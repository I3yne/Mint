//! Deterministic per-side ordering of RunService and startup handlers.
use crate::invariant::Invariant;
use crate::{
    config::Side,
    diagnostics::{Diagnostic, Result, Span},
    skeleton::ParsedClass,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::OnceLock,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    RunService,
    Phase,
}

pub fn event_kind(name: &str) -> Option<EventKind> {
    static EVENTS: OnceLock<BTreeMap<String, EventKind>> = OnceLock::new();
    EVENTS
        .get_or_init(|| {
            let data: serde_json::Value =
                serde_json::from_str(include_str!("../../../data/events.json"))
                    .invariant("event metadata");
            data["events"]
                .as_array()
                .invariant("event list")
                .iter()
                .filter_map(|event| {
                    let kind = match event["kind"].as_str()? {
                        "runservice" => EventKind::RunService,
                        "phase" => EventKind::Phase,
                        _ => return None,
                    };
                    Some((event["name"].as_str()?.to_owned(), kind))
                })
                .collect()
        })
        .get(name)
        .copied()
}

fn class_name(class: &ParsedClass) -> &str {
    class
        .header
        .schema
        .class_name
        .as_deref()
        .unwrap_or(&class.header.schema.name)
}

pub fn event_parameter_types(name: &str) -> Vec<String> {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../data/events.json")).invariant("event metadata");
    data["events"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|event| event["name"] == name)
        .and_then(|event| event["params"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|param| param["type"].as_str().map(str::to_owned))
        .collect()
}

#[derive(Debug, Default)]
pub struct Schedule {
    pub events: BTreeMap<String, Vec<String>>,
}

/// Sort independently per event. `before`/`after` names must resolve to a
/// class with that event on this side; ties prefer lower priority then name.
pub fn build(
    side: Side,
    inputs: &[(PathBuf, String)],
    classes: &[ParsedClass],
) -> Result<Schedule> {
    let mut events: BTreeMap<String, Vec<(usize, &crate::schema::Handler)>> = BTreeMap::new();
    for (id, class) in classes.iter().enumerate() {
        if !side.sees(&class.header.schema.side) {
            continue;
        }
        for handler in &class.header.schema.ons {
            if event_kind(&handler.target).is_some() {
                events
                    .entry(handler.target.clone())
                    .or_default()
                    .push((id, handler));
            }
        }
    }
    sort_events(side, inputs, classes, events)
}

type EventHandlers<'a> = BTreeMap<String, Vec<(usize, &'a crate::schema::Handler)>>;
fn sort_events(
    side: Side,
    inputs: &[(PathBuf, String)],
    classes: &[ParsedClass],
    events: EventHandlers<'_>,
) -> Result<Schedule> {
    let mut schedule = Schedule::default();
    for (event, handlers) in events {
        let mut names = BTreeMap::new();
        for (id, handler) in &handlers {
            let name = class_name(&classes[*id]);
            if names.insert(name.to_owned(), *id).is_some() {
                return Err(Diagnostic::error(
                    "MINT0701",
                    &inputs[*id].0,
                    &inputs[*id].1,
                    Span::line(&inputs[*id].1, handler.line),
                    format!(
                        "duplicate handler identity '{name}' for {event} on {}",
                        side.as_str()
                    ),
                    "use unique class names and one handler per event",
                )
                .into());
            }
        }
        let mut edges: BTreeMap<usize, BTreeSet<usize>> = handlers
            .iter()
            .map(|(id, _)| (*id, BTreeSet::new()))
            .collect();
        let mut indegree: BTreeMap<usize, usize> =
            handlers.iter().map(|(id, _)| (*id, 0)).collect();
        for (id, handler) in &handlers {
            for (target, before) in handler
                .order
                .before
                .iter()
                .map(|name| (name, true))
                .chain(handler.order.after.iter().map(|name| (name, false)))
            {
                let Some(other) = names.get(target) else {
                    return Err(Diagnostic::error(
                        "MINT0702",
                        &inputs[*id].0,
                        &inputs[*id].1,
                        Span::line(&inputs[*id].1, handler.line),
                        format!(
                            "ordering target '{target}' has no {event} handler on {}",
                            side.as_str()
                        ),
                        "choose a visible class with the same event handler",
                    )
                    .into());
                };
                let (from, to) = if before { (*id, *other) } else { (*other, *id) };
                if edges.get_mut(&from).invariant("event node").insert(to) {
                    *indegree.get_mut(&to).invariant("event node") += 1;
                }
            }
        }
        let mut ready: Vec<_> = handlers
            .iter()
            .filter(|(id, _)| indegree[id] == 0)
            .map(|(id, h)| (*id, h.order.priority.unwrap_or(0)))
            .collect();
        let priorities: BTreeMap<_, _> = handlers
            .iter()
            .map(|(id, h)| (*id, h.order.priority.unwrap_or(0)))
            .collect();
        let mut ordered = Vec::new();
        while !ready.is_empty() {
            ready.sort_by(|(a, pa), (b, pb)| {
                pa.cmp(pb)
                    .then_with(|| class_name(&classes[*a]).cmp(class_name(&classes[*b])))
            });
            let (id, _) = ready.remove(0);
            ordered.push(class_name(&classes[id]).to_owned());
            for next in &edges[&id] {
                let count = indegree.get_mut(next).invariant("event node");
                *count -= 1;
                if *count == 0 {
                    ready.push((*next, priorities[next]));
                }
            }
        }
        if ordered.len() != handlers.len() {
            let (id, handler) = handlers
                .iter()
                .find(|(id, _)| indegree[id] > 0)
                .invariant("cycle node");
            let blocked = handlers
                .iter()
                .filter(|(id, _)| indegree[id] > 0)
                .map(|(id, _)| class_name(&classes[*id]))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(Diagnostic::error(
                "MINT0703",
                &inputs[*id].0,
                &inputs[*id].1,
                Span::line(&inputs[*id].1, handler.line),
                format!("ordering cycle for {event}: {blocked}"),
                "remove a before/after edge",
            )
            .into());
        }
        schedule.events.insert(event, ordered);
    }
    Ok(schedule)
}

