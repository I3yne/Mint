//! Parsing for standalone Mint enum and struct files. Code generation is M7.
use crate::invariant::Invariant;
use crate::{
    config::valid_identifier,
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    lexer::tokenize,
};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataMember {
    pub name: String,
    pub type_name: Option<String>,
    pub default: Option<String>,
    pub type_range: Option<std::ops::Range<usize>>,
    pub default_range: Option<std::ops::Range<usize>>,
    pub span: Span,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataKind {
    Enum,
    Struct,
}
#[derive(Clone, Debug)]
pub struct DataFile {
    pub name: String,
    pub kind: DataKind,
    pub members: Vec<DataMember>,
    pub span: Span,
}
fn invalid(
    path: &Path,
    source: &str,
    span: Span,
    msg: impl Into<String>,
    fix: &str,
) -> Diagnostics {
    Diagnostic::error("MINT0101", path, source, span, msg, fix).into()
}
fn is_struct_boundary(ts: &[&crate::lexer::Token<'_>], at: usize) -> bool {
    let Some(tok) = ts.get(at) else {
        return true;
    };
    let stop = crate::skeleton::advance_line(ts, at);
    if tok.text == "end" && stop == at + 1 {
        return true;
    }
    valid_identifier(tok.text)
        && ts
            .get(at + 1)
            .is_some_and(|colon| colon.span.line == tok.span.line && colon.text == ":")
}
pub fn parse(path: &Path, source: &str) -> Result<DataFile> {
    let (file, errors) = parse_recovering(path, source)?;
    errors.finish()?;
    Ok(file)
}

pub fn parse_recovering(path: &Path, source: &str) -> Result<(DataFile, Diagnostics)> {
    let tokens = tokenize(path, source)?;
    let ts: Vec<_> = tokens
        .iter()
        .filter(|t| !t.trivia && !t.text.is_empty())
        .collect();
    if ts.is_empty() {
        return Err(invalid(
            path,
            source,
            Span::new(source, 0, 0),
            "expected enum or struct declaration",
            "write enum Name or struct Name",
        ));
    }
    let header_stop = crate::skeleton::advance_line(&ts, 0);
    let first = &ts[..header_stop];
    if first.len() != 2
        || !valid_identifier(first[1].text)
        || full_moon::parse(&format!("local {} = nil", first[1].text)).is_err()
    {
        return Err(invalid(
            path,
            source,
            first[0].span.clone(),
            "invalid data declaration header",
            "write enum Name or struct Name on one line",
        ));
    }
    let kind = match first[0].text {
        "enum" => DataKind::Enum,
        "struct" => DataKind::Struct,
        _ => {
            return Err(invalid(
                path,
                source,
                first[0].span.clone(),
                "expected enum or struct",
                "start the file with enum or struct",
            ));
        }
    };
    let mut members = Vec::new();
    let mut names = BTreeSet::new();
    let mut ending = None;
    let mut errors = Diagnostics::default();
    let mut i = header_stop;
    let recover_struct_member = |from: usize| -> usize {
        let mut pos = crate::skeleton::advance_line(&ts, from);
        while pos < ts.len() {
            let balanced =
                crate::skeleton::delimiter_state(&ts[from..pos]).is_ok_and(|u| u.is_none());
            let looks_like_member = balanced
                && valid_identifier(ts[pos].text)
                && !crate::skeleton::is_continuation_token(ts[pos - 1].text)
                && !crate::skeleton::is_continuation_token(ts[pos].text);
            if (is_struct_boundary(&ts, pos) && (ts[pos].span.column == 1 || balanced))
                || looks_like_member
            {
                break;
            }
            pos = crate::skeleton::advance_line(&ts, pos);
        }
        pos
    };
    while i < ts.len() {
        let line_stop = crate::skeleton::advance_line(&ts, i);
        if ts[i].text == "end" {
            if line_stop != i + 1 {
                errors.extend(invalid(
                    path,
                    source,
                    ts[i + 1].span.clone(),
                    "unexpected code after end",
                    "put end on its own line",
                ));
                ending = Some(ts[i].span.end);
                i = line_stop;
                continue;
            }
            if ending.is_some() {
                errors.extend(invalid(
                    path,
                    source,
                    ts[i].span.clone(),
                    "extra end",
                    "remove this end",
                ));
                i = line_stop;
                continue;
            }
            ending = Some(ts[i].span.end);
            i = line_stop;
            continue;
        }
        if ending.is_some() {
            errors.extend(invalid(
                path,
                source,
                ts[i].span.clone(),
                "code after data declaration",
                "remove the extra code or use a separate file",
            ));
            break;
        }
        let name = ts[i].text;
        if !valid_identifier(name)
            || full_moon::parse(&format!("local {name} = nil")).is_err()
            || !names.insert(name.to_owned())
        {
            errors.extend(invalid(
                path,
                source,
                ts[i].span.clone(),
                "invalid or duplicate member name",
                "use a unique identifier",
            ));
            i = match kind {
                DataKind::Enum => line_stop,
                DataKind::Struct => recover_struct_member(i),
            };
            continue;
        }
        match kind {
            DataKind::Enum => {
                if line_stop != i + 1 {
                    errors.extend(invalid(
                        path,
                        source,
                        ts[i].span.clone(),
                        "enum members must be bare names",
                        "write one member per line",
                    ));
                    i = line_stop;
                    continue;
                }
                members.push(DataMember {
                    name: name.into(),
                    type_name: None,
                    default: None,
                    type_range: None,
                    default_range: None,
                    span: Span::new(source, ts[i].span.start, ts[i].span.end),
                });
                i = line_stop;
            }
            DataKind::Struct => {
                if i + 1 >= line_stop || ts[i + 1].text != ":" {
                    errors.extend(invalid(
                        path,
                        source,
                        ts[i].span.clone(),
                        "struct member needs a type",
                        "write name: Type or name: Type = default",
                    ));
                    i = recover_struct_member(i);
                    continue;
                }
                let after_colon = i + 2;
                let mut probe = if after_colon >= line_stop {
                    if after_colon < ts.len() && !is_struct_boundary(&ts, after_colon) {
                        crate::skeleton::advance_line(&ts, after_colon)
                    } else {
                        errors.extend(invalid(
                            path,
                            source,
                            ts[i].span.clone(),
                            "incomplete struct member",
                            "supply a type and optional default expression",
                        ));
                        i = line_stop;
                        continue;
                    }
                } else {
                    line_stop
                };
                let mut accepted: Option<usize> = None;
                let mut unclosed_swallowed_end = false;
                let mut had_delim_err = false;
                loop {
                    let slice = &ts[after_colon..probe];
                    match crate::skeleton::delimiter_state(slice) {
                        Err(bad) => {
                            errors.extend(invalid(
                                path,
                                source,
                                bad.span.clone(),
                                "mismatched closing delimiter in struct member",
                                "match every '(', '{', and '['",
                            ));
                            had_delim_err = true;
                            break;
                        }
                        Ok(None) if !slice.is_empty() => {
                            let decl_slice = &source[ts[i + 1].span.start..ts[probe - 1].span.end];
                            let check = format!("local __mint_struct_field{decl_slice}");
                            if crate::skeleton::is_single_luau_stmt(&check) {
                                accepted = Some(probe);
                                let continues = probe < ts.len()
                                    && crate::skeleton::is_continuation_token(ts[probe].text)
                                    && !is_struct_boundary(&ts, probe);
                                if !continues {
                                    break;
                                }
                            }
                        }
                        Ok(None) => {}
                        Ok(Some(unclosed)) => {
                            let rest_before_end = ts[after_colon..]
                                .iter()
                                .position(|t| t.text == "end")
                                .map(|rel| &ts[after_colon..after_colon + rel])
                                .unwrap_or(&ts[after_colon..]);
                            if probe >= ts.len()
                                || (ts[probe].text == "end"
                                    && crate::skeleton::delimiter_state(rest_before_end)
                                        .map_or(true, |u| u.is_some()))
                            {
                                errors.extend(invalid(
                                    path,
                                    source,
                                    unclosed.span.clone(),
                                    format!("unclosed '{}' in struct member", unclosed.text),
                                    "close every '(', '{', and '[' in the struct member",
                                ));
                                unclosed_swallowed_end = true;
                                break;
                            }
                        }
                    }
                    if probe >= ts.len() || ts[probe].text == "end" {
                        break;
                    }
                    probe = crate::skeleton::advance_line(&ts, probe);
                }
                if unclosed_swallowed_end {
                    ending = Some(source.len());
                    break;
                }
                if had_delim_err {
                    i = recover_struct_member(i);
                    continue;
                }
                let Some(decl_stop) = accepted else {
                    errors.extend(invalid(
                        path,
                        source,
                        ts[i].span.clone(),
                        "incomplete struct member",
                        "supply a valid Luau type and optional default expression",
                    ));
                    i = recover_struct_member(i);
                    continue;
                };
                let tail = &ts[after_colon..decl_stop];
                let eq = crate::skeleton::top_level_eq(tail);
                let type_tokens = &tail[..eq.unwrap_or(tail.len())];
                let default_tokens = eq.map(|n| &tail[n + 1..]);
                if type_tokens.is_empty() || default_tokens.is_some_and(|s| s.is_empty()) {
                    errors.extend(invalid(
                        path,
                        source,
                        ts[i].span.clone(),
                        "incomplete struct member",
                        "supply a type and default expression",
                    ));
                    i = decl_stop;
                    continue;
                }
                members.push(DataMember {
                    name: name.into(),
                    type_name: Some(crate::skeleton::compact_text(source, type_tokens)),
                    default: default_tokens.map(|s| crate::skeleton::compact_text(source, s)),
                    type_range: crate::skeleton::token_range(type_tokens),
                    default_range: default_tokens.and_then(crate::skeleton::token_range),
                    span: Span::new(source, ts[i].span.start, ts[decl_stop - 1].span.end),
                });
                i = decl_stop;
            }
        }
    }
    let end = match ending {
        Some(end) => end,
        None => {
            errors.extend(invalid(
                path,
                source,
                first[0].span.clone(),
                "unterminated data declaration",
                "add end on its own line",
            ));
            source.len()
        }
    };
    if members.is_empty() && errors.0.is_empty() {
        errors.extend(invalid(
            path,
            source,
            first[0].span.clone(),
            "data declaration has no members",
            "add at least one member",
        ));
    }
    Ok((
        DataFile {
            name: first[1].text.into(),
            kind,
            members,
            span: Span::new(source, first[0].span.start, end),
        },
        errors,
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_enum_and_struct() {
        let e = parse(
            Path::new("State.mint"),
            "--!strict\nenum State\n Idle\n Run\nend\n",
        )
        .unwrap();
        assert_eq!(e.kind, DataKind::Enum);
        assert_eq!(e.members[1].name, "Run");
        let s = parse(
            Path::new("Hit.mint"),
            "struct Hit\n pos: Vector3\n dmg: number = 0\nend\n",
        )
        .unwrap();
        assert_eq!(s.members[0].type_name.as_deref(), Some("Vector3"));
        assert_eq!(s.members[1].default.as_deref(), Some("0"));
    }
    #[test]
    fn rejects_duplicate_missing_end_and_extra_code() {
        for src in [
            "enum A\n X\n X\nend",
            "struct X\n v: number\n",
            "enum X\n X\nend\nlocal x = 0",
        ] {
            assert!(parse(Path::new("X.mint"), src).is_err());
        }
    }
}

/// Emit a standalone data module without moving or removing user lines.
/// Generated constructor code is appended after the original declaration.
pub fn emit(path: &Path, source: &str) -> Result<(String, Vec<usize>)> {
    emit_with_imports(path, source, &[], &[], &[])
}

pub fn emit_with_imports(
    path: &Path,
    source: &str,
    imports: &[crate::codegen::Import<'_>],
    services: &[&str],
    builtins: &[crate::codegen::Import<'_>],
) -> Result<(String, Vec<usize>)> {
    let data = parse(path, source)?;
    let tokens = tokenize(path, source)?;
    let significant: Vec<_> = tokens
        .iter()
        .filter(|token| !token.trivia && !token.text.is_empty())
        .collect();
    let header = significant
        .iter()
        .find(|token| token.span.start == data.span.start)
        .invariant("data header");
    let name = significant
        .iter()
        .find(|token| token.span.start > header.span.start && token.text == data.name)
        .invariant("data name");
    let end = significant
        .iter()
        .find(|token| token.span.end == data.span.end && token.text == "end")
        .invariant("data end");
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut prologue = String::new();
    for service in services {
        prologue.push_str(&format!(
            "local {service} = game:GetService(\"{service}\"); "
        ));
    }
    for import in builtins {
        prologue.push_str(&format!("local {} = {}; ", import.name, import.require));
    }
    for import in imports {
        prologue.push_str(&format!(
            "local {0} = {1}; type {0} = {0}.{0}; ",
            import.name, import.require
        ));
    }
    let multiline_struct = data.kind == DataKind::Struct
        && data
            .members
            .iter()
            .any(|m| source[m.span.start..m.span.end].contains('\n'));
    if multiline_struct {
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
        let advance_newlines =
            |output: &mut String, offsets: &mut Vec<usize>, from: usize, to: usize| {
                for (rel, b) in source.as_bytes()[from..to.max(from)].iter().enumerate() {
                    if *b == b'\n' {
                        output.push('\n');
                        offsets.push(from + rel);
                    }
                }
            };
        push_verbatim(&mut output, &mut offsets, cursor..header.span.start);
        push_gen(
            &mut output,
            &mut offsets,
            header.span.start,
            &format!("{prologue}local {} = {{}}", data.name),
        );
        advance_newlines(&mut output, &mut offsets, header.span.start, name.span.end);
        cursor = name.span.end;
        for member in &data.members {
            push_verbatim(&mut output, &mut offsets, cursor..member.span.start);
            let Some(tr) = member.type_range.clone() else {
                cursor = member.span.end;
                continue;
            };
            let alias = format!("__mint_sty_{}", member.name);
            advance_newlines(&mut output, &mut offsets, member.span.start, tr.start);
            push_gen(
                &mut output,
                &mut offsets,
                tr.start,
                &format!("type {alias} = "),
            );
            push_verbatim(&mut output, &mut offsets, tr.clone());
            if let Some(dr) = member.default_range.clone() {
                push_gen(&mut output, &mut offsets, tr.end, "; ");
                advance_newlines(&mut output, &mut offsets, tr.end, dr.start);
                push_gen(
                    &mut output,
                    &mut offsets,
                    dr.start,
                    &format!(
                        "local function __mint_sdef_{}(): {alias} return ",
                        member.name
                    ),
                );
                push_verbatim(&mut output, &mut offsets, dr.clone());
                push_gen(&mut output, &mut offsets, dr.end, " end");
                advance_newlines(&mut output, &mut offsets, dr.end, member.span.end);
            } else {
                advance_newlines(&mut output, &mut offsets, tr.end, member.span.end);
            }
            cursor = member.span.end;
        }
        push_verbatim(&mut output, &mut offsets, cursor..end.span.start);
        advance_newlines(&mut output, &mut offsets, end.span.start, end.span.end);
        cursor = end.span.end;
        push_verbatim(&mut output, &mut offsets, cursor..source.len());
        if !output.ends_with('\n') {
            output.push('\n');
            offsets.push(source.len());
        }
        let type_fields = data
            .members
            .iter()
            .map(|m| format!("{}: __mint_sty_{}", m.name, m.name))
            .collect::<Vec<_>>()
            .join(", ");
        let params = data
            .members
            .iter()
            .map(|m| {
                if m.default.is_some() {
                    format!("{}: (__mint_sty_{})?", m.name, m.name)
                } else {
                    format!("{}: __mint_sty_{}", m.name, m.name)
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let fields = data
            .members
            .iter()
            .map(|m| {
                if m.default.is_some() {
                    format!("{} = {} :: __mint_sty_{}", m.name, m.name, m.name)
                } else {
                    format!("{} = {}", m.name, m.name)
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        output.push_str(&format!(
            "-- [mint] generated\nexport type {0} = {{ {type_fields} }}\nfunction {0}.new({params}): {0}\n",
            data.name
        ));
        for member in &data.members {
            if member.default.is_some() {
                output.push_str(&format!(
                    "    if {0} == nil then {0} = __mint_sdef_{0}() end\n",
                    member.name
                ));
            }
        }
        output.push_str(&format!(
            "    return {{ {fields} }}\nend\nfunction {0}.clone(value: {0}): {0}\n    return table.clone(value)\nend\nreturn {0}\n",
            data.name
        ));
        return Ok((output, offsets));
    }
    match data.kind {
        DataKind::Enum => {
            edits.push((
                header.span.start,
                name.span.end,
                format!("{prologue}local {} = table.freeze({{", data.name),
            ));
            for member in &data.members {
                edits.push((
                    member.span.start,
                    member.span.end,
                    format!(
                        "{} = \"{}\" :: \"{}\",",
                        member.name, member.name, member.name
                    ),
                ));
            }
            edits.push((end.span.start, end.span.end, "})".into()));
        }
        DataKind::Struct => {
            edits.push((
                header.span.start,
                name.span.end,
                format!("{prologue}export type {} = {{", data.name),
            ));
            for member in &data.members {
                let Some(type_range) = member.type_range.as_ref() else {
                    continue;
                };
                let removed_newlines = source[type_range.end..member.span.end]
                    .bytes()
                    .filter(|b| *b == b'\n')
                    .count();
                let mut suffix = String::with_capacity(1 + removed_newlines);
                suffix.push(',');
                for _ in 0..removed_newlines {
                    suffix.push('\n');
                }
                edits.push((type_range.end, member.span.end, suffix));
            }
            edits.push((end.span.start, end.span.end, "}".into()));
        }
    }
    let mut output = String::new();
    let mut offsets = Vec::new();
    let mut cursor = 0;
    for (start, end, replacement) in edits {
        output.push_str(&source[cursor..start]);
        offsets.extend(cursor..start);
        output.push_str(&replacement);
        offsets.extend(std::iter::repeat_n(start, replacement.len()));
        cursor = end;
    }
    output.push_str(&source[cursor..]);
    offsets.extend(cursor..source.len());
    if !output.ends_with('\n') {
        output.push('\n');
        offsets.push(source.len());
    }
    match data.kind {
        DataKind::Enum => {
            let variants = data
                .members
                .iter()
                .map(|member| format!("\"{}\"", member.name))
                .collect::<Vec<_>>()
                .join(" | ");
            output.push_str(&format!(
                "-- [mint] generated\nexport type {} = {}\nreturn {}\n",
                data.name, variants, data.name
            ));
        }
        DataKind::Struct => {
            let params = data
                .members
                .iter()
                .map(|member| {
                    let ty = member.type_name.as_deref().invariant("struct type");
                    if member.default.is_some() {
                        format!("{}: ({ty})?", member.name)
                    } else {
                        format!("{}: {ty}", member.name)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let fields = data
                .members
                .iter()
                .map(|member| {
                    if member.default.is_some() {
                        format!(
                            "{} = {} :: {}",
                            member.name,
                            member.name,
                            member.type_name.as_deref().invariant("struct type")
                        )
                    } else {
                        format!("{} = {}", member.name, member.name)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            output.push_str(&format!(
                "-- [mint] generated\nlocal {} = {{}}\nfunction {}.new({}): {}\n",
                data.name, data.name, params, data.name
            ));
            for member in &data.members {
                if let Some(default) = &member.default {
                    output.push_str(&format!(
                        "    if {} == nil then {} = {} end\n",
                        member.name, member.name, default
                    ));
                }
            }
            output.push_str(&format!("    return {{ {fields} }}\nend\nfunction {}.clone(value: {}): {}\n    return table.clone(value)\nend\nreturn {}\n", data.name, data.name, data.name, data.name));
        }
    }
    Ok((output, offsets))
}

#[cfg(test)]
mod emission_tests {
    use super::*;
    #[test]
    fn data_emission_preserves_lines_and_parses() {
        for source in [
            "--!strict\nenum State\n Idle\n Run -- running\nend\n",
            "--!strict\nstruct Hit\n pos: Vector3\n dmg: number = 3\nend\n",
        ] {
            let (output, offsets) = emit(Path::new("Test.mint"), source).unwrap();
            assert_eq!(
                output.lines().nth(source.lines().count()),
                Some("-- [mint] generated")
            );
            assert_eq!(offsets.len(), output.find("-- [mint] generated").unwrap());
            assert!(full_moon::parse(&output).is_ok(), "{output}");
        }
    }
}
