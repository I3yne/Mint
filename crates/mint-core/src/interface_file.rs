//! Interface signatures are compile-time contracts, not executable bodies.
use crate::invariant::Invariant;
use crate::{
    config::valid_identifier,
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    lexer::tokenize,
    schema::Parameter,
};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Debug)]
pub struct InterfaceMember {
    pub name: String,
    pub signal: bool,
    pub params: Vec<Parameter>,
    pub param_spans: Vec<crate::skeleton::ParamSpan>,
    pub returns: Option<String>,
    pub return_range: Option<std::ops::Range<usize>>,
    pub decl_range: std::ops::Range<usize>,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct InterfaceFile {
    pub name: String,
    pub members: Vec<InterfaceMember>,
    pub header_range: std::ops::Range<usize>,
    pub end_range: std::ops::Range<usize>,
    pub span: Span,
}

pub fn parse(path: &Path, source: &str) -> Result<InterfaceFile> {
    let (file, errors) = parse_recovering(path, source)?;
    errors.finish()?;
    Ok(file)
}

pub fn parse_recovering(path: &Path, source: &str) -> Result<(InterfaceFile, Diagnostics)> {
    let tokens = tokenize(path, source)?;
    let ts: Vec<_> = tokens
        .iter()
        .filter(|token| !token.trivia && !token.text.is_empty())
        .collect();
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
    if ts.is_empty() {
        return Err(err(Span::new(source, 0, 0), "missing interface declaration").into());
    }
    let header_stop = crate::skeleton::advance_line(&ts, 0);
    let first = &ts[..header_stop];
    if first.len() != 2 || first[0].text != "interface" || !valid_identifier(first[1].text) {
        return Err(err(first[0].span.clone(), "invalid interface declaration").into());
    }
    let header_range = first[0].span.start..first[1].span.end;
    let mut members = Vec::new();
    let mut names = BTreeSet::new();
    let mut end_range = None;
    let mut errors = Diagnostics::default();
    let mut i = header_stop;
    let recover_iface_member = |member_start: usize, after_tok: usize| -> usize {
        let mut pos = crate::skeleton::advance_line(&ts, after_tok);
        while pos < ts.len() {
            let stop = crate::skeleton::advance_line(&ts, pos);
            let is_end = ts[pos].text == "end" && stop == pos + 1;
            let is_sig = matches!(ts[pos].text, "func" | "signal");
            if is_end
                || (is_sig
                    && (ts[pos].span.column == 1
                        || crate::skeleton::delimiter_state(&ts[member_start..pos])
                            .is_ok_and(|u| u.is_none())))
            {
                break;
            }
            pos = stop;
        }
        pos
    };
    while i < ts.len() {
        if end_range.is_some() {
            errors.push(err(ts[i].span.clone(), "code after interface end"));
            break;
        }
        let line_stop = crate::skeleton::advance_line(&ts, i);
        if line_stop == i + 1 && ts[i].text == "end" {
            end_range = Some(ts[i].span.start..ts[i].span.end);
            i = line_stop;
            continue;
        }
        if i + 2 >= line_stop
            || !matches!(ts[i].text, "func" | "signal")
            || !valid_identifier(ts[i + 1].text)
            || ts[i + 2].text != "("
        {
            errors.push(err(
                ts[i].span.clone(),
                "interface allows only func and signal signatures",
            ));
            i = recover_iface_member(i, i);
            continue;
        }
        if !names.insert(ts[i + 1].text) {
            errors.push(err(ts[i + 1].span.clone(), "duplicate interface member"));
            i = recover_iface_member(i, i);
            continue;
        }
        let close = match crate::skeleton::scan_balanced_parens(
            path,
            source,
            &ts,
            i + 2,
            "unterminated interface parameters",
            "use interface Name with typed func/signal signatures and a closing end",
        ) {
            Ok(close) => close,
            Err(diag) => {
                errors.extend(diag);
                let next = recover_iface_member(i, i);
                if next >= ts.len() || ts[next].text == "end" {
                    end_range = Some(source.len()..source.len());
                    break;
                }
                i = next;
                continue;
            }
        };
        let (params, param_spans) =
            match crate::skeleton::parameters_with_spans(path, source, &ts[i + 3..close]) {
                Ok(ok) => ok,
                Err(diag) => {
                    errors.extend(diag);
                    i = recover_iface_member(i, close);
                    continue;
                }
            };
        if params
            .iter()
            .any(|param| param.type_name.is_none() || param.default.is_some())
        {
            errors.push(err(
                ts[i].span.clone(),
                "interface parameters must have types and no defaults",
            ));
            i = recover_iface_member(i, close);
            continue;
        }
        let close_line_stop = crate::skeleton::advance_line(&ts, close);
        let (decl_stop, returns, return_range) = if close + 1 == close_line_stop {
            (close_line_stop, None, None)
        } else {
            if ts[i].text == "signal" || ts[close + 1].text != ":" {
                errors.push(err(
                    ts[close + 1].span.clone(),
                    "invalid interface return annotation",
                ));
                i = recover_iface_member(i, close);
                continue;
            }
            if close + 2 >= ts.len()
                || (ts[close + 2].text == "end"
                    && crate::skeleton::advance_line(&ts, close + 2) == close + 3)
            {
                errors.push(err(
                    ts[close + 1].span.clone(),
                    "invalid interface return annotation",
                ));
                i = recover_iface_member(i, close);
                continue;
            }
            let (ret_stop, ret_ty, ret_range) = match crate::skeleton::scan_return_type_tail(
                path,
                source,
                &ts,
                close + 2,
                ts[close + 1].span.clone(),
                "invalid interface return annotation",
                "use interface Name with typed func/signal signatures and a closing end",
            ) {
                Ok(ok) => ok,
                Err(diag) => {
                    errors.extend(diag);
                    let next = recover_iface_member(i, close);
                    if next >= ts.len() || ts[next].text == "end" {
                        end_range = Some(source.len()..source.len());
                        break;
                    }
                    i = next;
                    continue;
                }
            };
            if ret_stop != crate::skeleton::advance_line(&ts, ret_stop - 1) {
                errors.push(err(
                    ts[ret_stop].span.clone(),
                    "invalid interface return annotation",
                ));
                i = recover_iface_member(i, ret_stop.saturating_sub(1));
                continue;
            }
            (ret_stop, Some(ret_ty), Some(ret_range))
        };
        let mut bad_type = false;
        for ty in params.iter().filter_map(|param| param.type_name.as_deref()) {
            if !crate::skeleton::is_valid_luau_type(ty) {
                errors.push(err(ts[i].span.clone(), "invalid interface type annotation"));
                bad_type = true;
                break;
            }
        }
        if let Some(ret) = returns.as_deref()
            && !crate::skeleton::is_valid_luau_return_type(ret)
        {
            errors.push(err(ts[i].span.clone(), "invalid interface type annotation"));
            bad_type = true;
        }
        if bad_type {
            i = decl_stop;
            continue;
        }
        members.push(InterfaceMember {
            name: ts[i + 1].text.to_owned(),
            signal: ts[i].text == "signal",
            params,
            param_spans,
            returns,
            return_range,
            decl_range: ts[i].span.start..ts[decl_stop - 1].span.end,
            span: ts[i + 1].span.clone(),
        });
        i = decl_stop;
    }
    let end_range = match end_range {
        Some(range) => range,
        None => {
            errors.push(err(first[0].span.clone(), "interface is missing end"));
            source.len()..source.len()
        }
    };
    Ok((
        InterfaceFile {
            name: first[1].text.to_owned(),
            members,
            header_range,
            end_range,
            span: first[1].span.clone(),
        },
        errors,
    ))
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

/// Emit an interface module while preserving user line numbers and 1-to-1
/// byte offsets across parameter and return type annotations.
pub fn emit_preserving_lines(
    source: &str,
    interface: &InterfaceFile,
    signal_require: Option<&str>,
    imports: &[crate::codegen::Import<'_>],
) -> Result<(String, Vec<usize>)> {
    if interface.members.iter().any(|member| member.signal) && signal_require.is_none() {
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
    let mut prologue = String::new();
    if let Some(require) = signal_require {
        prologue.push_str(&format!("local __mint_Signal = {require}; "));
    }
    for import in imports {
        prologue.push_str(&format!(
            "local {name} = {require}; type {name} = {name}.{name}; ",
            name = import.name,
            require = import.require
        ));
    }
    let name = &interface.name;
    let mut output = String::new();
    let mut offsets = Vec::new();
    let mut cursor = 0usize;
    let push_gen = |output: &mut String, offsets: &mut Vec<usize>, at: usize, text: &str| {
        output.push_str(text);
        offsets.extend(std::iter::repeat_n(at, text.len()));
    };
    let push_verbatim =
        |output: &mut String, offsets: &mut Vec<usize>, range: std::ops::Range<usize>| {
            output.push_str(&source[range.clone()]);
            offsets.extend(range);
        };
    let newlines_in = |start: usize, end: usize| -> String {
        "\n".repeat(source[start..end].bytes().filter(|b| *b == b'\n').count())
    };
    push_verbatim(
        &mut output,
        &mut offsets,
        cursor..interface.header_range.start,
    );
    push_gen(
        &mut output,
        &mut offsets,
        interface.header_range.start,
        &format!(
            "{prologue}export type {name} = {{{}",
            newlines_in(interface.header_range.start, interface.header_range.end)
        ),
    );
    cursor = interface.header_range.end;
    for member in &interface.members {
        push_verbatim(&mut output, &mut offsets, cursor..member.decl_range.start);
        let at = member.decl_range.start;
        let type_ranges: Vec<std::ops::Range<usize>> = member
            .param_spans
            .iter()
            .filter_map(|ps| ps.type_range.clone())
            .collect();
        if member.signal {
            if let [first, .., last] = type_ranges.as_slice() {
                let nl0 = newlines_in(member.decl_range.start, first.start);
                push_gen(
                    &mut output,
                    &mut offsets,
                    at,
                    &format!("{}: __mint_Signal.Signal<{nl0}", member.name),
                );
                for (idx, tr) in type_ranges.iter().enumerate() {
                    if idx > 0 {
                        let nlk = newlines_in(type_ranges[idx - 1].end, tr.start);
                        let sep = if nlk.is_empty() { ", " } else { "," };
                        push_gen(&mut output, &mut offsets, tr.start, &format!("{sep}{nlk}"));
                    }
                    push_verbatim(&mut output, &mut offsets, tr.clone());
                }
                let last_end = last.end;
                let nlt = newlines_in(last_end, member.decl_range.end);
                push_gen(&mut output, &mut offsets, last_end, &format!("{nlt}>,"));
            } else {
                let nl = newlines_in(member.decl_range.start, member.decl_range.end);
                push_gen(
                    &mut output,
                    &mut offsets,
                    at,
                    &format!("{}: __mint_Signal.Signal<{nl}>,", member.name),
                );
            }
        } else if let [first, .., last] = type_ranges.as_slice() {
            let nl0 = newlines_in(member.decl_range.start, first.start);
            let lead_sep = if nl0.is_empty() { " " } else { "" };
            push_gen(
                &mut output,
                &mut offsets,
                at,
                &format!("{}: (self: {name},{lead_sep}{nl0}", member.name),
            );
            for (idx, tr) in type_ranges.iter().enumerate() {
                if idx > 0 {
                    let nlk = newlines_in(type_ranges[idx - 1].end, tr.start);
                    let sep = if nlk.is_empty() { ", " } else { "," };
                    push_gen(&mut output, &mut offsets, tr.start, &format!("{sep}{nlk}"));
                }
                push_verbatim(&mut output, &mut offsets, tr.clone());
            }
            let last_end = last.end;
            if let Some(rr) = &member.return_range {
                let nlr = newlines_in(last_end, rr.start);
                push_gen(&mut output, &mut offsets, last_end, &format!("){nlr} -> "));
                push_verbatim(&mut output, &mut offsets, rr.clone());
                let nlt = newlines_in(rr.end, member.decl_range.end);
                push_gen(&mut output, &mut offsets, rr.end, &format!("{nlt},"));
            } else {
                let nlt = newlines_in(last_end, member.decl_range.end);
                push_gen(
                    &mut output,
                    &mut offsets,
                    last_end,
                    &format!("){nlt} -> (),"),
                );
            }
        } else if let Some(rr) = &member.return_range {
            let nl1 = newlines_in(member.decl_range.start, rr.start);
            push_gen(
                &mut output,
                &mut offsets,
                at,
                &format!("{}: (self: {name}){nl1} -> ", member.name),
            );
            push_verbatim(&mut output, &mut offsets, rr.clone());
            let nl2 = newlines_in(rr.end, member.decl_range.end);
            push_gen(&mut output, &mut offsets, rr.end, &format!("{nl2},"));
        } else {
            let nl = newlines_in(member.decl_range.start, member.decl_range.end);
            push_gen(
                &mut output,
                &mut offsets,
                at,
                &format!("{}: (self: {name}){nl} -> (),", member.name),
            );
        }
        cursor = member.decl_range.end;
    }
    push_verbatim(&mut output, &mut offsets, cursor..interface.end_range.start);
    push_gen(&mut output, &mut offsets, interface.end_range.start, "}");
    cursor = interface.end_range.end;
    push_verbatim(&mut output, &mut offsets, cursor..source.len());
    if !output.ends_with('\n') {
        output.push('\n');
        offsets.push(source.len());
    }
    output.push_str(&format!(
        "-- [mint] generated\nlocal {name} = {{}}\nfunction {name}.is(value: any): boolean\n    if type(value) ~= \"table\" then return false end\n    local class = getmetatable(value)\n    return type(class) == \"table\" and ((rawget(class, \"__implements\") :: any) or {{}})[\"{name}\"] == true\nend\nfunction {name}.cast(value: any): {name}?\n    return if {name}.is(value) then value :: {name} else nil\nend\nreturn {name}\n"
    ));
    Ok((output, offsets))
}

pub(crate) fn normalize_luau_type(value: Option<&str>) -> String {
    let text = value.unwrap_or("");
    let Ok(tokens) = crate::lexer::tokenize(Path::new("interface-type"), text) else {
        return text.trim().to_owned();
    };
    let sig: Vec<&str> = tokens
        .iter()
        .filter(|token| !token.trivia && !token.text.is_empty())
        .map(|token| token.text)
        .collect();
    let start = usize::from(matches!(sig.first().copied(), Some("|" | "&")));
    let mut out = String::new();
    for idx in start..sig.len() {
        if matches!(sig[idx], "," | ";") && sig.get(idx + 1) == Some(&"}") {
            continue;
        }
        if !out.is_empty()
            && sig[idx - 1]
                .bytes()
                .last()
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
            && sig[idx]
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            out.push(' ');
        }
        out.push_str(sig[idx]);
    }
    out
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
        normalize_luau_type(value)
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
