//! Incremental Mint skeleton parser. Header parsing is implemented here first;
//! declaration and body parsing are deliberately not exposed as complete yet.
use crate::invariant::Invariant;
use crate::{
    config::{Side, valid_identifier},
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
    lexer::{Token, tokenize},
    schema::ClassSchema,
};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Class,
    Enum,
    Struct,
    Interface,
}
#[derive(Clone, Debug)]
pub struct Header {
    pub schema: ClassSchema,
    pub kind: FileKind,
    /// Start byte of the first declaration (or source length).
    pub member_offset: usize,
    pub services: Vec<String>,
    /// Declared packages (`package Name`), in declaration order.
    pub packages: Vec<String>,
    /// Span of each declared service name, in declaration order; parallel to
    /// `services`. Code generation replaces the line a name was declared on,
    /// so each name needs its own location (the block form puts every name on
    /// its own line).
    pub service_spans: Vec<Span>,
    /// Span of each declared package name, in declaration order; parallel to
    /// `packages`.
    pub package_spans: Vec<Span>,
    pub pool_capacity: Option<usize>,
    pub pooled: bool,
    pub annotation_ranges: Vec<std::ops::Range<usize>>,
}

/// Parse only header lines. Header words are contextual: e.g. `name = 5`
/// terminates the header instead of being interpreted as a naming directive.
pub fn parse_header(path: &Path, source: &str, default_side: Option<Side>) -> Result<Header> {
    parse_header_with_plugins(
        path,
        source,
        default_side,
        &crate::plugins::PluginSet::default(),
    )
}

pub fn parse_header_with_plugins(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<Header> {
    let (header, errors) = parse_header_recovering(path, source, default_side, plugins)?;
    errors.finish()?;
    Ok(header)
}

/// One logical line of a header after `merge_blocks`. The block form keeps
/// every name it declares, with the span of the name's own token, so code
/// generation can emit one line per name (line-preserving).
enum HeaderLine<'a> {
    /// An ordinary header line: its non-trivia tokens.
    Raw(Vec<&'a Token<'a>>),
    /// A `service { ... }` or `package { ... }` block. Every problem the
    /// block can have is reported by `merge_blocks` with the location of the
    /// offending token; `poisoned` marks a block that reported an error, so
    /// the directive handling skips it (the build fails on those errors).
    Block {
        keyword: &'a str,
        names: Vec<(String, Span)>,
        poisoned: bool,
    },
}

/// Check the tokens between a block's braces: names separated by commas, a
/// trailing comma allowed, one name per line is the documented style. Every
/// offending token gets its own located error; the valid names come back for
/// the caller to record.
fn validate_block_names(
    path: &Path,
    source: &str,
    keyword: &str,
    tokens: &[&Token<'_>],
    errors: &mut Diagnostics,
) -> (Vec<(String, Span)>, bool) {
    let mut names: Vec<(String, Span)> = Vec::new();
    let mut invalid = false;
    if tokens.is_empty() {
        // D183: an empty block is accepted and declares nothing.
        return (names, false);
    }
    let mut expect_name = true;
    for token in tokens {
        if expect_name {
            if valid_identifier(token.text) {
                names.push((
                    token.text.to_owned(),
                    Span::new(source, token.span.start, token.span.end),
                ));
                expect_name = false;
            } else {
                invalid = true;
                errors.push(Diagnostic::error(
                    "MINT0101",
                    path,
                    source,
                    token.span.clone(),
                    format!(
                        "expected a name in the '{keyword}' block, found '{}'",
                        token.text
                    ),
                    "write names separated by commas; one name per line",
                ));
            }
        } else if token.text == "," {
            expect_name = true;
        } else if valid_identifier(token.text) {
            invalid = true;
            errors.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                token.span.clone(),
                format!("expected ',' before '{text}'", text = token.text),
                "write names separated by commas; one name per line",
            ));
            names.push((
                token.text.to_owned(),
                Span::new(source, token.span.start, token.span.end),
            ));
            expect_name = false;
        } else {
            invalid = true;
            errors.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                token.span.clone(),
                format!(
                    "expected ',' in the '{keyword}' block, found '{}'",
                    token.text
                ),
                "write names separated by commas; one name per line",
            ));
            expect_name = true;
        }
    }
    (names, invalid)
}

