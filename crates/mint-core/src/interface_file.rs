//! Interface signatures are compile-time contracts, not executable bodies.
use crate::invariant::Invariant;
use crate::{
    config::valid_identifier,
    diagnostics::{Diagnostic, Result, Span},
    lexer::tokenize,
    schema::Parameter,
};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Debug)]
pub struct InterfaceMember {
    pub name: String,
    pub signal: bool,
    pub params: Vec<Parameter>,
    pub returns: Option<String>,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct InterfaceFile {
    pub name: String,
    pub members: Vec<InterfaceMember>,
    pub span: Span,
}

pub fn parse(path: &Path, source: &str) -> Result<InterfaceFile> {
    let tokens = tokenize(path, source)?;
    let mut lines: Vec<Vec<_>> = Vec::new();
    for token in tokens
        .iter()
        .filter(|token| !token.trivia && !token.text.is_empty())
    {
        if lines.len() < token.span.line {
            lines.resize_with(token.span.line, Vec::new);
        }
        lines[token.span.line - 1].push(token);
    }
    let mut lines = lines.into_iter().filter(|line| !line.is_empty());
    let err = |span: Span, message: &str| {
        Diagnostic::error(
            "MINT0101",
            path,
            source,
            span,
            message,
            "use interface Name with typed func/signal signatures and a closing end",
        )
    };
    let first = lines
        .next()
        .ok_or_else(|| err(Span::new(source, 0, 0), "missing interface declaration"))?;
    if first.len() != 2 || first[0].text != "interface" || !valid_identifier(first[1].text) {
        return Err(err(first[0].span.clone(), "invalid interface declaration").into());
    }
    let mut members = Vec::new();
    let mut names = BTreeSet::new();
    let mut closed = false;
    for line in lines {
        if closed {
            return Err(err(line[0].span.clone(), "code after interface end").into());
        }
        if line.len() == 1 && line[0].text == "end" {
            closed = true;
            continue;
        }
        if line.len() < 4
            || !matches!(line[0].text, "func" | "signal")
            || !valid_identifier(line[1].text)
            || line[2].text != "("
        {
            return Err(err(
                line[0].span.clone(),
                "interface allows only func and signal signatures",
            )
            .into());
        }
        if !names.insert(line[1].text) {
            return Err(err(line[1].span.clone(), "duplicate interface member").into());
        }
        let mut depth = 0i32;
        let mut close = None;
        for (i, token) in line.iter().enumerate().skip(2) {
            match token.text {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let close =
            close.ok_or_else(|| err(line[2].span.clone(), "unterminated interface parameters"))?;
        let params = crate::skeleton::parameters(path, source, &line[3..close])?;
        if params
            .iter()
            .any(|param| param.type_name.is_none() || param.default.is_some())
        {
            return Err(err(
                line[0].span.clone(),
                "interface parameters must have types and no defaults",
            )
            .into());
        }
        let returns = if close + 1 == line.len() {
            None
        } else {
            if line[0].text == "signal" || line[close + 1].text != ":" || close + 2 == line.len() {
                return Err(err(
                    line[close + 1].span.clone(),
                    "invalid interface return annotation",
                )
                .into());
            }
            Some(
                source[line[close + 2].span.start
                    ..line
                        .last()
                        .invariant("a logical line holds at least one token")
                        .span
                        .end]
                    .trim()
                    .to_owned(),
            )
        };
        for ty in params
            .iter()
            .filter_map(|param| param.type_name.as_deref())
            .chain(returns.iter().map(String::as_str))
        {
            if !full_moon::parse(&format!("type __InterfaceType = {ty}")).is_ok_and(|ast| {
                ast.nodes().stmts().count() == 1 && ast.nodes().last_stmt().is_none()
            }) {
                return Err(err(line[0].span.clone(), "invalid interface type annotation").into());
            }
        }
        members.push(InterfaceMember {
            name: line[1].text.to_owned(),
            signal: line[0].text == "signal",
            params,
            returns,
            span: line[1].span.clone(),
        });
    }
    if !closed {
        return Err(err(first[0].span.clone(), "interface is missing end").into());
    }
    Ok(InterfaceFile {
        name: first[1].text.to_owned(),
        members,
        span: first[1].span.clone(),
    })
}

/// Emit an interface module independently of host classes. Imported signature
/// types and host intersections are wired by the project build separately.
pub fn emit(
    interface: &InterfaceFile,
    signal_require: Option<&str>,
    imports: &[crate::codegen::Import<'_>],
) -> Result<String> {
    let mut members = Vec::new();
    for member in &interface.members {
        let types = member
            .params
            .iter()
            .map(|param| param.type_name.as_deref().unwrap_or("any"))
            .collect::<Vec<_>>()
            .join(", ");
        if member.signal {
            if signal_require.is_none() {
                return Err(Diagnostic::error(
                    "MINT0101",
                    "interface",
                    "",
                    Span::default(),
                    "interface signal requires Signal runtime",
                    "supply the Signal module",
                )
                .into());
            }
            members.push(format!("{}: __mint_Signal.Signal<{types}>", member.name));
        } else {
            let args = if types.is_empty() {
                String::new()
            } else {
                format!(", {types}")
            };
            members.push(format!(
                "{}: (self: {}{args}) -> {}",
                member.name,
                interface.name,
                member.returns.as_deref().unwrap_or("()")
            ));
        }
    }
    let signal = signal_require
        .map(|require| format!("local __mint_Signal = {require}\n"))
        .unwrap_or_default();
    let name = &interface.name;
    let imports = imports
        .iter()
        .map(|import| {
            format!(
                "local {name} = {require}; type {name} = {name}.{name}\n",
                name = import.name,
                require = import.require
            )
        })
        .collect::<String>();
    Ok(format!(
        "--!strict\n{signal}{imports}export type {name} = {{ {} }}\nlocal {name} = {{}}\nfunction {name}.is(value: any): boolean\n    if type(value) ~= \"table\" then return false end\n    local class = getmetatable(value)\n    return type(class) == \"table\" and ((rawget(class, \"__implements\") :: any) or {{}})[\"{name}\"] == true\nend\nfunction {name}.cast(value: any): {name}?\n    return if {name}.is(value) then value :: {name} else nil\nend\nreturn {name}\n",
        members.join(", ")
    ))
}

/// Interfaces introduced by this class or its nested components (not parents).
pub(crate) fn composed_interfaces<'a>(
    index: &crate::project::ProjectIndex,
    classes: &'a [crate::skeleton::ParsedClass],
    id: usize,
) -> Vec<(usize, &'a crate::schema::InterfaceUse)> {
    fn walk<'a>(
        index: &crate::project::ProjectIndex,
        classes: &'a [crate::skeleton::ParsedClass],
        id: usize,
        out: &mut Vec<(usize, &'a crate::schema::InterfaceUse)>,
    ) {
        out.extend(
            classes[id]
                .header
                .schema
                .implements
                .iter()
                .map(|usage| (id, usage)),
        );
        for child in index.components_from(id) {
            walk(index, classes, child, out);
        }
    }
    let mut out = Vec::new();
    walk(index, classes, id, &mut out);
    out
}

/// Validate host and composed/inherited members against each referenced interface.
pub(crate) fn validate_implementations(
    inputs: &[(std::path::PathBuf, String)],
    classes: &[crate::skeleton::ParsedClass],
    index: &mut crate::project::ProjectIndex,
) -> Result<()> {
    fn providers(
        index: &crate::project::ProjectIndex,
        classes: &[crate::skeleton::ParsedClass],
        id: usize,
        out: &mut Vec<usize>,
    ) {
        if out.contains(&id) {
            return;
        }
        out.push(id);
        for child in index.components_from(id) {
            providers(index, classes, child, out);
        }
        let schema = &classes[id].header.schema;
        if !matches!(schema.parent.as_str(), "Object" | "System" | "Component")
            && let Some(parent) = index.resolve(&schema.parent, &schema.side)
        {
            providers(index, classes, parent, out);
        }
    }
    fn normalize(value: Option<&str>) -> String {
        let text = value.unwrap_or("");
        crate::lexer::tokenize(Path::new("interface-type"), text)
            .map(|tokens| {
                tokens
                    .into_iter()
                    .filter(|token| !token.trivia)
                    .map(|token| token.text)
                    .collect()
            })
            .unwrap_or_else(|_| text.trim().to_owned())
    }
    fn signature(a: &[Parameter], b: &[Parameter]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(a, b)| {
                normalize(a.type_name.as_deref()) == normalize(b.type_name.as_deref())
            })
    }
    for (host, class) in classes.iter().enumerate() {
        let schema = &class.header.schema;
        let mut seen = BTreeSet::new();
        for usage in &schema.implements {
            if !seen.insert(&usage.name) {
                return Err(Diagnostic::error(
                    "MINT1313",
                    &inputs[host].0,
                    &inputs[host].1,
                    Span::at_line_column(&inputs[host].1, usage.line, usage.column),
                    format!("duplicate interface '{}'", usage.name),
                    "list each interface once",
                )
                .into());
            }
        }
        let declarations = if schema.is_component() {
            schema
                .implements
                .iter()
                .map(|usage| (host, usage))
                .collect()
        } else {
            let mut result = composed_interfaces(index, classes, host);
            let mut parent = &schema.parent;
            let mut ancestors = BTreeSet::new();
            while !matches!(parent.as_str(), "Object" | "System" | "Component") {
                let Some(id) = index.resolve(parent, &schema.side) else {
                    break;
                };
                if !ancestors.insert(id) {
                    break;
                }
                result.extend(composed_interfaces(index, classes, id));
                parent = &classes[id].header.schema.parent;
            }
            result
        };
        let mut checked = BTreeSet::new();
        for (owner, usage) in declarations {
            if !checked.insert(&usage.name) {
                continue;
            }
            let at = Span::at_line_column(&inputs[owner].1, usage.line, usage.column);
            let target = index
                .resolve(&usage.name, &schema.side)
                .filter(|id| classes[*id].header.kind == crate::parser::FileKind::Interface);
            let Some(target) = target else {
                return Err(Diagnostic::error(
                    "MINT1313",
                    &inputs[owner].0,
                    &inputs[owner].1,
                    at,
                    format!("interface '{}' was not found or is not visible", usage.name),
                    "name a visible interface module",
                )
                .into());
            };
            if schema.is_component() {
                index
                    .add_import(host, target)
                    .invariant("interface visibility was checked");
                continue;
            }
            let mut available = Vec::new();
            providers(index, classes, host, &mut available);
            let expected = &classes[target].header.schema;
            for method in &expected.methods {
                let actual = available
                    .iter()
                    .flat_map(|id| &classes[*id].header.schema.methods)
                    .find(|m| {
                        m.name == method.name
                            && matches!(
                                m.kind,
                                crate::schema::MethodKind::Public
                                    | crate::schema::MethodKind::Override
                            )
                    });
                if !actual.is_some_and(|actual| {
                    signature(&actual.params, &method.params)
                        && normalize(actual.returns.as_deref())
                            == normalize(method.returns.as_deref())
                }) {
                    let found = actual
                        .map(|value| format!("{value:?}"))
                        .unwrap_or_else(|| "missing".into());
                    return Err(Diagnostic::error("MINT1314", &inputs[owner].0, &inputs[owner].1, at, format!("interface '{}' method '{}' mismatch: expected {:?}; found {found}", usage.name, method.name, method), "provide a public instance method with the declared parameter and return types").into());
                }
            }
            for signal in &expected.signals {
                let actual = available
                    .iter()
                    .flat_map(|id| &classes[*id].header.schema.signals)
                    .find(|s| s.name == signal.name);
                if !actual.is_some_and(|actual| signature(&actual.params, &signal.params)) {
                    let found = actual
                        .map(|value| format!("{value:?}"))
                        .unwrap_or_else(|| "missing".into());
                    return Err(Diagnostic::error(
                        "MINT1314",
                        &inputs[owner].0,
                        &inputs[owner].1,
                        at,
                        format!(
                            "interface '{}' signal '{}' mismatch: expected {:?}; found {found}",
                            usage.name, signal.name, signal
                        ),
                        "provide a signal with the declared parameter types",
                    )
                    .into());
                }
            }
            index
                .add_import(host, target)
                .invariant("interface visibility was checked");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conformance_uses_host_parent_and_component_public_signatures() {
        fn item(name: &str, source: &str) -> (std::path::PathBuf, String) {
            (name.into(), source.into())
        }
        let contract = item(
            "Damageable.mint",
            "interface Damageable\nfunc Hit(amount: number): boolean\nsignal Died(reason: string)\nend\n",
        );
        let component = item(
            "Health.mint",
            "extends Component\nclassName Health\nfunc Hit(amount: number): boolean\n return true\nend\n",
        );
        let base = item("Base.mint", "className Base\nsignal Died(reason: string)\n");
        let host = item(
            "Hero.mint",
            "extends Base\nclassName Hero\nuse Health\nimplements Damageable\n",
        );
        let inputs = [
            contract.clone(),
            component.clone(),
            base.clone(),
            host.clone(),
        ];
        let (index, _) =
            crate::project_loader::index_sources(&inputs, Some(crate::config::Side::Shared))
                .unwrap();
        assert!(index.imports_from(3).any(|id| id == 0));
        for (changed, code, line, column) in [
            (
                item(
                    "Hero.mint",
                    "extends Base\nclassName Hero\nuse Health\nimplements Missing\n",
                ),
                "MINT1313",
                4,
                12,
            ),
            (
                item(
                    "Hero.mint",
                    "extends Base\nclassName Hero\nimplements Damageable\n",
                ),
                "MINT1314",
                3,
                12,
            ),
            (
                item(
                    "Hero.mint",
                    "extends Base\nclassName Hero\nuse Health\nimplements Damageable, Damageable\n",
                ),
                "MINT1313",
                4,
                24,
            ),
        ] {
            let error = crate::project_loader::index_sources(
                &[contract.clone(), component.clone(), base.clone(), changed],
                Some(crate::config::Side::Shared),
            )
            .unwrap_err();
            assert_eq!(
                (
                    error.0[0].code,
                    error.0[0].span.line,
                    error.0[0].span.column
                ),
                (code, line, column)
            );
        }
        let wrong = item(
            "Health.mint",
            "extends Component\nclassName Health\nfunc Hit(amount: string): boolean\n return true\nend\n",
        );
        let error = crate::project_loader::index_sources(
            &[contract, wrong, base, host],
            Some(crate::config::Side::Shared),
        )
        .unwrap_err();
        assert_eq!(error.0[0].code, "MINT1314");
        assert!(error.0[0].message.contains("expected") && error.0[0].message.contains("found"));
    }

    #[test]
    fn inherited_component_contract_checks_child_overrides() {
        let contract = (
            "Contract.mint".into(),
            "interface Contract\nfunc Hit(value: number): boolean\nend\n".into(),
        );
        let component = (
            "Trait.mint".into(),
            "extends Component\nclassName Trait\nimplements Contract\n".into(),
        );
        let base = (
            "Base.mint".into(),
            "className Base\nuse Trait\nfunc Hit(value: number): boolean\n return true\nend\n"
                .into(),
        );
        let child = (
            "Child.mint".into(),
            "extends Base\noverride func Hit(value: string): boolean\n return true\nend\n".into(),
        );
        let error = crate::project_loader::index_sources(
            &[contract, component, base, child],
            Some(crate::config::Side::Shared),
        )
        .unwrap_err();
        assert_eq!(error.0[0].code, "MINT1314");
        assert!(error.0[0].message.contains("Hit"));
    }

    #[test]
    fn interface_type_normalization_preserves_literal_contents() {
        let contract = (
            "Contract.mint".into(),
            "interface Contract\nfunc Match(value: \"a b\")\nend\n".into(),
        );
        let host = (
            "Hero.mint".into(),
            "implements Contract\nfunc Match(value: \"ab\")\nend\n".into(),
        );
        let error = crate::project_loader::index_sources(
            &[contract, host],
            Some(crate::config::Side::Shared),
        )
        .unwrap_err();
        assert_eq!(error.0[0].code, "MINT1314");
    }

    #[test]
    fn component_contract_is_checked_against_concrete_hosts() {
        fn item(name: &str, source: &str) -> (std::path::PathBuf, String) {
            (name.into(), source.into())
        }
        let contract = item(
            "Damageable.mint",
            "interface Damageable\nfunc Hit(amount: number): boolean\nsignal Died(reason: string)\nend\n",
        );
        let inner = item(
            "Inner.mint",
            "extends Component\nclassName Inner\nimplements Damageable\nrequires func Hit(amount: number): boolean\n",
        );
        let outer = item(
            "Outer.mint",
            "extends Component\nclassName Outer\nuse Inner\n",
        );
        let host = item(
            "Hero.mint",
            "className Hero\nuse Outer\nsignal Died(reason: string)\nfunc Hit(amount: number): boolean\n return true\nend\n",
        );
        let (index, _) = crate::project_loader::index_sources(
            &[contract.clone(), inner.clone(), outer.clone(), host],
            Some(crate::config::Side::Shared),
        )
        .unwrap();
        assert!(index.imports_from(3).any(|id| id == 0));
        let invalid = item(
            "Hero.mint",
            "className Hero\nuse Outer\nfunc Hit(amount: number): boolean\n return true\nend\n",
        );
        let error = crate::project_loader::index_sources(
            &[contract, inner, outer, invalid],
            Some(crate::config::Side::Shared),
        )
        .unwrap_err();
        assert_eq!(error.0[0].code, "MINT1314");
        assert!(error.0[0].message.contains("Died"));
    }

    #[test]
    fn interface_signature_type_dependencies_are_indexed() {
        let inputs = vec![
            (
                "Item.mint".into(),
                "struct Item\nvalue: number\nend\n".into(),
            ),
            (
                "Contract.mint".into(),
                "interface Contract\nfunc Use(item: Item): Item\nsignal Used(item: Item)\nend\n"
                    .into(),
            ),
        ];
        let (index, _) =
            crate::project_loader::index_sources(&inputs, Some(crate::config::Side::Shared))
                .unwrap();
        assert!(index.value_imports_from(1).any(|id| id == 0));
    }

    #[test]
    fn interface_signatures_and_diagnostics() {
        let path = Path::new("Damageable.mint");
        let source = "interface Damageable\nfunc TakeDamage(amount: number): boolean\nsignal Died(reason: string)\nend\n";
        let value = parse(path, source).unwrap();
        assert_eq!(
            (&*value.name, value.span.line, value.members.len()),
            ("Damageable", 1, 2)
        );
        assert_eq!(value.members[0].returns.as_deref(), Some("boolean"));
        assert!(value.members[1].signal);
        let emitted = emit(&value, Some("require(\"./Signal\")"), &[]).unwrap();
        assert!(emitted.contains("TakeDamage: (self: Damageable, number) -> boolean"));
        assert!(emitted.contains("Died: __mint_Signal.Signal<string>"));
        assert!(emitted.contains("rawget(class, \"__implements\")"));
        full_moon::parse(&emitted).unwrap();
        let parsed =
            crate::skeleton::parse_file(path, source, Some(crate::config::Side::Shared)).unwrap();
        assert!(matches!(parsed, crate::skeleton::ParsedFile::Interface(_)));
        let (index, parsed) = crate::project_loader::index_sources(
            &[(path.to_path_buf(), source.to_owned())],
            Some(crate::config::Side::Shared),
        )
        .unwrap();
        assert_eq!(
            index.resolve("Damageable", &crate::config::Side::Shared),
            Some(0)
        );
        assert_eq!(parsed[0].header.schema.methods[0].name, "TakeDamage");
        assert_eq!(parsed[0].header.schema.signals[0].name, "Died");
        for bad in [
            "interface X\nvar hp: number\nend\n",
            "interface X\nfunc Hit(x)\nend\n",
            "interface X\nfunc Hit(): number return 1\nend\n",
            "interface X\nfunc Hit(x: number = 1)\nend\n",
            "interface X\nfunc Hit()\n print(1)\nend\nend\n",
            "interface X\nfunc Hit()\nfunc Hit()\nend\n",
            "interface X\nsignal Gone(): number\nend\n",
            "interface X\nfunc Hit()\n",
        ] {
            assert!(parse(path, bad).is_err(), "{bad}");
        }
    }
}
