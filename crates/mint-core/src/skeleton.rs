//! Token-based class skeleton parsing; Luau bodies remain exact source slices.
use crate::invariant::Invariant;
use crate::{
    config::{Side, valid_identifier},
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    lexer::{Token, tokenize},
    parser::{FileKind, Header, parse_header},
    schema::{Field, Handler, Method, MethodKind, Order, Parameter, Signal},
};
use std::{collections::BTreeSet, ops::Range, path::Path};

#[derive(Clone, Debug, Default)]
pub struct ParamSpan {
    pub type_range: Option<Range<usize>>,
    pub default_range: Option<Range<usize>>,
}

#[derive(Clone, Debug)]
pub struct ParsedClass {
    pub header: Header,
    pub fields: Vec<FieldDecl>,
    pub functions: Vec<FunctionDecl>,
    pub signal_ranges: Vec<Option<Range<usize>>>,
    pub signal_param_spans: Vec<Vec<ParamSpan>>,
    pub passthrough: Vec<Range<usize>>,
    pub annotation_ranges: Vec<Range<usize>>,
    /// Original lines occupied by `requires` declarations (not runtime members).
    pub requirement_ranges: Vec<Range<usize>>,
}
#[derive(Clone, Debug)]
pub struct FieldDecl {
    pub name: String,
    pub initializer: Option<String>,
    pub inferred: bool,
    pub type_range: Option<Range<usize>>,
    pub init_range: Option<Range<usize>>,
    /// Plugin-generated field has no span to replace in the original source.
    pub synthetic: bool,
    pub range: Range<usize>,
}
#[derive(Clone, Debug)]
pub struct FunctionDecl {
    pub name: String,
    pub kind: MethodKind,
    pub params: Vec<Parameter>,
    pub param_spans: Vec<ParamSpan>,
    pub returns: Option<String>,
    pub return_range: Option<Range<usize>>,
    pub header: Range<usize>,
    pub body: Range<usize>,
    pub end: Range<usize>,
    pub line: usize,
    pub handler: bool,
}

