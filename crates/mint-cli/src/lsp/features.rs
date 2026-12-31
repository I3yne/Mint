//! Navigation: document symbols and go-to-definition from Mint's own index,
//! hover and definitions inside function bodies through luau-lsp.
//!
//! The rule for everything that goes through the source map: a position
//! that does not map gets no answer. An editor shows "no definition found";
//! it never jumps somewhere that only looks plausible.
use super::luau::{self, Kind, Pending};
use super::map::{Pair, Place};
use super::rpc;
use super::server::Server;
use super::text;
use mint_core::build::{Check, Source};
use mint_core::plugins::PluginSet;
use mint_core::schema::{ClassSchema, MethodKind, RequirementKind};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// LSP `SymbolKind`.
const CLASS: u8 = 5;
const METHOD: u8 = 6;
const FIELD: u8 = 8;
const ENUM: u8 = 10;
const INTERFACE: u8 = 11;
const FUNCTION: u8 = 12;
const VARIABLE: u8 = 13;
const CONSTANT: u8 = 14;
const ENUM_MEMBER: u8 = 22;
const STRUCT: u8 = 23;
const EVENT: u8 = 24;
const TYPE_PARAMETER: u8 = 26;

struct EventMeta {
    name: String,
    kind: String,
    sides: Vec<String>,
    params: Vec<(String, String)>,
}

