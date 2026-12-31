//! Per-project Mint syntax customisation (`mint.toml`).
//!
//! A project may rename Mint's own contextual keywords and choose `{ ... }`
//! blocks for Mint declarations. Luau syntax is never renamed. The file is
//! project-scoped: it lives next to `mint.config`, so each project (and each
//! separately built package root) reads only its own `mint.toml`.
//!
//! Sources are translated to canonical Mint before the existing compiler and
//! LSP see them. Every edit stays on its original line, so generated Luau and
//! diagnostics keep a 1:1 line correspondence with the source. Column offsets
//! that move are recorded in [`SyntaxMap`] and mapped back for diagnostics.
use crate::config::valid_identifier;
use crate::diagnostics::{Diagnostic, Diagnostics, Result, Span};
use crate::lexer::{Token, tokenize};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// File name of the per-project syntax settings, next to `mint.config`.
pub const SYNTAX_FILE_NAME: &str = "mint.toml";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockStyle {
    /// Mint blocks end with `end` (the default).
    #[default]
    End,
    /// Mint blocks use `{` ... `}`. Luau blocks still end with `end`.
    Braces,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SyntaxConfig {
    pub blocks: BlockStyle,
    /// Canonical Mint keyword -> replacement name, for the keywords the project
    /// renamed. Empty by default.
    pub keywords: BTreeMap<String, String>,
}

/// Every Mint keyword that may be renamed. These are the words in
/// `data/keywords.json`; Luau words are deliberately absent.
pub const MINT_KEYWORDS: &[&str] = &[
    // headers
    "extends",
    "className",
    "name",
    "tags",
    "dynamic",
    "tracked",
    "pooled",
    "service",
    "package",
    "use",
    "implements",
    // declarations and modifiers
    "var",
    "func",
    "private",
    "static",
    "override",
    "reactive",
    "signal",
    "on",
    "enum",
    "struct",
    "interface",
    "has",
    "delegates",
    "requires",
    // body
    "is",
    "match",
    "case",
    "replicate",
    // handler order clauses
    "before",
    "after",
    "priority",
    // built-in annotations
    "server",
    "client",
    "ready",
];

/// Luau keywords that a replacement name may never collide with.
pub const LUAU_RESERVED: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local",
    "nil", "not", "or", "repeat", "return", "then", "true", "until", "while", "continue", "type",
    "export", "const",
];

fn is_mint_keyword(word: &str) -> Option<&'static str> {
    MINT_KEYWORDS.iter().copied().find(|known| *known == word)
}

fn is_luau_reserved(word: &str) -> bool {
    LUAU_RESERVED.contains(&word)
}

impl SyntaxConfig {
    pub fn is_default(&self) -> bool {
        self.blocks == BlockStyle::End && self.keywords.is_empty()
    }

    /// The replacement name of a canonical keyword, or the canonical word.
    pub fn alias<'a>(&'a self, canonical: &'a str) -> &'a str {
        self.keywords
            .get(canonical)
            .map(String::as_str)
            .unwrap_or(canonical)
    }

