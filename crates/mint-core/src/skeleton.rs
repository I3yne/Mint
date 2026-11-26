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

#[derive(Clone, Debug)]
pub struct ParsedClass {
    pub header: Header,
    pub fields: Vec<FieldDecl>,
    pub functions: Vec<FunctionDecl>,
    pub signal_ranges: Vec<Option<Range<usize>>>,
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
    /// Plugin-generated field has no span to replace in the original source.
    pub synthetic: bool,
    pub range: Range<usize>,
}
#[derive(Clone, Debug)]
pub struct FunctionDecl {
    pub name: String,
    pub kind: MethodKind,
    pub params: Vec<Parameter>,
    pub returns: Option<String>,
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
fn line_end(source: &str, at: usize) -> usize {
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
fn parts<'a>(ts: &'a [&'a Token<'a>], separator: &str) -> Vec<&'a [&'a Token<'a>]> {
    let mut result = Vec::new();
    let (mut start, mut depth) = (0, 0i32);
    for (i, t) in ts.iter().enumerate() {
        match t.text {
            "(" | "{" | "[" | "<" => depth += 1,
            ")" | "}" | "]" | ">" => depth -= 1,
            _ => {}
        };
        if t.text == separator && depth == 0 {
            result.push(&ts[start..i]);
            start = i + 1;
        }
    }
    result.push(&ts[start..]);
    result
}
pub(crate) fn parameters(path: &Path, source: &str, ts: &[&Token<'_>]) -> Result<Vec<Parameter>> {
    if ts.is_empty() {
        return Ok(vec![]);
    }
    let mut result = vec![];
    for group in parts(ts, ",") {
        if group.is_empty() || !valid_identifier(group[0].text) {
            return Err(diag(
                path,
                source,
                ts[0].span.clone(),
                "invalid parameter",
                "write name: Type, optionally followed by = default",
            ));
        }
        let colon = group.iter().position(|t| t.text == ":");
        let equal = group.iter().position(|t| t.text == "=");
        let type_name = colon.map(|i| text(source, &group[i + 1..equal.unwrap_or(group.len())]));
        if colon.is_some_and(|i| i != 1)
            || (colon.is_none() && equal.is_some_and(|i| i != 1))
            || type_name.as_deref() == Some("")
        {
            return Err(diag(
                path,
                source,
                group[0].span.clone(),
                "invalid parameter annotation",
                "write name: Type = default",
            ));
        }
        result.push(Parameter {
            name: group[0].text.into(),
            type_name,
            default: equal.map(|i| text(source, &group[i + 1..])),
        });
    }
    Ok(result)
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
    crate::memo::class(path, source, default_side, || {
        parse_class_uncached(path, source, default_side, plugins)
    })
}

fn parse_class_uncached(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<ParsedClass> {
    let mut header = crate::parser::parse_header_with_plugins(path, source, default_side, plugins)?;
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
    let (mut fields, mut functions, mut signal_ranges, mut passthrough) =
        (vec![], vec![], vec![], vec![]);
    let (mut i, mut names) = (0, BTreeSet::new());
    let mut pending_annotations: Vec<String> = Vec::new();
    let mut pending_args = std::collections::BTreeMap::new();
    let mut annotation_ranges = Vec::new();
    let mut requirement_ranges = Vec::new();
    while i < ts.len() {
        let start = i;
        let current_line = ts[i].span.line;
        let mut line_stop = i;
        while line_stop < ts.len() && ts[line_stop].span.line == current_line {
            line_stop += 1;
        }
        let mut annotations = std::mem::take(&mut pending_annotations);
        let mut annotation_args = std::mem::take(&mut pending_args);
        while i + 1 < line_stop && ts[i].text == "@" {
            let name = ts[i + 1].text;
            if name != "ready" && plugins.annotation(name).is_none() {
                let (code, fix) = if matches!(name, "remote" | "replicated" | "component" | "bind")
                {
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
            let (args, next) = crate::plugins::annotation_args(path, source, &ts, i, line_stop)?;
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
        if i == line_stop && !annotations.is_empty() {
            pending_annotations = annotations;
            pending_args = annotation_args;
            annotation_ranges.push(ts[start].span.start..ts[line_stop - 1].span.end);
            continue;
        }
        let mut modifiers = vec![];
        while i < line_stop && matches!(ts[i].text, "private" | "static" | "override" | "reactive")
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
            let rest = &ts[i + 1..line_stop];
            if rest.len() < 2
                || !matches!(rest[0].text, "var" | "func")
                || !valid_identifier(rest[1].text)
            {
                return Err(diag(
                    path,
                    source,
                    ts[i].span.clone(),
                    "invalid component requirement",
                    "write requires var name: Type or requires func name(...)",
                ));
            }
            let name = rest[1].text;
            if !names.insert(name.to_owned()) {
                return Err(diag(
                    path,
                    source,
                    rest[1].span.clone(),
                    format!("duplicate member '{name}'"),
                    "rename one declaration",
                ));
            }
            let (requirement_kind, type_name, params, returns) = if rest[0].text == "var" {
                if rest.len() < 4
                    || rest[2].text != ":"
                    || rest[3..].iter().any(|token| token.text == "=")
                {
                    return Err(diag(
                        path,
                        source,
                        rest[0].span.clone(),
                        "required field needs a type and no initializer",
                        "write requires var name: Type",
                    ));
                }
                (
                    crate::schema::RequirementKind::Var,
                    Some(text(source, &rest[3..])),
                    vec![],
                    None,
                )
            } else {
                if rest.len() < 4 || rest[2].text != "(" {
                    return Err(diag(
                        path,
                        source,
                        rest[0].span.clone(),
                        "required function needs a signature",
                        "write requires func name(args): ReturnType",
                    ));
                }
                let mut depth = 0usize;
                let mut close = None;
                for (pos, token) in rest.iter().enumerate().skip(2) {
                    match token.text {
                        "(" => depth += 1,
                        ")" => {
                            depth -= 1;
                            if depth == 0 {
                                close = Some(pos);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let close = close.ok_or_else(|| {
                    diag(
                        path,
                        source,
                        rest[2].span.clone(),
                        "unterminated required function",
                        "close the parameter list",
                    )
                })?;
                let params = parameters(path, source, &rest[3..close])?;
                if params
                    .iter()
                    .any(|param| param.type_name.is_none() || param.default.is_some())
                {
                    return Err(diag(
                        path,
                        source,
                        rest[0].span.clone(),
                        "required function parameters must have types and no defaults",
                        "write requires func name(arg: Type)",
                    ));
                }
                let returns = if close + 1 == rest.len() {
                    None
                } else if rest[close + 1].text == ":" && close + 2 < rest.len() {
                    Some(text(source, &rest[close + 2..]))
                } else {
                    return Err(diag(
                        path,
                        source,
                        rest[close].span.clone(),
                        "invalid required function return type",
                        "write requires func name(...): Type",
                    ));
                };
                (crate::schema::RequirementKind::Func, None, params, returns)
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
                    column: rest[1].span.column,
                });
            requirement_ranges.push(ts[start].span.start..line_end(source, ts[start].span.start));
            i = line_stop;
            continue;
        }
        if kind == "has" {
            if !modifiers.is_empty()
                || !annotations.is_empty()
                || i + 4 >= line_stop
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
            let mut depth = 0i32;
            let mut delegates_at = None;
            for (position, token) in ts.iter().enumerate().take(line_stop).skip(i + 4) {
                match token.text {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth -= 1,
                    "delegates"
                        if depth == 0
                            && position > i + 4
                            && !matches!(ts[position - 1].text, "." | ":") =>
                    {
                        delegates_at = Some(position);
                        break;
                    }
                    _ => {}
                }
            }
            let end = delegates_at.unwrap_or(line_stop);
            if end == i + 4 {
                return Err(diag(
                    path,
                    source,
                    ts[i].span.clone(),
                    "owned field needs an initializer",
                    "provide an object expression",
                ));
            }
            let initializer = text(source, &ts[i + 4..end]);
            let mut delegates = Vec::new();
            if let Some(position) = delegates_at {
                let list = &ts[position + 1..line_stop];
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
                synthetic: false,
                range: ts[start].span.start..line_end(source, ts[start].span.start),
            });
            i = line_stop;
            continue;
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
            let rest = &ts[i + 2..line_stop];
            let eq = rest.iter().position(|t| t.text == "=");
            let inferred = eq.is_some_and(|j| j > 0 && rest[j - 1].text == ":");
            let type_end = eq
                .map(|j| if inferred { j - 1 } else { j })
                .unwrap_or(rest.len());
            let type_name = if type_end > 0 && rest[0].text == ":" {
                Some(text(source, &rest[1..type_end]))
            } else {
                None
            };
            if type_end > 0 && rest[0].text != ":" {
                return Err(diag(
                    path,
                    source,
                    rest[0].span.clone(),
                    "invalid field declaration",
                    "write var name: Type = value or var name := value",
                ));
            }
            let initializer = eq.map(|j| text(source, &rest[j + 1..]));
            if initializer.as_deref() == Some("") || type_name.as_deref() == Some("") {
                return Err(diag(
                    path,
                    source,
                    ts[i].span.clone(),
                    "incomplete field declaration",
                    "supply a type and/or initializer",
                ));
            }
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
                synthetic: false,
                range: ts[start].span.start..line_end(source, ts[start].span.start),
            });
            i = line_stop;
            continue;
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
            // An on-target may itself call a function, e.g. getSource().Changed.
            // Its handler parameter list is the last top-level parenthesis pair.
            let mut depth = 0usize;
            let mut parameter_open = None;
            for (position, token) in ts.iter().enumerate().take(line_stop).skip(i + 1) {
                match token.text {
                    "(" => {
                        if depth == 0 {
                            parameter_open = Some(position);
                            if kind != "on" {
                                break;
                            }
                        }
                        depth += 1;
                    }
                    ")" => depth = depth.saturating_sub(1),
                    ":" if depth == 0 => break,
                    _ => {}
                }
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
            let name = text(source, &ts[i + 1..open]);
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
            let mut depth = 1;
            let mut close = open + 1;
            while close < line_stop && depth > 0 {
                match ts[close].text {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    _ => {}
                };
                close += 1;
            }
            if depth != 0 {
                return Err(diag(
                    path,
                    source,
                    ts[open].span.clone(),
                    "unterminated parameter list",
                    "close the parentheses on the declaration line",
                ));
            }
            let close = close - 1;
            let params = parameters(path, source, &ts[open + 1..close])?;
            if kind == "signal" {
                if close + 1 != line_stop {
                    return Err(diag(
                        path,
                        source,
                        ts[close].span.clone(),
                        "unexpected tokens after signal",
                        "remove trailing tokens",
                    ));
                }
                signal_ranges.push(Some(
                    ts[start].span.start..line_end(source, ts[start].span.start),
                ));
                header.schema.signals.push(Signal {
                    name,
                    params,
                    line: current_line,
                });
                i = line_stop;
                continue;
            }
            let returns = if kind == "func" && close + 1 < line_stop && ts[close + 1].text == ":" {
                Some(text(source, &ts[close + 2..line_stop]))
            } else {
                None
            };
            if kind == "func" && close + 1 < line_stop && returns.is_none() {
                return Err(diag(
                    path,
                    source,
                    ts[close + 1].span.clone(),
                    "body must start on a new line",
                    "put the function body on the next line",
                ));
            }
            let end = block_end(&ts, line_stop).ok_or_else(|| {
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
            if kind == "func" && header.schema.is_system() && method_kind == MethodKind::Override {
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
                let order = order_clause(path, source, &ts[close + 1..line_stop])?;
                header.schema.ons.push(Handler {
                    target: name.clone(),
                    params: params.clone(),
                    order,
                    line: current_line,
                });
            }
            let header_end = line_end(source, ts[start].span.start);
            let body_start = if header_end < source.len() {
                header_end + 1
            } else {
                header_end
            };
            functions.push(FunctionDecl {
                name,
                kind: method_kind,
                params,
                returns,
                header: ts[start].span.start..header_end,
                body: body_start..ts[end].span.start,
                end: ts[end].span.start..ts[end].span.end,
                line: current_line,
                handler: kind == "on",
            });
            i = end + 1;
            continue;
        }
        if kind == "local" && annotations.iter().any(|a| a == "ready") {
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
        if matches!(kind, "local" | "type" | "export") {
            // Find the shortest complete sequence of whole source lines accepted
            // by full-moon. This preserves multiline tables, closures and types
            // without guessing where their nested Luau expressions terminate.
            let start_byte = ts[start].span.start;
            let mut probe = line_stop;
            let mut accepted = None;
            loop {
                let last = if probe > start {
                    ts[probe - 1].span.start
                } else {
                    start_byte
                };
                let end_byte = line_end(source, last);
                let slice = &source[start_byte..end_byte];
                let balanced = {
                    let mut depth = 0i32;
                    for token in &ts[start..probe] {
                        match token.text {
                            "(" | "{" | "[" => depth += 1,
                            ")" | "}" | "]" => depth -= 1,
                            _ => {}
                        }
                    }
                    depth == 0
                };
                if balanced && full_moon::parse(slice).is_ok() {
                    accepted = Some((probe, end_byte));
                    break;
                }
                if probe >= ts.len() {
                    break;
                }
                let next_line = ts[probe].span.line;
                while probe < ts.len() && ts[probe].span.line == next_line {
                    probe += 1;
                }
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
            i = next;
            continue;
        }
        return Err(Diagnostic::error(
            "MINT0102",
            path,
            source,
            ts[i].span.clone(),
            "code outside func",
            "move this statement into a func or use a top-level local",
        )
        .into());
    }
    if !pending_annotations.is_empty() {
        return Err(diag(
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
            return Err(Diagnostic::error(
                "MINT0721",
                path,
                source,
                span,
                "reactive fields must be instance fields",
                "remove static or reactive",
            )
            .into());
        }
        if !names.insert(signal_name.clone()) {
            return Err(Diagnostic::error(
                "MINT0101",
                path,
                source,
                span,
                format!("reactive signal '{signal_name}' conflicts with another member"),
                "rename the field or conflicting member",
            )
            .into());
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
        let tokens = tokenize(path, body)?;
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
            let tokens = tokenize(path, value)?;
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
    Ok(ParsedClass {
        header,
        fields,
        functions,
        signal_ranges,
        passthrough,
        annotation_ranges,
        requirement_ranges,
    })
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
