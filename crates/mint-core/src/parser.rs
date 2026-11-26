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
    crate::memo::header(path, source, default_side, || {
        parse_header_uncached(path, source, default_side, plugins)
    })
}

fn parse_header_uncached(
    path: &Path,
    source: &str,
    default_side: Option<Side>,
    plugins: &crate::plugins::PluginSet,
) -> Result<Header> {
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
        pool_capacity: None,
        pooled: false,
        annotation_ranges: vec![],
    };
    let mut seen = BTreeSet::new();
    let mut explicit_side = false;
    let mut errors = Diagnostics::default();
    for line in by_line.iter().filter(|line| !line.is_empty()) {
        let first = line[0].text;
        if first == "@"
            && line.len() >= 2
            && plugins.annotation(line[1].text).is_some_and(|annotation| {
                // A `class_header` annotation only claims the header when the
                // line carries no declaration after it; `@replicated var hp`
                // is a field annotation and belongs to the member parser.
                annotation.target == "class"
                    || (annotation.class_header
                        && !line.get(2).is_some_and(|token| {
                            matches!(
                                token.text,
                                "var" | "func" | "private" | "static" | "reactive" | "@"
                            )
                        }))
            })
        {
            let name = line[1].text;
            if schema
                .annotations
                .iter()
                .any(|annotation| annotation == name)
            {
                return Err(Diagnostic::error(
                    "MINT0120",
                    path,
                    source,
                    line[1].span.clone(),
                    "duplicate class annotation",
                    "use each annotation once",
                )
                .into());
            }
            let (args, next) = crate::plugins::annotation_args(path, source, line, 2, line.len())?;
            if next != line.len() {
                return Err(Diagnostic::error(
                    "MINT0120",
                    path,
                    source,
                    line[next].span.clone(),
                    "unexpected tokens after class annotation",
                    "place class annotations on their own line",
                )
                .into());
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
        let (key, args) = if first == "@"
            && line.len() >= 2
            && matches!(line[1].text, "server" | "client")
        {
            ("side", &line[1..])
        } else if matches!(
            first,
            "extends" | "className" | "name" | "tags" | "service" | "pooled" | "use" | "implements"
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
        if !seen.insert(key) {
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
            "tags" | "tracked tags" | "service" => match parse_name_list(args) {
                Some(names) if key == "tags" => schema.tags = names,
                Some(names) if key == "tracked tags" => schema.tracked_tags = names,
                Some(names) => header.services = names,
                None => error(
                    format!("'{key}' requires a comma-separated list of names"),
                    "write names separated by commas",
                ),
            },
            "implements" => {
                if let Some(names) = parse_name_list(args) {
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
    errors.finish()?;
    // `schema` is the one the loop mutated; `header.schema` was a stale clone
    // until this point, so anything derived during the loop must be set here.
    schema.explicit_side = explicit_side;
    header.schema = schema;
    Ok(header)
}
fn parse_name_list(tokens: &[&Token<'_>]) -> Option<Vec<String>> {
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