/// Merge every `service { ... }` and `package { ... }` block into one logical
/// line (`HeaderLine::Block`), so the directive handling below treats both
/// forms through one path. Blank lines and comment lines carry no non-trivia
/// tokens, so they vanish everywhere they appear — including inside a block.
fn merge_blocks<'a>(
    path: &Path,
    source: &str,
    by_line: Vec<Vec<&'a Token<'a>>>,
    errors: &mut Diagnostics,
) -> Vec<HeaderLine<'a>> {
    let mut lines = Vec::with_capacity(by_line.len());
    let mut index = 0;
    while index < by_line.len() {
        let line = &by_line[index];
        // Merge `@annotation(\n ... \n)` across lines while `(` is open.
        if line.first().is_some_and(|first| first.text == "@")
            && line.get(2).is_some_and(|open| open.text == "(")
        {
            let mut merged = line.clone();
            let mut depth = 0i32;
            for token in &merged[2..] {
                match token.text {
                    "(" | "{" | "[" => depth += 1,
                    ")" | "}" | "]" => depth -= 1,
                    _ => {}
                }
            }
            let mut cursor = index + 1;
            while depth > 0 && cursor < by_line.len() {
                for &token in &by_line[cursor] {
                    match token.text {
                        "(" | "{" | "[" => depth += 1,
                        ")" | "}" | "]" => depth -= 1,
                        _ => {}
                    }
                    merged.push(token);
                }
                cursor += 1;
            }
            lines.push(HeaderLine::Raw(merged));
            index = cursor;
            continue;
        }
        let is_block = matches!(line.first(), Some(first)
            if matches!(first.text, "service" | "package"))
            && line.get(1).is_some_and(|token| token.text == "{");
        if !is_block {
            lines.push(HeaderLine::Raw(by_line[index].clone()));
            index += 1;
            continue;
        }
        let keyword = line[0].text;
        let open = Span::new(source, line[0].span.start, line[1].span.end);
        let mut inner: Vec<&'a Token<'a>> = Vec::new();
        let mut close: Option<&'a Token<'a>> = None;
        // The opening line may itself hold names and the closing brace
        // (`service { Players }`), so the scan starts on it, right after
        // the `keyword {`; later lines are scanned whole.
        let mut cursor = index;
        let mut first_line = true;
        while cursor < by_line.len() {
            let mut position = if first_line { 2 } else { 0 };
            first_line = false;
            while position < by_line[cursor].len() {
                let token = by_line[cursor][position];
                if token.text == "}" {
                    close = Some(token);
                    position += 1;
                    break;
                }
                inner.push(token);
                position += 1;
            }
            if close.is_some() {
                for rest in &by_line[cursor][position..] {
                    errors.push(Diagnostic::error(
                        "MINT0101",
                        path,
                        source,
                        rest.span.clone(),
                        format!("unexpected token '{}' after '}}'", rest.text),
                        "close the block with '}' on its own line",
                    ));
                }
                cursor += 1;
                break;
            }
            cursor += 1;
        }
        if close.is_none() {
            errors.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                open.clone(),
                format!("the '{keyword}' block is not closed"),
                "close it with '}'",
            ));
            lines.push(HeaderLine::Block {
                keyword,
                names: Vec::new(),
                poisoned: true,
            });
            index = by_line.len();
            continue;
        }
        let (names, invalid) = validate_block_names(path, source, keyword, &inner, errors);
        lines.push(HeaderLine::Block {
            keyword,
            names,
            poisoned: invalid,
        });
        index = cursor;
    }
    lines
}

