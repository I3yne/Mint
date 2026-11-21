//! Token-level lowering of Mint-only expression and match syntax.
//! Every edit preserves its original newline count; no Luau AST is reprinted.
use crate::{
    config::valid_identifier,
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    lexer::{Token, tokenize},
};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}
#[derive(Clone, Debug)]
pub struct Prepass {
    pub text: String,
    /// Sequential stages; each stage's offsets refer to the preceding text.
    pub stages: Vec<Vec<Edit>>,
}
impl Prepass {
    pub(crate) fn append_edits(&mut self, edits: Vec<Edit>) {
        self.text = apply(&self.text, &edits);
        self.stages.push(edits);
    }
    /// Map a byte offset in the final output back through every edit stage.
    pub fn original_offset(&self, mut offset: usize) -> usize {
        for stage in self.stages.iter().rev() {
            let mut delta: isize = 0;
            for edit in stage {
                let out_start = edit.start.saturating_add_signed(delta);
                let out_end = out_start + edit.replacement.len();
                if offset < out_start {
                    break;
                }
                if offset < out_end {
                    offset = edit.start;
                    delta = 0;
                    break;
                }
                delta += edit.replacement.len() as isize - (edit.end - edit.start) as isize;
            }
            offset = offset.saturating_add_signed(-delta);
        }
        offset
    }
    /// Resolve a transformed body location to a span in the original file.
    pub fn original_span(&self, source: &str, base: usize, line: usize, column: usize) -> Span {
        let transformed = Span::at_line_column(&self.text, line, column);
        let start = self.original_offset(transformed.start);
        let end = self.original_offset(transformed.end).max(start);
        Span::new(source, base + start, base + end)
    }
}
#[allow(
    clippy::too_many_arguments,
    reason = "diagnostics need the original file, relative range, code and fix"
)]
fn error(
    path: &Path,
    source: &str,
    base: usize,
    start: usize,
    end: usize,
    code: &'static str,
    message: &str,
    fix: &str,
) -> Diagnostics {
    Diagnostic::error(
        code,
        path,
        source,
        Span::new(source, base + start, base + end),
        message,
        fix,
    )
    .into()
}
fn apply(source: &str, edits: &[Edit]) -> String {
    let mut result = source.to_owned();
    for e in edits.iter().rev() {
        debug_assert_eq!(
            source[e.start..e.end].matches('\n').count(),
            e.replacement.matches('\n').count()
        );
        result.replace_range(e.start..e.end, &e.replacement);
    }
    result
}
fn significant<'a>(tokens: &'a [Token<'a>]) -> Vec<&'a Token<'a>> {
    tokens
        .iter()
        .filter(|t| !t.trivia && !t.text.is_empty())
        .collect()
}
fn is_expression_context(ts: &[&Token<'_>], i: usize) -> bool {
    i > 0
        && matches!(
            ts[i - 1].text,
            "=" | "return" | "(" | "[" | "," | "+" | "-" | "*" | "/" | ".." | "and" | "or"
        )
}
fn is_first_line(ts: &[&Token<'_>], i: usize) -> bool {
    i == 0 || ts[i - 1].span.line < ts[i].span.line
}

/// Lower `A is Name` first, then lower match headers and arms. The caller must
/// still parse the result with full-moon; malformed non-Mint Luau is not passed through.
pub fn transform(path: &Path, body: &str, source: &str, base: usize) -> Result<Prepass> {
    transform_with_enums(path, body, source, base, &[], false)
}

/// Lower matches with the visible enum definitions used for exhaustiveness.
pub fn transform_with_enums(
    path: &Path,
    body: &str,
    source: &str,
    base: usize,
    enums: &[(String, Vec<String>)],
    debug: bool,
) -> Result<Prepass> {
    let tokens = tokenize(path, body).map_err(|mut errors| {
        for d in &mut errors.0 {
            d.span = Span::new(source, base + d.span.start, base + d.span.end);
        }
        errors
    })?;
    let ts = significant(&tokens);
    let mut edits = Vec::new();
    let mut i = 0;
    while i < ts.len() {
        if ts[i].text != "is"
            || i == 0
            || i + 1 >= ts.len()
            || !valid_identifier(ts[i + 1].text)
            || matches!(ts[i - 1].text, "." | ":")
        {
            i += 1;
            continue;
        }
        let mut start = i - 1;
        if ts[start].text == ")" {
            let mut depth = 1i32;
            while start > 0 && depth > 0 {
                start -= 1;
                match ts[start].text {
                    ")" => depth += 1,
                    "(" => depth -= 1,
                    _ => {}
                }
            }
            if depth != 0 {
                return Err(error(
                    path,
                    source,
                    base,
                    ts[i].span.start,
                    ts[i].span.end,
                    "MINT0330",
                    "invalid parenthesized is operand",
                    "parenthesize the whole operand on one line",
                ));
            }
            if start > 0
                && (valid_identifier(ts[start - 1].text) || matches!(ts[start - 1].text, "." | ":"))
                && ts[start - 1].span.end == ts[start].span.start
            {
                return Err(error(
                    path,
                    source,
                    base,
                    ts[start].span.start,
                    ts[i].span.end,
                    "MINT0330",
                    "call expression before is needs parentheses",
                    "write (expression) is Class",
                ));
            }
        } else {
            if !valid_identifier(ts[start].text) {
                i += 1;
                continue;
            }
            while start >= 2 && ts[start - 1].text == "." && valid_identifier(ts[start - 2].text) {
                start -= 2;
            }
        }
        if ts[start].span.line != ts[i + 1].span.line {
            return Err(error(
                path,
                source,
                base,
                ts[start].span.start,
                ts[i + 1].span.end,
                "MINT0330",
                "is operand spans multiple lines",
                "put the operand, is and type on one line",
            ));
        }
        let operand = &body[ts[start].span.start..ts[i - 1].span.end];
        edits.push(Edit {
            start: ts[start].span.start,
            end: ts[i + 1].span.end,
            replacement: format!("{}.is({})", ts[i + 1].text, operand),
        });
        i += 2;
    }
    edits.sort_by_key(|e| e.start);
    if edits.windows(2).any(|w| w[0].end > w[1].start) {
        return Err(error(
            path,
            source,
            base,
            0,
            0,
            "MINT0330",
            "overlapping is expressions",
            "add parentheses to disambiguate the expressions",
        ));
    }
    let after_is = apply(body, &edits);
    let mapping = Prepass {
        text: after_is.clone(),
        stages: vec![edits.clone()],
    };
    let mapped_error = |start, end, code, message, fix| {
        error(
            path,
            source,
            base,
            mapping.original_offset(start),
            mapping.original_offset(end),
            code,
            message,
            fix,
        )
    };
    let tokens = tokenize(path, &after_is).map_err(|_| {
        mapped_error(
            0,
            0,
            "MINT0301",
            "could not tokenize preprocessed body",
            "move unsupported syntax into a plain .luau module",
        )
    })?;
    let ts = significant(&tokens);
    let mut used: BTreeSet<String> = ts
        .iter()
        .filter(|t| valid_identifier(t.text))
        .map(|t| t.text.to_owned())
        .collect();
    #[derive(Debug)]
    enum Block {
        Other,
        Loop(bool),
        Repeat,
        Match {
            temp: String,
            cases: usize,
            has_else: bool,
            enum_name: Option<String>,
            mixed: bool,
            seen: BTreeSet<String>,
            start: usize,
        },
    }
    let mut stack: Vec<Block> = Vec::new();
    let mut match_edits = Vec::new();
    let (mut i, mut serial) = (0, 0usize);
    while i < ts.len() {
        let t = ts[i];
        let first = is_first_line(&ts, i);
        if first && t.text == "match" {
            let mut end = i + 1;
            while end < ts.len() && ts[end].span.line == t.span.line {
                end += 1;
            }
            if end == i + 1 {
                return Err(mapped_error(
                    t.span.start,
                    t.span.end,
                    "MINT0101",
                    "match requires an expression",
                    "write match followed by an expression",
                ));
            }
            let mut temp = format!("__mint_match_{serial}");
            serial += 1;
            while used.contains(&temp) {
                temp.push('_');
            }
            used.insert(temp.clone());
            let expression = &after_is[ts[i + 1].span.start..ts[end - 1].span.end];
            match_edits.push(Edit {
                start: t.span.start,
                end: ts[end - 1].span.end,
                replacement: format!("local {temp} = {expression}"),
            });
            stack.push(Block::Match {
                temp,
                cases: 0,
                has_else: false,
                enum_name: None,
                mixed: false,
                seen: BTreeSet::new(),
                start: t.span.start,
            });
            i = end;
            continue;
        }
        if first && t.text == "case" {
            let Some(Block::Match {
                temp,
                cases,
                has_else,
                enum_name,
                mixed,
                seen,
                ..
            }) = stack.last_mut()
            else {
                return Err(mapped_error(
                    t.span.start,
                    t.span.end,
                    "MINT0811",
                    "case outside match",
                    "place case directly inside match",
                ));
            };
            if *has_else {
                return Err(mapped_error(
                    t.span.start,
                    t.span.end,
                    "MINT0811",
                    "case after else",
                    "put else after all case arms",
                ));
            }
            let mut end = i + 1;
            while end < ts.len() && ts[end].span.line == t.span.line {
                end += 1;
            }
            let arms = &ts[i + 1..end];
            let mut values = Vec::new();
            let mut j = 0;
            while j < arms.len() {
                if j + 2 >= arms.len()
                    || !valid_identifier(arms[j].text)
                    || arms[j + 1].text != "."
                    || !valid_identifier(arms[j + 2].text)
                {
                    return Err(mapped_error(
                        t.span.start,
                        t.span.end,
                        "MINT0811",
                        "case values must be qualified enum members",
                        "write case Enum.Member, Enum.Other",
                    ));
                }
                let enum_part = arms[j].text;
                let variant = arms[j + 2].text;
                if let Some((_, members)) = enums.iter().find(|(name, _)| name == enum_part) {
                    if !members.iter().any(|member| member == variant) {
                        return Err(mapped_error(
                            arms[j + 2].span.start,
                            arms[j + 2].span.end,
                            "MINT0811",
                            "unknown enum member in case",
                            "use a declared member of this enum",
                        ));
                    }
                    values.push(format!("{temp} == \"{variant}\""));
                } else {
                    values.push(format!("{temp} == {enum_part}.{variant}"));
                }
                match enum_name {
                    Some(previous) if previous != enum_part => *mixed = true,
                    None => *enum_name = Some(enum_part.to_owned()),
                    _ => {}
                }
                seen.insert(variant.to_owned());
                j += 3;
                if j < arms.len() {
                    if arms[j].text != "," || j + 1 == arms.len() {
                        return Err(mapped_error(
                            t.span.start,
                            t.span.end,
                            "MINT0811",
                            "invalid case list",
                            "separate qualified enum members with commas",
                        ));
                    }
                    j += 1;
                }
            }
            if values.is_empty() {
                return Err(mapped_error(
                    t.span.start,
                    t.span.end,
                    "MINT0811",
                    "case has no values",
                    "add a qualified enum member",
                ));
            }
            let keyword = if *cases == 0 { "if" } else { "elseif" };
            *cases += 1;
            match_edits.push(Edit {
                start: t.span.start,
                end: ts[end - 1].span.end,
                replacement: format!("{keyword} {} then", values.join(" or ")),
            });
            i = end;
            continue;
        }
        if first
            && t.text == "else"
            && let Some(Block::Match {
                cases, has_else, ..
            }) = stack.last_mut()
        {
            if *cases == 0 || *has_else {
                return Err(mapped_error(
                    t.span.start,
                    t.span.end,
                    "MINT0811",
                    "invalid match else",
                    "place one else after at least one case",
                ));
            }
            *has_else = true;
            i += 1;
            continue;
        }
        match t.text {
            "function" => stack.push(Block::Other),
            "if" if !is_expression_context(&ts, i) => stack.push(Block::Other),
            "for" | "while" => stack.push(Block::Loop(true)),
            "do" => match stack.last_mut() {
                Some(Block::Loop(waiting)) if *waiting => *waiting = false,
                _ => stack.push(Block::Other),
            },
            "repeat" => stack.push(Block::Repeat),
            "until" => {
                if matches!(stack.last(), Some(Block::Repeat)) {
                    stack.pop();
                }
            }
            "end" => {
                if let Some(Block::Match {
                    cases,
                    has_else,
                    enum_name,
                    mixed,
                    seen,
                    start,
                    ..
                }) = stack.pop()
                {
                    if cases == 0 {
                        return Err(mapped_error(
                            t.span.start,
                            t.span.end,
                            "MINT0811",
                            "match has no cases",
                            "add at least one case",
                        ));
                    }
                    if !has_else
                        && !mixed
                        && let Some(name) = enum_name
                        && let Some((_, members)) =
                            enums.iter().find(|(enum_name, _)| enum_name == &name)
                    {
                        let missing: Vec<_> = members
                            .iter()
                            .filter(|member| !seen.contains(*member))
                            .cloned()
                            .collect();
                        if !missing.is_empty() {
                            return Err(mapped_error(
                                start,
                                start + "match".len(),
                                "MINT0810",
                                &format!(
                                    "non-exhaustive match on {name}; missing {}",
                                    missing.join(", ")
                                ),
                                "add the missing cases or an else arm",
                            ));
                        }
                        if debug {
                            match_edits.push(Edit {
                                start: t.span.start,
                                end: t.span.end,
                                replacement: "else error(\"unreachable match\") end".into(),
                            });
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    if stack.iter().any(|b| matches!(b, Block::Match { .. })) {
        return Err(mapped_error(
            body.len(),
            body.len(),
            "MINT0101",
            "unterminated match",
            "close match with end",
        ));
    }
    match_edits.sort_by_key(|e| e.start);
    Ok(Prepass {
        text: apply(&after_is, &match_edits),
        stages: vec![edits, match_edits],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pass(s: &str) -> Result<Prepass> {
        transform(Path::new("Test.mint"), s, s, 0)
    }
    #[test]
    fn is_rewrites_identifier_path_and_expression() {
        let s =
            "local ok = item is Player\nlocal other = a.b is Enemy\nlocal x = (f(a)) is Thing\n";
        let p = pass(s).unwrap();
        assert_eq!(
            p.text,
            "local ok = Player.is(item)\nlocal other = Enemy.is(a.b)\nlocal x = Thing.is((f(a)))\n"
        );
        assert_eq!(p.text.lines().count(), s.lines().count());
    }
    #[test]
    fn is_rejects_multiline_operands() {
        let e = pass("local x = (a\n + b) is Thing\n").unwrap_err();
        assert_eq!(e.0[0].code, "MINT0330");
    }
    #[test]
    fn match_rewrites_arms_and_preserves_nesting() {
        let s = "match state\ncase State.Idle\n if ready then print(1) end\ncase State.Run, State.Jump\n print(2)\nelse\n print(3)\nend\n";
        let p = pass(s).unwrap();
        assert!(p.text.contains("if __mint_match_0 == State.Idle then"));
        assert!(
            p.text.contains(
                "elseif __mint_match_0 == State.Run or __mint_match_0 == State.Jump then"
            )
        );
        assert!(full_moon::parse(&p.text).is_ok());
        assert_eq!(p.text.lines().count(), s.lines().count());
    }
    #[test]
    fn invalid_case_is_diagnostic() {
        let e = pass("match x\ncase Idle\nend\n").unwrap_err();
        assert_eq!(e.0[0].code, "MINT0811");
    }
    #[test]
    fn contextual_names_unchanged() {
        let s = "local is = 3\nlocal match = obj.match\n";
        assert_eq!(pass(s).unwrap().text, s);
    }
    #[test]
    fn diagnostics_after_is_use_original_line_and_column() {
        let source = "local x = entity is Character\nmatch x\ncase Invalid\nend\n";
        let error = pass(source).unwrap_err();
        assert_eq!((error.0[0].span.line, error.0[0].span.column), (3, 1));
    }
    #[test]
    fn nested_matches_and_unique_temporary_names() {
        let source = "local __mint_match_0 = 1\nmatch state\ncase State.One\n match other\n case State.Two\n  print(other)\n end\nend\n";
        let result = pass(source).unwrap();
        assert!(result.text.contains("local __mint_match_0_ = state"));
        assert!(result.text.contains("local __mint_match_1 = other"));
        assert!(full_moon::parse(&result.text).is_ok());
    }
}