/// Compose component handler ordering onto its concrete host identity. Each
/// host/event has one scheduler batch even when several components contribute.
pub fn build_composed(
    side: Side,
    inputs: &[(PathBuf, String)],
    classes: &[ParsedClass],
    index: &crate::project::ProjectIndex,
) -> Result<Schedule> {
    fn collect(index: &crate::project::ProjectIndex, id: usize, out: &mut Vec<usize>) {
        for child in index.components_from(id) {
            collect(index, child, out);
            out.push(child);
        }
    }
    let mut merged: Vec<(usize, crate::schema::Handler)> = Vec::new();
    for (host, class) in classes.iter().enumerate() {
        if class.header.schema.is_component() || !side.sees(&class.header.schema.side) {
            continue;
        }
        let mut providers = Vec::new();
        collect(index, host, &mut providers);
        providers.push(host);
        let mut per_event: BTreeMap<String, crate::schema::Handler> = BTreeMap::new();
        for provider in providers {
            let mut local_events = BTreeSet::new();
            for handler in &classes[provider].header.schema.ons {
                if event_kind(&handler.target).is_none() {
                    continue;
                }
                if !local_events.insert(handler.target.as_str()) {
                    return Err(Diagnostic::error(
                        "MINT0701",
                        &inputs[provider].0,
                        &inputs[provider].1,
                        Span::line(&inputs[provider].1, handler.line),
                        format!("duplicate {} handler", handler.target),
                        "use one handler per event in each class or component",
                    )
                    .into());
                }
                if let Some(existing) = per_event.get_mut(&handler.target) {
                    if existing.order.priority.is_some()
                        && handler.order.priority.is_some()
                        && existing.order.priority != handler.order.priority
                    {
                        return Err(Diagnostic::error(
                            "MINT0701",
                            &inputs[provider].0,
                            &inputs[provider].1,
                            Span::line(&inputs[provider].1, handler.line),
                            format!(
                                "conflicting {} priorities on composed host '{}'",
                                handler.target,
                                class_name(class)
                            ),
                            "use the same priority on handlers combined into one host batch",
                        )
                        .into());
                    }
                    existing.order.priority = existing.order.priority.or(handler.order.priority);
                    existing
                        .order
                        .before
                        .extend(handler.order.before.iter().cloned());
                    existing
                        .order
                        .after
                        .extend(handler.order.after.iter().cloned());
                } else {
                    let mut merged_handler = handler.clone();
                    if provider != host {
                        merged_handler.line = class
                            .header
                            .schema
                            .components
                            .first()
                            .map_or(1, |usage| usage.line);
                    }
                    per_event.insert(handler.target.clone(), merged_handler);
                }
            }
        }
        merged.extend(per_event.into_values().map(|handler| (host, handler)));
    }
    let mut events: EventHandlers<'_> = BTreeMap::new();
    for (host, handler) in &merged {
        events
            .entry(handler.target.clone())
            .or_default()
            .push((*host, handler));
    }
    sort_events(side, inputs, classes, events)
}

