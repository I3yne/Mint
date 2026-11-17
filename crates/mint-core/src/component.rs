//! Project-level composition graph and use-site checks for Component mixins.
use crate::{
    diagnostics::{Diagnostic, Result, Span},
    project::ProjectIndex,
    skeleton::ParsedClass,
};
use std::path::{Component, Path, PathBuf};

/// Lexical normalization also works for in-memory source fixtures, where paths do
/// not necessarily exist and canonicalize would be both racy and unusable.
fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(result.components().next_back(), Some(Component::Normal(_))) {
                    result.pop();
                } else {
                    result.push("..");
                }
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

/// Resolve ordered `use` edges, then reject cycles and more than two nested
/// component levels before adding edges to the ordinary dependency graph.
pub(crate) fn resolve_uses(
    inputs: &[(PathBuf, String)],
    parsed: &[ParsedClass],
    index: &mut ProjectIndex,
) -> Result<()> {
    let mut edges: Vec<Vec<usize>> = vec![vec![]; parsed.len()];
    for (id, class) in parsed.iter().enumerate() {
        let schema = &class.header.schema;
        if !schema.is_component()
            && let Some(req) = schema.requirements.first()
        {
            return Err(Diagnostic::error(
                "MINT1305",
                &inputs[id].0,
                &inputs[id].1,
                Span::at_line_column(&inputs[id].1, req.line, req.column),
                "requires declarations belong only to Component mixins",
                "move this requirement into a Component",
            )
            .into());
        }
        for usage in &schema.components {
            let at = Span::at_line_column(&inputs[id].1, usage.line, usage.column);
            let target = if usage.is_path {
                let path = Path::new(&usage.target);
                if path.is_absolute() {
                    None
                } else {
                    let mut joined = inputs[id].0.parent().unwrap_or(Path::new("")).join(path);
                    if joined.extension().is_none() {
                        joined.set_extension("mint");
                    }
                    let wanted = normalize(&joined);
                    inputs
                        .iter()
                        .position(|(candidate, _)| normalize(candidate) == wanted)
                }
            } else {
                index.resolve(&usage.target, &schema.side)
            };
            let Some(target) = target else {
                return Err(Diagnostic::error(
                    "MINT1304",
                    &inputs[id].0,
                    &inputs[id].1,
                    at,
                    format!(
                        "component '{}' was not found or is not visible",
                        usage.target
                    ),
                    "use a visible Component className or a relative source path",
                )
                .into());
            };
            if !schema.side.sees(&parsed[target].header.schema.side)
                || !parsed[target].header.schema.is_component()
            {
                return Err(Diagnostic::error(
                    "MINT1304",
                    &inputs[id].0,
                    &inputs[id].1,
                    at,
                    format!("'{}' is not a visible Component mixin", usage.target),
                    "use a visible class declared with extends Component",
                )
                .into());
            }
            edges[id].push(target);
        }
    }
    fn visit_cycle(
        node: usize,
        edges: &[Vec<usize>],
        active: &mut Vec<usize>,
        done: &mut [bool],
        parsed: &[ParsedClass],
        inputs: &[(PathBuf, String)],
    ) -> Result<()> {
        active.push(node);
        for (edge, &next) in edges[node].iter().enumerate() {
            if let Some(start) = active.iter().position(|&id| id == next) {
                let usage = &parsed[node].header.schema.components[edge];
                let names = active[start..]
                    .iter()
                    .chain(std::iter::once(&next))
                    .map(|&id| {
                        parsed[id]
                            .header
                            .schema
                            .class_name
                            .as_deref()
                            .unwrap_or(&parsed[id].header.schema.name)
                    })
                    .collect::<Vec<_>>()
                    .join(" -> ");
                return Err(Diagnostic::error(
                    "MINT1306",
                    &inputs[node].0,
                    &inputs[node].1,
                    Span::at_line_column(&inputs[node].1, usage.line, usage.column),
                    format!("component use cycle: {names}"),
                    "remove a use edge to break the cycle",
                )
                .into());
            }
            if !done[next] {
                visit_cycle(next, edges, active, done, parsed, inputs)?;
            }
        }
        active.pop();
        done[node] = true;
        Ok(())
    }
    let mut done = vec![false; parsed.len()];
    for node in 0..parsed.len() {
        if !done[node] {
            visit_cycle(node, &edges, &mut vec![], &mut done, parsed, inputs)?;
        }
    }
    fn depth(
        node: usize,
        level: usize,
        edges: &[Vec<usize>],
        parsed: &[ParsedClass],
        inputs: &[(PathBuf, String)],
    ) -> Result<()> {
        for (edge, &next) in edges[node].iter().enumerate() {
            if level >= 2 {
                let usage = &parsed[node].header.schema.components[edge];
                return Err(Diagnostic::error(
                    "MINT1306",
                    &inputs[node].0,
                    &inputs[node].1,
                    Span::at_line_column(&inputs[node].1, usage.line, usage.column),
                    "component nesting exceeds depth 2",
                    "flatten the composition to at most two Component levels",
                )
                .into());
            }
            depth(next, level + 1, edges, parsed, inputs)?;
        }
        Ok(())
    }
    for node in 0..parsed.len() {
        depth(node, 0, &edges, parsed, inputs)?;
    }
    for (from, targets) in edges.into_iter().enumerate() {
        for target in targets {
            index
                .add_component_use(from, target)
                .expect("validated component use");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{config::Side, project_loader::index_sources};
    use std::path::PathBuf;
    fn source(path: &str, text: &str) -> (PathBuf, String) {
        (path.into(), text.into())
    }
    #[test]
    fn component_graph_resolves_ordered_names_and_relative_paths() {
        let inputs = vec![
            source(
                "src/Hero.mint",
                "className Hero\nuse Health, \"./components/Movement.mint\"\n",
            ),
            source(
                "src/components/Health.mint",
                "extends Component\nclassName Health\nuse \"./Nested\"\n",
            ),
            source("src/components/Movement.mint", "extends Component\n"),
            source("src/components/Nested.mint", "extends Component\n"),
        ];
        let (index, _) = index_sources(&inputs, Some(Side::Shared)).unwrap();
        assert_eq!(index.components_from(0).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(index.components_from(1).collect::<Vec<_>>(), vec![3]);
        assert!(index.imports_from(0).any(|id| id == 1));
        assert!(index.imports_from(0).any(|id| id == 2));
    }
    #[test]
    fn component_construction_is_rejected_without_rejecting_shadowed_names() {
        let component = source("Health.mint", "extends Component\nclassName Health\n");
        let host = source("Host.mint", "func Make()\n    Health.new()\nend\n");
        let error = index_sources(&[component.clone(), host], Some(Side::Shared)).unwrap_err();
        assert_eq!(
            (
                error.0[0].code,
                error.0[0].span.line,
                error.0[0].span.column
            ),
            ("MINT1312", 2, 12)
        );
        let host = source(
            "Host.mint",
            "func Make(Health: any)\n    Health.new()\nend\n",
        );
        assert!(index_sources(&[component, host], Some(Side::Shared)).is_ok());
    }
    #[test]
    fn component_graph_reports_bad_targets_context_cycles_and_depth() {
        let tests: &[(&[(&str, &str)], &str, usize, usize)] = &[
            (&[("Hero.mint", "use Missing\n")], "MINT1304", 1, 5),
            (
                &[
                    ("Hero.mint", "use Other\n"),
                    ("Other.mint", "className Other\n"),
                ],
                "MINT1304",
                1,
                5,
            ),
            (
                &[("Hero.mint", "use \"/absolute.mint\"\n")],
                "MINT1304",
                1,
                5,
            ),
            (
                &[("Hero.mint", "requires var x: number\n")],
                "MINT1305",
                1,
                14,
            ),
            (
                &[
                    ("A.mint", "extends Component\nclassName A\nuse B\n"),
                    ("B.mint", "extends Component\nclassName B\nuse A\n"),
                ],
                "MINT1306",
                3,
                5,
            ),
            (
                &[
                    ("Host.mint", "use A\n"),
                    ("A.mint", "extends Component\nclassName A\nuse B\n"),
                    ("B.mint", "extends Component\nclassName B\nuse C\n"),
                    ("C.mint", "extends Component\nclassName C\n"),
                ],
                "MINT1306",
                3,
                5,
            ),
            (
                &[
                    ("Host.mint", "extends A\n"),
                    ("A.mint", "extends Component\nclassName A\n"),
                ],
                "MINT1312",
                1,
                9,
            ),
        ];
        for (files, code, line, column) in tests {
            let inputs = files
                .iter()
                .map(|(name, body)| source(name, body))
                .collect::<Vec<_>>();
            let errors = index_sources(&inputs, Some(Side::Shared)).unwrap_err();
            assert_eq!(
                (
                    errors.0[0].code,
                    errors.0[0].span.line,
                    errors.0[0].span.column
                ),
                (*code, *line, *column),
                "{errors:?}"
            );
        }
    }
}