    /// Read `<root>/mint.toml`. A missing file is the default configuration.
    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join(SYNTAX_FILE_NAME);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => crate::paths::normalise_text(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => {
                return Err(Diagnostic::error(
                    "MINT0002",
                    &path,
                    "",
                    Span::new("", 0, 0),
                    format!("cannot read {SYNTAX_FILE_NAME}: {error}"),
                    "check the file permissions, or remove mint.toml to use the default syntax",
                )
                .into());
            }
        };
        let (config, diagnostics) = Self::parse(&path, &text)?;
        diagnostics.finish()?;
        Ok(config)
    }

    /// Parse `mint.toml` text. Every independent problem is collected.
    pub fn parse(path: &Path, text: &str) -> Result<(Self, Diagnostics)> {
        let mut config = Self::default();
        let mut diagnostics = Diagnostics::default();
        let mut table = "";
        let mut seen_tables = BTreeSet::new();
        let mut seen_keys: BTreeMap<String, usize> = BTreeMap::new();
        let mut keyword_lines: Vec<(String, String, usize)> = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = strip_toml_comment(raw);
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let at = line_offset(text, line_number) + raw.find(trimmed).unwrap_or(0);
            let span = Span::new(text, at, (at + trimmed.len()).min(text.len()));
            let error = |diagnostics: &mut Diagnostics, message: String, fix: &str| {
                diagnostics.push(Diagnostic::error(
                    "MINT0001",
                    path,
                    text,
                    span.clone(),
                    message,
                    fix,
                ));
            };
            if trimmed.starts_with('[') {
                if !trimmed.ends_with(']') {
                    error(
                        &mut diagnostics,
                        format!("unterminated table header '{trimmed}'"),
                        "write [syntax] or [syntax.keywords] on its own line",
                    );
                    continue;
                }
                let name = trimmed[1..trimmed.len() - 1].trim();
                match name {
                    "syntax" | "syntax.keywords" => {
                        if !seen_tables.insert(name.to_owned()) {
                            error(
                                &mut diagnostics,
                                format!("duplicate table [{name}]"),
                                "keep each table once",
                            );
                        }
                        table = if name == "syntax" { "syntax" } else { "keywords" };
                    }
                    _ => {
                        error(
                            &mut diagnostics,
                            format!("unknown table [{name}] in mint.toml"),
                            "use [syntax] and [syntax.keywords]",
                        );
                        table = "unknown";
                    }
                }
                continue;
            }
            let Some((raw_key, raw_value)) = split_key_value(trimmed) else {
                error(
                    &mut diagnostics,
                    format!("expected 'key = value', found '{trimmed}'"),
                    "write one setting per line, for example blocks = \"braces\"",
                );
                continue;
            };
            let key = unquote_toml_key(raw_key.trim());
            if key.is_empty() {
                error(
                    &mut diagnostics,
                    "empty key in mint.toml".into(),
                    "write a key before '='",
                );
                continue;
            }
            let Some(value) = parse_toml_string(raw_value.trim()) else {
                error(
                    &mut diagnostics,
                    format!("the value of '{key}' must be a quoted string"),
                    "write a string in double quotes, for example \"braces\"",
                );
                continue;
            };
            let unique = format!("{table}.{key}");
            if let Some(previous) = seen_keys.insert(unique, line_number) {
                error(
                    &mut diagnostics,
                    format!("duplicate key '{key}' (first set on line {previous})"),
                    "keep one declaration of each key",
                );
                continue;
            }
            match table {
                "syntax" => match key.as_str() {
                    "blocks" => match value.as_str() {
                        "end" => config.blocks = BlockStyle::End,
                        "braces" => config.blocks = BlockStyle::Braces,
                        other => error(
                            &mut diagnostics,
                            format!(
                                "unknown blocks value '{other}'; expected \"end\" or \"braces\""
                            ),
                            "use blocks = \"end\" or blocks = \"braces\"",
                        ),
                    },
                    _ => {
                        let suggestion = crate::diagnostics::did_you_mean(&key, ["blocks"]);
                        error(
                            &mut diagnostics,
                            format!("unknown key '{key}' in [syntax]"),
                            &suggestion
                                .map(|s| format!("did you mean '{s}'?"))
                                .unwrap_or_else(|| "use blocks = \"end\" or \"braces\"".into()),
                        );
                    }
                },
                "keywords" => {
                    if is_mint_keyword(&key).is_none() {
                        let suggestion = crate::diagnostics::did_you_mean(&key, MINT_KEYWORDS.iter().copied());
                        error(
                            &mut diagnostics,
                            format!("'{key}' is not a Mint keyword and cannot be renamed"),
                            &suggestion
                                .map(|s| format!("did you mean '{s}'?"))
                                .unwrap_or_else(|| {
                                    "use a Mint keyword such as var, func or enum".into()
                                }),
                        );
                        continue;
                    }
                    keyword_lines.push((key.clone(), value.clone(), line_number));
                    config.keywords.insert(key, value);
                }
                "unknown" => {}
                _ => {
                    error(
                        &mut diagnostics,
                        format!("setting '{key}' appears before any table header"),
                        "put settings under [syntax] or [syntax.keywords]",
                    );
                }
            }
        }
        // Validate every rename after the whole file is read, so collisions
        // between two renames are reported on the later line.
        let mut aliases: BTreeMap<String, String> = BTreeMap::new();
        let mut errors: Vec<(usize, String, String, &'static str)> = Vec::new();
        for (canonical, alias, line) in &keyword_lines {
            if !valid_identifier(alias) {
                errors.push((
                    *line,
                    format!(
                        "the replacement for '{canonical}' must be a valid identifier, not '{alias}'"
                    ),
                    "use letters, digits and underscores, starting with a letter or underscore"
                        .into(),
                    "MINT0001",
                ));
                continue;
            }
            if is_luau_reserved(alias) {
                errors.push((
                    *line,
                    format!(
                        "the replacement '{alias}' for '{canonical}' is a reserved Luau keyword"
                    ),
                    "choose a name that is not a Luau keyword; Luau syntax cannot be renamed"
                        .into(),
                    "MINT0001",
                ));
                continue;
            }
            if alias != canonical
                && let Some(other) = is_mint_keyword(alias)
                && other != canonical
            {
                errors.push((
                    *line,
                    format!(
                        "the replacement '{alias}' for '{canonical}' collides with the Mint keyword '{other}'"
                    ),
                    "choose a name that is not another Mint keyword".into(),
                    "MINT0001",
                ));
                continue;
            }
            if let Some(existing) = aliases.get(alias)
                && existing != canonical
            {
                errors.push((
                    *line,
                    format!(
                        "the replacement '{alias}' is used for both '{existing}' and '{canonical}'"
                    ),
                    "give each renamed keyword a different name".into(),
                    "MINT0001",
                ));
                continue;
            }
            // The alias must also not be the canonical name of a keyword that
            // the project has renamed away or kept; checked above for every
            // Mint keyword. A self-rename is a no-op and kept out of the map.
            if alias != canonical {
                aliases.insert(alias.clone(), canonical.clone());
            }
        }
        config.keywords.retain(|canonical, alias| canonical != alias);
        let mut sorted = errors;
        sorted.sort_by_key(|(line, _, _, _)| *line);
        for (line, message, fix, code) in sorted {
            let start = line_offset(text, line);
            // Point at the line, as config errors do.
            let span = Span::new(text, start, start);
            diagnostics.push(Diagnostic::error(code, path, text, span, message, &fix));
        }
        // Errors are returned, not silently dropped: the caller fails the build.
        let failed = !diagnostics.0.is_empty();
        if failed {
            return Err(diagnostics);
        }
        Ok((config, diagnostics))
    }

    /// Translate one `.mint` source to canonical Mint. The returned text has the
    /// same number of lines as `source`. Diagnostics are syntax errors in the
    /// chosen block style (for example a missing `{` or `end` in braces mode).
    pub fn canonicalize(&self, path: &Path, source: &str) -> CanonicalSource {
        if self.is_default() {
            return CanonicalSource {
                text: source.to_owned(),
                map: None,
                diagnostics: Diagnostics::default(),
            };
        }
        let mut diagnostics = Diagnostics::default();
        let tokens = match tokenize(path, source) {
            Ok(tokens) => tokens,
            // A lexical error is reported by the normal parser with its own
            // located diagnostic; leave the source untouched.
            Err(_) => {
                return CanonicalSource {
                    text: source.to_owned(),
                    map: None,
                    diagnostics,
                };
            }
        };
        let sig: Vec<&Token<'_>> = tokens
            .iter()
            .filter(|token| !token.trivia && !token.text.is_empty())
            .collect();
        let mut edits: Vec<TextEdit> = Vec::new();
        let mut overrides: Vec<Option<&'static str>> = vec![None; sig.len()];
        let mut block_starts: BTreeMap<usize, MintBlockKind> = BTreeMap::new();
        let mut planned_lines: BTreeMap<usize, ()> = BTreeMap::new();
        let mut stack: Vec<Frame> = Vec::new();
        let mut table_braces = 0usize;
        let mut parens = 0i32;
        let mut brackets = 0i32;
        let mut loop_do = 0usize;
        // A class in braces mode is wrapped in `{ ... }`. Its closing brace
        // has no canonical `end` (a Mint class ends at end of file), so it is
        // removed rather than rewritten.
        let mut class_open = false;
        let mut class_header_seen = false;
        let mut class_header_span: Option<Span> = None;
        let mut class_missing_reported = false;
        let mut i = 0usize;
        while i < sig.len() {
            let token = sig[i];
            let line_start = i == 0 || sig[i - 1].span.line < token.span.line;
            if line_start && !planned_lines.contains_key(&i) {
                planned_lines.insert(i, ());
                let top_level = stack.is_empty();
                if top_level {
                    let head = plan_top_level_line(self, &sig, i, &mut overrides, &mut block_starts);
                    if self.blocks == BlockStyle::Braces {
                        if matches!(head, Some("className" | "extends")) {
                            if !class_open {
                                class_header_seen = true;
                                class_header_span = Some(token.span.clone());
                            }
                        } else if matches!(
                            head,
                            Some("var" | "func" | "signal" | "on" | "has" | "requires")
                        ) && class_header_seen
                            && !class_open
                            && !class_missing_reported
                        {
                            class_missing_reported = true;
                            diagnostics.push(Diagnostic::error(
                                "MINT0101",
                                path,
                                source,
                                class_header_span.clone().unwrap_or_else(|| token.span.clone()),
                                "this class needs '{' before its body in braces mode",
                                "put '{' at the end of the class header line, and '}' after its last member",
                            ));
                        }
                    }
                } else {
                    let in_body = stack.iter().rev().find_map(|frame| match frame.kind {
                        FrameKind::Mint(kind) => Some(kind),
                        FrameKind::Luau(_) => None,
                    });
                    if let Some(kind) = in_body {
                        let word = self.keyword_of(token.text);
                        if kind == MintBlockKind::Interface {
                            // Interface members are signatures, not blocks, but
                            // their keywords may still be renamed.
                            if let Some(canonical @ ("func" | "signal")) = word
                                && token.text != canonical
                            {
                                overrides[i] = Some(canonical);
                            }
                        } else if !matches!(kind, MintBlockKind::Enum | MintBlockKind::Struct)
                            && let Some(canonical @ ("match" | "case")) = word
                        {
                            if token.text != canonical {
                                overrides[i] = Some(canonical);
                            }
                            if canonical == "match" {
                                block_starts.insert(i, MintBlockKind::Match);
                            }
                        }
                    }
                }
            }
            // `is` and `replicate` are expression-level Mint keywords. They are
            // replaced where the canonical prepass recognises them, never as
            // member names (`obj.is`, `obj.match`).
            if matches!(token.kind, full_moon::tokenizer::TokenKind::Identifier)
                && overrides[i].is_none()
            {
                if let Some(canonical) = self.keyword_of(token.text) {
                    let previous = i.checked_sub(1).map(|at| sig[at].text);
                    let next = sig.get(i + 1).map(|at| at.text);
                    if canonical == "is"
                        && i > 0
                        && next.is_some_and(valid_identifier)
                        && !matches!(previous, Some("." | ":"))
                    {
                        overrides[i] = Some("is");
                    } else if canonical == "replicate"
                        && next == Some("(")
                        && !matches!(previous, Some("." | ":"))
                    {
                        overrides[i] = Some("replicate");
                    } else if canonical == "delegates"
                        && previous != Some(".")
                        && previous != Some(":")
                    {
                        overrides[i] = Some("delegates");
                    }
                }
            }
            let word = overrides[i]
                .map(str::to_owned)
                .unwrap_or_else(|| token.text.to_owned());
            // Push a Mint block at its header keyword.
            if let Some(kind) = block_starts.get(&i).copied() {
                // A `func`/`on` inside an interface or data body is a member
                // signature, not a block; plan_top_level_line only marks block
                // starts at top level, so only the interface declaration itself
                // reaches here.
                stack.push(Frame {
                    kind: FrameKind::Mint(kind),
                    opener_seen: self.blocks != BlockStyle::Braces,
                    header_line: token.span.line,
                    header_span: token.span.clone(),
                });
            }
            // Block syntax in braces mode.
            if self.blocks == BlockStyle::Braces {
                if word == "{" {
                    let expecting = stack.last().is_some_and(|frame| {
                        matches!(frame.kind, FrameKind::Mint(_)) && !frame.opener_seen
                    });
                    let previous = i.checked_sub(1).map(|at| sig[at].text);
                    if expecting
                        && parens == 0
                        && brackets == 0
                        && opener_position(previous)
                    {
                        if let Some(frame) = stack.last_mut() {
                            frame.opener_seen = true;
                        }
                        edits.push(TextEdit {
                            start: token.span.start,
                            end: token.span.end,
                            replacement: String::new(),
                        });
                    } else if class_header_seen
                        && !class_open
                        && stack.is_empty()
                        && parens == 0
                        && brackets == 0
                        && table_braces == 0
                        && opener_position(previous)
                    {
                        class_open = true;
                        class_header_seen = false;
                        edits.push(TextEdit {
                            start: token.span.start,
                            end: token.span.end,
                            replacement: String::new(),
                        });
                    } else {
                        table_braces += 1;
                    }
                } else if word == "}" {
                    if table_braces > 0 {
                        table_braces -= 1;
                    } else if class_open && stack.is_empty() {
                        edits.push(TextEdit {
                            start: token.span.start,
                            end: token.span.end,
                            replacement: String::new(),
                        });
                        class_open = false;
                        class_header_seen = false;
                    } else if stack
                        .last()
                        .is_some_and(|frame| matches!(frame.kind, FrameKind::Mint(_)))
                    {
                        let frame = stack.pop().unwrap_or(Frame {
                            kind: FrameKind::Mint(MintBlockKind::Func),
                            opener_seen: true,
                            header_line: token.span.line,
                            header_span: token.span.clone(),
                        });
                        if !frame.opener_seen {
                            diagnostics.push(Diagnostic::error(
                                "MINT0101",
                                path,
                                source,
                                frame.header_span,
                                "this Mint block needs '{' before its body in braces mode",
                                "put '{' after the block header, or set blocks = \"end\" in mint.toml",
                            ));
                        }
                        if token.span.line == frame.header_line {
                            diagnostics.push(Diagnostic::error(
                                "MINT0101",
                                path,
                                source,
                                token.span.clone(),
                                "a Mint block must span lines in braces mode",
                                "put the body after the opening line and '}' on its own line so lines stay 1:1",
                            ));
                        }
                        edits.push(TextEdit {
                            start: token.span.start,
                            end: token.span.end,
                            replacement: "end".into(),
                        });
                    }
                } else if word == "end" {
                    if stack
                        .last()
                        .is_some_and(|frame| matches!(frame.kind, FrameKind::Mint(_)))
                    {
                        let frame = stack.pop().unwrap_or(Frame {
                            kind: FrameKind::Mint(MintBlockKind::Func),
                            opener_seen: true,
                            header_line: token.span.line,
                            header_span: token.span.clone(),
                        });
                        if !frame.opener_seen {
                            diagnostics.push(Diagnostic::error(
                                "MINT0101",
                                path,
                                source,
                                frame.header_span,
                                "this Mint block needs '{' before its body in braces mode",
                                "put '{' after the block header, or set blocks = \"end\" in mint.toml",
                            ));
                        }
                        diagnostics.push(Diagnostic::error(
                            "MINT0101",
                            path,
                            source,
                            token.span.clone(),
                            "Mint blocks use '{ ... }' in braces mode",
                            "close this Mint block with '}'",
                        ));
                    } else if stack
                        .last()
                        .is_some_and(|frame| matches!(frame.kind, FrameKind::Luau(_)))
                    {
                        stack.pop();
                    }
                }
            } else {
                // End style: only track Luau/Mint frames to know top-level.
                match word.as_str() {
                    "end" => {
                        stack.pop();
                    }
                    "until" => {
                        if stack
                            .last()
                            .is_some_and(|frame| frame.kind == FrameKind::Luau(LuauBlockKind::Repeat))
                        {
                            stack.pop();
                        }
                    }
                    _ => {}
                }
            }
            // Luau block openers are tracked in both styles.
            match word.as_str() {
                "function" => stack.push(Frame::luau(LuauBlockKind::Function, token)),
                "if"
                    if i == 0
                        || !matches!(
                            sig[i - 1].text,
                            "=" | "return"
                                | "("
                                | "["
                                | ","
                                | "+"
                                | "-"
                                | "*"
                                | "/"
                                | ".."
                                | "and"
                                | "or"
                        ) =>
                {
                    stack.push(Frame::luau(LuauBlockKind::If, token))
                }
                "for" | "while" => {
                    stack.push(Frame::luau(
                        if word == "for" {
                            LuauBlockKind::For
                        } else {
                            LuauBlockKind::While
                        },
                        token,
                    ));
                    loop_do += 1;
                }
                "do" => {
                    if loop_do > 0 {
                        loop_do -= 1;
                    } else {
                        stack.push(Frame::luau(LuauBlockKind::Do, token));
                    }
                }
                "repeat" => stack.push(Frame::luau(LuauBlockKind::Repeat, token)),
                "(" => parens += 1,
                ")" => parens = (parens - 1).max(0),
                "[" => brackets += 1,
                "]" => brackets = (brackets - 1).max(0),
                _ => {}
            }
            if word == "until" && self.blocks == BlockStyle::Braces {
                if stack
                    .last()
                    .is_some_and(|frame| frame.kind == FrameKind::Luau(LuauBlockKind::Repeat))
                {
                    stack.pop();
                }
            }
            // Any alias we decided to replace becomes an edit.
            if let Some(canonical) = overrides[i] {
                if token.text != canonical {
                    edits.push(TextEdit {
                        start: token.span.start,
                        end: token.span.end,
                        replacement: canonical.to_owned(),
                    });
                }
            }
            i += 1;
        }
        if self.blocks == BlockStyle::Braces {
            for frame in stack {
                if let FrameKind::Mint(_) = frame.kind {
                    if !frame.opener_seen {
                        diagnostics.push(Diagnostic::error(
                            "MINT0101",
                            path,
                            source,
                            frame.header_span,
                            "this Mint block needs '{' before its body in braces mode",
                            "put '{' after the block header, or set blocks = \"end\" in mint.toml",
                        ));
                    } else {
                        diagnostics.push(Diagnostic::error(
                            "MINT0101",
                            path,
                            source,
                            frame.header_span,
                            "this Mint block is not closed",
                            "add a matching '}' at the same nesting level",
                        ));
                    }
                }
            }
            if class_open {
                diagnostics.push(Diagnostic::error(
                    "MINT0101",
                    path,
                    source,
                    class_header_span.unwrap_or_else(|| Span::new(source, 0, 0)),
                    "this class block is not closed",
                    "add a matching '}' after the class's last member",
                ));
            } else if class_header_seen && !class_missing_reported {
                diagnostics.push(Diagnostic::error(
                    "MINT0101",
                    path,
                    source,
                    class_header_span.unwrap_or_else(|| Span::new(source, 0, 0)),
                    "this class needs '{' in braces mode",
                    "put '{' at the end of the class header line",
                ));
            }
        }
        edits.sort_by_key(|edit| edit.start);
        // Defensive: edits are produced per token, so they never overlap, but a
        // future change must not corrupt the text silently.
        let mut deduped: Vec<TextEdit> = Vec::with_capacity(edits.len());
        for edit in edits {
            if deduped
                .last()
                .is_some_and(|last| last.end > edit.start)
            {
                continue;
            }
            deduped.push(edit);
        }
        if deduped.is_empty() {
            return CanonicalSource {
                text: source.to_owned(),
                map: None,
                diagnostics,
            };
        }
        let mut text = String::with_capacity(source.len());
        let mut cursor = 0usize;
        let mut map_edits = Vec::with_capacity(deduped.len());
        for edit in &deduped {
            text.push_str(&source[cursor..edit.start]);
            text.push_str(&edit.replacement);
            cursor = edit.end;
            map_edits.push(MapEdit {
                start: edit.start,
                end: edit.end,
                replacement_len: edit.replacement.len(),
            });
        }
        text.push_str(&source[cursor..]);
        CanonicalSource {
            text,
            map: Some(SyntaxMap {
                original: source.to_owned(),
                edits: map_edits,
            }),
            diagnostics,
        }
    }

    /// Public form of the keyword lookup for editor tooling (formatting,
    /// completion, semantic helpers): the canonical Mint keyword for `word`,
    /// or `None` when the word is not an active keyword.
    pub fn canonical_keyword(&self, word: &str) -> Option<&'static str> {
        self.keyword_of(word)
    }

    /// The canonical Mint keyword for `word`, either the canonical word itself
    /// or the replacement name the project chose for it.
    fn keyword_of(&self, word: &str) -> Option<&'static str> {
        if let Some(canonical) = is_mint_keyword(word) {
            // A keyword the project renamed away is no longer a keyword; the
            // old spelling becomes an ordinary identifier.
            return (!self.keywords.contains_key(canonical)).then_some(canonical);
        }
        self.keywords.iter().find_map(|(canonical, alias)| {
            (alias == word)
                .then(|| is_mint_keyword(canonical))
                .flatten()
        })
    }
}

