//! Project-level composition graph and use-site checks for Component mixins.
use crate::invariant::Invariant;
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
        if (schema.is_component() || schema.is_system())
            && let Some(owned) = schema.owned_fields.first()
        {
            return Err(Diagnostic::error(
                "MINT1315",
                &inputs[id].0,
                &inputs[id].1,
                Span::at_line_column(&inputs[id].1, owned.line, owned.column),
                "owned fields require an ordinary host class",
                "move the owned field to a concrete class",
            )
            .into());
        }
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
    validate_members(inputs, parsed, index, &edges)?;
    for (from, targets) in edges.into_iter().enumerate() {
        for target in targets {
            index
                .add_component_use(from, target)
                .invariant("validated component use");
        }
    }
    Ok(())
}

/// A computed self index can name any required host field. Reject writes rather
/// than guessing the field and silently missing a replicated mutation.
pub(crate) fn has_dynamic_self_write(body: &str) -> bool {
    use full_moon::{
        ast::{
            Assignment, CompoundAssignment, Expression, FunctionArgs, FunctionCall, Index, Prefix,
            Suffix, Var,
        },
        visitors::Visitor,
    };
    fn dynamic(var: &Var) -> bool {
        let Var::Expression(expr) = var else {
            return false;
        };
        if !matches!(expr.prefix(), Prefix::Name(name) if name.token().to_string() == "self") {
            return false;
        }
        matches!(expr.suffixes().next(), Some(Suffix::Index(Index::Brackets { expression, .. })) if !matches!(expression.as_ref(), Expression::String(token) if matches!(token.token().token_type(), full_moon::tokenizer::TokenType::StringLiteral { literal, .. } if !literal.contains('\\'))))
    }
    struct Scan(bool);
    impl Visitor for Scan {
        fn visit_assignment(&mut self, node: &Assignment) {
            self.0 |= node.variables().iter().any(dynamic);
        }
        fn visit_compound_assignment(&mut self, node: &CompoundAssignment) {
            self.0 |= dynamic(node.lhs());
        }
        fn visit_function_call(&mut self, node: &FunctionCall) {
            let Prefix::Name(root) = node.prefix() else {
                return;
            };
            if root.token().to_string() != "table" {
                return;
            }
            let suffixes = node.suffixes().collect::<Vec<_>>();
            if let [
                Suffix::Index(Index::Dot { name, .. }),
                Suffix::Call(full_moon::ast::Call::AnonymousCall(args)),
                ..,
            ] = suffixes.as_slice()
            {
                if !matches!(
                    name.token().to_string().as_str(),
                    "insert" | "remove" | "clear" | "sort" | "move"
                ) {
                    return;
                }
                if let FunctionArgs::Parentheses { arguments, .. } = args.as_ref()
                    && let Some(Expression::Var(var)) = arguments.iter().next()
                {
                    self.0 |= dynamic(var);
                }
            }
        }
    }
    let Ok(ast) = full_moon::parse(body) else {
        return true;
    };
    let mut scan = Scan(false);
    scan.visit_ast(&ast);
    scan.0
}

/// A binding may read a replica field, but it must not let the replica itself
/// escape into a local, call, return, table, or method receiver where later
/// writes would evade the direct target-write collector.
pub(crate) fn has_escaped_binding_target(body: &str) -> bool {
    let Ok(tokens) = crate::lexer::tokenize(Path::new("binding"), body) else {
        return true;
    };
    let tokens: Vec<_> = tokens
        .iter()
        .filter(|token| !token.trivia && !token.text.is_empty())
        .collect();
    for (i, token) in tokens.iter().enumerate() {
        if token.text != "self" {
            continue;
        }
        // A computed read can retrieve target just as a computed write can
        // replace it. Only simple unescaped literal string keys are provable.
        if tokens.get(i + 1).is_some_and(|t| t.text == "[") {
            let literal = tokens.get(i + 2).is_some_and(|t| {
                matches!(t.kind, full_moon::tokenizer::TokenKind::StringLiteral)
                    && (t.text.starts_with('"') || t.text.starts_with('\''))
                    && !t.text.contains('\\')
            });
            if !literal || tokens.get(i + 3).is_none_or(|t| t.text != "]") {
                return true;
            }
        }
        let end = if tokens.get(i + 1).is_some_and(|t| t.text == ".")
            && tokens.get(i + 2).is_some_and(|t| t.text == "target")
        {
            Some(i + 3)
        } else if tokens.get(i + 1).is_some_and(|t| t.text == "[")
            && tokens
                .get(i + 2)
                .is_some_and(|t| matches!(t.text, "\"target\"" | "'target'"))
            && tokens.get(i + 3).is_some_and(|t| t.text == "]")
        {
            Some(i + 4)
        } else {
            None
        };
        if let Some(end) = end
            && !tokens
                .get(end)
                .is_some_and(|next| matches!(next.text, "." | "["))
        {
            return true;
        }
    }
    false
}