fn diag(
    path: &Path,
    source: &str,
    span: Span,
    message: impl Into<String>,
    fix: &str,
) -> Diagnostics {
    Diagnostic::error("MINT0101", path, source, span, message, fix).into()
}
pub(crate) fn line_end(source: &str, at: usize) -> usize {
    source[at..]
        .find('\n')
        .map(|n| at + n)
        .unwrap_or(source.len())
}
fn text(source: &str, tokens: &[&Token<'_>]) -> String {
    if tokens.is_empty() {
        String::new()
    } else {
        source[tokens[0].span.start
            ..tokens
                .last()
                .invariant("a logical line holds at least one token")
                .span
                .end]
            .trim()
            .to_owned()
    }
}
/// Normalize a potentially multi-line token slice into a single-line Luau
/// fragment (stripping comments and collapsing line breaks) while leaving
/// single-line slices byte-for-byte identical to [`text`].
pub(crate) fn compact_text(source: &str, tokens: &[&Token<'_>]) -> String {
    let raw = text(source, tokens);
    if !raw.contains('\n') {
        return raw;
    }
    let mut out = String::with_capacity(raw.len());
    for (idx, token) in tokens.iter().enumerate() {
        if idx > 0 {
            let prev = tokens[idx - 1];
            let between = &source[prev.span.end..token.span.start];
            if prev.span.line == token.span.line && !between.contains("--") {
                out.push_str(between);
            } else if !matches!(prev.text, "(" | "[" | "<")
                && !matches!(token.text, ")" | "]" | ">" | ">>" | ">>>" | "," | "?")
            {
                out.push(' ');
            }
        }
        out.push_str(token.text);
    }
    out
}
pub(crate) fn token_range(tokens: &[&Token<'_>]) -> Option<Range<usize>> {
    tokens
        .first()
        .zip(tokens.last())
        .map(|(first, last)| first.span.start..last.span.end)
}
pub(crate) fn is_valid_luau_type(ty: &str) -> bool {
    full_moon::parse(&format!("type __MintTypeCheck = {ty}"))
        .is_ok_and(|ast| ast.nodes().stmts().count() == 1 && ast.nodes().last_stmt().is_none())
}
pub(crate) fn is_valid_luau_return_type(ty: &str) -> bool {
    full_moon::parse(&format!("type __MintReturnCheck = () -> {ty}"))
        .is_ok_and(|ast| ast.nodes().stmts().count() == 1 && ast.nodes().last_stmt().is_none())
}
pub(crate) fn is_single_luau_stmt(code: &str) -> bool {
    full_moon::parse(code)
        .is_ok_and(|ast| ast.nodes().stmts().count() == 1 && ast.nodes().last_stmt().is_none())
}
pub(crate) fn is_continuation_token(text: &str) -> bool {
    matches!(
        text,
        "|" | "&"
            | "->"
            | "::"
            | "="
            | "?"
            | "+"
            | "-"
            | "*"
            | "/"
            | "//"
            | "%"
            | "^"
            | ".."
            | "=="
            | "~="
            | "<="
            | ">="
            | "<"
            | ">"
            | "and"
            | "or"
            | "."
            | ":"
    )
}
fn is_type_continuation_token(text: &str) -> bool {
    matches!(text, "|" | "&" | "->" | "?")
}
/// True when `ts[at..]` begins a new top-level Mint/Luau declaration on its line.
pub(crate) fn is_member_decl_start(ts: &[&Token<'_>], at: usize) -> bool {
    let Some(first) = ts.get(at) else {
        return false;
    };
    let line = first.span.line;
    let next_same_line = |offset: usize| {
        ts.get(at + offset)
            .filter(|tok| tok.span.line == line)
            .copied()
    };
    match first.text {
        "@" => next_same_line(1).is_some_and(|tok| valid_identifier(tok.text)),
        "private" | "static" | "override" | "reactive" => next_same_line(1).is_some_and(|tok| {
            matches!(
                tok.text,
                "private" | "static" | "override" | "reactive" | "var" | "func"
            )
        }),
        "func" => next_same_line(1).is_some_and(|tok| valid_identifier(tok.text)),
        "var" => {
            next_same_line(1).is_some_and(|tok| valid_identifier(tok.text))
                && !next_same_line(1).is_some_and(|tok| tok.text == "=")
        }
        "signal" => {
            next_same_line(1).is_some_and(|tok| valid_identifier(tok.text))
                && next_same_line(2).is_some_and(|tok| tok.text == "(")
        }
        "on" => {
            next_same_line(1).is_some_and(|tok| !matches!(tok.text, "=" | "," | "}" | ")" | "]"))
        }
        "has" => {
            next_same_line(1).is_some_and(|tok| valid_identifier(tok.text))
                && next_same_line(2).is_some_and(|tok| tok.text == ":")
                && next_same_line(3).is_some_and(|tok| tok.text == "=")
        }
        "requires" => next_same_line(1).is_some_and(|tok| matches!(tok.text, "var" | "func")),
        "local" | "const" | "type" | "export" => true,
        _ => false,
    }
}
/// Check `()`, `{}`, `[]` pairing across `slice`. Returns `Err(mismatched_tok)`
/// on a bad closer, or `Ok(Some(unclosed_opener))` / `Ok(None)`.
pub(crate) fn delimiter_state<'a>(
    slice: &[&'a Token<'a>],
) -> std::result::Result<Option<&'a Token<'a>>, &'a Token<'a>> {
    let mut stack: Vec<(&'a Token<'a>, &'static str)> = Vec::new();
    for &tok in slice {
        match tok.text {
            "(" => stack.push((tok, ")")),
            "{" => stack.push((tok, "}")),
            "[" => stack.push((tok, "]")),
            ")" | "}" | "]" => match stack.pop() {
                Some((_, expected)) if expected == tok.text => {}
                _ => return Err(tok),
            },
            _ => {}
        }
    }
    Ok(stack.first().map(|(tok, _)| *tok))
}
fn angle_delta(text: &str) -> i32 {
    match text {
        "<" => 1,
        ">" => -1,
        ">>" => -2,
        ">>>" => -3,
        _ => 0,
    }
}
/// Find the first `=` at depth 0 of `()`, `{}`, `[]`, and (while in type position) `<>`.
pub(crate) fn top_level_eq(ts: &[&Token<'_>]) -> Option<usize> {
    let (mut paren, mut brace, mut bracket, mut angle) = (0i32, 0i32, 0i32, 0i32);
    for (i, t) in ts.iter().enumerate() {
        match t.text {
            "(" => paren += 1,
            ")" => paren = (paren - 1).max(0),
            "{" => brace += 1,
            "}" => brace = (brace - 1).max(0),
            "[" => bracket += 1,
            "]" => bracket = (bracket - 1).max(0),
            "=" if paren == 0 && brace == 0 && bracket == 0 && angle == 0 => return Some(i),
            other if paren == 0 && brace == 0 && bracket == 0 => {
                angle = (angle + angle_delta(other)).max(0);
            }
            _ => {}
        }
    }
    None
}
fn parts<'a>(ts: &'a [&'a Token<'a>], separator: &str) -> Vec<&'a [&'a Token<'a>]> {
    let mut result = Vec::new();
    let (mut start, mut paren, mut brace, mut bracket, mut angle) =
        (0usize, 0i32, 0i32, 0i32, 0i32);
    let mut in_default = false;
    for (i, t) in ts.iter().enumerate() {
        match t.text {
            "(" => paren += 1,
            ")" => paren = (paren - 1).max(0),
            "{" => brace += 1,
            "}" => brace = (brace - 1).max(0),
            "[" => bracket += 1,
            "]" => bracket = (bracket - 1).max(0),
            "=" if paren == 0 && brace == 0 && bracket == 0 && angle == 0 => {
                in_default = true;
            }
            other
                if !in_default
                    && paren == 0
                    && brace == 0
                    && bracket == 0
                    && other != separator =>
            {
                angle = (angle + angle_delta(other)).max(0);
            }
            _ => {}
        };
        if t.text == separator && paren == 0 && brace == 0 && bracket == 0 && angle == 0 {
            result.push(&ts[start..i]);
            start = i + 1;
            in_default = false;
        }
    }
    result.push(&ts[start..]);
    result
}
pub(crate) fn parameters(path: &Path, source: &str, ts: &[&Token<'_>]) -> Result<Vec<Parameter>> {
    parameters_with_spans(path, source, ts).map(|(params, _)| params)
}
pub(crate) fn parameters_with_spans(
    path: &Path,
    source: &str,
    ts: &[&Token<'_>],
) -> Result<(Vec<Parameter>, Vec<ParamSpan>)> {
    if ts.is_empty() {
        return Ok((vec![], vec![]));
    }
    let (mut result, mut spans) = (vec![], vec![]);
    for group in parts(ts, ",") {
        if group.is_empty() || !valid_identifier(group[0].text) {
            let err_span = group
                .first()
                .or_else(|| ts.last())
                .map(|t| t.span.clone())
                .unwrap_or_default();
            return Err(diag(
                path,
                source,
                err_span,
                "invalid parameter",
                "write name: Type, optionally followed by = default",
            ));
        }
        let colon = (group.len() > 1 && group[1].text == ":").then_some(1usize);
        let equal = top_level_eq(group);
        if (group.len() > 1 && colon.is_none() && equal != Some(1))
            || equal.is_some_and(|eq| colon.is_some_and(|c| eq <= c))
        {
            return Err(diag(
                path,
                source,
                group[0].span.clone(),
                "invalid parameter annotation",
                "write name: Type = default",
            ));
        }
        let type_tokens = colon.map(|i| &group[i + 1..equal.unwrap_or(group.len())]);
        let default_tokens = equal.map(|i| &group[i + 1..]);
        let type_name = type_tokens.map(|slice| compact_text(source, slice));
        let default = default_tokens.map(|slice| text(source, slice));
        if type_name.as_deref() == Some("") || default.as_deref() == Some("") {
            return Err(diag(
                path,
                source,
                group[0].span.clone(),
                "invalid parameter annotation",
                "write name: Type = default",
            ));
        }
        if let (Some(ty), Some(slice)) = (type_name.as_deref(), type_tokens)
            && !is_valid_luau_type(ty)
        {
            let span = slice
                .first()
                .map(|t| t.span.clone())
                .unwrap_or_else(|| group[0].span.clone());
            return Err(diag(
                path,
                source,
                span,
                "invalid parameter type annotation",
                "write a valid Luau type annotation",
            ));
        }
        if let (Some(def), Some(slice)) = (default.as_deref(), default_tokens)
            && !is_single_luau_stmt(&format!("local __mint_default = {def}"))
        {
            let span = slice
                .first()
                .map(|t| t.span.clone())
                .unwrap_or_else(|| group[0].span.clone());
            return Err(diag(
                path,
                source,
                span,
                "invalid parameter default expression",
                "write a valid Luau expression after '='",
            ));
        }
        spans.push(ParamSpan {
            type_range: type_tokens.and_then(token_range),
            default_range: default_tokens.and_then(token_range),
        });
        result.push(Parameter {
            name: group[0].text.into(),
            type_name,
            default,
        });
    }
    Ok((result, spans))
}
fn order_clause(path: &Path, source: &str, tokens: &[&Token<'_>]) -> Result<Order> {
    let mut order = Order::default();
    let mut i = 0;
    while i < tokens.len() {
        let key = tokens[i].text;
        i += 1;
        if key == "priority" {
            if order.priority.is_some() || i >= tokens.len() {
                return Err(diag(
                    path,
                    source,
                    tokens[i - 1].span.clone(),
                    "invalid or duplicate priority",
                    "write priority followed by an integer",
                ));
            }
            let mut value = tokens[i].text.to_owned();
            i += 1;
            if value == "-" && i < tokens.len() {
                value.push_str(tokens[i].text);
                i += 1;
            }
            order.priority = Some(value.parse().map_err(|_| {
                diag(
                    path,
                    source,
                    tokens[i - 1].span.clone(),
                    "invalid priority",
                    "use an integer priority",
                )
            })?);
        } else if key == "before" || key == "after" {
            let list = if key == "before" {
                &mut order.before
            } else {
                &mut order.after
            };
            if !list.is_empty() {
                return Err(diag(
                    path,
                    source,
                    tokens[i - 1].span.clone(),
                    "duplicate ordering clause",
                    "combine names in one comma-separated clause",
                ));
            }
            let mut expect_name = true;
            while i < tokens.len() && !matches!(tokens[i].text, "before" | "after" | "priority") {
                if expect_name {
                    if !valid_identifier(tokens[i].text) {
                        return Err(diag(
                            path,
                            source,
                            tokens[i].span.clone(),
                            "invalid ordering target",
                            "use class names separated by commas",
                        ));
                    }
                    list.push(tokens[i].text.to_owned());
                } else if tokens[i].text != "," {
                    return Err(diag(
                        path,
                        source,
                        tokens[i].span.clone(),
                        "missing ordering separator",
                        "separate class names with commas",
                    ));
                }
                expect_name = !expect_name;
                i += 1;
            }
            if list.is_empty() || expect_name {
                return Err(diag(
                    path,
                    source,
                    tokens[i - 1].span.clone(),
                    "incomplete ordering clause",
                    "supply class names separated by commas",
                ));
            }
        } else {
            return Err(diag(
                path,
                source,
                tokens[i - 1].span.clone(),
                "invalid handler ordering clause",
                "use before, after, or priority",
            ));
        }
    }
    Ok(order)
}
/// Find the `end` closing a declaration, ignoring nested Luau blocks and repeat-until.
fn block_end(ts: &[&Token<'_>], start: usize) -> Option<usize> {
    let mut stack: Vec<&str> = vec!["function"];
    let mut loop_do = 0usize;
    for (i, t) in ts.iter().enumerate().skip(start) {
        match t.text {
            "function" => stack.push(t.text),
            "if" if i == 0
                || !matches!(
                    ts[i - 1].text,
                    "=" | "return" | "(" | "[" | "," | "+" | "-" | "*" | "/" | ".." | "and" | "or"
                ) =>
            {
                stack.push("if")
            }
            "match" if (i == 0 || ts[i - 1].span.line < t.span.line) => stack.push("match"),
            "for" | "while" => {
                stack.push(t.text);
                loop_do += 1;
            }
            "do" => {
                if loop_do > 0 {
                    loop_do -= 1
                } else {
                    stack.push("do")
                }
            }
            "repeat" => stack.push("repeat"),
            "until" => {
                if stack.last() == Some(&"repeat") {
                    stack.pop();
                }
            }
            "end" => {
                stack.pop()?;
                if stack.is_empty() {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Advance `at` past every token on the logical line(s) spanned by `ts[at]`.
pub(crate) fn advance_line(ts: &[&Token<'_>], mut at: usize) -> usize {
    if at >= ts.len() {
        return ts.len();
    }
    let mut target_line = ts[at].span.line;
    while at < ts.len() && ts[at].span.line <= target_line {
        let extra = ts[at].text.bytes().filter(|b| *b == b'\n').count();
        target_line = target_line.max(ts[at].span.line + extra);
        at += 1;
    }
    at
}

fn has_multiline_comment_before_eol(mut rest: &str) -> bool {
    while let Some(pos) = rest.find("--") {
        let after = &rest[pos + 2..];
        if let Some(after_open) = after.strip_prefix('[') {
            let eq_len = after_open.bytes().take_while(|b| *b == b'=').count();
            if after_open.as_bytes().get(eq_len) == Some(&b'[') {
                let body = &after_open[eq_len + 1..];
                let closer = format!("]{}]", "=".repeat(eq_len));
                if let Some(close_pos) = body.find(&closer) {
                    rest = &body[close_pos + closer.len()..];
                    continue;
                }
                return true;
            }
        }
        return false;
    }
    false
}

pub(crate) fn tok_line_end(source: &str, tok: &Token<'_>) -> usize {
    let le = line_end(source, tok.span.end.saturating_sub(1).max(tok.span.start));
    if tok.span.end <= le && has_multiline_comment_before_eol(&source[tok.span.end..le]) {
        tok.span.end
    } else {
        le
    }
}

/// Scan a `(` ... `)` group starting at `ts[open]` across one or more lines.
pub(crate) fn scan_balanced_parens(
    path: &Path,
    source: &str,
    ts: &[&Token<'_>],
    open: usize,
    unclosed_msg: &str,
    unclosed_fix: &str,
) -> Result<usize> {
    let mut stack: Vec<(&Token<'_>, &'static str)> = Vec::new();
    for (pos, &tok) in ts.iter().enumerate().skip(open) {
        if pos > open
            && tok.span.column == 1
            && is_member_decl_start(ts, pos)
            && delimiter_state(&ts[open..]).map_or(true, |u| u.is_some())
        {
            let unclosed = stack.first().map(|(t, _)| *t).unwrap_or(ts[open]);
            return Err(diag(
                path,
                source,
                unclosed.span.clone(),
                unclosed_msg,
                unclosed_fix,
            ));
        }
        match tok.text {
            "(" => stack.push((tok, ")")),
            "{" => stack.push((tok, "}")),
            "[" => stack.push((tok, "]")),
            ")" | "}" | "]" => {
                let Some((_, expected)) = stack.pop() else {
                    return Err(diag(
                        path,
                        source,
                        tok.span.clone(),
                        "mismatched closing delimiter",
                        "match every '(', '{', and '['",
                    ));
                };
                if expected != tok.text {
                    return Err(diag(
                        path,
                        source,
                        tok.span.clone(),
                        "mismatched closing delimiter",
                        "match every '(', '{', and '['",
                    ));
                }
                if stack.is_empty() {
                    return Ok(pos);
                }
            }
            _ => {}
        }
    }
    let unclosed = stack.first().map(|(t, _)| *t).unwrap_or(ts[open]);
    Err(diag(
        path,
        source,
        unclosed.span.clone(),
        unclosed_msg,
        unclosed_fix,
    ))
}

/// Scan a Luau type annotation starting at `ts[type_start]` across one or more lines.
pub(crate) fn scan_type_tail(
    path: &Path,
    source: &str,
    ts: &[&Token<'_>],
    type_start: usize,
    empty_span: Span,
    empty_msg: &str,
    empty_fix: &str,
) -> Result<(usize, String, Range<usize>)> {
    scan_type_tail_with(
        path,
        source,
        ts,
        type_start,
        empty_span,
        empty_msg,
        empty_fix,
        is_valid_luau_type,
    )
}

pub(crate) fn scan_return_type_tail(
    path: &Path,
    source: &str,
    ts: &[&Token<'_>],
    type_start: usize,
    empty_span: Span,
    empty_msg: &str,
    empty_fix: &str,
) -> Result<(usize, String, Range<usize>)> {
    scan_type_tail_with(
        path,
        source,
        ts,
        type_start,
        empty_span,
        empty_msg,
        empty_fix,
        is_valid_luau_return_type,
    )
}

#[allow(clippy::too_many_arguments)]
fn scan_type_tail_with(
    path: &Path,
    source: &str,
    ts: &[&Token<'_>],
    type_start: usize,
    empty_span: Span,
    empty_msg: &str,
    empty_fix: &str,
    validator: fn(&str) -> bool,
) -> Result<(usize, String, Range<usize>)> {
    if type_start >= ts.len() || is_member_decl_start(ts, type_start) {
        return Err(diag(path, source, empty_span, empty_msg, empty_fix));
    }
    let mut probe = advance_line(ts, type_start);
    let mut accepted: Option<(usize, String, Range<usize>)> = None;
    loop {
        let slice = &ts[type_start..probe];
        match delimiter_state(slice) {
            Err(bad) => {
                return Err(diag(
                    path,
                    source,
                    bad.span.clone(),
                    "mismatched closing delimiter in type annotation",
                    "match every '(', '{', and '[' in the type",
                ));
            }
            Ok(None) => {
                let compact = compact_text(source, slice);
                if validator(&compact)
                    && let Some(range) = token_range(slice)
                {
                    accepted = Some((probe, compact, range));
                    let continues = probe < ts.len()
                        && is_type_continuation_token(ts[probe].text)
                        && !is_member_decl_start(ts, probe);
                    if !continues {
                        break;
                    }
                }
            }
            Ok(Some(unclosed)) => {
                if probe >= ts.len()
                    || (is_member_decl_start(ts, probe)
                        && delimiter_state(&ts[type_start..]).map_or(true, |u| u.is_some()))
                {
                    return Err(diag(
                        path,
                        source,
                        unclosed.span.clone(),
                        format!("unclosed '{}' in type annotation", unclosed.text),
                        "close every '(', '{', and '[' in the type annotation",
                    ));
                }
            }
        }
        if probe >= ts.len() {
            break;
        }
        probe = advance_line(ts, probe);
    }
    accepted.ok_or_else(|| {
        diag(
            path,
            source,
            ts[type_start].span.clone(),
            empty_msg,
            empty_fix,
        )
    })
}

/// Scan `: Type`, `= Expr`, `:= Expr`, or `: Type = Expr` after `var <name>`.
#[allow(clippy::type_complexity)]
fn scan_var_tail(
    path: &Path,
    source: &str,
    ts: &[&Token<'_>],
    var_idx: usize,
    line_stop: usize,
) -> Result<(
    usize,
    bool,
    Option<String>,
    Option<Range<usize>>,
    Option<String>,
    Option<Range<usize>>,
)> {
    let after_name = var_idx + 2;
    let mut probe = if after_name >= line_stop {
        if after_name < ts.len() && matches!(ts[after_name].text, ":" | "=") {
            advance_line(ts, after_name)
        } else {
            return Ok((line_stop, false, None, None, None, None));
        }
    } else {
        line_stop
    };
    if !matches!(ts[after_name].text, ":" | "=") {
        return Err(diag(
            path,
            source,
            ts[after_name].span.clone(),
            "invalid field declaration",
            "write var name: Type = value or var name := value",
        ));
    }
    let inferred = ts[after_name].text == ":"
        && ts
            .get(after_name + 1)
            .is_some_and(|eq| eq.text == "=" && ts[after_name].span.end == eq.span.start);
    let body_start = if inferred {
        after_name + 2
    } else {
        after_name + 1
    };
    if body_start >= probe {
        if body_start < ts.len()
            && !is_member_decl_start(ts, body_start)
            && ts[body_start].text != "end"
        {
            probe = advance_line(ts, body_start);
        } else {
            return Err(diag(
                path,
                source,
                ts[var_idx].span.clone(),
                "incomplete field declaration",
                "supply a type and/or initializer",
            ));
        }
    }
    let mut accepted: Option<usize> = None;
    loop {
        let slice = &ts[after_name..probe];
        match delimiter_state(slice) {
            Err(bad) => {
                return Err(diag(
                    path,
                    source,
                    bad.span.clone(),
                    "mismatched closing delimiter in field declaration",
                    "match every '(', '{', and '[' in the declaration",
                ));
            }
            Ok(None) => {
                let end_byte = ts[probe - 1].span.end;
                let check = if inferred || ts[after_name].text == "=" {
                    let expr_slice = &source[ts[body_start].span.start..end_byte];
                    format!("local __mint_var = {expr_slice}")
                } else {
                    let decl_slice = &source[ts[after_name].span.start..end_byte];
                    format!("local __mint_var{decl_slice}")
                };
                if is_single_luau_stmt(&check) {
                    accepted = Some(probe);
                    let continues = probe < ts.len()
                        && is_continuation_token(ts[probe].text)
                        && !is_member_decl_start(ts, probe);
                    if !continues {
                        break;
                    }
                }
            }
            Ok(Some(unclosed)) => {
                if probe >= ts.len()
                    || (is_member_decl_start(ts, probe)
                        && delimiter_state(&ts[after_name..]).map_or(true, |u| u.is_some()))
                {
                    return Err(diag(
                        path,
                        source,
                        unclosed.span.clone(),
                        format!("unclosed '{}' in field declaration", unclosed.text),
                        "close every '(', '{', and '[' in the declaration",
                    ));
                }
            }
        }
        if probe >= ts.len() {
            break;
        }
        probe = advance_line(ts, probe);
    }
    let Some(decl_stop) = accepted else {
        return Err(diag(
            path,
            source,
            ts[var_idx].span.clone(),
            "incomplete or invalid field declaration",
            "supply a valid Luau type and/or initializer",
        ));
    };
    if inferred {
        let init_tokens = &ts[after_name + 2..decl_stop];
        if init_tokens.is_empty() {
            return Err(diag(
                path,
                source,
                ts[var_idx].span.clone(),
                "incomplete field declaration",
                "supply a type and/or initializer",
            ));
        }
        return Ok((
            decl_stop,
            true,
            None,
            None,
            Some(text(source, init_tokens)),
            token_range(init_tokens),
        ));
    }
    if ts[after_name].text == "=" {
        let init_tokens = &ts[after_name + 1..decl_stop];
        if init_tokens.is_empty() {
            return Err(diag(
                path,
                source,
                ts[var_idx].span.clone(),
                "incomplete field declaration",
                "supply a type and/or initializer",
            ));
        }
        return Ok((
            decl_stop,
            false,
            None,
            None,
            Some(text(source, init_tokens)),
            token_range(init_tokens),
        ));
    }
    let tail = &ts[after_name + 1..decl_stop];
    let eq = top_level_eq(tail);
    if eq.is_some_and(|j| j > 0 && tail[j - 1].text == ":") {
        return Err(diag(
            path,
            source,
            tail[eq.unwrap_or(0)].span.clone(),
            "invalid field declaration",
            "write var name: Type = value or var name := value",
        ));
    }
    let type_tokens = &tail[..eq.unwrap_or(tail.len())];
    let init_tokens = eq.map(|j| &tail[j + 1..]);
    if type_tokens.is_empty() || init_tokens.is_some_and(|s| s.is_empty()) {
        return Err(diag(
            path,
            source,
            ts[var_idx].span.clone(),
            "incomplete field declaration",
            "supply a type and/or initializer",
        ));
    }
    Ok((
        decl_stop,
        false,
        Some(compact_text(source, type_tokens)),
        token_range(type_tokens),
        init_tokens.map(|s| text(source, s)),
        init_tokens.and_then(token_range),
    ))
}

pub fn parse_class(path: &Path, source: &str, default_side: Option<Side>) -> Result<ParsedClass> {
    parse_class_with_plugins(
        path,
        source,
        default_side,
        &crate::plugins::PluginSet::default(),
    )
}

pub fn parse_class_with_plugins(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<ParsedClass> {
    let (parsed, errors) = parse_class_recovering(path, source, default_side, plugins)?;
    errors.finish()?;
    Ok(parsed)
}

fn is_recovery_decl_head(ts: &[&Token<'_>], at: usize) -> bool {
    if is_member_decl_start(ts, at) {
        return true;
    }
    let Some(tok) = ts.get(at) else {
        return false;
    };
    if tok.span.column != 1 {
        return false;
    }
    let same_line_next = ts
        .get(at + 1)
        .filter(|n| n.span.line == tok.span.line)
        .map(|n| n.text);
    matches!(
        tok.text,
        "var"
            | "func"
            | "signal"
            | "requires"
            | "private"
            | "static"
            | "override"
            | "reactive"
            | "@"
            | "local"
            | "const"
    ) && same_line_next != Some("=")
}

fn recover_after_decl_error(ts: &[&Token<'_>], start: usize) -> usize {
    let mut kw = start;
    while kw + 1 < ts.len()
        && ts[kw].text == "@"
        && (kw == start || ts[kw].span.line == ts[kw - 1].span.line)
    {
        if ts[kw + 1].span.line != ts[kw].span.line {
            break;
        }
        kw += 2;
        if kw < ts.len() && ts[kw].text == "(" && ts[kw].span.line == ts[kw - 1].span.line {
            let mut depth = 0i32;
            while kw < ts.len() {
                match ts[kw].text {
                    "(" | "{" | "[" => depth += 1,
                    ")" | "}" | "]" => {
                        depth -= 1;
                        if depth == 0 {
                            kw += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                kw += 1;
            }
        }
    }
    while kw < ts.len() && matches!(ts[kw].text, "private" | "static" | "override" | "reactive") {
        kw += 1;
    }
    if kw < ts.len() && matches!(ts[kw].text, "func" | "on") {
        return block_end(ts, kw + 1).map_or(ts.len(), |end| end + 1);
    }
    if kw + 1 < ts.len()
        && matches!(ts[kw].text, "local" | "const")
        && ts[kw + 1].text == "function"
    {
        return block_end(ts, kw + 2).map_or(ts.len(), |end| end + 1);
    }
    let started_as_decl = is_recovery_decl_head(ts, start);
    let mut pos = advance_line(ts, start);
    while pos < ts.len() {
        match delimiter_state(&ts[start..pos]) {
            Ok(None) => {
                if is_recovery_decl_head(ts, pos) {
                    break;
                }
                if !started_as_decl
                    && !is_continuation_token(ts[pos - 1].text)
                    && ts[pos - 1].text != "="
                    && !is_continuation_token(ts[pos].text)
                {
                    break;
                }
            }
            Ok(Some(_)) => {
                if ts[pos].span.column == 1 && is_member_decl_start(ts, pos) {
                    break;
                }
            }
            Err(_) => {
                if is_recovery_decl_head(ts, pos) {
                    break;
                }
            }
        }
        pos = advance_line(ts, pos);
    }
    pos
}

pub fn parse_class_recovering(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<(ParsedClass, Diagnostics)> {
    crate::memo::class(path, source, default_side, plugins.plugins.len(), || {
        parse_class_recovering_uncached(path, source, default_side, plugins)
    })
}

fn parse_class_recovering_uncached(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<(ParsedClass, Diagnostics)> {
    let (mut header, mut errors) =
        crate::parser::parse_header_recovering(path, source, default_side, plugins)?;
    if header.kind != FileKind::Class {
        return Err(diag(
            path,
            source,
            Span::new(source, header.member_offset, header.member_offset),
            "enum/struct declarations are not yet supported by the class parser",
            "use a class file for this build",
        ));
    }
    let tokens = tokenize(path, source)?;
    let ts: Vec<&Token<'_>> = tokens
        .iter()
        .filter(|t| !t.trivia && !t.text.is_empty() && t.span.start >= header.member_offset)
        .collect();
    let (mut fields, mut functions, mut signal_ranges, mut signal_param_spans, mut passthrough) =
        (vec![], vec![], vec![], vec![], vec![]);
    let (mut i, mut names) = (0, BTreeSet::new());
    let mut pending_annotations: Vec<String> = Vec::new();
    let mut pending_args = std::collections::BTreeMap::new();
    let mut annotation_ranges = Vec::new();
    let mut requirement_ranges = Vec::new();
    while i < ts.len() {
        let start = i;
        let step_res: Result<usize> = (|| {
            let mut i = start;
            let current_line = ts[i].span.line;
            let mut annotations = std::mem::take(&mut pending_annotations);
            let mut annotation_args = std::mem::take(&mut pending_args);
            while i < ts.len()
                && ts[i].text == "@"
                && (i == start || ts[i].span.line == ts[i - 1].span.line)
            {
                if i + 1 >= ts.len()
                    || ts[i + 1].span.line != ts[i].span.line
                    || !valid_identifier(ts[i + 1].text)
                {
                    return Err(Diagnostic::error(
                        "MINT0120",
                        path,
                        source,
                        ts[i].span.clone(),
                        "expected an annotation name after '@'",
                        "write an annotation name after '@', such as '@ready' or '@remote'",
                    )
                    .into());
                }
                let name = ts[i + 1].text;
                if name != "ready" && plugins.annotation(name).is_none() {
                    let (code, fix) =
                        if matches!(name, "remote" | "replicated" | "component" | "bind") {
                            ("MINT0121", "enable the required plugin in mint.config")
                        } else {
                            ("MINT0120", "remove or correct the annotation")
                        };
                    return Err(Diagnostic::error(
                        code,
                        path,
                        source,
                        ts[i + 1].span.clone(),
                        format!("unsupported annotation '@{name}'"),
                        fix,
                    )
                    .into());
                }
                if annotations.iter().any(|a| a == name) {
                    return Err(diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        "duplicate annotation",
                        "use an annotation only once",
                    ));
                }
                annotations.push(name.to_owned());
                i += 2;
                let (args, next) = crate::plugins::annotation_args(path, source, &ts, i, ts.len())?;
                if name == "ready" && next != i {
                    return Err(Diagnostic::error(
                        "MINT0120",
                        path,
                        source,
                        ts[i].span.clone(),
                        "@ready does not take arguments",
                        "remove the arguments",
                    )
                    .into());
                }
                annotation_args.insert(name.to_owned(), args);
                i = next;
            }
            if i > start && (i >= ts.len() || ts[i].span.line > ts[i - 1].span.line) {
                pending_annotations = annotations;
                pending_args = annotation_args;
                annotation_ranges.push(ts[start].span.start..tok_line_end(source, ts[i - 1]));
                return Ok(i);
            }
            let line_stop = advance_line(&ts, i);
            let mut modifiers = vec![];
            while i < line_stop
                && matches!(ts[i].text, "private" | "static" | "override" | "reactive")
            {
                modifiers.push(ts[i].text);
                i += 1;
            }
            if i >= line_stop {
                return Err(diag(
                    path,
                    source,
                    ts[start].span.clone(),
                    "missing declaration after modifier",
                    "write var or func after modifiers",
                ));
            }
            let kind = ts[i].text;
            for annotation in &annotations {
                if let Some(owner) = plugins.annotation(annotation) {
                    let valid = (owner.target == "field" && kind == "var")
                        || (owner.target == "func" && kind == "func");
                    if !valid {
                        return Err(Diagnostic::error(
                            "MINT0120",
                            path,
                            source,
                            ts[start].span.clone(),
                            format!(
                                "annotation '@{annotation}' targets {} declarations",
                                owner.target
                            ),
                            "move the annotation to the correct declaration",
                        )
                        .into());
                    }
                }
            }
            let valid_mods = match kind {
                "var" => {
                    let mut last = 0;
                    modifiers.iter().all(|m| {
                        let n = match *m {
                            "private" => 1,
                            "static" => 2,
                            "reactive" => 3,
                            _ => 0,
                        };
                        let ok = n > last;
                        last = n;
                        ok
                    })
                }
                "func" => {
                    modifiers.len() <= 1
                        && modifiers
                            .iter()
                            .all(|m| matches!(*m, "private" | "static" | "override"))
                }
                "signal" | "on" => modifiers.is_empty(),
                _ => modifiers.is_empty(),
            };
            if !valid_mods {
                return Err(diag(
                    path,
                    source,
                    ts[start].span.clone(),
                    "invalid modifier order",
                    "use annotations, private, static, reactive, then var or func",
                ));
            }
            if kind == "requires" {
                if !modifiers.is_empty() || !annotations.is_empty() {
                    return Err(diag(
                        path,
                        source,
                        ts[start].span.clone(),
                        "requirements cannot have modifiers or annotations",
                        "write requires var or requires func",
                    ));
                }
                let head_rest = &ts[i + 1..line_stop];
                if head_rest.len() < 2
                    || !matches!(head_rest[0].text, "var" | "func")
                    || !valid_identifier(head_rest[1].text)
                {
                    return Err(diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        "invalid component requirement",
                        "write requires var name: Type or requires func name(...)",
                    ));
                }
                let req_kind_tok = ts[i + 1];
                let req_name_tok = ts[i + 2];
                let name = req_name_tok.text;
                if !names.insert(name.to_owned()) {
                    return Err(diag(
                        path,
                        source,
                        req_name_tok.span.clone(),
                        format!("duplicate member '{name}'"),
                        "rename one declaration",
                    ));
                }
                let (req_stop, requirement_kind, type_name, params, returns) =
                    if req_kind_tok.text == "var" {
                        if i + 3 >= line_stop || ts[i + 3].text != ":" {
                            return Err(diag(
                                path,
                                source,
                                req_kind_tok.span.clone(),
                                "required field needs a type and no initializer",
                                "write requires var name: Type",
                            ));
                        }
                        let (stop, ty, _) = scan_type_tail(
                            path,
                            source,
                            &ts,
                            i + 4,
                            req_kind_tok.span.clone(),
                            "required field needs a type and no initializer",
                            "write requires var name: Type",
                        )?;
                        if top_level_eq(&ts[i + 4..stop]).is_some() {
                            return Err(diag(
                                path,
                                source,
                                req_kind_tok.span.clone(),
                                "required field needs a type and no initializer",
                                "write requires var name: Type",
                            ));
                        }
                        (
                            stop,
                            crate::schema::RequirementKind::Var,
                            Some(ty),
                            vec![],
                            None,
                        )
                    } else {
                        if i + 3 >= line_stop || ts[i + 3].text != "(" {
                            return Err(diag(
                                path,
                                source,
                                req_kind_tok.span.clone(),
                                "required function needs a signature",
                                "write requires func name(args): ReturnType",
                            ));
                        }
                        let open = i + 3;
                        let close = scan_balanced_parens(
                            path,
                            source,
                            &ts,
                            open,
                            "unterminated required function",
                            "close the parameter list",
                        )?;
                        let params = parameters(path, source, &ts[open + 1..close])?;
                        if params
                            .iter()
                            .any(|param| param.type_name.is_none() || param.default.is_some())
                        {
                            return Err(diag(
                                path,
                                source,
                                req_kind_tok.span.clone(),
                                "required function parameters must have types and no defaults",
                                "write requires func name(arg: Type)",
                            ));
                        }
                        let close_line_stop = advance_line(&ts, close);
                        let (stop, returns) = if close + 1 == close_line_stop {
                            (close_line_stop, None)
                        } else if ts[close + 1].text == ":" {
                            let (ret_stop, ret_ty, _) = scan_return_type_tail(
                                path,
                                source,
                                &ts,
                                close + 2,
                                ts[close].span.clone(),
                                "invalid required function return type",
                                "write requires func name(...): Type",
                            )?;
                            if ret_stop != advance_line(&ts, ret_stop - 1) {
                                return Err(diag(
                                    path,
                                    source,
                                    ts[ret_stop].span.clone(),
                                    "invalid required function return type",
                                    "write requires func name(...): Type",
                                ));
                            }
                            (ret_stop, Some(ret_ty))
                        } else {
                            return Err(diag(
                                path,
                                source,
                                ts[close].span.clone(),
                                "invalid required function return type",
                                "write requires func name(...): Type",
                            ));
                        };
                        (
                            stop,
                            crate::schema::RequirementKind::Func,
                            None,
                            params,
                            returns,
                        )
                    };
                header
                    .schema
                    .requirements
                    .push(crate::schema::ComponentRequirement {
                        name: name.to_owned(),
                        kind: requirement_kind,
                        type_name,
                        params,
                        returns,
                        line: current_line,
                        column: req_name_tok.span.column,
                    });
                requirement_ranges
                    .push(ts[start].span.start..line_end(source, ts[req_stop - 1].span.start));
                return Ok(req_stop);
            }
            if kind == "has" {
                if !modifiers.is_empty()
                    || !annotations.is_empty()
                    || i + 3 >= line_stop
                    || !valid_identifier(ts[i + 1].text)
                    || ts[i + 2].text != ":"
                    || ts[i + 3].text != "="
                {
                    return Err(diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        "invalid owned field",
                        "write has name := expression, optionally followed by delegates Method",
                    ));
                }
                let name = ts[i + 1].text;
                if !names.insert(name.to_owned()) {
                    return Err(diag(
                        path,
                        source,
                        ts[i + 1].span.clone(),
                        format!("duplicate member '{name}'"),
                        "rename one declaration",
                    ));
                }
                let expr_start = i + 4;
                let mut probe = if expr_start >= line_stop {
                    if expr_start < ts.len() && !is_member_decl_start(&ts, expr_start) {
                        advance_line(&ts, expr_start)
                    } else {
                        return Err(diag(
                            path,
                            source,
                            ts[i].span.clone(),
                            "owned field needs an initializer",
                            "provide an object expression",
                        ));
                    }
                } else {
                    line_stop
                };
                let mut accepted_has: Option<(usize, usize, Option<usize>)> = None;
                loop {
                    let mut depth = 0i32;
                    let mut delegates_at = None;
                    for (position, token) in ts.iter().enumerate().take(probe).skip(expr_start) {
                        match token.text {
                            "(" | "[" | "{" => depth += 1,
                            ")" | "]" | "}" => depth -= 1,
                            "delegates"
                                if depth == 0
                                    && position > expr_start
                                    && !matches!(ts[position - 1].text, "." | ":") =>
                            {
                                delegates_at = Some(position);
                                break;
                            }
                            _ => {}
                        }
                    }
                    let expr_end = delegates_at.unwrap_or(probe);
                    match delimiter_state(&ts[expr_start..expr_end]) {
                        Err(bad) => {
                            return Err(diag(
                                path,
                                source,
                                bad.span.clone(),
                                "mismatched closing delimiter in owned field",
                                "match every '(', '{', and '['",
                            ));
                        }
                        Ok(None) if expr_end > expr_start => {
                            let expr_text = text(source, &ts[expr_start..expr_end]);
                            if is_single_luau_stmt(&format!("local __mint_has = {expr_text}")) {
                                accepted_has = Some((probe, expr_end, delegates_at));
                                let continues = delegates_at.is_none()
                                    && probe < ts.len()
                                    && (ts[probe].text == "delegates"
                                        || is_continuation_token(ts[probe].text))
                                    && !is_member_decl_start(&ts, probe);
                                if !continues {
                                    break;
                                }
                            }
                        }
                        Ok(None) => {}
                        Ok(Some(unclosed)) => {
                            if probe >= ts.len()
                                || (is_member_decl_start(&ts, probe)
                                    && delimiter_state(&ts[expr_start..])
                                        .map_or(true, |u| u.is_some()))
                            {
                                return Err(diag(
                                    path,
                                    source,
                                    unclosed.span.clone(),
                                    format!("unclosed '{}' in owned field", unclosed.text),
                                    "close every '(', '{', and '[' in the expression",
                                ));
                            }
                        }
                    }
                    if probe >= ts.len() {
                        break;
                    }
                    probe = advance_line(&ts, probe);
                }
                let Some((has_stop, end, delegates_at)) = accepted_has else {
                    return Err(diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        "owned field needs an initializer",
                        "provide an object expression",
                    ));
                };
                let init_tokens = &ts[expr_start..end];
                let initializer = text(source, init_tokens);
                let init_range = token_range(init_tokens);
                let mut delegates = Vec::new();
                if let Some(position) = delegates_at {
                    let list = &ts[position + 1..has_stop];
                    if list.is_empty()
                        || list.len().is_multiple_of(2)
                        || list.iter().enumerate().any(|(n, token)| {
                            if n % 2 == 0 {
                                !valid_identifier(token.text)
                            } else {
                                token.text != ","
                            }
                        })
                    {
                        return Err(diag(
                            path,
                            source,
                            ts[position].span.clone(),
                            "invalid delegation list",
                            "write delegates Add, Remove",
                        ));
                    }
                    for token in list.iter().step_by(2) {
                        if !names.insert(token.text.to_owned()) {
                            return Err(diag(
                                path,
                                source,
                                token.span.clone(),
                                format!("duplicate member '{}'", token.text),
                                "rename or remove the delegation",
                            ));
                        }
                        delegates.push(token.text.to_owned());
                    }
                }
                header.schema.owned_fields.push(crate::schema::OwnedField {
                    name: name.to_owned(),
                    delegates,
                    line: current_line,
                    column: ts[i + 1].span.column,
                });
                header.schema.fields.push(Field {
                    name: name.into(),
                    type_name: None,
                    private: false,
                    is_static: false,
                    reactive: false,
                    ready: false,
                    annotations,
                    annotation_args,
                    line: current_line,
                    replication_index: None,
                    inferred_type: crate::codegen::infer_type(&initializer, &[], &[]),
                });
                fields.push(FieldDecl {
                    name: name.into(),
                    initializer: Some(initializer),
                    inferred: true,
                    type_range: None,
                    init_range,
                    synthetic: false,
                    range: ts[start].span.start..tok_line_end(source, ts[has_stop - 1]),
                });
                return Ok(has_stop);
            }
            if kind == "var" {
                if i + 1 >= line_stop || !valid_identifier(ts[i + 1].text) {
                    return Err(diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        "field requires a name",
                        "write var name: Type = value",
                    ));
                }
                let name = ts[i + 1].text;
                if !names.insert(name.to_owned()) {
                    return Err(diag(
                        path,
                        source,
                        ts[i + 1].span.clone(),
                        format!("duplicate member '{name}'"),
                        "rename one declaration",
                    ));
                }
                let (var_stop, inferred, type_name, type_range, initializer, init_range) =
                    scan_var_tail(path, source, &ts, i, line_stop)?;
                header.schema.fields.push(Field {
                    name: name.into(),
                    type_name,
                    private: modifiers.contains(&"private"),
                    is_static: modifiers.contains(&"static"),
                    reactive: modifiers.contains(&"reactive"),
                    ready: annotations.iter().any(|a| a == "ready"),
                    annotations,
                    annotation_args,
                    line: current_line,
                    replication_index: None,
                    inferred_type: initializer
                        .as_deref()
                        .and_then(|value| crate::codegen::infer_type(value, &[], &[])),
                });
                fields.push(FieldDecl {
                    name: name.into(),
                    initializer,
                    inferred,
                    type_range,
                    init_range,
                    synthetic: false,
                    range: ts[start].span.start..tok_line_end(source, ts[var_stop - 1]),
                });
                return Ok(var_stop);
            }
            if matches!(kind, "func" | "signal" | "on") {
                if annotations.iter().any(|annotation| annotation == "ready")
                    || (kind != "func" && !annotations.is_empty())
                {
                    return Err(diag(
                        path,
                        source,
                        ts[start].span.clone(),
                        "@ready only applies to var",
                        "remove the annotation or apply it to a field",
                    ));
                }
                // An on-target may itself call a function, e.g. getSource().Changed(...).
                // Scan on the declaration line, allowing balanced (...) inside an on-target
                // to span lines, and take the last top-level '(' as the parameter list.
                let mut parameter_open = None;
                let mut pos = i + 1;
                let mut scan_line_stop = line_stop;
                while pos < scan_line_stop {
                    if ts[pos].text == "(" {
                        parameter_open = Some(pos);
                        if kind != "on" {
                            break;
                        }
                        let close_target_call = scan_balanced_parens(
                            path,
                            source,
                            &ts,
                            pos,
                            "unterminated parameter list",
                            "close the parentheses with ')'",
                        )?;
                        pos = close_target_call + 1;
                        scan_line_stop = advance_line(&ts, close_target_call);
                        continue;
                    }
                    if ts[pos].text == ":" {
                        break;
                    }
                    pos += 1;
                }
                let open = parameter_open.ok_or_else(|| {
                    diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        "missing parameter list",
                        "add parentheses to the declaration",
                    )
                })?;
                let name = compact_text(source, &ts[i + 1..open]);
                if (kind != "on" && !valid_identifier(&name)) || name.is_empty() {
                    return Err(diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        "invalid declaration name",
                        "supply a valid name",
                    ));
                }
                if kind != "on" && !names.insert(name.clone()) {
                    return Err(diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        format!("duplicate member '{name}'"),
                        "rename one declaration",
                    ));
                }
                let close = scan_balanced_parens(
                    path,
                    source,
                    &ts,
                    open,
                    "unterminated parameter list",
                    "close the parentheses with ')'",
                )?;
                let (params, param_spans) =
                    parameters_with_spans(path, source, &ts[open + 1..close])?;
                let close_line_stop = advance_line(&ts, close);
                if kind == "signal" {
                    if close + 1 != close_line_stop {
                        return Err(diag(
                            path,
                            source,
                            ts[close].span.clone(),
                            "unexpected tokens after signal",
                            "remove trailing tokens",
                        ));
                    }
                    signal_ranges.push(Some(
                        ts[start].span.start..line_end(source, ts[close].span.start),
                    ));
                    signal_param_spans.push(param_spans);
                    header.schema.signals.push(Signal {
                        name,
                        params,
                        line: current_line,
                    });
                    return Ok(close_line_stop);
                }
                let (header_stop, returns, return_range) =
                    if kind == "func" && close + 1 < close_line_stop && ts[close + 1].text == ":" {
                        let (ret_stop, ret_ty, ret_range) = scan_return_type_tail(
                            path,
                            source,
                            &ts,
                            close + 2,
                            ts[close + 1].span.clone(),
                            "incomplete return type annotation",
                            "write a Luau return type after ':'",
                        )?;
                        let ret_line_stop = advance_line(&ts, ret_stop - 1);
                        if ret_stop < ret_line_stop {
                            return Err(diag(
                                path,
                                source,
                                ts[ret_stop].span.clone(),
                                "body must start on a new line",
                                "put the function body on the next line",
                            ));
                        }
                        (ret_stop, Some(ret_ty), Some(ret_range))
                    } else if kind == "func" && close + 1 < close_line_stop {
                        return Err(diag(
                            path,
                            source,
                            ts[close + 1].span.clone(),
                            "body must start on a new line",
                            "put the function body on the next line",
                        ));
                    } else {
                        (close_line_stop, None, None)
                    };
                let end = block_end(&ts, header_stop).ok_or_else(|| {
                    diag(
                        path,
                        source,
                        ts[i].span.clone(),
                        "unterminated function or handler",
                        "add an end for this declaration",
                    )
                })?;
                let method_kind = if modifiers.contains(&"private") {
                    MethodKind::Private
                } else if modifiers.contains(&"static") {
                    MethodKind::Static
                } else if modifiers.contains(&"override") {
                    MethodKind::Override
                } else {
                    MethodKind::Public
                };
                if kind == "func"
                    && header.schema.is_system()
                    && method_kind == MethodKind::Override
                {
                    return Err(Diagnostic::error(
                        "MINT1408",
                        path,
                        source,
                        ts[start].span.clone(),
                        "a System has no superclass method to override",
                        "remove override or use an ordinary class",
                    )
                    .into());
                }
                if kind == "func" {
                    header.schema.methods.push(Method {
                        name: name.clone(),
                        kind: method_kind,
                        params: params.clone(),
                        returns: returns.clone(),
                        annotations: annotations.clone(),
                        annotation_args: annotation_args.clone(),
                        line: current_line,
                        remote: None,
                    });
                } else {
                    let order = order_clause(path, source, &ts[close + 1..close_line_stop])?;
                    header.schema.ons.push(Handler {
                        target: name.clone(),
                        params: params.clone(),
                        order,
                        line: current_line,
                    });
                }
                let header_last_tok = ts[header_stop - 1];
                let header_end = tok_line_end(source, header_last_tok);
                let body_start = if source.as_bytes().get(header_end) == Some(&b'\n') {
                    header_end + 1
                } else {
                    header_end
                };
                let header_end_line = Span::new(source, header_end, header_end).line;
                functions.push(FunctionDecl {
                    name,
                    kind: method_kind,
                    params,
                    param_spans,
                    returns,
                    return_range,
                    header: ts[start].span.start..header_end,
                    body: body_start..ts[end].span.start,
                    end: ts[end].span.start..ts[end].span.end,
                    line: header_end_line,
                    handler: kind == "on",
                });
                return Ok(end + 1);
            }
            if matches!(kind, "local" | "const") && annotations.iter().any(|a| a == "ready") {
                return Err(Diagnostic::error(
                    "MINT0502",
                    path,
                    source,
                    ts[start].span.clone(),
                    "@ready applies only to fields",
                    "replace local with var or remove @ready",
                )
                .into());
            }
            if !modifiers.is_empty() || !annotations.is_empty() {
                return Err(diag(
                    path,
                    source,
                    ts[start].span.clone(),
                    "unexpected modifiers",
                    "place modifiers before var or func",
                ));
            }
            if matches!(kind, "local" | "const" | "type" | "export") {
                let start_byte = ts[start].span.start;
                let mut probe = line_stop;
                let mut accepted = None;
                loop {
                    let (check_end, end_byte) = if probe > start {
                        (ts[probe - 1].span.end, tok_line_end(source, ts[probe - 1]))
                    } else {
                        let le = line_end(source, start_byte);
                        (le, le)
                    };
                    let slice = &source[start_byte..check_end];
                    match delimiter_state(&ts[start..probe]) {
                        Err(bad) => {
                            return Err(diag(
                                path,
                                source,
                                bad.span.clone(),
                                "mismatched closing delimiter in top-level Luau declaration",
                                "match every '(', '{', and '['",
                            ));
                        }
                        Ok(None) if is_single_luau_stmt(slice) => {
                            accepted = Some((probe, end_byte));
                            let continues = probe < ts.len()
                                && is_continuation_token(ts[probe].text)
                                && !is_member_decl_start(&ts, probe);
                            if !continues {
                                break;
                            }
                        }
                        Ok(None) => {}
                        Ok(Some(unclosed)) => {
                            if probe >= ts.len()
                                || (is_member_decl_start(&ts, probe)
                                    && delimiter_state(&ts[start..]).map_or(true, |u| u.is_some()))
                            {
                                return Err(diag(
                                    path,
                                    source,
                                    unclosed.span.clone(),
                                    format!(
                                        "unclosed '{}' in top-level Luau declaration",
                                        unclosed.text
                                    ),
                                    "close every '(', '{', and '[' in the declaration",
                                ));
                            }
                        }
                    }
                    if probe >= ts.len() {
                        break;
                    }
                    probe = advance_line(&ts, probe);
                }
                let (next, end_byte) = accepted.ok_or_else(|| {
                    diag(
                        path,
                        source,
                        ts[start].span.clone(),
                        "invalid or unterminated top-level Luau declaration",
                        "complete the local or type declaration; move executable code into a func",
                    )
                })?;
                passthrough.push(start_byte..end_byte);
                return Ok(next);
            }
            Err(Diagnostic::error(
                "MINT0102",
                path,
                source,
                ts[i].span.clone(),
                "code outside func",
                "move this statement into a func or use a top-level local",
            )
            .into())
        })();
        match step_res {
            Ok(next_i) => i = next_i,
            Err(step_err) => {
                errors.extend(step_err);
                i = recover_after_decl_error(&ts, start);
            }
        }
    }
    if !pending_annotations.is_empty() {
        errors.extend(diag(
            path,
            source,
            Span::new(source, source.len(), source.len()),
            "annotation has no declaration",
            "place a var declaration after @ready",
        ));
    }
    for (field, decl) in header
        .schema
        .fields
        .iter()
        .zip(&fields)
        .filter(|(field, _)| field.reactive)
    {
        let mut chars = field.name.chars();
        let signal_name = format!(
            "{}{}Changed",
            chars
                .next()
                .map(|c| c.to_ascii_uppercase())
                .unwrap_or_default(),
            chars.as_str()
        );
        let span = Span::new(source, decl.range.start, decl.range.end);
        if field.is_static && !header.schema.is_system() {
            errors.push(Diagnostic::error(
                "MINT0721",
                path,
                source,
                span,
                "reactive fields must be instance fields",
                "remove static or reactive",
            ));
            continue;
        }
        if !names.insert(signal_name.clone()) {
            errors.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                span,
                format!("reactive signal '{signal_name}' conflicts with another member"),
                "rename the field or conflicting member",
            ));
            continue;
        }
        let inferred = decl
            .initializer
            .as_deref()
            .and_then(|value| crate::codegen::infer_type(value, &[], &[]));
        let ty = field.type_name.clone().or(inferred);
        header.schema.signals.push(Signal {
            name: signal_name,
            params: vec![
                Parameter {
                    name: "new".into(),
                    type_name: ty.clone(),
                    default: None,
                },
                Parameter {
                    name: "old".into(),
                    type_name: ty,
                    default: None,
                },
            ],
            line: field.line,
        });
        signal_ranges.push(None);
        signal_param_spans.push(vec![]);
    }
    let event_data: serde_json::Value =
        serde_json::from_str(include_str!("../../../data/events.json")).invariant("event data");
    if header.schema.ons.iter().any(|handler| {
        handler.target.contains('.')
            || !event_data["events"]
                .as_array()
                .is_some_and(|events| events.iter().any(|event| event["name"] == handler.target))
    }) {
        header.schema.uses_maid = true;
    }
    // A maid is allocated only if an unbound method reference or explicit
    // self.maid access needs the protected Object field.
    for function in &functions {
        let body = &source[function.body.clone()];
        let params = function
            .params
            .iter()
            .map(|p| crate::body::ParamSpec {
                name: p.name.clone(),
                source_location: None,
            })
            .collect::<Vec<_>>();
        if let Ok(lowered) =
            crate::body::prepass::transform(path, body, source, function.body.start)
            && let Ok(refs) =
                crate::body::free_references(&format!("\n{}", lowered.text), &params, function.line)
            && refs.iter().any(|r| r.name == "maid")
        {
            header.schema.uses_maid = true;
        }
        if let Ok(tokens) = tokenize(path, body) {
            let tokens = tokens
                .iter()
                .filter(|t| !t.trivia && !t.text.is_empty())
                .collect::<Vec<_>>();
            if tokens
                .windows(3)
                .any(|t| t[0].text == "self" && t[1].text == "." && t[2].text == "maid")
            {
                header.schema.uses_maid = true;
            }
        }
    }
    for (field, metadata) in fields
        .iter()
        .zip(&header.schema.fields)
        .filter(|(_, f)| f.ready)
    {
        if let Some(value) = &field.initializer {
            if let Ok(refs) =
                crate::body::free_references(&format!("\nreturn {value}"), &[], metadata.line)
                && refs.iter().any(|r| r.name == "maid")
            {
                header.schema.uses_maid = true;
            }
            if let Ok(tokens) = tokenize(path, value) {
                let tokens = tokens
                    .iter()
                    .filter(|t| !t.trivia && !t.text.is_empty())
                    .collect::<Vec<_>>();
                if tokens
                    .windows(3)
                    .any(|t| t[0].text == "self" && t[1].text == "." && t[2].text == "maid")
                {
                    header.schema.uses_maid = true;
                }
            }
        }
    }
    Ok((
        ParsedClass {
            header,
            fields,
            functions,
            signal_ranges,
            signal_param_spans,
            passthrough,
            annotation_ranges,
            requirement_ranges,
        },
        errors,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_field_parses_initializer_delegates_and_conflicts() {
        let path = Path::new("Hero.mint");
        let source = "className Hero\nhas inventory := Inventory.new(Factory.delegates) delegates Add, Remove, Has\nhas helper := Factory.delegates\n";
        let class = parse_class(path, source, Some(Side::Shared)).unwrap();
        assert_eq!(class.header.schema.owned_fields.len(), 2);
        let owned = &class.header.schema.owned_fields[0];
        assert_eq!(
            (&*owned.name, owned.line, owned.column),
            ("inventory", 2, 5)
        );
        assert_eq!(owned.delegates, ["Add", "Remove", "Has"]);
        assert_eq!(
            class.fields[0].initializer.as_deref(),
            Some("Inventory.new(Factory.delegates)")
        );
        assert_eq!(
            class.fields[1].initializer.as_deref(),
            Some("Factory.delegates")
        );
        for bad in [
            "has inventory := Inventory.new() delegates Add,\n",
            "has inventory := \n",
            "has inventory := Inventory.new() delegates Add, Add\n",
            "has inventory := Inventory.new() delegates Add\nfunc Add()\nend\n",
        ] {
            assert!(parse_class(path, bad, Some(Side::Shared)).is_err(), "{bad}");
        }
    }

    #[test]
    fn component_requirements_keep_signatures_and_source_spans() {
        let source = "extends Component\nclassName Health\nrequires var owner: Instance?\nrequires func Die(reason: string, force: boolean): boolean\nvar hp: number = 100\nfunc TakeDamage(amount: number)\n    hp -= amount\nend\n";
        let class = parse_class(Path::new("Health.mint"), source, Some(Side::Shared)).unwrap();
        assert!(class.header.schema.is_component());
        let reqs = &class.header.schema.requirements;
        assert_eq!(reqs.len(), 2);
        assert_eq!(
            (
                reqs[0].name.as_str(),
                reqs[0].kind,
                reqs[0].type_name.as_deref(),
                reqs[0].line,
                reqs[0].column
            ),
            (
                "owner",
                crate::schema::RequirementKind::Var,
                Some("Instance?"),
                3,
                14
            )
        );
        assert_eq!(
            (
                reqs[1].name.as_str(),
                reqs[1].kind,
                reqs[1].returns.as_deref(),
                reqs[1].line,
                reqs[1].column
            ),
            (
                "Die",
                crate::schema::RequirementKind::Func,
                Some("boolean"),
                4,
                15
            )
        );
        assert_eq!(reqs[1].params.len(), 2);
        assert_eq!(reqs[1].params[0].type_name.as_deref(), Some("string"));
        assert_eq!(
            &source[class.requirement_ranges[0].clone()],
            "requires var owner: Instance?"
        );
        assert_eq!(
            class.header.schema.fields.len(),
            1,
            "requirements are not own fields"
        );
        assert_eq!(
            class.header.schema.methods.len(),
            1,
            "requirements are not own methods"
        );
    }

    #[test]
    fn malformed_component_requirements_report_the_declaration() {
        for declaration in [
            "requires var owner",
            "requires var owner: number = 2",
            "requires func Die(",
            "requires func Die(arg)",
            "requires func Die(x: number = 1)",
        ] {
            let source = format!("extends Component\n{declaration}\n");
            let errors =
                parse_class(Path::new("Health.mint"), &source, Some(Side::Shared)).unwrap_err();
            assert_eq!(errors.0[0].code, "MINT0101", "{declaration}: {errors:?}");
            assert_eq!(errors.0[0].span.line, 2);
        }
    }

    #[test]
    fn system_class_model_has_effectively_static_members() {
        let source = "extends System\nclassName Clock\nvar count: number = 0\nprivate var hidden: number = 1\nstatic reactive var elapsed: number = 0\nfunc Tick()\nend\nprivate func Helper()\nend\nsignal Changed(value: number)\n";
        let parsed = parse_class(Path::new("Clock.mint"), source, Some(Side::Shared)).unwrap();
        let schema = &parsed.header.schema;
        assert!(schema.is_system());
        assert!(
            schema
                .fields
                .iter()
                .all(|field| schema.field_is_static(field))
        );
        assert!(!schema.fields[0].is_static); // retain the source modifier
        assert!(schema.fields[1].private);
        assert!(schema.fields[2].reactive);
        assert!(
            schema
                .methods
                .iter()
                .all(|method| schema.method_is_static(method))
        );
        assert_eq!(schema.methods[1].kind, MethodKind::Private);
        assert!(
            schema
                .signals
                .iter()
                .any(|signal| signal.name == "ElapsedChanged")
        );
        let regular = parse_class(
            Path::new("Clock.mint"),
            "var count: number = 0\nfunc Tick()\nend\n",
            Some(Side::Shared),
        )
        .unwrap();
        assert!(!regular.header.schema.is_system());
        assert!(
            !regular
                .header
                .schema
                .field_is_static(&regular.header.schema.fields[0])
        );
        assert!(
            !regular
                .header
                .schema
                .method_is_static(&regular.header.schema.methods[0])
        );
    }
    #[test]
    fn system_rejects_override_with_location() {
        let source = "extends System\noverride func Run()\nend\n";
        let errors = parse_class(Path::new("Clock.mint"), source, Some(Side::Shared)).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1408");
        assert_eq!((errors.0[0].span.line, errors.0[0].span.column), (2, 1));
    }
    #[test]
    fn fields_methods_and_nested_blocks() {
        let s = "className Warrior\nvar hp := 100\nprivate var secret: number = 0\nfunc Damage(amount: number)\n if amount > 0 then\n  hp -= amount\n end\nend\n";
        let c = parse_class(Path::new("Warrior.mint"), s, Some(Side::Shared)).unwrap();
        assert_eq!(c.fields.len(), 2);
        assert_eq!(c.functions.len(), 1);
        assert!(s[c.functions[0].body.clone()].contains("hp -= amount"));
        assert_eq!(c.header.schema.methods[0].params[0].name, "amount");
    }
    #[test]
    fn rejects_bad_order_and_top_level_code() {
        for s in ["reactive private var x = 1\n", "print(1)\n"] {
            assert!(parse_class(Path::new("X.mint"), s, Some(Side::Shared)).is_err());
        }
    }
    #[test]
    fn parses_signal_and_handler() {
        let s = "signal Died(reason: string)\non Heartbeat(dt: number)\n print(dt)\nend\n";
        let c = parse_class(Path::new("X.mint"), s, Some(Side::Shared)).unwrap();
        assert_eq!(c.header.schema.signals.len(), 1);
        assert_eq!(c.header.schema.ons.len(), 1);
        let c = parse_class(
            Path::new("X.mint"),
            "on Heartbeat(dt: number) after Foo, Bar priority -2\nend\n",
            Some(Side::Shared),
        )
        .unwrap();
        assert_eq!(c.header.schema.ons[0].order.after, ["Foo", "Bar"]);
        assert_eq!(c.header.schema.ons[0].order.priority, Some(-2));
    }
    #[test]
    fn preserves_multiline_toplevel_declarations() {
        let source = "local values = {\n  first = 1,\n  second = 2,\n}\nlocal function helper(x: number)\n if x > 0 then\n  return x\n end\n return 0\nend\ntype Pair = {\n a: number,\n b: number,\n}\nvar hp := 1\n";
        let parsed = parse_class(Path::new("Example.mint"), source, Some(Side::Shared)).unwrap();
        assert_eq!(parsed.passthrough.len(), 3);
        assert!(source[parsed.passthrough[1].clone()].contains("return 0\nend"));
        assert_eq!(parsed.fields.len(), 1);
    }
    #[test]
    fn nested_luau_if_expression_does_not_consume_a_block_end() {
        let source = "func Query(flag: boolean)\n local value = if flag then 1 else 2\n if value > 0 then return value end\nend\n";
        let parsed = parse_class(Path::new("Example.mint"), source, Some(Side::Shared)).unwrap();
        assert!(source[parsed.functions[0].body.clone()].contains("return value end"));
    }
    #[test]
    fn rejects_unterminated_toplevel_luau() {
        let source = "local function helper()\n return 1\nvar hp := 1\n";
        assert!(parse_class(Path::new("Example.mint"), source, Some(Side::Shared)).is_err());
    }
}

/// Parse any Mint file without conflating data declarations with classes.
#[derive(Debug)]
pub enum ParsedFile {
    Class(Box<ParsedClass>),
    Data(crate::data_file::DataFile),
    Interface(crate::interface_file::InterfaceFile),
}
pub fn parse_file(path: &Path, source: &str, default_side: Option<Side>) -> Result<ParsedFile> {
    let header = parse_header(path, source, default_side)?;
    match header.kind {
        FileKind::Class => {
            parse_class(path, source, default_side).map(|class| ParsedFile::Class(Box::new(class)))
        }
        FileKind::Enum | FileKind::Struct => {
            crate::data_file::parse(path, source).map(ParsedFile::Data)
        }
        FileKind::Interface => {
            crate::interface_file::parse(path, source).map(ParsedFile::Interface)
        }
    }
}