fn opener_position(previous: Option<&str>) -> bool {
    !matches!(
        previous,
        None | Some(
            ":" | "="
                | "("
                | ","
                | "{"
                | "["
                | "<"
                | "->"
                | "|"
                | "&"
                | "?"
                | "+"
                | "-"
                | "*"
                | "/"
                | "//"
                | "%"
                | "^"
                | ".."
                | "and"
                | "or"
                | "return"
                | "then"
                | "do"
                | "else"
        )
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MintBlockKind {
    Func,
    On,
    Enum,
    Struct,
    Interface,
    Match,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LuauBlockKind {
    Function,
    If,
    Do,
    For,
    While,
    Repeat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FrameKind {
    Mint(MintBlockKind),
    Luau(LuauBlockKind),
}

#[derive(Clone, Debug)]
struct Frame {
    kind: FrameKind,
    opener_seen: bool,
    header_line: usize,
    header_span: Span,
}

impl Frame {
    fn luau(kind: LuauBlockKind, token: &Token<'_>) -> Self {
        Self {
            kind: FrameKind::Luau(kind),
            opener_seen: true,
            header_line: token.span.line,
            header_span: token.span.clone(),
        }
    }
}

struct TextEdit {
    start: usize,
    end: usize,
    replacement: String,
}

/// One translated source and, when it changed, its position map.
#[derive(Clone, Debug)]
pub struct CanonicalSource {
    pub text: String,
    pub map: Option<SyntaxMap>,
    pub diagnostics: Diagnostics,
}

/// Maps byte offsets between the canonical text and the original `.mint`
/// source. Every edit is on one line, so line numbers are identical; columns
/// can differ on a line where a replacement name has a different length.
#[derive(Clone, Debug)]
pub struct SyntaxMap {
    original: String,
    edits: Vec<MapEdit>,
}

#[derive(Clone, Debug)]
struct MapEdit {
    start: usize,
    end: usize,
    replacement_len: usize,
}

impl SyntaxMap {
    pub fn original(&self) -> &str {
        &self.original
    }

    /// Map an original source byte offset to the canonical text.
    fn to_canonical(&self, offset: usize, is_end: bool) -> usize {
        let mut delta: isize = 0;
        for edit in &self.edits {
            if offset < edit.start {
                break;
            }
            let canonical_start = edit.start.saturating_add_signed(delta);
            if offset < edit.end {
                return if is_end {
                    canonical_start + edit.replacement_len
                } else {
                    canonical_start
                };
            }
            if offset == edit.end && edit.replacement_len == 0 {
                return if is_end {
                    canonical_start + edit.replacement_len
                } else {
                    canonical_start
                };
            }
            delta += edit.replacement_len as isize - (edit.end - edit.start) as isize;
        }
        offset.saturating_add_signed(delta)
    }

    /// A 1-based (line, scalar column) in canonical text -> original source.
    pub fn original_position(&self, canonical: &str, line: usize, column: usize) -> (usize, usize) {
        let offset = position_to_offset(canonical, line, column);
        let original = self.to_original(offset, false);
        offset_to_position(&self.original, original)
    }

    /// A 1-based (line, scalar column) in the original source -> canonical text.
    pub fn canonical_position(
        &self,
        canonical: &str,
        line: usize,
        column: usize,
    ) -> (usize, usize) {
        let offset = position_to_offset(&self.original, line, column);
        let mapped = self.to_canonical(offset, false);
        offset_to_position(canonical, mapped)
    }

    /// Map a byte offset in the canonical text to the original source.
    fn to_original(&self, offset: usize, is_end: bool) -> usize {
        let mut delta: isize = 0;
        for edit in &self.edits {
            let canonical_start = edit.start.saturating_add_signed(delta);
            let canonical_end = canonical_start + edit.replacement_len;
            if offset < canonical_start {
                break;
            }
            if offset < canonical_end {
                return if is_end { edit.end } else { edit.start };
            }
            if offset == canonical_end && edit.replacement_len == 0 {
                return if is_end { edit.end } else { edit.start };
            }
            delta += edit.replacement_len as isize - (edit.end - edit.start) as isize;
        }
        offset.saturating_add_signed(-delta)
    }

    /// Map a canonical span back to the original source.
    pub fn span_to_original(&self, span: &Span) -> Span {
        let start = self.to_original(span.start, false).min(self.original.len());
        let end = self
            .to_original(span.end, true)
            .max(start)
            .min(self.original.len());
        Span::new(&self.original, start, end)
    }

    /// Map a diagnostic's span back to the original source.
    pub fn map_diagnostic(&self, diagnostic: &mut Diagnostic) {
        diagnostic.span = self.span_to_original(&diagnostic.span);
    }
}

fn position_to_offset(text: &str, line: usize, column: usize) -> usize {
    let mut start = 0usize;
    for _ in 1..line.max(1) {
        start = text[start..]
            .find('\n')
            .map(|index| start + index + 1)
            .unwrap_or(text.len());
    }
    let end = text[start..]
        .find('\n')
        .map(|index| start + index)
        .unwrap_or(text.len());
    let line_text = &text[start..end];
    let extra = line_text
        .char_indices()
        .nth(column.saturating_sub(1))
        .map(|(at, _)| at)
        .unwrap_or(line_text.len());
    (start + extra).min(text.len())
}

fn offset_to_position(text: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(text.len());
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

fn plan_top_level_line(
    config: &SyntaxConfig,
    sig: &[&Token<'_>],
    start: usize,
    overrides: &mut [Option<&'static str>],
    block_starts: &mut BTreeMap<usize, MintBlockKind>,
) -> Option<&'static str> {
    let line = sig[start].span.line;
    let line_end = sig[start..]
        .iter()
        .position(|token| token.span.line > line)
        .map_or(sig.len(), |offset| start + offset);
    let mut j = start;
    // Leading annotations (`@ready var x`, `@server`). Their arguments may
    // contain identifiers but never keywords to rename.
    while j < line_end && sig[j].text == "@" {
        if j + 1 < line_end && sig[j + 1].span.line == line {
            if let Some(canonical) = config.keyword_of(sig[j + 1].text)
                && matches!(canonical, "server" | "client" | "ready")
                && sig[j + 1].text != canonical
            {
                overrides[j + 1] = Some(canonical);
            }
            j += 2;
            if j < line_end && sig[j].text == "(" {
                let mut depth = 0i32;
                while j < line_end {
                    match sig[j].text {
                        "(" | "{" | "[" => depth += 1,
                        ")" | "}" | "]" => {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
            }
        } else {
            j += 1;
        }
    }
    // Modifiers may be renamed and chained before the declaration keyword.
    while j < line_end {
        let Some(canonical) = config.keyword_of(sig[j].text) else {
            break;
        };
        if matches!(canonical, "private" | "static" | "override" | "reactive") {
            if sig[j].text != canonical {
                overrides[j] = Some(canonical);
            }
            j += 1;
        } else {
            break;
        }
    }
    let mut head: Option<&'static str> = None;
    if j < line_end {
        if let Some(canonical) = config.keyword_of(sig[j].text)
            && (matches!(
                canonical,
                "var" | "func"
                    | "signal"
                    | "on"
                    | "enum"
                    | "struct"
                    | "interface"
                    | "has"
                    | "requires"
                    | "extends"
                    | "className"
                    | "name"
                    | "tags"
                    | "dynamic"
                    | "tracked"
                    | "pooled"
                    | "service"
                    | "package"
                    | "use"
                    | "implements"
            ) || (j == start
                && matches!(
                    canonical,
                    "var" | "func"
                        | "signal"
                        | "on"
                        | "enum"
                        | "struct"
                        | "interface"
                        | "has"
                        | "requires"
                        | "extends"
                        | "className"
                        | "name"
                        | "tags"
                        | "dynamic"
                        | "tracked"
                        | "pooled"
                        | "service"
                        | "package"
                        | "use"
                        | "implements"
                )))
        {
            if sig[j].text != canonical {
                overrides[j] = Some(canonical);
            }
            head = Some(canonical);
            match canonical {
                "func" => {
                    block_starts.insert(j, MintBlockKind::Func);
                }
                "on" => {
                    block_starts.insert(j, MintBlockKind::On);
                }
                "enum" => {
                    block_starts.insert(j, MintBlockKind::Enum);
                }
                "struct" => {
                    block_starts.insert(j, MintBlockKind::Struct);
                }
                "interface" => {
                    block_starts.insert(j, MintBlockKind::Interface);
                }
                _ => {}
            }
            j += 1;
        }
    }
    if let Some("dynamic" | "tracked") = head
        && j < line_end
        && let Some(canonical) = config.keyword_of(sig[j].text)
        && canonical == "tags"
    {
        if sig[j].text != canonical {
            overrides[j] = Some("tags");
        }
        j += 1;
    }
    if head == Some("requires")
        && j < line_end
        && let Some(canonical) = config.keyword_of(sig[j].text)
        && matches!(canonical, "var" | "func")
    {
        if sig[j].text != canonical {
            overrides[j] = Some(canonical);
        }
        j += 1;
    }
    // Ordering clauses on `on` lines and `delegates` on `has` lines can appear
    // later on the same top-level line.
    for k in j..line_end {
        if let Some(canonical) = config.keyword_of(sig[k].text) {
            let previous = k.checked_sub(1).map(|at| sig[at].text);
            if matches!(canonical, "before" | "after" | "priority")
                && !matches!(previous, Some("." | ":"))
                && sig[k].text != canonical
            {
                overrides[k] = Some(canonical);
            } else if canonical == "delegates"
                && !matches!(previous, Some("." | ":"))
                && sig[k].text != canonical
            {
                overrides[k] = Some(canonical);
            }
        }
    }
    head
}

fn strip_toml_comment(line: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote == Some('"') && ch == '\\' {
            escaped = true;
            continue;
        }
        if Some(ch) == quote {
            quote = None;
        } else if quote.is_none() && (ch == '"' || ch == '\'') {
            quote = Some(ch);
        } else if quote.is_none() && ch == '#' {
            return &line[..index];
        }
    }
    line
}

fn line_offset(text: &str, line_number: usize) -> usize {
    let mut offset = 0;
    for _ in 1..line_number.max(1) {
        offset = text[offset..]
            .find('\n')
            .map(|index| offset + index + 1)
            .unwrap_or(text.len());
    }
    offset
}

fn split_key_value(line: &str) -> Option<(&str, &str)> {
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote == Some('"') && ch == '\\' {
            escaped = true;
            continue;
        }
        if Some(ch) == quote {
            quote = None;
        } else if quote.is_none() && (ch == '"' || ch == '\'') {
            quote = Some(ch);
        } else if quote.is_none() && ch == '=' {
            return Some((&line[..index], &line[index + 1..]));
        }
    }
    None
}

fn unquote_toml_key(raw: &str) -> String {
    parse_toml_string(raw).unwrap_or_else(|| raw.trim().to_owned())
}

fn parse_toml_string(raw: &str) -> Option<String> {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let mut out = String::new();
        let mut chars = raw[1..raw.len() - 1].chars();
        while let Some(ch) = chars.next() {
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            match chars.next()? {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                _ => return None,
            }
        }
        return Some(out);
    }
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        return Some(raw[1..raw.len() - 1].to_owned());
    }
    None
}

/// Apply diagnostics' position maps for every canonical source in a project.
pub fn map_diagnostics(diagnostics: &mut Diagnostics, maps: &BTreeMap<String, SyntaxMap>) {
    map_diagnostic_list(&mut diagnostics.0, maps);
}

/// Apply position maps to a warning list (`BuildContext::warnings`).
pub fn map_diagnostic_list(diagnostics: &mut [Diagnostic], maps: &BTreeMap<String, SyntaxMap>) {
    if maps.is_empty() {
        return;
    }
    for diagnostic in diagnostics {
        if let Some(map) = maps.get(&diagnostic.file) {
            map.map_diagnostic(diagnostic);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<SyntaxConfig> {
        SyntaxConfig::parse(Path::new("mint.toml"), text).map(|(config, _)| config)
    }

    #[test]
    fn default_config_and_valid_toml() {
        assert!(parse("").unwrap().is_default());
        let config = parse(
            "[syntax]\nblocks = \"braces\"\n\n[syntax.keywords]\nvar = \"cat\"\nfunc = \"fn\"\n",
        )
        .unwrap();
        assert_eq!(config.blocks, BlockStyle::Braces);
        assert_eq!(config.canonical_keyword("cat"), Some("var"));
        assert_eq!(config.canonical_keyword("fn"), Some("func"));
        assert_eq!(config.canonical_keyword("var"), None);
        let plain = parse("[syntax.keywords]\nvar = \"cat\"\n").unwrap();
        assert_eq!(plain.canonical_keyword("var"), None);
        assert_eq!(plain.canonical_keyword("func"), Some("func"));
    }

    #[test]
    fn rejects_unknown_tables_keys_and_bad_values() {
        for (text, needle) in [
            ("[other]\nblocks = \"braces\"\n", "unknown table"),
            ("[syntax]\nblock = \"braces\"\n", "did you mean 'blocks'"),
            ("[syntax]\nblocks = \"curly\"\n", "unknown blocks value"),
            ("[syntax.keywords]\ncats = \"cat\"\n", "did you mean"),
            ("[syntax]\nblocks = braces\n", "quoted string"),
            ("blocks = \"braces\"\n", "before any table"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(
                error.0.iter().any(|d| {
                    d.message.contains(needle) || d.fix.contains(needle)
                }),
                "{text:?}: {:?}",
                error.0
            );
        }
    }

    #[test]
    fn rejects_reserved_luau_and_colliding_names() {
        for (text, needle) in [
            ("[syntax.keywords]\nvar = \"end\"\n", "reserved Luau keyword"),
            ("[syntax.keywords]\nvar = \"local\"\n", "reserved Luau keyword"),
            ("[syntax.keywords]\nfunc = \"type\"\n", "reserved Luau keyword"),
            ("[syntax.keywords]\nvar = \"func\"\n", "collides with the Mint keyword"),
            (
                "[syntax.keywords]\nvar = \"cat\"\nfunc = \"cat\"\n",
                "used for both",
            ),
            ("[syntax.keywords]\nvar = \"1bad\"\n", "valid identifier"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(
                error.0.iter().any(|d| {
                    d.message.contains(needle) || d.fix.contains(needle)
                }),
                "{text:?}: {:?}",
                error.0
            );
        }
    }

    #[test]
    fn renames_keywords_contextually_and_keeps_line_count() {
        let config = parse("[syntax.keywords]\nvar = \"cat\"\nfunc = \"fn\"\n").unwrap();
        let source = "className Hero\ncat hp: number = 1\nfn Heal(amount: number)\n    hp += amount\nend\n";
        let out = config.canonicalize(Path::new("Hero.mint"), source);
        assert!(
            out.diagnostics.0.is_empty(),
            "{:?}",
            out.diagnostics.0
        );
        assert_eq!(out.text.lines().count(), source.lines().count());
        assert!(out.text.contains("var hp: number = 1"));
        assert!(out.text.contains("func Heal(amount: number)"));
        // A body variable with the alias name stays untouched.
        let source = "className Hero\ncat hp: number = 1\nfn Go()\n    local cat = 2\n    return cat\nend\n";
        let out = config.canonicalize(Path::new("Hero.mint"), source);
        assert!(out.text.contains("var hp: number = 1"));
        assert!(out.text.contains("local cat = 2"));
        assert!(out.text.contains("return cat"));
    }

    #[test]
    fn braces_style_converts_mint_blocks_but_not_luau_blocks_or_tables() {
        let config = parse("[syntax]\nblocks = \"braces\"\n[syntax.keywords]\nfunc = \"fn\"\n").unwrap();
        let source = "className Hero {\nfn Go() {\n    local t = { a = 1 }\n    if t.a == 1 then\n        return t\n    end\n}\n}\n";
        let out = config.canonicalize(Path::new("Hero.mint"), source);
        assert!(out.diagnostics.0.is_empty(), "{:?}", out.diagnostics.0);
        assert_eq!(out.text.lines().count(), source.lines().count());
        assert!(out.text.contains("func Go()"));
        assert!(out.text.contains("local t = { a = 1 }"));
        assert!(out.text.contains("if t.a == 1 then"));
        assert!(out.text.trim_end().ends_with("end"));
    }

    #[test]
    fn braces_style_reports_missing_open_and_stray_end() {
        let config = parse("[syntax]\nblocks = \"braces\"\n").unwrap();
        let missing = config.canonicalize(Path::new("A.mint"), "func Go()\n    print(1)\n}\n");
        assert!(
            missing
                .diagnostics
                .0
                .iter()
                .any(|d| d.message.contains("needs '{'")),
            "{:?}",
            missing.diagnostics.0
        );
        let stray = config.canonicalize(Path::new("A.mint"), "func Go() {\n    print(1)\nend\n");
        assert!(
            stray
                .diagnostics
                .0
                .iter()
                .any(|d| d.message.contains("use '{ ... }'")),
            "{:?}",
            stray.diagnostics.0
        );
    }

    #[test]
    fn syntax_map_restores_original_columns() {
        let config = parse("[syntax.keywords]\nfunc = \"fn\"\n").unwrap();
        let source = "fn Go()\n    return 1\nend\n";
        let out = config.canonicalize(Path::new("A.mint"), source);
        let map = out.map.expect("renamed keyword produces a map");
        let canonical_return = out.text.find("return").unwrap();
        let span = Span::new(&out.text, canonical_return, canonical_return + 6);
        let original = map.span_to_original(&span);
        assert_eq!(&source[original.start..original.end], "return");
    }
}