/// Conservative alias guard: a component cannot let `self` escape while it
/// requires replicated state. Non-scalar required values cannot safely be
/// exposed at all without interprocedural alias analysis.
pub(crate) fn has_unsafe_replication_alias(
    body: &str,
    field: &str,
    type_name: Option<&str>,
) -> bool {
    let scalar = matches!(
        type_name.map(str::trim),
        Some("number" | "string" | "boolean" | "Vector2" | "Vector3" | "CFrame" | "Color3")
    );
    let Ok(tokens) = crate::lexer::tokenize(Path::new("component"), body) else {
        return true;
    };
    let tokens: Vec<_> = tokens
        .iter()
        .filter(|token| !token.trivia && !token.text.is_empty())
        .collect();
    for (i, token) in tokens.iter().enumerate() {
        if token.text != "self" {
            continue;
        }
        let Some(next) = tokens.get(i + 1) else {
            return true;
        };
        if !matches!(next.text, "." | "[" | ":") {
            return true;
        }
        if !scalar {
            if next.text == "." && tokens.get(i + 2).is_some_and(|name| name.text == field) {
                return true;
            }
            if next.text == "[" {
                let Some(name) = tokens.get(i + 2) else {
                    return true;
                };
                let literal = name
                    .text
                    .strip_prefix('"')
                    .and_then(|x| x.strip_suffix('"'))
                    .or_else(|| {
                        name.text
                            .strip_prefix('\'')
                            .and_then(|x| x.strip_suffix('\''))
                    });
                if literal.is_none() || literal == Some(field) {
                    return true;
                }
            }
        }
    }
    false
}