/// Record declared service or package names with their spans. A name declared
/// twice in one class (across the one-name and the block forms, or twice in
/// one list) is an error naming the declaration site of the new occurrence
/// and, through `related`, where the first one is.
#[allow(clippy::too_many_arguments)]
fn record_declared_names(
    path: &Path,
    source: &str,
    key: &str,
    pairs: Vec<(String, Span)>,
    declared: &mut std::collections::BTreeMap<String, Span>,
    header: &mut Header,
    errors: &mut Diagnostics,
) {
    let is_package = key == "package";
    for (name, span) in pairs {
        if let Some(first) = declared.get(&name) {
            let mut diagnostic = Diagnostic::error(
                "MINT0101",
                path,
                source,
                span.clone(),
                format!("duplicate declaration '{name}'"),
                "declare each name once",
            );
            diagnostic.related.push(format!(
                "{}:{}",
                crate::paths::display_path(path),
                first.line
            ));
            errors.push(diagnostic);
            continue;
        }
        declared.insert(name.clone(), span.clone());
        if is_package {
            header.packages.push(name);
            header.package_spans.push(span);
        } else {
            header.services.push(name);
            header.service_spans.push(span);
        }
    }
}

pub fn parse_header_recovering(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<(Header, Diagnostics)> {
    crate::memo::header(path, source, default_side, plugins.plugins.len(), || {
        parse_header_uncached(path, source, default_side, plugins)
    })
}

fn parse_header_uncached(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<(Header, Diagnostics)> {
    let tokens = tokenize(path, source)?;
    let mut by_line: Vec<Vec<&Token<'_>>> = vec![];
    for token in &tokens {
        if token.trivia || token.text.is_empty() {
            continue;
        }
        let line = token.span.line;
        if by_line.len() < line {
            by_line.resize_with(line, Vec::new);
        }
        by_line[line - 1].push(token);
    }
    let file_name = path.file_stem().and_then(|x| x.to_str()).unwrap_or("");
    let mut schema = ClassSchema::new(
        file_name,
        // This string becomes `schema.file`, which reaches the IR, `mint schema`,
        // source maps and every diagnostic about this class -- so it is a display
        // path, not a raw one. `paths::display` drops a Windows verbatim prefix
        // and normalises separators (D082).
        crate::paths::display_path(path),
        default_side.unwrap_or(Side::Shared),
    );
    let mut header = Header {
        schema: schema.clone(),
        kind: FileKind::Class,
        member_offset: source.len(),
        services: vec![],
        packages: vec![],
        service_spans: vec![],
        package_spans: vec![],
        pool_capacity: None,
        pooled: false,
        annotation_ranges: vec![],
    };
    let mut seen = BTreeSet::new();
    let mut explicit_side = false;
    let mut errors = Diagnostics::default();
    let mut declared: std::collections::BTreeMap<String, Span> = std::collections::BTreeMap::new();
    let lines = merge_blocks(path, source, by_line, &mut errors);
    let mut line_idx = 0usize;
    while line_idx < lines.len() {
        let line = match &lines[line_idx] {
            HeaderLine::Raw(tokens) => {
                if tokens.is_empty() {
                    line_idx += 1;
                    continue;
                }
                tokens.clone()
            }
            HeaderLine::Block {
                keyword,
                names,
                poisoned,
            } => {
                if *poisoned {
                    // The block reported its problems; the build fails on
                    // them, and nothing else can be learned from the line.
                    line_idx += 1;
                    continue;
                }
                // Several declarations in one class are allowed; the names
                // are unique across them (record_declared_names reports both
                // sites).
                record_declared_names(
                    path,
                    source,
                    keyword,
                    names.clone(),
                    &mut declared,
                    &mut header,
                    &mut errors,
                );
                line_idx += 1;
                continue;
            }
        };
        line_idx += 1;
        let first = line[0].text;
        let after_args = if first == "@"
            && line.len() >= 3
            && line[2].text == "("
            && line[2].span.line == line[1].span.line
        {
            let mut depth = 0i32;
            let mut pos = 2usize;
            while pos < line.len() {
                match line[pos].text {
                    "(" | "{" | "[" => depth += 1,
                    ")" | "}" | "]" => {
                        depth -= 1;
                        if depth == 0 {
                            pos += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                pos += 1;
            }
            pos
        } else {
            2
        };
        let next_starts_field = lines[line_idx..].iter().find_map(|hl| match hl {
            HeaderLine::Raw(ts) if !ts.is_empty() => Some(
                matches!(ts[0].text, "var" | "private" | "static" | "reactive")
                    || (ts[0].text == "@" && ts.get(1).is_some_and(|t| t.text == "ready")),
            ),
            HeaderLine::Block { .. } => Some(false),
            _ => None,
        }) == Some(true);
        if first == "@"
            && !line
                .get(1)
                .is_some_and(|t| t.span.line == line[0].span.line && valid_identifier(t.text))
        {
            errors.push(Diagnostic::error(
                "MINT0120",
                path,
                source,
                line[0].span.clone(),
                "expected an annotation name after '@'",
                "write an annotation name after '@', such as '@server' or '@ready'",
            ));
            continue;
        }
        if first == "@"
            && line.len() >= 2
            && plugins.annotation(line[1].text).is_some_and(|annotation| {
                // A `class_header` annotation only claims the header when the
                // line carries no declaration after it; `@replicated var hp`
                // (or a second `@replicated` on the line right above `var hp`)
                // is a field annotation and belongs to the member parser.
                annotation.target == "class"
                    || (annotation.class_header
                        && !line.get(after_args).is_some_and(|token| {
                            matches!(
                                token.text,
                                "var" | "func" | "private" | "static" | "reactive" | "@"
                            )
                        })
                        && !(schema.annotations.iter().any(|a| a == line[1].text)
                            && next_starts_field))
            })
        {
            let name = line[1].text;
            if schema
                .annotations
                .iter()
                .any(|annotation| annotation == name)
            {
                errors.push(Diagnostic::error(
                    "MINT0120",
                    path,
                    source,
                    line[1].span.clone(),
                    "duplicate class annotation",
                    "use each annotation once",
                ));
                continue;
            }
            let (args, next) =
                match crate::plugins::annotation_args(path, source, &line, 2, line.len()) {
                    Ok(ok) => ok,
                    Err(err) => {
                        errors.extend(err);
                        continue;
                    }
                };
            if next != line.len() {
                errors.push(Diagnostic::error(
                    "MINT0120",
                    path,
                    source,
                    line[next].span.clone(),
                    "unexpected tokens after class annotation",
                    "place class annotations on their own line",
                ));
                continue;
            }
            schema.annotations.push(name.to_owned());
            schema.annotation_args.insert(name.to_owned(), args);
            header.annotation_ranges.push(
                line[0].span.start
                    ..line
                        .last()
                        .invariant("a logical line holds at least one token")
                        .span
                        .end,
            );
            continue;
        }
        if matches!(first, "enum" | "struct" | "interface") && seen.is_empty() {
            header.kind = if first == "enum" {
                FileKind::Enum
            } else if first == "struct" {
                FileKind::Struct
            } else {
                FileKind::Interface
            };
            header.member_offset = line[0].span.start;
            break;
        }
        let (key, args) =
            if first == "@" && line.len() >= 2 && matches!(line[1].text, "server" | "client") {
                ("side", &line[1..])
            } else if matches!(
                first,
                "extends"
                    | "className"
                    | "name"
                    | "tags"
                    | "service"
                    | "package"
                    | "pooled"
                    | "use"
                    | "implements"
            ) && (line.len() == 1
                || (first == "pooled" && line[1].text.parse::<usize>().is_ok())
                || (matches!(first, "extends" | "use")
                    && matches!(line[1].kind, full_moon::tokenizer::TokenKind::StringLiteral))
                || (first != "pooled" && valid_identifier(line[1].text)))
            {
                (
                    if first == "name" { "className" } else { first },
                    &line[1..],
                )
            } else if matches!(first, "dynamic" | "tracked")
                && line.get(1).is_some_and(|t| t.text == "tags")
            {
                (
                    if first == "dynamic" {
                        "dynamic tags"
                    } else {
                        "tracked tags"
                    },
                    &line[2..],
                )
            } else {
                header.member_offset = line[0].span.start;
                break;
            };
        let span = Span::new(
            source,
            line[0].span.start,
            line.last()
                .invariant("a logical line holds at least one token")
                .span
                .end,
        );
        let mut error = |message: String, fix: &str| {
            errors.push(Diagnostic::error(
                "MINT0101",
                path,
                source,
                span.clone(),
                message,
                fix,
            ))
        };
        // Several declarations in one class are allowed for service and
        // package; names are unique across them, and every other header
        // stays one-per-class.
        let tracks_seen = key != "service" && key != "package";
        if tracks_seen && !seen.insert(key) {
            if key == "side" {
                errors.push(Diagnostic::error(
                    "MINT0904",
                    path,
                    source,
                    span,
                    "multiple side annotations",
                    "choose either @server or @client",
                ));
                continue;
            }
            error(
                format!("duplicate header '{key}'"),
                "write each header only once",
            );
            continue;
        }
        match key {
            "side" => {
                if args.len() != 1 {
                    error(
                        "side annotation must be on its own line".into(),
                        "write @server or @client on its own line",
                    );
                } else {
                    schema.side = if args[0].text == "server" {
                        Side::Server
                    } else {
                        Side::Client
                    };
                    explicit_side = true;
                }
            }
            "extends" | "className" => {
                if args.len() != 1
                    || !(valid_identifier(args[0].text)
                        || (key == "extends"
                            && matches!(
                                args[0].kind,
                                full_moon::tokenizer::TokenKind::StringLiteral
                            )))
                {
                    error(
                        format!("'{key}' expects one identifier"),
                        "write the header followed by one class name",
                    );
                } else if key == "extends" {
                    schema.parent = args[0].text.trim_matches(['\"', '\'']).to_owned();
                } else {
                    schema.class_name = Some(args[0].text.into());
                }
            }
            "dynamic tags" => {
                if !args.is_empty() {
                    error(
                        "dynamic tags does not take a list".into(),
                        "write dynamic tags on its own line",
                    );
                } else {
                    schema.dynamic_tags = true;
                }
            }
            "tags" | "tracked tags" | "service" | "package" => {
                let allow_trailing = key == "service" || key == "package";
                match parse_name_list(args, allow_trailing) {
                    Some(names) if key == "tags" => schema.tags = names,
                    Some(names) if key == "tracked tags" => schema.tracked_tags = names,
                    Some(names) => {
                        // The names and the `args` list interleave (name, comma,
                        // ...), so the name tokens are the even-indexed ones.
                        let pairs: Vec<(String, Span)> =
                            names
                                .into_iter()
                                .zip(args.iter().step_by(2).map(|token| {
                                    Span::new(source, token.span.start, token.span.end)
                                }))
                                .collect();
                        record_declared_names(
                            path,
                            source,
                            key,
                            pairs,
                            &mut declared,
                            &mut header,
                            &mut errors,
                        );
                    }
                    None => error(
                        format!("'{key}' requires a comma-separated list of names"),
                        "write names separated by commas",
                    ),
                }
            }
            "implements" => {
                if let Some(names) = parse_name_list(args, false) {
                    schema.implements = names
                        .into_iter()
                        .zip(args.iter().step_by(2))
                        .map(|(name, token)| crate::schema::InterfaceUse {
                            name,
                            line: token.span.line,
                            column: token.span.column,
                        })
                        .collect();
                } else {
                    error(
                        "'implements' expects a comma-separated interface list".into(),
                        "write implements Damageable, Healable",
                    );
                }
            }
            "use" => {
                if args.is_empty() || args.len().is_multiple_of(2) {
                    error(
                        "'use' expects a comma-separated component list".into(),
                        "write use Health, Movement or a relative path string",
                    );
                } else {
                    let mut references = Vec::new();
                    let mut valid = true;
                    for (index, token) in args.iter().enumerate() {
                        if index % 2 == 1 {
                            valid &= token.text == ",";
                            continue;
                        }
                        let is_path = token.kind == full_moon::tokenizer::TokenKind::StringLiteral;
                        if !is_path && !valid_identifier(token.text) {
                            valid = false;
                            break;
                        }
                        let target = if is_path {
                            token.text.trim_matches(['\"', '\'']).to_owned()
                        } else {
                            token.text.to_owned()
                        };
                        if target.is_empty() || (is_path && target.contains('\\')) {
                            valid = false;
                            break;
                        }
                        references.push(crate::schema::ComponentUse {
                            target,
                            is_path,
                            line: token.span.line,
                            column: token.span.column,
                        });
                    }
                    if valid {
                        schema.components = references;
                    } else {
                        error(
                            "invalid component list".into(),
                            "write names or relative path strings separated by commas",
                        );
                    }
                }
            }
            "pooled" => {
                header.pooled = true;
                if args.is_empty() {
                    continue;
                }
                if args.len() == 1
                    && let Ok(n) = args[0].text.parse::<usize>()
                    && n > 0
                {
                    header.pool_capacity = Some(n);
                    continue;
                }
                error(
                    "pooled capacity must be a positive integer".into(),
                    "write pooled or pooled 100",
                );
            }
            _ => unreachable!(),
        }
    }
    if default_side.is_none() && !explicit_side && header.kind == FileKind::Class {
        errors.push(Diagnostic::error(
            "MINT0905",
            path,
            source,
            Span::new(source, 0, 0),
            "class has no side annotation",
            "add @server or @client, or set defaultSide = shared",
        ));
    }
    // `schema` is the one the loop mutated; `header.schema` was a stale clone
    // until this point, so anything derived during the loop must be set here.
    schema.explicit_side = explicit_side;
    header.schema = schema;
    Ok((header, errors))
}
fn parse_name_list(tokens: &[&Token<'_>], allow_trailing_comma: bool) -> Option<Vec<String>> {
    let tokens = if allow_trailing_comma && tokens.last().is_some_and(|token| token.text == ",") {
        &tokens[..tokens.len() - 1]
    } else {
        tokens
    };
    if tokens.is_empty() {
        return None;
    }
    let mut result = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if i % 2 == 0 {
            if !valid_identifier(token.text) {
                return None;
            }
            result.push(token.text.to_owned());
        } else if token.text != "," {
            return None;
        }
    }
    if tokens.len().is_multiple_of(2) {
        None
    } else {
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn component_use_header_records_names_paths_and_sites() {
        let source =
            "extends Object\nuse Health, \"./components/Movement.mint\"\nvar hp: number = 2\n";
        let header = parse_header(Path::new("Hero.mint"), source, Some(Side::Shared)).unwrap();
        assert_eq!(header.schema.components.len(), 2);
        let a = &header.schema.components[0];
        let b = &header.schema.components[1];
        assert_eq!(
            (&*a.target, a.is_path, a.line, a.column),
            ("Health", false, 2, 5)
        );
        assert_eq!(
            (&*b.target, b.is_path, b.line, b.column),
            ("./components/Movement.mint", true, 2, 13)
        );
        assert_eq!(
            &source[header.member_offset..header.member_offset + 3],
            "var"
        );
        let json = serde_json::to_value(&header.schema).unwrap();
        assert_eq!(json["components"][1]["isPath"], true);
        assert!(json.get("requirements").is_none());
        for bad in [
            "use\n",
            "use Health,\n",
            "use Health Movement\n",
            "use \"\"\n",
            "use Health,, Other\n",
        ] {
            let error = parse_header(Path::new("Hero.mint"), bad, Some(Side::Shared)).unwrap_err();
            assert_eq!(error.0[0].code, "MINT0101", "{bad:?}");
            assert_eq!((error.0[0].span.line, error.0[0].span.column), (1, 1));
        }
    }

    #[test]
    fn parses_implements_with_source_sites() {
        let source = "className Hero\nimplements Damageable, Healable\nvar hp = 1\n";
        let header = super::parse_header(
            std::path::Path::new("Hero.mint"),
            source,
            Some(crate::config::Side::Shared),
        )
        .unwrap();
        assert_eq!(
            header
                .schema
                .implements
                .iter()
                .map(|item| (&*item.name, item.line, item.column))
                .collect::<Vec<_>>(),
            [("Damageable", 2, 12), ("Healable", 2, 24)]
        );
        assert!(
            super::parse_header(
                std::path::Path::new("Hero.mint"),
                "implements Damageable,\n",
                Some(crate::config::Side::Shared)
            )
            .is_err()
        );
        let ordinary = super::parse_header(
            std::path::Path::new("Hero.mint"),
            "implements = 1\n",
            Some(crate::config::Side::Shared),
        )
        .unwrap();
        assert!(ordinary.schema.implements.is_empty());
    }

    #[test]
    fn parses_headers_after_comments() {
        let source = "--!strict\n--[[ header ]]\n@server\nextends Character\nclassName Warrior\ntags Enemy, Boss\ndynamic tags\ntracked tags Enemy\nservice Players, RunService\npooled 100\nvar hp: number = 10\n";
        let header =
            parse_header(Path::new("src/Fighter.mint"), source, Some(Side::Shared)).unwrap();
        assert_eq!(header.schema.name, "Fighter");
        assert_eq!(header.schema.class_name.as_deref(), Some("Warrior"));
        assert_eq!(header.schema.parent, "Character");
        assert_eq!(header.schema.side, Side::Server);
        assert_eq!(header.schema.tags, ["Enemy", "Boss"]);
        assert!(header.schema.dynamic_tags);
        assert_eq!(header.schema.tracked_tags, ["Enemy"]);
        assert_eq!(header.services, ["Players", "RunService"]);
        assert_eq!(header.pool_capacity, Some(100));
        assert!(source[header.member_offset..].starts_with("var hp"));
    }
    #[test]
    fn name_assignment_is_not_header() {
        let source = "name = 5\n";
        let header = parse_header(Path::new("A.mint"), source, Some(Side::Shared)).unwrap();
        assert_eq!(header.member_offset, 0);
        assert_eq!(header.schema.class_name, None);
    }
    #[test]
    fn diagnoses_duplicate_and_malformed_headers() {
        let source = "className Foo\nname Bar\ntags Foo,\n";
        let errors = parse_header(Path::new("A.mint"), source, Some(Side::Shared)).unwrap_err();
        assert_eq!(errors.0.len(), 2);
        assert_eq!(errors.0[0].span.line, 2);
        assert_eq!(errors.0[1].span.line, 3);
    }
    #[test]
    fn recognizes_enum_and_requires_explicit_side_when_configured() {
        let parsed =
            parse_header(Path::new("Color.mint"), "-- test\nenum Color\nend\n", None).unwrap();
        assert_eq!(parsed.kind, FileKind::Enum);
        assert!(parse_header(Path::new("A.mint"), "var x = 1\n", None).is_err());
    }
}

#[cfg(test)]
mod binding_annotation_tests {
    #[test]
    fn replication_plugin_recognizes_bind_header_and_retains_arguments() {
        let plugins =
            crate::plugins::PluginSet::load(std::path::Path::new("."), &["replication".into()])
                .unwrap();
        let header = super::parse_header_with_plugins(
            std::path::Path::new("View.mint"),
            "@client\n@bind(Enemy)\nclassName View\n",
            None,
            &plugins,
        )
        .unwrap();
        assert!(header.schema.annotations.iter().any(|a| a == "bind"));
        assert!(header.schema.annotation_args["bind"].contains("Enemy"));
        assert_eq!(header.schema.side, crate::config::Side::Client);
        let result = crate::project_loader::index_sources_with_plugins(
            &[
                (
                    "View.mint".into(),
                    "@client\n@bind(Enemy)\nclassName View\n".into(),
                ),
                (
                    "Enemy.mint".into(),
                    "@server\nclassName Enemy\n@replicated var hp: number = 1\n".into(),
                ),
            ],
            None,
            &plugins,
        );
        assert!(result.is_ok());
        let disabled = crate::project_loader::index_sources(
            &[(
                "View.mint".into(),
                "@client\n@bind(Enemy)\nclassName View\n".into(),
            )],
            None,
        )
        .unwrap_err();
        assert_eq!(disabled.0[0].code, "MINT0121");
    }
}