fn table(schedule: &Schedule) -> String {
    let mut output = "{\n".to_owned();
    for (event, names) in &schedule.events {
        output.push_str(&format!("    {event} = {{ "));
        for (rank, name) in names.iter().enumerate() {
            output.push_str(&format!("{name} = {}, ", rank + 1));
        }
        output.push_str("},\n");
    }
    output.push('}');
    output
}
pub fn emit(schedule: &Schedule) -> String {
    format!(
        "--!strict\n-- [mint] generated schedule; lower rank runs first\nreturn {}\n",
        table(schedule)
    )
}
pub fn emit_combined(server: &Schedule, client: &Schedule, lune: bool) -> String {
    let require = if lune {
        "require(\"./Services\")"
    } else {
        "require(script.Parent.Services)"
    };
    format!(
        "--!strict\n-- [mint] generated side-aware scheduler ranks\nlocal Services = {require}\nlocal server = {}\nlocal client = {}\nreturn if Services.get(\"RunService\"):IsClient() then client else server\n",
        table(server),
        table(client)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::parse_class;
    fn sources(rows: &[(&str, &str)]) -> (Vec<(PathBuf, String)>, Vec<ParsedClass>) {
        let inputs: Vec<_> = rows
            .iter()
            .map(|(name, text)| (PathBuf::from(format!("{name}.mint")), text.to_string()))
            .collect();
        let classes = inputs
            .iter()
            .map(|(path, source)| parse_class(path, source, Some(Side::Shared)).unwrap())
            .collect();
        (inputs, classes)
    }
    #[test]
    fn system_shutdown_phase_is_server_only() {
        assert_eq!(super::event_kind("Shutdown"), Some(super::EventKind::Phase));
        assert_eq!(
            crate::sides::event_required_side("Shutdown"),
            Some(crate::config::Side::Server)
        );
        assert!(super::event_parameter_types("Shutdown").is_empty());
    }
    #[test]
    fn order_priority_ties_and_constraints() {
        let (inputs, classes) = sources(&[
            (
                "DifferentFile",
                "className Alpha\non Heartbeat(dt) after Gamma\nend\n",
            ),
            ("Beta", "on Heartbeat(dt) priority -2\nend\n"),
            ("Gamma", "on Heartbeat(dt)\nend\n"),
        ]);
        let schedule = build(Side::Server, &inputs, &classes).unwrap();
        assert_eq!(schedule.events["Heartbeat"], ["Beta", "Gamma", "Alpha"]);
        assert!(emit(&schedule).contains("Beta = 1, Gamma = 2, Alpha = 3"));
    }
    #[test]
    fn composed_schedule_uses_host_identity_and_merged_constraints() {
        let inputs = vec![
            (
                "Hero.mint".into(),
                "className Hero\nuse Health, Movement\non Heartbeat(dt)\nend\n".into(),
            ),
            (
                "Health.mint".into(),
                "extends Component\nclassName Health\non Heartbeat(dt) after ZClock\nend\n".into(),
            ),
            (
                "Movement.mint".into(),
                "extends Component\nclassName Movement\non Heartbeat(dt)\nend\n".into(),
            ),
            (
                "ZClock.mint".into(),
                "className ZClock\non Heartbeat(dt)\nend\n".into(),
            ),
        ];
        let (index, parsed) =
            crate::project_loader::index_sources(&inputs, Some(Side::Shared)).unwrap();
        let schedule = super::build_composed(Side::Server, &inputs, &parsed, &index).unwrap();
        assert_eq!(schedule.events["Heartbeat"], ["ZClock", "Hero"]);
        assert!(!super::emit(&schedule).contains("Health ="));
    }

    #[test]
    fn cycles_missing_targets_and_duplicates_are_diagnostics() {
        for (rows, code) in [
            (
                vec![
                    ("A", "on Startup() after B\nend\n"),
                    ("B", "on Startup() after A\nend\n"),
                ],
                "MINT0703",
            ),
            (vec![("A", "on Heartbeat(dt) before B\nend\n")], "MINT0702"),
            (
                vec![("A", "on Heartbeat(dt)\nend\non Heartbeat(dt)\nend\n")],
                "MINT0701",
            ),
        ] {
            let (inputs, classes) = sources(&rows);
            assert_eq!(
                build(Side::Server, &inputs, &classes).unwrap_err().0[0].code,
                code
            );
        }
    }
}