fn events_meta() -> &'static [EventMeta] {
    static EVENTS: OnceLock<Vec<EventMeta>> = OnceLock::new();
    EVENTS.get_or_init(|| {
        let data: Value = serde_json::from_str(include_str!("../../../../data/events.json"))
            .unwrap_or(Value::Null);
        data["events"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|entry| {
                        Some(EventMeta {
                            name: entry["name"].as_str()?.to_owned(),
                            kind: entry["kind"].as_str().unwrap_or("event").to_owned(),
                            sides: entry["sides"]
                                .as_array()?
                                .iter()
                                .filter_map(|s| s.as_str().map(str::to_owned))
                                .collect(),
                            params: entry["params"]
                                .as_array()?
                                .iter()
                                .filter_map(|p| {
                                    Some((
                                        p["name"].as_str()?.to_owned(),
                                        p["type"].as_str()?.to_owned(),
                                    ))
                                })
                                .collect(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Extract `(field_name, target_class_name, delegated_methods)` from a `has` line.
fn parse_has_line_info(raw_line: &str) -> Option<(&str, &str, Vec<&str>)> {
    let code_part = raw_line.split("--").next().unwrap_or(raw_line).trim();
    let rest = code_part
        .strip_prefix("has")
        .filter(|s| s.starts_with([' ', '\t']))?
        .trim_start();
    let (fname, rhs) = rest.split_once(":=")?;
    let fname = fname.trim();
    if fname.is_empty() || !fname.chars().all(is_word) {
        return None;
    }
    let rhs = rhs.trim_start();
    let target_len = rhs.chars().take_while(|ch| is_word(*ch)).count();
    if target_len == 0 {
        return None;
    }
    let target = &rhs[..target_len];
    let mut delegates = Vec::new();
    if let Some((_, after_del)) = rhs.split_once("delegates") {
        let trimmed = after_del.trim_start();
        if after_del.starts_with([' ', '\t']) {
            for part in trimmed.split(',') {
                let d = part.trim();
                if !d.is_empty() && d.chars().all(is_word) {
                    delegates.push(d);
                }
            }
        }
    }
    Some((fname, target, delegates))
}

/// Top-level (`depth == 0`) declarations not stored in compiled `ClassSchema`:
/// `(line_1based, name, symbol_kind, detail, tag)`.
fn scan_top_level_decls(text: &str) -> Vec<(usize, String, u8, String, &'static str)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut special = false;
    for (idx, raw) in text.lines().enumerate() {
        let code_line = raw.split("--").next().unwrap_or(raw).trim();
        if code_line.is_empty() {
            continue;
        }
        if idx == 0 || depth == 0 {
            let first_word = code_line.split_whitespace().next().unwrap_or("");
            if matches!(first_word, "enum" | "struct" | "interface") {
                special = true;
            }
        }
        if special {
            continue;
        }
        if depth == 0 {
            if let Some(rest) = code_line
                .strip_prefix("export")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
                .and_then(|s| {
                    s.strip_prefix("type")
                        .filter(|r| r.starts_with([' ', '\t']))
                })
                .map(str::trim_start)
            {
                let name: String = rest.chars().take_while(|ch| is_word(*ch)).collect();
                if !name.is_empty() {
                    out.push((idx + 1, name, TYPE_PARAMETER, "export type".into(), "type"));
                }
            } else if let Some(rest) = code_line
                .strip_prefix("type")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
            {
                let name: String = rest.chars().take_while(|ch| is_word(*ch)).collect();
                if !name.is_empty() && rest[name.len()..].contains('=') {
                    out.push((idx + 1, name, TYPE_PARAMETER, "type".into(), "type"));
                }
            } else if let Some(rest) = code_line
                .strip_prefix("const")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
            {
                let lhs = rest.split_once('=').map_or(rest, |(l, _)| l);
                for part in lhs.split(',') {
                    let name = part.split(':').next().unwrap_or("").trim();
                    if !name.is_empty() && name.chars().all(is_word) {
                        out.push((idx + 1, name.to_owned(), CONSTANT, "const".into(), "const"));
                    }
                }
            } else if let Some(rest) = code_line
                .strip_prefix("local")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
            {
                if let Some(after_fn) = rest
                    .strip_prefix("function")
                    .filter(|s| s.starts_with([' ', '\t']))
                    .map(str::trim_start)
                {
                    let name: String = after_fn.chars().take_while(|ch| is_word(*ch)).collect();
                    if !name.is_empty() {
                        out.push((idx + 1, name, FUNCTION, "local function".into(), "local"));
                    }
                } else {
                    let lhs = rest.split_once('=').map_or(rest, |(l, _)| l);
                    for part in lhs.split(',') {
                        let name = part.split(':').next().unwrap_or("").trim();
                        if !name.is_empty() && name.chars().all(is_word) {
                            out.push((idx + 1, name.to_owned(), VARIABLE, "local".into(), "local"));
                        }
                    }
                }
            } else if let Some(rest) = code_line
                .strip_prefix("requires")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
            {
                if let Some(after_var) = rest
                    .strip_prefix("var")
                    .filter(|s| s.starts_with([' ', '\t']))
                    .map(str::trim_start)
                {
                    let (name, ty) = after_var
                        .split_once(':')
                        .map_or((after_var.trim(), None), |(n, t)| {
                            (n.trim(), Some(t.trim()))
                        });
                    if !name.is_empty() && name.chars().all(is_word) {
                        let detail = match ty {
                            Some(t) if !t.is_empty() => format!("requires var: {t}"),
                            _ => "requires var".into(),
                        };
                        out.push((idx + 1, name.to_owned(), FIELD, detail, "requires"));
                    }
                } else if let Some(after_fn) = rest
                    .strip_prefix("func")
                    .filter(|s| s.starts_with([' ', '\t']))
                    .map(str::trim_start)
                {
                    let name: String = after_fn.chars().take_while(|ch| is_word(*ch)).collect();
                    if !name.is_empty() {
                        out.push((idx + 1, name, METHOD, "requires func".into(), "requires"));
                    }
                }
            }
        }

        // Update block depth for `func`, `on`, `if ... then` (statement), `for`/`while`/`do`, `match`, `function`, and `end`.
        let words: Vec<&str> = code_line
            .split(|ch: char| !is_word(ch))
            .filter(|w| !w.is_empty())
            .collect();
        if let Some(&first_w) = words.first()
            && (matches!(first_w, "func" | "on" | "match" | "do" | "repeat")
                || (matches!(first_w, "private" | "static" | "override")
                    && words.contains(&"func"))
                || (first_w == "if" && words.contains(&"then"))
                || (matches!(first_w, "for" | "while") && words.contains(&"do")))
        {
            depth += 1;
        }
        let fn_count = words.iter().filter(|&&w| w == "function").count() as i32;
        if fn_count > 0
            && words.first().copied() != Some("type")
            && words.get(1).copied() != Some("type")
        {
            depth += fn_count;
        }
        let end_count = words
            .iter()
            .filter(|&&w| w == "end" || w == "until")
            .count() as i32;
        depth = (depth - end_count).max(0);
    }
    out
}

/// A position in an open document: 1-based line and scalar column.
pub(super) struct At {
    pub(super) root: PathBuf,
    pub(super) path: PathBuf,
    /// The document's text as the compiler reads it (canonical Mint).
    pub(super) text: String,
    /// The editor's text, in the project's own syntax.
    pub(super) original_text: String,
    /// Maps canonical positions back to the editor's syntax.
    pub(super) map: Option<mint_core::syntax::SyntaxMap>,
    pub(super) line: usize,
    pub(super) column: usize,
}

/// One class of the project: where it is, what it declares, and the text
/// the lines refer to.
#[derive(Clone)]
struct Entry {
    path: PathBuf,
    schema: ClassSchema,
    text: String,
    original_text: String,
    map: Option<mint_core::syntax::SyntaxMap>,
}

/// The project index of one project, kept between requests until the check or
/// an open buffer changes, so a request does not copy every file's text and
/// schema again.
pub(super) struct CachedIndex {
    /// Holds the check the entries came from, so a new check cannot reuse its
    /// address while the entries are cached.
    check: Option<Arc<Check>>,
    /// Hash of the open documents' paths and text in the project.
    open: u64,
    entries: Arc<Vec<Entry>>,
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Scalar 1-based columns of whole word `name` on a 1-based line, with the
/// end column exclusive (the position just after the word).
fn name_columns(text: &str, line: usize, name: &str) -> Option<(usize, usize)> {
    let starts = text::line_starts(text);
    let content = text::line_text(text, &starts, line.checked_sub(1)?);
    let chars: Vec<char> = content.chars().collect();
    let wanted: Vec<char> = name.chars().collect();
    if wanted.is_empty() || wanted.len() > chars.len() {
        return None;
    }
    let at = (0..=chars.len() - wanted.len()).find(|&at| {
        chars[at..].starts_with(&wanted)
            && (at == 0 || !is_word(chars[at - 1]))
            && !chars.get(at + wanted.len()).copied().is_some_and(is_word)
    })?;
    Some((at + 1, at + wanted.len() + 1))
}

/// Words of the language that are never a name. `true`, `false` and `nil`
/// are values and keep their hover; `type`, `export`, `typeof` and
/// `continue` can be names and are judged by where they stand.
const KEYWORDS: [&str; 18] = [
    "and", "break", "do", "else", "elseif", "end", "for", "function", "if", "in", "local", "not",
    "or", "repeat", "return", "then", "until", "while",
];

/// Whether the word at a column is a keyword there.
fn is_keyword_at(line: &str, column: usize) -> bool {
    let Some((word, start, qualifier)) = word_and_qualifier(line, column) else {
        return false;
    };
    if qualifier.is_some() {
        return false;
    }
    if KEYWORDS.contains(&word.as_str()) {
        return true;
    }
    let chars: Vec<char> = line.chars().collect();
    let before: String = chars[..start.saturating_sub(1).min(chars.len())]
        .iter()
        .collect();
    let after: String = chars[(start - 1 + word.chars().count()).min(chars.len())..]
        .iter()
        .collect();
    let (before, after) = (before.trim(), after.trim_start());
    match word.as_str() {
        // The statement `continue`, not a variable of that name.
        "continue" => before.is_empty() && (after.is_empty() || after.starts_with("--")),
        // `type Name = ...` and `export type Name = ...`.
        "type" => {
            (before.is_empty() || before == "export")
                && after
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_alphabetic() || ch == '_')
        }
        "export" => before.is_empty() && after.starts_with("type "),
        _ => false,
    }
}

/// The identifier at a column, where it starts, and the identifier before a
/// `.` or `:` in front of it (`Base` in `Base.Twice`).
fn word_and_qualifier(line: &str, column: usize) -> Option<(String, usize, Option<String>)> {
    let chars: Vec<char> = line.chars().collect();
    let mut at = column.checked_sub(1)?;
    // Just past the end of a word still counts as on it.
    if !chars.get(at).copied().is_some_and(is_word) {
        at = at.checked_sub(1)?;
        if !chars.get(at).copied().is_some_and(is_word) {
            return None;
        }
    }
    let mut start = at;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = at + 1;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    let word: String = chars[start..end].iter().collect();
    if word.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let mut qualifier = None;
    let sep = if start >= 1 {
        Some(chars[start - 1])
    } else {
        None
    };
    let is_member_sep = match sep {
        Some('.') => start < 2 || chars[start - 2] != '.',
        Some(':') => {
            // `::` is a Luau type cast (`val::Position`), never a method call.
            // A single `:` is a method call (`other:Get()`) only when followed by
            // Luau call arguments (`(`, `{`, string literal); otherwise (`pos:Position`,
            // `var x:Position`, `{ x:Position }`) it is a type annotation colon.
            let is_double_colon = start >= 2 && chars[start - 2] == ':';
            let after_word = chars[end..].iter().copied().find(|ch| !ch.is_whitespace());
            !is_double_colon && matches!(after_word, Some('(' | '{' | '"' | '\'' | '['))
        }
        _ => false,
    };
    if is_member_sep && start >= 2 && is_word(chars[start - 2]) {
        let stop = start - 1;
        let mut from = stop;
        while from > 0 && is_word(chars[from - 1]) {
            from -= 1;
        }
        // `a.b.c`: the qualifier of `c` is not a plain name.
        if from == 0 || !matches!(chars[from - 1], '.' | ':') {
            qualifier = Some(chars[from..stop].iter().collect());
        }
    } else if is_member_sep && start >= 1 {
        // `).name`, `].name`: a member of something that is not a name.
        qualifier = Some(String::new());
    }
    Some((word, start + 1, qualifier))
}

fn class_name(schema: &ClassSchema) -> &str {
    schema.class_name.as_deref().unwrap_or(&schema.name)
}

/// The line a member of a class is declared on.
fn member_line(schema: &ClassSchema, name: &str) -> Option<usize> {
    schema
        .methods
        .iter()
        .find(|method| method.name == name)
        .map(|method| method.line)
        .or_else(|| {
            schema
                .fields
                .iter()
                .find(|field| field.name == name)
                .map(|field| field.line)
        })
        .or_else(|| {
            schema
                .signals
                .iter()
                .find(|signal| signal.name == name)
                .map(|signal| signal.line)
        })
}

/// Which characters of a line are code (not comment or string content).
fn code_mask(line: &str) -> Vec<bool> {
    let chars: Vec<char> = line.chars().collect();
    let mut mask = vec![true; chars.len()];
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            mask[i] = false;
            if c == '\\' && i + 1 < chars.len() {
                mask[i + 1] = false;
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
        } else if c == '-' && chars.get(i + 1) == Some(&'-') {
            for item in &mut mask[i..] {
                *item = false;
            }
            break;
        } else if matches!(c, '"' | '\'' | '`') {
            quote = Some(c);
            mask[i] = false;
            i += 1;
        } else {
            i += 1;
        }
    }
    mask
}

fn keyword(name: &str) -> bool {
    matches!(
        name,
        "and"
            | "break"
            | "className"
            | "const"
            | "continue"
            | "do"
            | "else"
            | "elseif"
            | "end"
            | "export"
            | "extends"
            | "false"
            | "for"
            | "from"
            | "func"
            | "function"
            | "has"
            | "if"
            | "implements"
            | "in"
            | "interface"
            | "is"
            | "local"
            | "nil"
            | "not"
            | "on"
            | "or"
            | "override"
            | "package"
            | "private"
            | "reactive"
            | "repeat"
            | "requires"
            | "return"
            | "self"
            | "service"
            | "signal"
            | "static"
            | "struct"
            | "super"
            | "then"
            | "true"
            | "type"
            | "typeof"
            | "until"
            | "use"
            | "var"
            | "while"
    )
}

/// The package aliases a `.mint` file declares in its `package` header lines:
/// `package A, B` and the block form `package { A, B, }`.
pub(super) fn package_aliases(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut collect = |code: &str| {
        for piece in code.split(|ch: char| !is_word(ch)) {
            if piece.is_empty() || !piece.chars().all(is_word) {
                continue;
            }
            if piece.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
                continue;
            }
            if !names.iter().any(|known| known == piece) {
                names.push(piece.to_owned());
            }
        }
    };
    let mut in_block = false;
    for raw in text.lines() {
        let code = raw.split("--").next().unwrap_or(raw).trim();
        if in_block {
            match code.split_once('}') {
                Some((inside, _)) => {
                    collect(inside);
                    in_block = false;
                }
                None => collect(code),
            }
            continue;
        }
        let Some(rest) = code
            .strip_prefix("package")
            .filter(|rest| rest.starts_with([' ', '\t', '{']))
            .map(str::trim_start)
        else {
            continue;
        };
        if let Some(block) = rest.strip_prefix('{') {
            match block.split_once('}') {
                Some((inside, _)) => collect(inside),
                None => {
                    collect(block);
                    in_block = true;
                }
            }
        } else {
            collect(rest);
        }
    }
    names
}

/// What the semantic token provider may colour: the project's named types,
/// the packages of the open file, and its own members.
pub(super) struct SemanticInfo {
    /// `(name, legend token type)`.
    pub(super) types: Vec<(String, &'static str)>,
    pub(super) packages: Vec<String>,
    /// `(name, legend token type)`.
    pub(super) members: Vec<(String, &'static str)>,
}

/// The line of the type/class declaration in a source (`className`, `name`,
/// `struct`, `enum`, `interface`), else line 1.
fn class_line(text: &str) -> usize {
    text.lines()
        .position(|line| {
            let code = line.split("--").next().unwrap_or("").trim_start();
            let first = code.split_whitespace().next().unwrap_or("");
            matches!(
                first,
                "className" | "name" | "struct" | "enum" | "interface"
            )
        })
        .map_or(1, |at| at + 1)
}

impl Server {
    pub(super) fn at(&self, params: &Value) -> Option<At> {
        let uri = params["textDocument"]["uri"].as_str()?;
        let document = self.documents.get(uri)?;
        let root = document.root.clone()?;
        let original = mint_core::paths::normalise_text(&document.text);
        let canonical = super::syntax::canonicalize(&root, &document.path, &original);
        let line = usize::try_from(params["position"]["line"].as_u64()?).ok()?;
        let character = params["position"]["character"].as_u64()?;
        let starts = text::line_starts(&original);
        let content = text::line_text(&original, &starts, line);
        let original_column = text::column(content, character, self.encoding);
        let column = match &canonical.map {
            Some(map) => {
                map.canonical_position(&canonical.text, line + 1, original_column)
                    .1
            }
            None => original_column,
        };
        Some(At {
            root,
            path: document.path.clone(),
            text: canonical.text,
            original_text: original,
            map: canonical.map,
            line: line + 1,
            column,
        })
    }

    /// The URI the editor knows a file by.
    pub(super) fn uri_of(&self, path: &Path) -> String {
        match self.open_document(path) {
            Some((uri, _)) => uri.clone(),
            None => text::path_to_uri(path),
        }
    }

    /// The range of `name` where it is written as a whole word on a 1-based
    /// line of `text`.
    pub(super) fn find_name(&self, text: &str, line: usize, name: &str) -> Option<Value> {
        let (at, end) = name_columns(text, line, name)?;
        let starts = text::line_starts(text);
        let content = text::line_text(text, &starts, line - 1);
        Some(json!({
            "start": text::position(line - 1, text::character(content, at, self.encoding)),
            "end": text::position(line - 1, text::character(content, end, self.encoding)),
        }))
    }

    /// Map canonical scalar columns on a line back to an LSP range in the
    /// author's syntax.
    pub(super) fn mapped_range(
        &self,
        map: Option<&mint_core::syntax::SyntaxMap>,
        canonical: &str,
        original: &str,
        line: usize,
        start: usize,
        end: usize,
    ) -> Value {
        let (line, start, end) = match map {
            Some(map) => {
                let (first_line, start) = map.original_position(canonical, line, start);
                let (_, end) = map.original_position(canonical, line, end);
                (first_line, start, end)
            }
            None => (line, start, end),
        };
        let starts = text::line_starts(original);
        let content = text::line_text(original, &starts, line.saturating_sub(1));
        json!({
            "start": text::position(line.saturating_sub(1), text::character(content, start, self.encoding)),
            "end": text::position(line.saturating_sub(1), text::character(content, end, self.encoding)),
        })
    }

    /// A range on a canonical line, mapped back to the author's syntax.
    pub(super) fn range_at(&self, at: &At, line: usize, start: usize, end: usize) -> Value {
        self.mapped_range(at.map.as_ref(), &at.text, &at.original_text, line, start, end)
    }

    /// The range of `name` in an index entry, mapped to the author's syntax.
    fn find_name_entry(&self, entry: &Entry, line: usize, name: &str) -> Option<Value> {
        let (start, end) = name_columns(&entry.text, line, name)?;
        Some(self.mapped_range(
            entry.map.as_ref(),
            &entry.text,
            &entry.original_text,
            line,
            start,
            end,
        ))
    }

    /// The range of `name` on a line; the line without its indentation when
    /// the name is not on it.
    fn name_range(&self, text: &str, line: usize, name: &str) -> Value {
        if let Some(range) = self.find_name(text, line, name) {
            return range;
        }
        let starts = text::line_starts(text);
        let content = text::line_text(text, &starts, line.saturating_sub(1));
        let indent = content.chars().take_while(|ch| ch.is_whitespace()).count();
        let end = content.trim_end().chars().count().max(indent);
        json!({
            "start": text::position(line.saturating_sub(1), text::character(content, indent + 1, self.encoding)),
            "end": text::position(line.saturating_sub(1), text::character(content, end + 1, self.encoding)),
        })
    }

    /// The schema of an open document: from the last check when the text is
    /// the text that was checked, else recovered from the buffer as it is.
    pub(super) fn schema_of(&self, root: &Path, path: &Path, text: &str) -> ClassSchema {
        let checked = self
            .projects
            .get(root)
            .and_then(|project| project.last.as_ref())
            .and_then(|check| check.sources.iter().find(|source| source.path == path))
            .filter(|source| source.text == text);
        match checked {
            Some(source) => source.schema.clone(),
            None => mint_core::salvage::parse_schema(
                text,
                &mint_core::paths::display_path(path),
                mint_core::config::Side::Shared,
            ),
        }
    }

    pub(super) fn document_symbols(&mut self, params: &Value) -> Value {
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return Value::Null;
        };
        let Some(document) = self.documents.get(uri) else {
            return Value::Null;
        };
        let original = mint_core::paths::normalise_text(&document.text);
        let path = document.path.clone();
        let root = document.root.clone().unwrap_or_default();
        let canonical = super::syntax::canonicalize(&root, &path, &original);
        let text = canonical.text;
        let schema = self.schema_of(&root, &path, &text);
        let lines = text.lines().count().max(1);
        let symbol = |name: &str,
                      select_name: &str,
                      detail: Option<String>,
                      kind: u8,
                      line: usize|
         -> Value {
            let line = line.clamp(1, lines);
            let selection = match name_columns(&text, line, select_name) {
                Some((start, end)) => self.mapped_range(
                    canonical.map.as_ref(),
                    &text,
                    &original,
                    line,
                    start,
                    end,
                ),
                None => self.name_range(&text, line, select_name),
            };
            let mut whole = self.mapped_range(
                canonical.map.as_ref(),
                &text,
                &original,
                line,
                1,
                text.lines()
                    .nth(line.saturating_sub(1))
                    .map_or(1, |line| line.chars().count() + 1),
            );
            // The symbol's range must contain its selection range.
            whole["start"]["character"] = json!(0);
            let mut value =
                json!({"name": name, "kind": kind, "range": whole, "selectionRange": selection});
            if let Some(detail) = detail {
                value["detail"] = json!(detail);
            }
            value
        };
        let field_kind = if schema.file_kind.as_deref() == Some("enum") {
            ENUM_MEMBER
        } else {
            FIELD
        };
        let mut children = Vec::new();
        let mut seen_line_name = BTreeSet::new();
        for field in &schema.fields {
            let mut detail = field
                .type_name
                .clone()
                .or_else(|| field.inferred_type.clone());
            if field.annotations.iter().any(|name| name == "replicated") {
                detail = Some(
                    format!("@replicated {}", detail.unwrap_or_default())
                        .trim_end()
                        .to_owned(),
                );
            }
            seen_line_name.insert((field.line, field.name.clone()));
            children.push((
                field.line,
                symbol(&field.name, &field.name, detail, field_kind, field.line),
            ));
        }
        for method in &schema.methods {
            let params: Vec<String> = method
                .params
                .iter()
                .map(|param| match &param.type_name {
                    Some(type_name) => format!("{}: {type_name}", param.name),
                    None => param.name.clone(),
                })
                .collect();
            let mut detail = format!("({})", params.join(", "));
            if let Some(returns) = &method.returns {
                detail.push_str(": ");
                detail.push_str(returns);
            }
            let kind = if matches!(method.kind, MethodKind::Static) {
                FUNCTION
            } else {
                METHOD
            };
            seen_line_name.insert((method.line, method.name.clone()));
            children.push((
                method.line,
                symbol(&method.name, &method.name, Some(detail), kind, method.line),
            ));
        }
        for signal in &schema.signals {
            let params: Vec<String> = signal
                .params
                .iter()
                .map(|param| param.name.clone())
                .collect();
            seen_line_name.insert((signal.line, signal.name.clone()));
            children.push((
                signal.line,
                symbol(
                    &signal.name,
                    &signal.name,
                    Some(format!("signal({})", params.join(", "))),
                    EVENT,
                    signal.line,
                ),
            ));
        }
        for on in &schema.ons {
            let params: Vec<String> = on.params.iter().map(|param| param.name.clone()).collect();
            let label = format!("on {}", on.target);
            if seen_line_name.insert((on.line, label.clone())) {
                children.push((
                    on.line,
                    symbol(
                        &label,
                        &on.target,
                        Some(format!("on({})", params.join(", "))),
                        EVENT,
                        on.line,
                    ),
                ));
            }
        }
        for req in &schema.requirements {
            if seen_line_name.insert((req.line, req.name.clone())) {
                let (kind, detail) = match req.kind {
                    RequirementKind::Var => (
                        FIELD,
                        match &req.type_name {
                            Some(ty) => format!("requires var: {ty}"),
                            None => "requires var".into(),
                        },
                    ),
                    RequirementKind::Func => {
                        let params: Vec<String> = req
                            .params
                            .iter()
                            .map(|p| match &p.type_name {
                                Some(ty) => format!("{}: {ty}", p.name),
                                None => p.name.clone(),
                            })
                            .collect();
                        let mut d = format!("requires func({})", params.join(", "));
                        if let Some(ret) = &req.returns {
                            d.push_str(": ");
                            d.push_str(ret);
                        }
                        (METHOD, d)
                    }
                };
                children.push((
                    req.line,
                    symbol(&req.name, &req.name, Some(detail), kind, req.line),
                ));
            }
        }
        for (decl_line, decl_name, decl_kind, decl_detail, _) in scan_top_level_decls(&text) {
            if seen_line_name.insert((decl_line, decl_name.clone())) {
                children.push((
                    decl_line,
                    symbol(
                        &decl_name,
                        &decl_name,
                        Some(decl_detail),
                        decl_kind,
                        decl_line,
                    ),
                ));
            }
        }
        children.sort_by_key(|(line, _)| *line);
        let name = class_name(&schema).to_owned();
        let kind = match schema.file_kind.as_deref() {
            Some("interface") => INTERFACE,
            Some("enum") => ENUM,
            Some("struct") => STRUCT,
            _ => CLASS,
        };
        let header = class_line(&text);
        let last = original.lines().last().unwrap_or("");
        let original_lines = original.lines().count().max(1);
        let mut class = json!({
            "name": if name.is_empty() { "(unnamed)" } else { name.as_str() },
            "kind": kind,
            "range": {
                "start": text::position(0, 0),
                "end": text::position(original_lines - 1, text::character(last, last.chars().count() + 1, self.encoding)),
            },
            "selectionRange": match name_columns(&text, header, &name) {
                Some((start, end)) => self.mapped_range(canonical.map.as_ref(), &text, &original, header, start, end),
                None => self.name_range(&text, header, &name),
            },
            "children": children.into_iter().map(|(_, child)| child).collect::<Vec<_>>(),
        });
        if !schema.parent.is_empty() && schema.parent != "Object" {
            class["detail"] = json!(format!("extends {}", schema.parent));
        }
        json!([class])
    }

    /// The project's classes as they are now. A file that is open and has
    /// moved on from the text the index was built from is indexed again from
    /// the buffer, so a location is never a line of an older text. When the
    /// latest check failed before indexing `sources`, `check.inputs` and open
    /// project buffers supply the current files without falling back to stale
    /// `project.compiled` names.
    /// The project index, rebuilt only when the check or the open documents
    /// of the project change. An open buffer at the cursor that the check has
    /// not indexed yet is added for this request only.
    fn index(&self, check: Option<Arc<Check>>, at: &At) -> Arc<Vec<Entry>> {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        let mut open: Vec<(&PathBuf, &str)> = self
            .documents
            .values()
            .filter(|document| document.root.as_deref() == Some(at.root.as_path()))
            .map(|document| (&document.path, document.text.as_str()))
            .collect();
        open.sort_by(|left, right| left.0.cmp(right.0));
        for (path, text) in &open {
            path.hash(&mut hasher);
            text.hash(&mut hasher);
        }
        let open = hasher.finish();
        let cached = {
            let cache = self.index_cache.borrow();
            cache.get(&at.root).and_then(|cached| {
                let same_check = match (&cached.check, &check) {
                    (Some(known), Some(current)) => Arc::ptr_eq(known, current),
                    (None, None) => true,
                    _ => false,
                };
                (same_check && cached.open == open).then(|| cached.entries.clone())
            })
        };
        let entries = match cached {
            Some(entries) => entries,
            None => {
                let entries = Arc::new(self.build_index(check.as_deref(), at));
                self.index_cache.borrow_mut().insert(
                    at.root.clone(),
                    CachedIndex {
                        check,
                        open,
                        entries: entries.clone(),
                    },
                );
                entries
            }
        };
        if entries.iter().any(|entry| entry.path == at.path) {
            return entries;
        }
        let mut with_at = (*entries).clone();
        with_at.push(Self::entry_at(at));
        Arc::new(with_at)
    }

    fn entry_at(at: &At) -> Entry {
        Entry {
            schema: mint_core::salvage::parse_schema(
                &at.text,
                &mint_core::paths::display_path(&at.path),
                mint_core::config::Side::Shared,
            ),
            path: at.path.clone(),
            text: at.text.clone(),
            original_text: at.original_text.clone(),
            map: at.map.clone(),
        }
    }

    fn build_index(&self, check: Option<&Check>, at: &At) -> Vec<Entry> {
        let mut entries = Vec::new();
        if let Some(check) = check {
            if !check.sources.is_empty() {
                for source in &check.sources {
                    let current = self.open_document(&source.path).map(|(_, document)| {
                        let original = mint_core::paths::normalise_text(&document.text);
                        let canonical =
                            super::syntax::canonicalize(&at.root, &source.path, &original);
                        (original, canonical)
                    });
                    let current = current.filter(|(_, canonical)| canonical.text != source.text);
                    match current {
                        Some((original, canonical)) => entries.push(Entry {
                            schema: mint_core::salvage::parse_schema(
                                &canonical.text,
                                &mint_core::paths::display_path(&source.path),
                                source.schema.side,
                            ),
                            path: source.path.clone(),
                            text: canonical.text,
                            original_text: original,
                            map: canonical.map,
                        }),
                        None => {
                            let (original, map) = super::syntax::original_for(
                                &at.root,
                                &source.path,
                                &source.text,
                            );
                            entries.push(Entry {
                                path: source.path.clone(),
                                schema: source.schema.clone(),
                                text: source.text.clone(),
                                original_text: original,
                                map,
                            })
                        }
                    }
                }
            } else {
                for (path, input_text) in &check.inputs {
                    let (text, original, map) = match self.open_document(path) {
                        Some((_, document)) => {
                            let original = mint_core::paths::normalise_text(&document.text);
                            let canonical =
                                super::syntax::canonicalize(&at.root, path, &original);
                            (canonical.text, original, canonical.map)
                        }
                        None => {
                            let (original, map) =
                                super::syntax::original_for(&at.root, path, input_text);
                            (input_text.clone(), original, map)
                        }
                    };
                    entries.push(Entry {
                        schema: mint_core::salvage::parse_schema(
                            &text,
                            &mint_core::paths::display_path(path),
                            mint_core::config::Side::Shared,
                        ),
                        path: path.clone(),
                        text,
                        original_text: original,
                        map,
                    });
                }
            }
        }
        // Any open buffer in this project that the check has not indexed yet.
        for document in self.documents.values() {
            if document.root.as_deref() == Some(&at.root)
                && !entries.iter().any(|entry| entry.path == document.path)
            {
                let original = mint_core::paths::normalise_text(&document.text);
                let canonical =
                    super::syntax::canonicalize(&at.root, &document.path, &original);
                entries.push(Entry {
                    schema: mint_core::salvage::parse_schema(
                        &canonical.text,
                        &mint_core::paths::display_path(&document.path),
                        mint_core::config::Side::Shared,
                    ),
                    path: document.path.clone(),
                    text: canonical.text,
                    original_text: original,
                    map: canonical.map,
                });
            }
        }
        entries
    }

    /// Where a `package` alias declared by the open file points: the module
    /// its generated `require(...)` loads (`mint-packages.json` `$path`), or
    /// the mapping entry when that file is missing.
    fn package_definition(&self, at: &At, own: &Entry, alias: &str) -> Option<Value> {
        if !package_aliases(&own.text).iter().any(|name| name == alias) {
            return None;
        }
        let mapping = mint_core::packages::Mapping::load(&at.root).ok().flatten();
        if let Some(entry) = mapping
            .as_ref()
            .and_then(|mapping| mapping.entries.get(alias))
        {
            let path = at.root.join(&entry.path);
            if path.is_file() {
                return Some(json!({
                    "uri": self.uri_of(&path),
                    "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}},
                }));
            }
        }
        let mapping_path = at.root.join(mint_core::packages::MAPPING_FILE_NAME);
        let text = std::fs::read_to_string(&mapping_path).ok()?;
        let needle = format!("\"{alias}\"");
        let line = text.lines().position(|line| line.contains(&needle))?;
        let content = text.lines().nth(line)?;
        let column = content.find(&needle)?;
        Some(json!({
            "uri": self.uri_of(&mapping_path),
            "range": {
                "start": text::position(line, text::character(content, column + 2, self.encoding)),
                "end": text::position(line, text::character(content, column + 2 + alias.chars().count(), self.encoding)),
            },
        }))
    }

    /// Where a member of a `package` alias is declared in its module file:
    /// `function Alias.member(`, `function Alias:member(` or `Alias.member =`.
    /// Both engines use it, so `Alias.member` jumps into the package source
    /// even when the in-process engine holds only generated modules.
    fn package_member_definition(
        &self,
        at: &At,
        own: &Entry,
        alias: &str,
        member: &str,
    ) -> Option<Value> {
        if !package_aliases(&own.text).iter().any(|name| name == alias) {
            return None;
        }
        let mapping = mint_core::packages::Mapping::load(&at.root)
            .ok()
            .flatten()?;
        let entry = mapping.entries.get(alias)?;
        let path = at.root.join(&entry.path);
        let text = std::fs::read_to_string(&path).ok()?;
        let needles = [format!("{alias}.{member}"), format!("{alias}:{member}")];
        for (number, raw) in text.lines().enumerate() {
            let code = raw.split("--").next().unwrap_or(raw);
            for needle in &needles {
                let mut from = 0;
                while let Some(offset) = code[from..].find(needle.as_str()) {
                    let start = from + offset;
                    let end = start + needle.len();
                    let before = code[..start].trim_end();
                    let after = &code[end..];
                    let word_end = after.chars().next().is_none_or(|ch| !is_word(ch));
                    let declares = before.strip_suffix("function").is_some_and(|rest| {
                        rest.is_empty()
                            || rest
                                .chars()
                                .last()
                                .is_some_and(|ch| ch.is_whitespace() || ch == ';')
                    });
                    let assigns = !before.ends_with('.')
                        && !before.ends_with(':')
                        && after.trim_start().starts_with('=')
                        && !after.trim_start().starts_with("==");
                    if word_end && (declares || assigns) {
                        let begin = code[..start].chars().count() + alias.chars().count() + 1;
                        return Some(json!({
                            "uri": self.uri_of(&path),
                            "range": {
                                "start": text::position(
                                    number,
                                    text::character(raw, begin + 1, self.encoding),
                                ),
                                "end": text::position(
                                    number,
                                    text::character(
                                        raw,
                                        begin + 1 + member.chars().count(),
                                        self.encoding,
                                    ),
                                ),
                            },
                        }));
                    }
                    from = end;
                }
            }
        }
        None
    }

    /// What the semantic token provider can colour for an open document.
    pub(super) fn semantic_info(&self, at: &At) -> SemanticInfo {
        let check = self
            .projects
            .get(&at.root)
            .and_then(|project| project.last.as_ref().or(project.compiled.as_ref()).cloned());
        let index = self.index(check, at);
        let mut types: Vec<(String, &'static str)> = Vec::new();
        for entry in index.iter() {
            let (name, kind) = match entry.schema.file_kind.as_deref() {
                Some("enum") => (entry.schema.name.as_str(), "enum"),
                Some("struct") => (entry.schema.name.as_str(), "struct"),
                Some("interface") => (entry.schema.name.as_str(), "interface"),
                _ => (class_name(&entry.schema), "class"),
            };
            if !name.is_empty() && !types.iter().any(|(known, _)| known == name) {
                types.push((name.to_owned(), kind));
            }
        }
        let own = index.iter().find(|entry| entry.path == at.path);
        let packages = own
            .map(|entry| package_aliases(&entry.text))
            .unwrap_or_default();
        let mut members: Vec<(String, &'static str)> = Vec::new();
        let mut add = |name: &str, kind: &'static str| {
            if !name.is_empty() && !members.iter().any(|(known, _)| known == name) {
                members.push((name.to_owned(), kind));
            }
        };
        if let Some(own) = own {
            let enum_file = own.schema.file_kind.as_deref() == Some("enum");
            for field in &own.schema.fields {
                add(
                    &field.name,
                    if enum_file { "enumMember" } else { "property" },
                );
            }
            for method in &own.schema.methods {
                add(&method.name, "method");
            }
            for signal in &own.schema.signals {
                add(&signal.name, "event");
            }
        }
        SemanticInfo {
            types,
            packages,
            members,
        }
    }

    /// What Mint's own index says a name refers to. `.0` is certain (a class
    /// name, `Class.member`, `self.member`); `.1` is a member of this class
    /// with the bare name, which a local variable may shadow, so luau-lsp is
    /// asked first.
    fn mint_definition(&self, at: &At) -> (Option<Value>, Option<Value>) {
        let starts = text::line_starts(&at.text);
        let content = text::line_text(&at.text, &starts, at.line - 1);
        let Some((word, _, qualifier)) = word_and_qualifier(content, at.column) else {
            return (None, None);
        };
        let check = self
            .projects
            .get(&at.root)
            .and_then(|project| project.last.as_ref().or(project.compiled.as_ref()).cloned());
        let index = self.index(check, at);
        // Only files declaring an explicit class/enum/struct/interface name are
        // addressable across files; unnamed files (such as `Sub/init.mint`)
        // must never hijack local variables of the same stem.
        let class_named = |name: &str| {
            index
                .iter()
                .find(|entry| entry.schema.class_name.as_deref() == Some(name))
        };
        // A member of a class, an owned delegate, or one of its parents.
        let member_of = |class: &Entry, name: &str| -> Option<Value> {
            let mut current = class;
            // A parent chain is short; the bound only guards a cycle the
            // build would have rejected.
            for _ in 0..64 {
                if let Some(line) = member_line(&current.schema, name) {
                    // If `line` is a `has ... := TargetClass... delegates ...` line,
                    // jump to the method's real declaration in `TargetClass` instead of `has`.
                    if let Some(raw_line) = current.text.lines().nth(line.saturating_sub(1))
                        && let Some((_, target_cls, delegates)) = parse_has_line_info(raw_line)
                        && delegates.contains(&name)
                        && let Some(target_entry) = class_named(target_cls)
                    {
                        current = target_entry;
                        continue;
                    }
                    return Some(self.location(current, line, name));
                }
                if current.schema.parent.is_empty() {
                    return None;
                }
                current = class_named(&current.schema.parent)?;
            }
            None
        };
        let own = index.iter().find(|entry| entry.path == at.path);
        let code_line = content.split("--").next().unwrap_or(content).trim();

        // `has field := TargetClass.new(...) delegates Method`: jump to `TargetClass.Method`.
        if let Some((_, target_cls, delegates)) = parse_has_line_info(code_line)
            && qualifier.is_none()
            && delegates.contains(&word.as_str())
            && let Some(target_entry) = class_named(target_cls)
        {
            return (member_of(target_entry, &word), None);
        }

        // `override func Method(...)`: jump to the parent class's `func Method`.
        if qualifier.is_none()
            && let Some(after_override) = code_line
                .strip_prefix("override")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
                .and_then(|s| {
                    s.strip_prefix("func")
                        .filter(|r| r.starts_with([' ', '\t']))
                })
                .map(str::trim_start)
        {
            let mname: String = after_override
                .chars()
                .take_while(|ch| is_word(*ch))
                .collect();
            if mname == word
                && let Some(own) = own
                && !own.schema.parent.is_empty()
                && let Some(parent) = class_named(&own.schema.parent)
            {
                return (member_of(parent, &word), None);
            }
        }

        // Lookup owned `has <field> := <TargetClass>...` target class on `own`.
        let owned_target = |field_name: &str| -> Option<&Entry> {
            let own = own?;
            for raw in own.text.lines() {
                if let Some((fname, target_cls, _)) = parse_has_line_info(raw)
                    && fname == field_name
                {
                    return class_named(target_cls);
                }
            }
            None
        };

        match qualifier.as_deref() {
            None => {
                if word == "super"
                    && let Some(own) = own
                    && !own.schema.parent.is_empty()
                    && let Some(parent) = class_named(&own.schema.parent)
                {
                    return (
                        Some(self.location(
                            parent,
                            class_line(&parent.text),
                            &parent.schema.parent,
                        )),
                        None,
                    );
                }
                if let Some(own) = own
                    && let Some(location) = self.package_definition(at, own, &word)
                {
                    return (Some(location), None);
                }
                if let Some(class) = class_named(&word) {
                    return (
                        Some(self.location(class, class_line(&class.text), &word)),
                        None,
                    );
                }
                // `on Signal()` / `on inv.Updated()` header lines do not map as locals in luau-lsp.
                if code_line
                    .strip_prefix("on")
                    .is_some_and(|s| s.starts_with([' ', '\t']))
                    && let Some(own) = own
                    && let Some(loc) = member_of(own, &word)
                {
                    return (Some(loc), None);
                }
                // Top-level file-local `type`, `export type`, `const`, `local` in `own`.
                let local_decl = own.and_then(|own| {
                    scan_top_level_decls(&own.text)
                        .into_iter()
                        .find(|(dline, dname, _, _, tag)| {
                            dname == &word
                                && (*dline != at.line)
                                && (*tag == "type" || *dline < at.line)
                        })
                        .map(|(dline, _, _, _, _)| self.location(own, dline, &word))
                });
                (
                    None,
                    local_decl.or_else(|| own.and_then(|own| member_of(own, &word))),
                )
            }
            Some("self") => (own.and_then(|own| member_of(own, &word)), None),
            Some("super") => (
                own.and_then(|own| {
                    if own.schema.parent.is_empty() {
                        None
                    } else {
                        class_named(&own.schema.parent).and_then(|parent| member_of(parent, &word))
                    }
                }),
                None,
            ),
            Some(qualifier) => {
                if class_named(qualifier).is_none()
                    && owned_target(qualifier).is_none()
                    && let Some(own) = own
                    && let Some(location) =
                        self.package_member_definition(at, own, qualifier, &word)
                {
                    return (Some(location), None);
                }
                (
                    class_named(qualifier)
                        .or_else(|| owned_target(qualifier))
                        .and_then(|class| {
                            member_of(class, &word).or_else(|| {
                                // `new`, `is` and `cast` are generated on the class
                                // table; point at the class declaration instead.
                                matches!(word.as_str(), "new" | "is" | "cast")
                                    .then(|| {
                                        let name = class_name(&class.schema);
                                        (!name.is_empty()).then(|| {
                                            self.location(class, class_line(&class.text), name)
                                        })
                                    })
                                    .flatten()
                            })
                        }),
                    None,
                )
            }
        }
    }

    fn location(&self, entry: &Entry, line: usize, name: &str) -> Value {
        let range = self
            .find_name_entry(entry, line, name)
            .unwrap_or_else(|| self.name_range(&entry.text, line, name));
        json!({"uri": self.uri_of(&entry.path), "range": range})
    }

    /// Send a request about a source position to luau-lsp. `Err` when the
    /// position has no place in the generated code, or luau-lsp is not in
    /// step with the document.
    fn forward(
        &mut self,
        id: &Value,
        method: &str,
        kind: Kind,
        at: &At,
        fallback: Option<Value>,
    ) -> Result<(), Option<Value>> {
        let Some(project) = self.projects.get_mut(&at.root) else {
            return Err(fallback);
        };
        let proxy = &mut project.luau;
        if !proxy.is_ready() {
            return Err(fallback);
        }
        let Some(check) = proxy.check().cloned() else {
            return Err(fallback);
        };
        let Some(source) = check.sources.iter().find(|source| source.path == at.path) else {
            return Err(fallback);
        };
        // The answer is about the text that was compiled; if the document has
        // moved on, positions no longer correspond.
        if source.text != at.text || !proxy.holds(&source.output) {
            return Err(fallback);
        }
        let (Some(map), Some(generated)) = (
            check.map(&source.output),
            check
                .output(&source.output)
                .and_then(|bytes| std::str::from_utf8(bytes).ok()),
        ) else {
            return Err(fallback);
        };
        let pair = Pair::new(&map, &source.text, generated);
        let Some((line, column)) = pair
            .to_generated(at.line, at.column)
            .or_else(|| pair.parameter_to_generated(at.line, at.column))
        else {
            return Err(fallback);
        };
        proxy.forward(
            method,
            &source.output,
            line,
            column,
            pair.generated_line(line),
            Pending::new(
                id.clone(),
                kind,
                check.clone(),
                source.output.clone(),
                fallback,
                word_and_qualifier(pair.source_line(at.line), at.column)
                    .map(|(word, _, _)| word)
                    .unwrap_or_default(),
            ),
        );
        Ok(())
    }

    pub(super) fn definition(&mut self, id: &Value, params: &Value) -> Option<Value> {
        let Some(at) = self.at(params) else {
            return Some(rpc::response(id, Value::Null));
        };
        let (certain, member) = self.mint_definition(&at);
        if let Some(location) = certain {
            return Some(rpc::response(id, location));
        }
        #[cfg(feature = "internal-luau")]
        if self.options.internal_engine {
            let starts = text::line_starts(&at.text);
            let content = text::line_text(&at.text, &starts, at.line - 1);
            let found = word_and_qualifier(content, at.column)
                .and_then(|(word, _, _)| self.internal_definition(&at, &word));
            let answer = found.or(member);
            return Some(rpc::response(id, answer.unwrap_or(Value::Null)));
        }
        match self.forward(id, "textDocument/definition", Kind::Definition, &at, member) {
            Ok(()) => None,
            Err(fallback) => Some(rpc::response(id, fallback.unwrap_or(Value::Null))),
        }
    }

    /// A class/struct/enum/interface declaration at the cursor and the
    /// project's files: only names that resolve to a type declaration are
    /// renamed or listed by references. Members need type-aware resolution
    /// and are deliberately left unsupported.
    fn class_target(&self, at: &At) -> Option<(String, Value, String, Arc<Vec<Entry>>)> {
        let starts = text::line_starts(&at.text);
        let content = text::line_text(&at.text, &starts, at.line - 1);
        let (word, _, qualifier) = word_and_qualifier(content, at.column)?;
        if qualifier.is_some() {
            return None;
        }
        let (certain, _) = self.mint_definition(at);
        let location = certain?;
        let uri = location["uri"].as_str()?.to_owned();
        let line = usize::try_from(location["range"]["start"]["line"].as_u64()?).ok()? + 1;
        let check = self
            .projects
            .get(&at.root)
            .and_then(|project| project.last.as_ref().or(project.compiled.as_ref()).cloned());
        let index = self.index(check, at);
        let entry = index
            .iter()
            .find(|entry| self.uri_of(&entry.path) == uri && class_line(&entry.text) == line)?;
        let declared = match entry.schema.file_kind.as_deref() {
            Some("enum" | "struct" | "interface") => entry.schema.name.as_str(),
            _ => entry.schema.class_name.as_deref()?,
        };
        if declared != word || class_name(&entry.schema) != word {
            return None;
        }
        let declaration = self.find_name_entry(entry, line, &word)?;
        Some((word, declaration, uri, index))
    }

    fn occurrences(&self, index: &[Entry], name: &str) -> Vec<(String, Value)> {
        let wanted: Vec<char> = name.chars().collect();
        let mut out = Vec::new();
        for entry in index {
            let uri = self.uri_of(&entry.path);
            for (line_index, line) in entry.text.lines().enumerate() {
                let chars: Vec<char> = line.chars().collect();
                let mask = code_mask(line);
                let mut at = 0;
                while at + wanted.len() <= chars.len() {
                    if mask[at]
                        && chars[at..].starts_with(&wanted)
                        && (at == 0 || !is_word(chars[at - 1]))
                        && !chars.get(at + wanted.len()).copied().is_some_and(is_word)
                    {
                        let range = self.mapped_range(
                            entry.map.as_ref(),
                            &entry.text,
                            &entry.original_text,
                            line_index + 1,
                            at + 1,
                            at + wanted.len() + 1,
                        );
                        out.push((uri.clone(), range));
                        at += wanted.len();
                    } else {
                        at += 1;
                    }
                }
            }
        }
        out
    }

    pub(super) fn references(&self, params: &Value) -> Value {
        let Some(at) = self.at(params) else {
            return Value::Null;
        };
        let include_declaration = params["context"]["includeDeclaration"]
            .as_bool()
            .unwrap_or(true);
        if let Some((name, declaration, uri, index)) = self.class_target(&at) {
            let locations: Vec<Value> = self
                .occurrences(&index, &name)
                .into_iter()
                .filter(|(entry_uri, range)| {
                    include_declaration || !(entry_uri == &uri && range == &declaration)
                })
                .map(|(uri, range)| json!({"uri": uri, "range": range}))
                .collect();
            return json!(locations);
        }
        #[cfg(feature = "internal-luau")]
        if self.options.internal_engine
            && let Some(refs) = self.internal_references_for(&at)
        {
            let super::luau::SymbolReferences {
                owner,
                declaration,
                uses,
            } = refs;
            let declaration = declaration.or_else(|| {
                let starts = text::line_starts(&at.text);
                let content = text::line_text(&at.text, &starts, at.line - 1);
                let (word, _, _) = word_and_qualifier(content, at.column)?;
                self.symbol_declaration(&at, owner.as_deref(), &word)
            });
            let mut all: Vec<(String, Value)> = Vec::new();
            if include_declaration && let Some(declaration) = declaration {
                all.push(declaration);
            }
            for (uri, range) in uses {
                if !all
                    .iter()
                    .any(|(known, other)| known == &uri && other == &range)
                {
                    all.push((uri, range));
                }
            }
            let locations: Vec<Value> = all
                .into_iter()
                .map(|(uri, range)| json!({"uri": uri, "range": range}))
                .collect();
            return json!(locations);
        }
        Value::Null
    }

    /// Highlights of the symbol under the cursor inside the current file: a
    /// class/struct/enum/interface name, and with `luauEngine: "internal"` a
    /// local, parameter or project member. Kind 3 marks the declaration (a
    /// write), kind 2 a read.
    pub(super) fn document_highlight(&self, params: &Value) -> Value {
        let Some(at) = self.at(params) else {
            return Value::Null;
        };
        let current_uri = self.uri_of(&at.path);
        let mut highlights: Vec<(Value, u32)> = Vec::new();
        let mut add = |uri: &str, range: Value, kind: u32| {
            if uri != current_uri {
                return;
            }
            if let Some((_, known)) = highlights.iter_mut().find(|(other, _)| *other == range) {
                *known = (*known).max(kind);
            } else {
                highlights.push((range, kind));
            }
        };
        if let Some((name, declaration, uri, index)) = self.class_target(&at) {
            for (entry_uri, range) in self.occurrences(&index, &name) {
                let kind = if entry_uri == uri && range == declaration {
                    3
                } else {
                    2
                };
                add(&entry_uri, range, kind);
            }
        } else {
            #[cfg(feature = "internal-luau")]
            if self.options.internal_engine
                && let Some(refs) = self.internal_references_for(&at)
            {
                let super::luau::SymbolReferences {
                    owner,
                    declaration,
                    uses,
                } = refs;
                let declaration = declaration.or_else(|| {
                    let starts = text::line_starts(&at.text);
                    let content = text::line_text(&at.text, &starts, at.line - 1);
                    let (word, _, _) = word_and_qualifier(content, at.column)?;
                    self.symbol_declaration(&at, owner.as_deref(), &word)
                });
                if let Some((uri, range)) = declaration {
                    add(&uri, range, 3);
                }
                for (uri, range) in uses {
                    add(&uri, range, 2);
                }
            }
        }
        if highlights.is_empty() {
            return Value::Null;
        }
        Value::Array(
            highlights
                .into_iter()
                .map(|(range, kind)| json!({"range": range, "kind": kind}))
                .collect(),
        )
    }

    /// References for the in-process engine: a local/parameter or member use,
    /// or a cursor on a class member declaration line (matched by class and
    /// member name).
    #[cfg(feature = "internal-luau")]
    fn internal_references_for(&self, at: &At) -> Option<super::luau::SymbolReferences> {
        if let Some(refs) = self.internal_symbol_references(at) {
            return Some(refs);
        }
        let starts = text::line_starts(&at.text);
        let content = text::line_text(&at.text, &starts, at.line - 1);
        let (word, _, _) = word_and_qualifier(content, at.column)?;
        let (class, declaration) = self.own_member_at(at, &word)?;
        let mut refs = self.internal_declaration_references(at, &class, &word)?;
        refs.declaration = Some(declaration);
        Some(refs)
    }

    /// The class name and declaration URI/range of a member declared on the
    /// cursor's line in the current file.
    #[cfg(feature = "internal-luau")]
    fn own_member_at(&self, at: &At, word: &str) -> Option<(String, (String, Value))> {
        let check = self
            .projects
            .get(&at.root)
            .and_then(|project| project.last.as_ref().or(project.compiled.as_ref()).cloned());
        let index = self.index(check, at);
        let own = index.iter().find(|entry| entry.path == at.path)?;
        if member_line(&own.schema, word) != Some(at.line) {
            return None;
        }
        let class = own
            .schema
            .class_name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| own.schema.name.clone());
        let location = self.location(own, at.line, word);
        Some((
            class,
            (
                location["uri"].as_str()?.to_owned(),
                location["range"].clone(),
            ),
        ))
    }

    /// The declaration URI and range of a member whose generated property
    /// location does not map back to `.mint` (class fields and methods are
    /// declared in the export type block). `owner` is the owning class name
    /// when the engine gave one; otherwise the current file's class is tried.
    #[cfg(feature = "internal-luau")]
    pub(super) fn symbol_declaration(
        &self,
        at: &At,
        owner: Option<&str>,
        word: &str,
    ) -> Option<(String, Value)> {
        let check = self
            .projects
            .get(&at.root)
            .and_then(|project| project.last.as_ref().or(project.compiled.as_ref()).cloned());
        let index = self.index(check, at);
        let from = |entry: &Entry| -> Option<(String, Value)> {
            let line = member_line(&entry.schema, word)?;
            let location = self.location(entry, line, word);
            Some((
                location["uri"].as_str()?.to_owned(),
                location["range"].clone(),
            ))
        };
        if let Some(owner) = owner
            && let Some(entry) = index.iter().find(|entry| {
                entry.schema.class_name.as_deref() == Some(owner) || entry.schema.name == owner
            })
            && let Some(found) = from(entry)
        {
            return Some(found);
        }
        let own = index.iter().find(|entry| entry.path == at.path)?;
        from(own)
    }

    pub(super) fn prepare_rename(&self, params: &Value) -> Option<Value> {
        let at = self.at(params)?;
        let starts = text::line_starts(&at.text);
        let content = text::line_text(&at.text, &starts, at.line - 1);
        let (word, start, _) = word_and_qualifier(content, at.column)?;
        let name = if let Some((name, _, _, _)) = self.class_target(&at) {
            name
        } else {
            #[cfg(feature = "internal-luau")]
            if self.options.internal_engine && self.internal_references_for(&at).is_some() {
                word
            } else {
                return None;
            }
            #[cfg(not(feature = "internal-luau"))]
            {
                let _ = word;
                return None;
            }
        };
        // `start` is the 1-based scalar column of the word in canonical text.
        let range = self.range_at(&at, at.line, start, start + name.chars().count());
        Some(json!({"range": range, "placeholder": name}))
    }

    pub(super) fn rename(&self, id: &Value, params: &Value) -> Value {
        let Some(at) = self.at(params) else {
            return rpc::response(id, Value::Null);
        };
        let Some(new_name) = params["newName"].as_str() else {
            return Value::Null;
        };
        let valid = !new_name.is_empty()
            && new_name.chars().all(is_word)
            && !new_name.starts_with(char::is_numeric)
            && !keyword(new_name);
        if !valid {
            return rpc::error(
                id,
                rpc::INVALID_PARAMS,
                format!("not a valid Mint name: {new_name}"),
            );
        }
        if let Some((name, _, _, index)) = self.class_target(&at) {
            let mut changes: std::collections::BTreeMap<String, Vec<Value>> = Default::default();
            for (uri, range) in self.occurrences(&index, &name) {
                changes
                    .entry(uri)
                    .or_default()
                    .push(json!({"range": range, "newText": new_name}));
            }
            for edits in changes.values_mut() {
                edits.sort_by(|a, b| {
                    let key = |edit: &Value| {
                        (
                            edit["range"]["start"]["line"].as_u64().unwrap_or(0),
                            edit["range"]["start"]["character"].as_u64().unwrap_or(0),
                        )
                    };
                    key(b).cmp(&key(a))
                });
            }
            return rpc::response(id, json!({"changes": changes}));
        }
        #[cfg(feature = "internal-luau")]
        if self.options.internal_engine
            && let Some(refs) = self.internal_references_for(&at)
        {
            let super::luau::SymbolReferences {
                owner,
                declaration,
                uses,
            } = refs;
            let declaration = declaration.or_else(|| {
                let starts = text::line_starts(&at.text);
                let content = text::line_text(&at.text, &starts, at.line - 1);
                let (word, _, _) = word_and_qualifier(content, at.column)?;
                self.symbol_declaration(&at, owner.as_deref(), &word)
            });
            let mut all: Vec<(String, Value)> = Vec::new();
            for (uri, range) in declaration.into_iter().chain(uses) {
                if !all
                    .iter()
                    .any(|(known, other)| known == &uri && other == &range)
                {
                    all.push((uri, range));
                }
            }
            let mut changes: std::collections::BTreeMap<String, Vec<Value>> = Default::default();
            for (uri, range) in all {
                changes
                    .entry(uri)
                    .or_default()
                    .push(json!({"range": range, "newText": new_name}));
            }
            for edits in changes.values_mut() {
                edits.sort_by(|a, b| {
                    let key = |edit: &Value| {
                        (
                            edit["range"]["start"]["line"].as_u64().unwrap_or(0),
                            edit["range"]["start"]["character"].as_u64().unwrap_or(0),
                        )
                    };
                    key(b).cmp(&key(a))
                });
            }
            return rpc::response(id, json!({"changes": changes}));
        }
        rpc::response(id, Value::Null)
    }

    fn mint_hover(&self, at: &At, line: &str) -> Option<Value> {
        let chars: Vec<char> = line.chars().collect();
        let mut cursor = at.column.checked_sub(1)?;
        // Clicking directly on `@` in `@server` resolves the annotation word right after `@`.
        if chars.get(cursor) == Some(&'@') {
            cursor += 1;
        }
        let (word, start, qualifier) = word_and_qualifier(line, cursor + 1)?;
        let code_line = line.split("--").next().unwrap_or(line).trim();
        let word_range = || {
            self.range_at(at, at.line, start, start + word.chars().count())
        };

        // 1. `@annotation` names (preceded immediately by `@`).
        if qualifier.is_none() && start >= 2 && chars.get(start - 2) == Some(&'@') {
            let desc = match word.as_str() {
                "server" => Some(
                    "```mint\n@server\n```\nMarks this class or `System` as server-only (`ServerScriptService`)."
                        .to_owned(),
                ),
                "client" => Some(
                    "```mint\n@client\n```\nMarks this class or `System` as client-only (`StarterPlayerScripts`)."
                        .to_owned(),
                ),
                "ready" => Some(
                    "```mint\n@ready\n```\nInitializes this `var` field during the `_ready` phase, with `self` and instance members in scope."
                        .to_owned(),
                ),
                "replicated" => Some(
                    "```mint\n@replicated(rate?, chunk?)\n```\nReplicates class or field state from `@server` to clients."
                        .to_owned(),
                ),
                "remote" => Some(
                    "```mint\n@remote(...)\n```\nDeclares a typed client-server network RPC on a `static func` or `System` method."
                        .to_owned(),
                ),
                "bind" => Some(
                    "```mint\n@bind(ServerClass)\n```\nSpawns one `@client` view instance per replicated `ServerClass` replica, injecting `target: ServerClass`."
                        .to_owned(),
                ),
                "component" => Some(
                    "```mint\n@component(\"Tag\")\n```\nBinds this class to `CollectionService` instances carrying `\"Tag\"` (`_init(instance: Instance)`)."
                        .to_owned(),
                ),
                custom => {
                    let config = mint_core::config::Config::load(&at.root)
                        .ok()
                        .map(|(c, _)| c);
                    let plugins = config
                        .map(|c| PluginSet::load(&at.root, &c.plugins).unwrap_or_default())
                        .unwrap_or_default();
                    plugins.plugins.iter().find_map(|p| {
                        p.annotations
                            .iter()
                            .find(|a| a.name == custom)
                            .map(|a| {
                                format!(
                                    "```mint\n@{}\n```\nPlugin `{}` annotation targeting `{}`.",
                                    a.name, p.name, a.target
                                )
                            })
                    })
                }
            }?;
            return Some(json!({
                "contents": { "kind": "markdown", "value": desc },
                "range": word_range(),
            }));
        }

        // 2. `service <ServiceName>` (single-line or inside a `service { ... }` header block).
        if qualifier.is_none() && word != "service" && mint_core::sides::is_service(&word) {
            let on_service_line = code_line
                .strip_prefix("service")
                .is_some_and(|r| r.starts_with([' ', '\t', '{']));
            let in_service_block = !on_service_line && {
                let mut open_service_brace = false;
                for prev in at.text.lines().take(at.line.saturating_sub(1)) {
                    let c = prev.split("--").next().unwrap_or(prev).trim();
                    if c.strip_prefix("service")
                        .is_some_and(|r| r.trim_start().starts_with('{'))
                        && !c.contains('}')
                    {
                        open_service_brace = true;
                    } else if open_service_brace && c.contains('}') {
                        open_service_brace = false;
                    }
                }
                open_service_brace
            };
            if on_service_line || in_service_block {
                let side_label = match mint_core::sides::required_side(&word) {
                    Some(mint_core::config::Side::Server) => "server-only",
                    Some(mint_core::config::Side::Client) => "client-only",
                    _ => "shared (server & client)",
                };
                let md = format!(
                    "```mint\nservice {word}\n```\nRoblox engine service (`game:GetService(\"{word}\")`) — **{side_label}**."
                );
                return Some(json!({
                    "contents": { "kind": "markdown", "value": md },
                    "range": word_range(),
                }));
            }
        }

        // 3. `on <EngineEvent>(...)` header line.
        if qualifier.is_none()
            && let Some(after_on) = code_line
                .strip_prefix("on")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim_start)
        {
            let ev_name: String = after_on.chars().take_while(|ch| is_word(*ch)).collect();
            if ev_name == word
                && let Some(ev) = events_meta().iter().find(|e| e.name == word)
            {
                let sig = ev
                    .params
                    .iter()
                    .map(|(n, t)| format!("{n}: {t}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let sides = ev.sides.join(", ");
                let md = format!(
                    "```mint\non {word}({sig})\n```\nBuilt-in `{}` handler — sides: **{}**.",
                    ev.kind, sides
                );
                return Some(json!({
                    "contents": { "kind": "markdown", "value": md },
                    "range": word_range(),
                }));
            }
        }

        None
    }

    pub(super) fn hover(&mut self, id: &Value, params: &Value) -> Option<Value> {
        let Some(at) = self.at(params) else {
            return Some(rpc::response(id, Value::Null));
        };
        // A keyword has no type. luau-lsp answers for the syntax around it
        // (on `return` or `end`, the type of the enclosing function), which
        // reads as if the keyword were that function.
        let line = text::line_text(&at.text, &text::line_starts(&at.text), at.line - 1);
        if is_keyword_at(line, at.column) {
            return Some(rpc::response(id, Value::Null));
        }
        if let Some(hover) = self.mint_hover(&at, line) {
            return Some(rpc::response(id, hover));
        }
        #[cfg(feature = "internal-luau")]
        if self.options.internal_engine {
            let answer = self.internal_hover(&at);
            return Some(rpc::response(id, answer.unwrap_or(Value::Null)));
        }
        match self.forward(id, "textDocument/hover", Kind::Hover, &at, None) {
            Ok(()) => None,
            Err(_) => Some(rpc::response(id, Value::Null)),
        }
    }

    /// `$/cancelRequest`. Only a request that is waiting for luau-lsp can
    /// still be cancelled; every other one was answered when it arrived.
    pub(super) fn cancel_request(&mut self, params: &Value) {
        let id = &params["id"];
        let mut cancelled = false;
        for project in self.projects.values_mut() {
            cancelled |= project.luau.cancel(id);
        }
        cancelled |= self.body_cancel(id);
        if cancelled {
            self.send(&rpc::error(id, rpc::REQUEST_CANCELLED, "cancelled"));
        }
    }

    /// luau-lsp's answer to a forwarded request, mapped back for the editor.
    pub(super) fn luau_answer(&mut self, root: &Path, pending: &Pending, result: Value) -> Value {
        let Some(luau_encoding) = self.projects.get(root).map(|project| project.luau.encoding)
        else {
            return Value::Null;
        };
        let check: &Arc<Check> = &pending.check;
        // The file pair of a generated module, when it has one.
        let with_pair = |output: &Path, run: &mut dyn FnMut(&Source, &Pair)| {
            let Some(source) = check.sources.iter().find(|source| source.output == output) else {
                return false;
            };
            let (Some(map), Some(generated)) = (
                check.map(&source.output),
                check
                    .output(&source.output)
                    .and_then(|bytes| std::str::from_utf8(bytes).ok()),
            ) else {
                return false;
            };
            run(source, &Pair::new(&map, &source.text, generated));
            true
        };
        match pending.kind {
            Kind::Hints(span) => self.hints_answer(root, pending, span, &result, luau_encoding),
            Kind::Hover => {
                if result.is_null() || result.get("contents").is_none() {
                    return Value::Null;
                }
                let mut hover = json!({"contents": result["contents"]});
                // The range is kept only when it is text the author wrote.
                if result.get("range").is_some() {
                    with_pair(&pending.output, &mut |_, pair| {
                        if let Some(range) =
                            luau::exact_range(pair, &result["range"], luau_encoding, self.encoding)
                        {
                            hover["range"] = range;
                        }
                    });
                }
                hover
            }
            Kind::Definition => {
                let targets: Vec<(String, Value)> = match &result {
                    Value::Array(list) => list.iter().filter_map(target_of).collect(),
                    Value::Null => Vec::new(),
                    single => target_of(single).into_iter().collect(),
                };
                let mut locations = Vec::new();
                let mut exact = false;
                for (uri, range) in targets {
                    let Some(path) = text::uri_to_path(&uri) else {
                        continue;
                    };
                    let output = check
                        .sources
                        .iter()
                        .map(|source| &source.output)
                        .find(|output| luau::same_file(output, &path))
                        .cloned();
                    let Some(output) = output else {
                        // Not generated from a `.mint` file: a module the
                        // author wrote, a package, Mint's runtime. The
                        // location is real as it is.
                        locations.push(json!({"uri": uri, "range": range}));
                        exact = true;
                        continue;
                    };
                    with_pair(&output, &mut |source, pair| {
                        let mapped =
                            match luau::exact_range(pair, &range, luau_encoding, self.encoding) {
                                Some(range) => {
                                    exact = true;
                                    Some(range)
                                }
                                None => {
                                    let line =
                                        range["start"]["line"].as_u64().unwrap_or(0) as usize + 1;
                                    match pair.to_source(line, 1) {
                                        // Generated for a declaration: accepted
                                        // when the name is written on that
                                        // line (a parameter on its `func`
                                        // line). The constructor stands on
                                        // the first field, which is not
                                        // where `new` is declared.
                                        Place::Exact(at, _) | Place::Declaration(at) => {
                                            self.find_name(&source.text, at, &pending.word)
                                        }
                                        Place::Nowhere => None,
                                    }
                                }
                            };
                        if let Some(range) = mapped {
                            let location =
                                json!({"uri": self.uri_of(&source.path), "range": range});
                            if !locations.contains(&location) {
                                locations.push(location);
                            }
                        }
                    });
                }
                // A member Mint knows by name beats a declaration line that
                // luau-lsp could only place roughly.
                match (&pending.fallback, exact) {
                    (Some(member), false) => member.clone(),
                    _ if locations.is_empty() => Value::Null,
                    _ => Value::Array(locations),
                }
            }
        }
    }
}

/// `(uri, range)` of a `Location` or a `LocationLink`.
fn target_of(value: &Value) -> Option<(String, Value)> {
    if let Some(uri) = value["uri"].as_str() {
        return Some((uri.to_owned(), value["range"].clone()));
    }
    let uri = value["targetUri"].as_str()?;
    let range = value
        .get("targetSelectionRange")
        .unwrap_or(&value["targetRange"]);
    Some((uri.to_owned(), range.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_under_the_cursor_and_what_it_is_a_member_of() {
        let line = "    return Base.Twice(self.hp) + other:Get().value + count";
        let at = |needle: &str, offset: usize| line.find(needle).unwrap() + 1 + offset;
        let word = |column: usize| word_and_qualifier(line, column);
        assert_eq!(
            word(at("Base", 0)),
            Some(("Base".into(), at("Base", 0), None))
        );
        assert_eq!(
            word(at("Base", 4)),
            Some(("Base".into(), at("Base", 0), None)),
            "just past the end"
        );
        assert_eq!(
            word(at("Twice", 2)),
            Some(("Twice".into(), at("Twice", 0), Some("Base".into())))
        );
        assert_eq!(
            word(at("hp", 0)),
            Some(("hp".into(), at("hp", 0), Some("self".into())))
        );
        assert_eq!(
            word(at("Get", 1)),
            Some(("Get".into(), at("Get", 0), Some("other".into())))
        );
        assert_eq!(
            word(at("value", 0)),
            Some(("value".into(), at("value", 0), Some(String::new()))),
            "member of a call result"
        );
        assert_eq!(
            word(at("count", 0)),
            Some(("count".into(), at("count", 0), None))
        );
        assert_eq!(word(at("+", 0)), None);
        assert_eq!(word(1), None);
        assert_eq!(word(0), None);
        assert_eq!(word(500), None);
        assert_eq!(
            word_and_qualifier("a.b.c", 5),
            Some(("c".into(), 5, None)),
            "a chain has no plain qualifier"
        );
        assert_eq!(
            word_and_qualifier("x = 42", 5),
            None,
            "a number is not a name"
        );
    }
}