/// Validate each concrete host against the complete flattened component set.
/// Requirements are contracts, not members; lifecycle hooks are intentionally
/// chained rather than treated as conflicting names.
fn validate_members(
    inputs: &[(PathBuf, String)],
    parsed: &[ParsedClass],
    index: &ProjectIndex,
    edges: &[Vec<usize>],
) -> Result<()> {
    use crate::schema::{MethodKind, RequirementKind};
    use std::collections::{BTreeMap, BTreeSet};
    fn flatten(id: usize, edges: &[Vec<usize>], out: &mut Vec<usize>) {
        for &next in &edges[id] {
            flatten(next, edges, out);
            out.push(next);
        }
    }
    for host in 0..parsed.len() {
        if parsed[host].header.schema.is_component() || edges[host].is_empty() {
            continue;
        }
        let mut components = vec![];
        flatten(host, edges, &mut components);
        let mut providers = vec![host];
        let mut current = host;
        let mut seen = BTreeSet::new();
        while seen.insert(current) {
            let schema = &parsed[current].header.schema;
            if matches!(schema.parent.as_str(), "Object" | "System" | "Component") {
                break;
            }
            let Some(parent) = index.resolve(&schema.parent, &schema.side).or_else(|| {
                let relative = inputs[current]
                    .0
                    .parent()
                    .unwrap_or(Path::new(""))
                    .join(&schema.parent)
                    .with_extension("mint");
                inputs.iter().position(|(p, _)| *p == relative)
            }) else {
                break;
            };
            providers.push(parent);
            // Inherited compositions participate in the host's visible surface.
            flatten(parent, edges, &mut components);
            current = parent;
        }
        let mut names: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for &id in &providers {
            let schema = &parsed[id].header.schema;
            for field in &schema.fields {
                if !field.private {
                    names.entry(&field.name).or_insert((id, field.line));
                }
            }
            for method in &schema.methods {
                if !matches!(method.kind, MethodKind::Private | MethodKind::Static)
                    && !matches!(method.name.as_str(), "_init" | "_ready" | "_destroy")
                {
                    names.entry(&method.name).or_insert((id, method.line));
                }
            }
            for signal in &schema.signals {
                names.entry(&signal.name).or_insert((id, signal.line));
            }
        }
        let use_site = &parsed[host].header.schema.components[0];
        let at = || Span::at_line_column(&inputs[host].1, use_site.line, use_site.column);
        for &id in &components {
            let schema = &parsed[id].header.schema;
            let members = schema
                .fields
                .iter()
                .filter(|f| !f.private && !f.is_static)
                .map(|f| (f.name.as_str(), f.line))
                .chain(
                    schema
                        .methods
                        .iter()
                        .filter(|m| {
                            !matches!(m.kind, MethodKind::Private | MethodKind::Static)
                                && !matches!(m.name.as_str(), "_init" | "_ready" | "_destroy")
                        })
                        .map(|m| (m.name.as_str(), m.line)),
                )
                .chain(schema.signals.iter().map(|s| (s.name.as_str(), s.line)));
            for (name, line) in members {
                if let Some((other, other_line)) = names.insert(name, (id, line)) {
                    let mut diagnostic = Diagnostic::error(
                        "MINT1307",
                        &inputs[host].0,
                        &inputs[host].1,
                        at(),
                        format!("component member '{name}' collides with another member"),
                        "rename one of the conflicting members",
                    );
                    diagnostic.related.push(format!(
                        "{}:{} and {}:{}",
                        inputs[other].0.display(),
                        other_line,
                        inputs[id].0.display(),
                        line
                    ));
                    return Err(diagnostic.into());
                }
            }
        }
        providers.extend(components.iter().copied());
        for &id in &components {
            for req in &parsed[id].header.schema.requirements {
                let valid = providers
                    .iter()
                    .copied()
                    .filter(|&provider| provider != id)
                    .any(|provider| {
                        let schema = &parsed[provider].header.schema;
                        match req.kind {
                            RequirementKind::Var => schema.fields.iter().any(|field| {
                                !field.private
                                    && !field.is_static
                                    && field.name == req.name
                                    && crate::interface_file::normalize_luau_type(
                                        field.type_name.as_deref(),
                                    ) == crate::interface_file::normalize_luau_type(
                                        req.type_name.as_deref(),
                                    )
                            }),
                            RequirementKind::Func => schema.methods.iter().any(|method| {
                                !matches!(method.kind, MethodKind::Private | MethodKind::Static)
                                    && method.name == req.name
                                    && crate::interface_file::normalize_luau_type(
                                        method.returns.as_deref(),
                                    ) == crate::interface_file::normalize_luau_type(
                                        req.returns.as_deref(),
                                    )
                                    && method.params.len() == req.params.len()
                                    && method.params.iter().zip(&req.params).all(|(a, b)| {
                                        crate::interface_file::normalize_luau_type(
                                            a.type_name.as_deref(),
                                        ) == crate::interface_file::normalize_luau_type(
                                            b.type_name.as_deref(),
                                        )
                                    })
                            }),
                        }
                    });
                if !valid {
                    let mut diagnostic = Diagnostic::error(
                        "MINT1308",
                        &inputs[host].0,
                        &inputs[host].1,
                        at(),
                        format!(
                            "component requirement '{}' is missing or has a mismatched type",
                            req.name
                        ),
                        "provide a public member with the required declared signature",
                    );
                    diagnostic.related.push(format!(
                        "required at {}:{}",
                        inputs[id].0.display(),
                        req.line
                    ));
                    return Err(diagnostic.into());
                }
                if req.kind == RequirementKind::Var
                    && providers.iter().any(|&provider| {
                        parsed[provider].header.schema.fields.iter().any(|field| {
                            field.name == req.name
                                && field.annotations.iter().any(|a| a == "replicated")
                        })
                    })
                {
                    let fields = vec![req.name.clone()];
                    for function in &parsed[id].functions {
                        let source = &inputs[id].1;
                        let body = &source[function.body.clone()];
                        let lowered = crate::body::prepass::transform(
                            &inputs[id].0,
                            body,
                            source,
                            function.body.start,
                        )?;
                        let params = function
                            .params
                            .iter()
                            .map(|p| crate::body::ParamSpec {
                                name: p.name.clone(),
                                source_location: None,
                            })
                            .collect::<Vec<_>>();
                        let resolved =
                            crate::body::resolve_body(&lowered.text, &fields, &params, 1).map_err(
                                |errors| {
                                    let first = &errors[0];
                                    Diagnostic::error(
                                        first.code,
                                        &inputs[id].0,
                                        source,
                                        Span::line(
                                            source,
                                            function.line + first.location.line.saturating_sub(1),
                                        ),
                                        first.message.clone(),
                                        "rename a shadowing binding or correct this component body",
                                    )
                                },
                            )?;
                        if has_unsafe_replication_alias(
                            &resolved.0,
                            &req.name,
                            req.type_name.as_deref(),
                        ) {
                            let mut diagnostic = Diagnostic::error(
                                "MINT1309",
                                &inputs[host].0,
                                &inputs[host].1,
                                at(),
                                "component may alias required replicated state",
                                "read scalar fields directly; access mutable replicated values through host functions",
                            );
                            diagnostic.related.push(format!(
                                "potential alias in {} near line {}",
                                inputs[id].0.display(),
                                function.line
                            ));
                            return Err(diagnostic.into());
                        }
                        if has_dynamic_self_write(&resolved.0) {
                            let mut diagnostic = Diagnostic::error(
                                "MINT1309",
                                &inputs[host].0,
                                &inputs[host].1,
                                at(),
                                "component has a computed self write that may target a required replicated field",
                                "use a named non-replicated field or a requires func implemented by the host",
                            );
                            diagnostic.related.push(format!(
                                "computed write in {} near line {}",
                                inputs[id].0.display(),
                                function.line
                            ));
                            return Err(diagnostic.into());
                        }
                        if let Some(write) =
                            crate::body::replication::collect(&resolved.0, &fields).first()
                        {
                            let resolved_line = Span::new(&resolved.0, write.start, write.end).line;
                            let mut diagnostic = Diagnostic::error(
                                "MINT1309",
                                &inputs[host].0,
                                &inputs[host].1,
                                at(),
                                format!(
                                    "component writes required replicated field '{}'",
                                    req.name
                                ),
                                "read the field freely, but perform writes through a requires func implemented by the host",
                            );
                            diagnostic.related.push(format!(
                                "write in {} near line {}",
                                inputs[id].0.display(),
                                function.line + resolved_line.saturating_sub(2)
                            ));
                            return Err(diagnostic.into());
                        }
                    }
                }
            }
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
    fn component_members_do_not_create_spurious_class_imports() {
        let host = source(
            "Host.mint",
            "className Host\nuse Health\nfunc Die()\nend\nfunc Act()\n    Hit()\nend\n",
        );
        let health = source(
            "Health.mint",
            "extends Component\nclassName Health\nrequires func Die()\nfunc Hit()\n    Die()\nend\n",
        );
        let die = source("Die.mint", "className Die\n");
        let hit = source("Hit.mint", "className Hit\n");
        let (index, _) = index_sources(&[host, health, die, hit], Some(Side::Shared)).unwrap();
        assert!(!index.value_imports_from(1).any(|id| id == 2));
        assert!(!index.value_imports_from(0).any(|id| id == 3));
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
        let passthrough = source("Host.mint", "local item = Health.new()\n");
        let error =
            index_sources(&[component.clone(), passthrough], Some(Side::Shared)).unwrap_err();
        assert_eq!(
            (
                error.0[0].code,
                error.0[0].span.line,
                error.0[0].span.column
            ),
            ("MINT1312", 1, 21)
        );
        let host = source("Host.mint", "var item = Health.new()\n");
        let error = index_sources(&[component.clone(), host], Some(Side::Shared)).unwrap_err();
        assert_eq!(
            (
                error.0[0].code,
                error.0[0].span.line,
                error.0[0].span.column
            ),
            ("MINT1312", 1, 19)
        );
        let host = source(
            "Host.mint",
            "func Make(Health: any)\n    Health.new()\nend\n",
        );
        assert!(index_sources(&[component, host], Some(Side::Shared)).is_ok());
    }
    #[test]
    fn component_requirements_and_collisions_are_checked_at_use_site() {
        let health = source(
            "Health.mint",
            "extends Component\nclassName Health\nrequires var owner: Instance?\nrequires func Die(reason: string): boolean\nvar hp: number = 100\n",
        );
        let host = source(
            "Host.mint",
            "use Health\nvar owner: Instance? = nil\nfunc Die(reason: string): boolean\n    return true\nend\n",
        );
        assert!(index_sources(&[host, health.clone()], Some(Side::Shared)).is_ok());
        for (host, code) in [
            (
                "use Health\nvar owner: string = \"x\"\nfunc Die(reason: string): boolean\n return true\nend\n",
                "MINT1308",
            ),
            (
                "use Health\nvar owner: Instance? = nil\nfunc Die(reason: number): boolean\n return true\nend\n",
                "MINT1308",
            ),
            (
                "use Health\nvar hp: number = 1\nvar owner: Instance? = nil\nfunc Die(reason: string): boolean\n return true\nend\n",
                "MINT1307",
            ),
        ] {
            let errors = index_sources(
                &[source("Host.mint", host), health.clone()],
                Some(Side::Shared),
            )
            .unwrap_err();
            assert_eq!(
                (
                    errors.0[0].code,
                    errors.0[0].span.line,
                    errors.0[0].span.column
                ),
                (code, 1, 5)
            );
            assert!(!errors.0[0].related.is_empty());
        }
        let base = source(
            "Base.mint",
            "className Base\nvar owner: Instance? = nil\nfunc Die(reason: string): boolean\n return true\nend\n",
        );
        let host = source("Host.mint", "extends Base\nuse Health\n");
        assert!(index_sources(&[host, health.clone(), base], Some(Side::Shared)).is_ok());
        let sibling = source(
            "Other.mint",
            "extends Component\nclassName Other\nvar hp: number = 10\n",
        );
        let host = source(
            "Host.mint",
            "use Health, Other\nvar owner: Instance? = nil\nfunc Die(reason: string): boolean\n return true\nend\n",
        );
        assert_eq!(
            index_sources(&[host, health, sibling], Some(Side::Shared))
                .unwrap_err()
                .0[0]
                .code,
            "MINT1307"
        );
    }

    #[test]
    fn component_required_replicated_fields_are_read_only() {
        let plugins =
            crate::plugins::PluginSet::load(std::path::Path::new("."), &["replication".into()])
                .unwrap();
        let host = source(
            "Host.mint",
            "use Health\n@replicated var hp: number = 100\n",
        );
        for body in ["hp -= 1", "self.hp = 0", "self[\"hp\"] = 0"] {
            let comp = source(
                "Health.mint",
                &format!(
                    "extends Component\nclassName Health\nrequires var hp: number\nfunc Hit()\n    {body}\nend\n"
                ),
            );
            let e = crate::project_loader::index_sources_with_plugins(
                &[host.clone(), comp],
                Some(Side::Shared),
                &plugins,
            )
            .unwrap_err();
            assert_eq!(
                (e.0[0].code, e.0[0].span.line, e.0[0].span.column),
                ("MINT1309", 1, 5)
            );
        }
        let nested_host = source(
            "Host.mint",
            "use Outer\n@replicated var items: {number} = {}\n",
        );
        let outer = source(
            "Outer.mint",
            "extends Component\nclassName Outer\nuse Health\n",
        );
        for body in [
            "items[1] = 3",
            "table.insert(items, 3)",
            "table.insert(self[\"items\"], 3)",
            "table.insert(self[key], 3)",
        ] {
            let comp = source(
                "Health.mint",
                &format!(
                    "extends Component\nclassName Health\nrequires var items: {{number}}\nfunc Hit()\n    {body}\nend\n"
                ),
            );
            let e = crate::project_loader::index_sources_with_plugins(
                &[nested_host.clone(), outer.clone(), comp],
                Some(Side::Shared),
                &plugins,
            )
            .unwrap_err();
            assert_eq!(e.0[0].code, "MINT1309", "{body}: {e:?}");
        }
        for body in [
            "local other = self; other.hp = 0",
            "local other = (self); other.hp = 0",
            "return self",
        ] {
            let comp = source(
                "Health.mint",
                &format!(
                    "extends Component\nclassName Health\nrequires var hp: number\nfunc Hit()\n    {body}\nend\n"
                ),
            );
            let error = crate::project_loader::index_sources_with_plugins(
                &[host.clone(), comp],
                Some(Side::Shared),
                &plugins,
            )
            .unwrap_err();
            assert_eq!(error.0[0].code, "MINT1309", "{body}");
        }
        for body in [
            "local alias = items; alias[1] = 3",
            "local alias = items; table.insert(alias, 3)",
            "return items",
            "local alias = self[key]; table.insert(alias, 3)",
        ] {
            let comp = source(
                "Health.mint",
                &format!(
                    "extends Component\nclassName Health\nrequires var items: {{number}}\nfunc Hit()\n    {body}\nend\n"
                ),
            );
            let error = crate::project_loader::index_sources_with_plugins(
                &[nested_host.clone(), outer.clone(), comp],
                Some(Side::Shared),
                &plugins,
            )
            .unwrap_err();
            assert_eq!(error.0[0].code, "MINT1309", "{body}");
        }
        let comp = source(
            "Health.mint",
            "extends Component\nclassName Health\nrequires var hp: number\nfunc Peek(): number\n    return hp\nend\n",
        );
        assert!(
            crate::project_loader::index_sources_with_plugins(
                &[host, comp],
                Some(Side::Shared),
                &plugins
            )
            .is_ok()
        );
    }

    #[test]
    fn component_graph_reports_bad_targets_context_cycles_and_depth() {
        type GraphCase<'a> = (&'a [(&'a str, &'a str)], &'a str, usize, usize);
        let tests: &[GraphCase<'_>] = &[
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
