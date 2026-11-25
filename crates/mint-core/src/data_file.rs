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
pub fn parse(path: &Path, source: &str) -> Result<DataFile> {
    let tokens = tokenize(path, source)?;
    let mut lines: Vec<Vec<_>> = vec![];
    for token in tokens.iter().filter(|t| !t.trivia && !t.text.is_empty()) {
        let line = token.span.line;
        if lines.len() < line {
            lines.resize_with(line, Vec::new);
        }
        lines[line - 1].push(token);
    }
    let mut iter = lines.iter().filter(|l| !l.is_empty());
    let first = iter.next().ok_or_else(|| {
        invalid(
            path,
            source,
            Span::new(source, 0, 0),
            "expected enum or struct declaration",
            "write enum Name or struct Name",
        )
    })?;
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
    for line in iter {
        if line[0].text == "end" {
            if line.len() != 1 {
                return Err(invalid(
                    path,
                    source,
                    line[1].span.clone(),
                    "unexpected code after end",
                    "put end on its own line",
                ));
            }
            if ending.is_some() {
                return Err(invalid(
                    path,
                    source,
                    line[0].span.clone(),
                    "extra end",
                    "remove this end",
                ));
            }
            ending = Some(line[0].span.end);
            continue;
        }
        if ending.is_some() {
            return Err(invalid(
                path,
                source,
                line[0].span.clone(),
                "code after data declaration",
                "remove the extra code or use a separate file",
            ));
        }
        let name = line[0].text;
        if !valid_identifier(name)
            || full_moon::parse(&format!("local {name} = nil")).is_err()
            || !names.insert(name.to_owned())
        {
            return Err(invalid(
                path,
                source,
                line[0].span.clone(),
                "invalid or duplicate member name",
                "use a unique identifier",
            ));
        }
        let (type_name, default) = match kind {
            DataKind::Enum => {
                if line.len() != 1 {
                    return Err(invalid(
                        path,
                        source,
                        line[0].span.clone(),
                        "enum members must be bare names",
                        "write one member per line",
                    ));
                }
                (None, None)
            }
            DataKind::Struct => {
                if line.len() < 3 || line[1].text != ":" {
                    return Err(invalid(
                        path,
                        source,
                        line[0].span.clone(),
                        "struct member needs a type",
                        "write name: Type or name: Type = default",
                    ));
                }
                let equal = line.iter().position(|t| t.text == "=");
                let last = equal.unwrap_or(line.len());
                if last <= 2 || equal == Some(line.len() - 1) {
                    return Err(invalid(
                        path,
                        source,
                        line[0].span.clone(),
                        "incomplete struct member",
                        "supply a type and default expression",
                    ));
                }
                let ty = source[line[2].span.start..line[last - 1].span.end]
                    .trim()
                    .to_owned();
                let default = equal.map(|n| {
                    source[line[n + 1].span.start
                        ..line
                            .last()
                            .invariant("a logical line holds at least one token")
                            .span
                            .end]
                        .trim()
                        .to_owned()
                });
                (Some(ty), default)
            }
        };
        members.push(DataMember {
            name: name.into(),
            type_name,
            default,
            span: Span::new(
                source,
                line[0].span.start,
                line.last()
                    .invariant("a logical line holds at least one token")
                    .span
                    .end,
            ),
        });
    }
    let end = ending.ok_or_else(|| {
        invalid(
            path,
            source,
            first[0].span.clone(),
            "unterminated data declaration",
            "add end on its own line",
        )
    })?;
    if members.is_empty() {
        return Err(invalid(
            path,
            source,
            first[0].span.clone(),
            "data declaration has no members",
            "add at least one member",
        ));
    }
    Ok(DataFile {
        name: first[1].text.into(),
        kind,
        members,
        span: Span::new(source, first[0].span.start, end),
    })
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
                edits.push((
                    member.span.start,
                    member.span.end,
                    format!(
                        "{}: {},",
                        member.name,
                        member.type_name.as_deref().invariant("struct type")
                    ),
                ));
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
