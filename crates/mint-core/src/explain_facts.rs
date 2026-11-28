//! Facts a debug class module hands to `Mint/Explain` (Round 9, M2).
//!
//! When an error is caught at run time, `Explain` lists *possible* causes. A
//! cause may only be something the compiler knows about the class: a field
//! declared optional, a `cast` that can return nil, a parameter without a
//! type. This module collects those facts per method and renders the one
//! statement that records them. It reads the generated Luau, not the `.mint`
//! text: names are already resolved there (`self.hp`, `WaveSystem.elapsed`),
//! and the generated module keeps the line numbers of the source.
//!
//! Nothing here runs in a release build.
use crate::skeleton::ParsedClass;
use std::collections::{BTreeMap, BTreeSet};

/// What the scan needs to know beyond the class itself.
pub struct Context<'a> {
    /// Source path as a user would type it, with forward slashes.
    pub file: &'a str,
    pub source: &'a str,
    pub class: &'a ParsedClass,
    /// Names that are real classes in this module (the class itself and
    /// imports that are not facades): `<name>.cast(...)` exists on them.
    pub castable: &'a [&'a str],
    /// Imports that are replica facades: `<name>.getById(...)` exists on them.
    pub replicas: &'a [&'a str],
    /// `(System, field)` pairs that are nil on a client until the System is
    /// ready, restricted to Systems this module imports as replicas.
    pub late: &'a [(String, String)],
    /// Fields `_init` assigns.
    pub assigned_in_init: &'a BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Ident(String),
    Symbol(char),
}

/// Tokens of `text` with their 1-based line, skipping comments and the
/// literal part of strings. Code inside `{}` of an interpolated string is kept.
fn tokens(text: &str, first_line: usize) -> Vec<(Token, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut line = first_line;
    let mut i = 0;
    // Brace depth of each interpolated string we are inside the `{}` of.
    let mut interpolation: Vec<usize> = Vec::new();
    // Length of a long bracket opener (`[[`, `[=[`) at `at`, if there is one.
    let long_open = |at: usize| -> Option<usize> {
        if bytes.get(at) != Some(&b'[') {
            return None;
        }
        let mut level = 0;
        while bytes.get(at + 1 + level) == Some(&b'=') {
            level += 1;
        }
        (bytes.get(at + 1 + level) == Some(&b'[')).then_some(level)
    };
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'\n' {
            line += 1;
            i += 1;
        } else if c == b'-' && bytes.get(i + 1) == Some(&b'-') {
            if let Some(level) = long_open(i + 2) {
                i = skip_long(bytes, i + 4 + level, level, &mut line);
            } else {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
        } else if let Some(level) = long_open(i) {
            i = skip_long(bytes, i + 2 + level, level, &mut line);
        } else if c == b'"' || c == b'\'' {
            i += 1;
            while i < bytes.len() && bytes[i] != c && bytes[i] != b'\n' {
                if bytes[i] == b'\\' {
                    i += 1;
                    if bytes.get(i) == Some(&b'\n') {
                        line += 1;
                    }
                }
                i += 1;
            }
            i += 1;
        } else if c == b'`' {
            i = skip_template(bytes, i + 1, &mut line, &mut interpolation);
        } else if c == b'{' {
            if let Some(depth) = interpolation.last_mut() {
                *depth += 1;
            }
            out.push((Token::Symbol('{'), line));
            i += 1;
        } else if c == b'}' {
            match interpolation.last_mut() {
                Some(0) => {
                    interpolation.pop();
                    i = skip_template(bytes, i + 1, &mut line, &mut interpolation);
                }
                Some(depth) => {
                    *depth -= 1;
                    out.push((Token::Symbol('}'), line));
                    i += 1;
                }
                None => {
                    out.push((Token::Symbol('}'), line));
                    i += 1;
                }
            }
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push((Token::Ident(text[start..i].to_owned()), line));
        } else if c.is_ascii_digit() {
            // A number, with its fraction and exponent: `1.5e3` holds no name.
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii() {
            out.push((Token::Symbol(c as char), line));
            i += 1;
        } else {
            // Non-ASCII text only occurs in strings and comments in valid Luau.
            i += 1;
        }
    }
    out
}

/// Skip to after the closing long bracket of the given level.
fn skip_long(bytes: &[u8], mut i: usize, level: usize, line: &mut usize) -> usize {
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            *line += 1;
        } else if bytes[i] == b']' {
            let mut n = 0;
            while bytes.get(i + 1 + n) == Some(&b'=') {
                n += 1;
            }
            if n == level && bytes.get(i + 1 + n) == Some(&b']') {
                return i + 2 + n;
            }
        }
        i += 1;
    }
    i
}

/// Skip the literal part of an interpolated string from `i`. Stops after the
/// closing backtick, or after a `{`, in which case code follows.
fn skip_template(
    bytes: &[u8],
    mut i: usize,
    line: &mut usize,
    interpolation: &mut Vec<usize>,
) -> usize {
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'\n' => *line += 1,
            b'`' => return i + 1,
            b'{' => {
                interpolation.push(0);
                return i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    i
}

/// A Luau string literal for `text`.
fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// `name` as a table key: bare when Luau allows it.
fn key(name: &str) -> String {
    const KEYWORDS: [&str; 21] = [
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in",
        "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
    ];
    if crate::config::valid_identifier(name) && !KEYWORDS.contains(&name) {
        name.to_owned()
    } else {
        format!("[{}]", quote(name))
    }
}

fn optional(ty: &str) -> bool {
    let ty = ty.trim();
    ty.ends_with('?') || ty == "nil" || ty.split('|').any(|part| part.trim() == "nil")
}
fn unchecked(ty: Option<&str>) -> bool {
    matches!(
        ty.map(str::trim),
        None | Some("any") | Some("unknown") | Some("")
    )
}

fn line_of(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset.min(source.len())]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// The kind of fact a read of each field is, with the declared type.
fn field_kinds(ctx: &Context) -> BTreeMap<String, (char, String)> {
    let schema = &ctx.class.header.schema;
    let mut kinds = BTreeMap::new();
    for (index, field) in schema.fields.iter().enumerate() {
        let declared = field.type_name.as_deref().map(str::trim);
        let decl = ctx.class.fields.get(index).filter(|d| d.name == field.name);
        let kind = if declared.is_some_and(optional) {
            'o'
        } else if matches!(declared, Some("any") | Some("unknown")) {
            'y'
        } else if decl.is_some_and(|d| d.initializer.is_none() && !d.synthetic)
            && !field.is_static
            && !ctx.assigned_in_init.contains(&field.name)
        {
            'u'
        } else {
            '-'
        };
        kinds.insert(
            field.name.clone(),
            (kind, declared.unwrap_or_default().to_owned()),
        );
    }
    for owned in &schema.owned_fields {
        kinds
            .entry(owned.name.clone())
            .or_insert(('-', String::new()));
    }
    kinds
}

/// The Luau table of facts for one class, or `None` when the class has no
/// name to register under.
pub fn table(ctx: &Context, output: &str) -> Option<String> {
    let schema = &ctx.class.header.schema;
    let class = schema.class_name.as_deref()?;
    let kinds = field_kinds(ctx);
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(output.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let source_lines = ctx.source.lines().count();
    let is_system = schema.is_system();

    let mut methods = Vec::new();
    for function in &ctx.class.functions {
        let first = line_of(ctx.source, function.header.start);
        let last = line_of(ctx.source, function.end.end.saturating_sub(1)).max(first);
        let mut facts: BTreeSet<(usize, char, String, String)> = BTreeSet::new();
        for param in &function.params {
            if unchecked(param.type_name.as_deref()) {
                let declared = param
                    .type_name
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or_default();
                facts.insert((first, 'a', param.name.clone(), declared.to_owned()));
            } else if let Some(ty) = param.type_name.as_deref().filter(|ty| optional(ty)) {
                facts.insert((first, 'p', param.name.clone(), ty.trim().to_owned()));
            }
        }
        if first <= line_starts.len() {
            let from = line_starts[first - 1];
            let to = line_starts.get(last).copied().unwrap_or(output.len());
            let toks = tokens(&output[from..to], first);
            let ident = |at: usize| match toks.get(at) {
                Some((Token::Ident(name), _)) => Some(name.as_str()),
                _ => None,
            };
            let symbol = |at: usize, wanted: char| matches!(toks.get(at), Some((Token::Symbol(found), _)) if *found == wanted);
            for (at, (_, line)) in toks.iter().enumerate() {
                let line = *line;
                let number = line.to_string();
                // `x:FindFirstChild(...)` and the rest of that family.
                if symbol(at, ':')
                    && let Some(name) = ident(at + 1)
                    && name.starts_with("FindFirst")
                    && symbol(at + 2, '(')
                {
                    facts.insert((line, 'f', name.to_owned(), number.clone()));
                }
                let Some(base) = ident(at) else { continue };
                if at > 0 && (symbol(at - 1, '.') || symbol(at - 1, ':')) {
                    continue;
                }
                if !symbol(at + 1, '.') {
                    continue;
                }
                let Some(member) = ident(at + 2) else {
                    continue;
                };
                let called = symbol(at + 3, '(');
                if member == "cast" && called && ctx.castable.contains(&base) {
                    facts.insert((line, 'c', base.to_owned(), number));
                } else if member == "getById" && called && ctx.replicas.contains(&base) {
                    facts.insert((line, 'g', base.to_owned(), number));
                } else if ctx
                    .late
                    .iter()
                    .any(|(system, field)| system == base && field == member)
                {
                    facts.insert((line, 's', format!("{base}.{member}"), number));
                } else if base == "self" || (is_system && base == class) {
                    // A plain `=` after the name is a write; `==` and the
                    // compound assignments read the field first.
                    let write = symbol(at + 3, '=') && !symbol(at + 4, '=');
                    if !write && let Some((kind, _)) = kinds.get(member) {
                        if *kind != '-' {
                            facts.insert((line, *kind, member.to_owned(), number.clone()));
                        }
                        // A pooled object is cleared when it goes back to the
                        // pool, so any field read can meet nil after Destroy.
                        // One fact per line is enough to say so.
                        if ctx.class.header.pooled
                            && base == "self"
                            && !facts
                                .iter()
                                .any(|(at, kind, ..)| *at == line && *kind == 'd')
                        {
                            facts.insert((line, 'd', member.to_owned(), number));
                        }
                    }
                }
            }
        }
        // Name, first line, last line, then kind, name and line (or declared
        // type) per fact: strings only, so the literal has one element type
        // and passes a strict analyzer.
        let mut packed = vec![
            quote(&function.name),
            quote(&first.to_string()),
            quote(&last.to_string()),
        ];
        for (_, kind, name, third) in facts {
            packed.push(format!("\"{kind}\""));
            packed.push(quote(&name));
            packed.push(quote(&third));
        }
        methods.push(format!("{{{}}}", packed.join(",")));
    }
    // Every field by name, so that a report can say that the indexed key is
    // a member of the class; the declared type only where a cause quotes it.
    let fields = kinds
        .iter()
        .map(|(name, (kind, ty))| {
            let value = if *kind == 'o' { ty.as_str() } else { "" };
            format!("{}={}", key(name), quote(value))
        })
        .collect::<Vec<_>>()
        .join(",");
    let parent = match schema.parent.as_str() {
        "" | "Object" | "System" | "Component" => "nil".to_owned(),
        other => quote(other),
    };
    Some(format!(
        "{{class={},file={},side={},lines={source_lines},parent={parent},fields={{{fields}}},methods={{{}}}}}",
        quote(class),
        quote(ctx.file),
        quote(schema.side.as_str()),
        methods.join(",")
    ))
}

/// `output` with the registration inserted before the module's final
/// `return`. That line is past the last source line, so no user line moves
/// and the source map is unaffected. Output without a final `return` is
/// returned unchanged.
///
/// The facts go into a table in `_G`, under the chunk name the VM puts in
/// front of an error raised in this module. The class module requires
/// nothing for it: `Mint/Explain` reads the table when an error is being
/// reported, and a module that is loaded by a test harness with its own
/// `require` still loads. Where there is no `_G` table (a sandbox that does
/// not provide one), the statement does nothing: recording facts must never
/// stop a class from loading.
pub fn splice(output: &str, table: &str) -> String {
    let body = output.strip_suffix('\n').unwrap_or(output);
    let start = body.rfind('\n').map(|at| at + 1).unwrap_or(0);
    if !body[start..].starts_with("return ") {
        return output.to_owned();
    }
    // `do ... end`: a statement that starts with `(` could be read as a call
    // of whatever ends the line before it.
    format!(
        "{}{MARKER}\ndo local g: any = _G; if type(g) == \"table\" then local facts = g.__mintFacts or {{}}; g.__mintFacts = facts; facts[debug.info(1, \"s\")] = {table} end end\n{}",
        &output[..start],
        &output[start..]
    )
}

/// The line before the registration in a debug class module.
pub const MARKER: &str = "-- [mint:explain]";

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<(String, usize)> {
        tokens(text, 1)
            .into_iter()
            .filter_map(|(token, line)| match token {
                Token::Ident(name) => Some((name, line)),
                Token::Symbol(_) => None,
            })
            .collect()
    }

    #[test]
    fn comments_and_string_literals_hold_no_names() {
        let text = "a -- b\n--[[ c\n d ]] e\n\"f\" 'g\\'h' [[ i\n]] j [==[ k ]] ]==] l\n1.5e3 m";
        assert_eq!(
            names(text),
            [("a", 1), ("e", 3), ("j", 5), ("l", 5), ("m", 6)]
                .map(|(name, line)| (name.to_owned(), line))
        );
    }

    #[test]
    fn interpolated_strings_keep_the_code_between_braces() {
        assert_eq!(
            names("`x {self.hp} y {f({ z })} w` tail"),
            ["self", "hp", "f", "z", "tail"].map(|name| (name.to_owned(), 1))
        );
    }

    #[test]
    fn splice_puts_the_registration_before_the_final_return() {
        let out = splice("a\nreturn A :: AClass\n", "{}");
        assert_eq!(
            out,
            "a\n-- [mint:explain]\ndo local g: any = _G; if type(g) == \"table\" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, \"s\")] = {} end end\nreturn A :: AClass\n"
        );
        assert_eq!(splice("a\n}\n", "{}"), "a\n}\n");
    }

    #[test]
    fn a_key_is_bare_unless_it_is_a_keyword() {
        assert_eq!(key("hp"), "hp");
        assert_eq!(key("end"), "[\"end\"]");
    }

    #[test]
    fn quote_escapes_what_a_type_can_contain() {
        assert_eq!(quote("\"a\" | \"b\""), "\"\\\"a\\\" | \\\"b\\\"\"");
    }
}
