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
use mint_core::schema::{ClassSchema, MethodKind};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// LSP `SymbolKind`.
const CLASS: u8 = 5;
const METHOD: u8 = 6;
const FIELD: u8 = 8;
const ENUM: u8 = 10;
const INTERFACE: u8 = 11;
const FUNCTION: u8 = 12;
const ENUM_MEMBER: u8 = 22;
const STRUCT: u8 = 23;
const EVENT: u8 = 24;

/// A position in an open document: 1-based line and scalar column.
pub(super) struct At {
    pub(super) root: PathBuf,
    pub(super) path: PathBuf,
    /// The document's text as the compiler reads it.
    pub(super) text: String,
    pub(super) line: usize,
    pub(super) column: usize,
}

/// One class of the project: where it is, what it declares, and the text
/// the lines refer to.
struct Entry {
    path: PathBuf,
    schema: ClassSchema,
    text: String,
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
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
        let text = mint_core::paths::normalise_text(&document.text);
        let line = usize::try_from(params["position"]["line"].as_u64()?).ok()?;
        let character = params["position"]["character"].as_u64()?;
        let starts = text::line_starts(&text);
        let content = text::line_text(&text, &starts, line);
        let column = text::column(content, character, self.encoding);
        Some(At {
            root,
            path: document.path.clone(),
            text,
            line: line + 1,
            column,
        })
    }

    /// The URI the editor knows a file by.
    fn uri_of(&self, path: &Path) -> String {
        match self.open_document(path) {
            Some((uri, _)) => uri.clone(),
            None => text::path_to_uri(path),
        }
    }

    /// The range of `name` where it is written as a whole word on a 1-based
    /// line of `text`.
    fn find_name(&self, text: &str, line: usize, name: &str) -> Option<Value> {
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
        Some(json!({
            "start": text::position(line - 1, text::character(content, at + 1, self.encoding)),
            "end": text::position(line - 1, text::character(content, at + wanted.len() + 1, self.encoding)),
        }))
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
    fn schema_of(&self, root: &Path, path: &Path, text: &str) -> ClassSchema {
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
        let text = mint_core::paths::normalise_text(&document.text);
        let path = document.path.clone();
        let root = document.root.clone().unwrap_or_default();
        let schema = self.schema_of(&root, &path, &text);
        let lines = text.lines().count().max(1);
        let symbol = |name: &str, detail: Option<String>, kind: u8, line: usize| -> Value {
            let line = line.clamp(1, lines);
            let selection = self.name_range(&text, line, name);
            let mut whole = self.name_range(&text, line, "");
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
            children.push((
                field.line,
                symbol(&field.name, detail, field_kind, field.line),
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
            children.push((
                method.line,
                symbol(&method.name, Some(detail), kind, method.line),
            ));
        }
        for signal in &schema.signals {
            let params: Vec<String> = signal
                .params
                .iter()
                .map(|param| param.name.clone())
                .collect();
            children.push((
                signal.line,
                symbol(
                    &signal.name,
                    Some(format!("signal({})", params.join(", "))),
                    EVENT,
                    signal.line,
                ),
            ));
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
        let last = text.lines().last().unwrap_or("");
        let mut class = json!({
            "name": if name.is_empty() { "(unnamed)" } else { name.as_str() },
            "kind": kind,
            "range": {
                "start": text::position(0, 0),
                "end": text::position(lines - 1, text::character(last, last.chars().count() + 1, self.encoding)),
            },
            "selectionRange": self.name_range(&text, header, &name),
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
    fn index(&self, check: Option<&Check>, at: &At) -> Vec<Entry> {
        let mut entries = Vec::new();
        if let Some(check) = check {
            if !check.sources.is_empty() {
                for source in &check.sources {
                    let current = self
                        .open_document(&source.path)
                        .map(|(_, document)| mint_core::paths::normalise_text(&document.text))
                        .filter(|text| *text != source.text);
                    match current {
                        Some(text) => entries.push(Entry {
                            schema: mint_core::salvage::parse_schema(
                                &text,
                                &mint_core::paths::display_path(&source.path),
                                source.schema.side,
                            ),
                            path: source.path.clone(),
                            text,
                        }),
                        None => entries.push(Entry {
                            path: source.path.clone(),
                            schema: source.schema.clone(),
                            text: source.text.clone(),
                        }),
                    }
                }
            } else {
                for (path, input_text) in &check.inputs {
                    let text = self
                        .open_document(path)
                        .map(|(_, document)| mint_core::paths::normalise_text(&document.text))
                        .unwrap_or_else(|| input_text.clone());
                    entries.push(Entry {
                        schema: mint_core::salvage::parse_schema(
                            &text,
                            &mint_core::paths::display_path(path),
                            mint_core::config::Side::Shared,
                        ),
                        path: path.clone(),
                        text,
                    });
                }
            }
        }
        // Any open buffer in this project that the check has not indexed yet.
        for document in self.documents.values() {
            if document.root.as_deref() == Some(&at.root)
                && !entries.iter().any(|entry| entry.path == document.path)
            {
                let text = mint_core::paths::normalise_text(&document.text);
                entries.push(Entry {
                    schema: mint_core::salvage::parse_schema(
                        &text,
                        &mint_core::paths::display_path(&document.path),
                        mint_core::config::Side::Shared,
                    ),
                    path: document.path.clone(),
                    text,
                });
            }
        }
        if !entries.iter().any(|entry| entry.path == at.path) {
            entries.push(Entry {
                schema: mint_core::salvage::parse_schema(
                    &at.text,
                    &mint_core::paths::display_path(&at.path),
                    mint_core::config::Side::Shared,
                ),
                path: at.path.clone(),
                text: at.text.clone(),
            });
        }
        entries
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
            .and_then(|project| project.last.as_deref().or(project.compiled.as_deref()));
        let index = self.index(check, at);
        // Only files declaring an explicit class/enum/struct/interface name are
        // addressable across files; unnamed files (such as `Sub/init.mint`)
        // must never hijack local variables of the same stem.
        let class_named = |name: &str| {
            index
                .iter()
                .find(|entry| entry.schema.class_name.as_deref() == Some(name))
        };
        // A member of a class or of one of its parents.
        let member_of = |class: &Entry, name: &str| -> Option<Value> {
            let mut current = class;
            // A parent chain is short; the bound only guards a cycle the
            // build would have rejected.
            for _ in 0..64 {
                if let Some(line) = member_line(&current.schema, name) {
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
        match qualifier.as_deref() {
            None => {
                if let Some(class) = class_named(&word) {
                    return (
                        Some(self.location(class, class_line(&class.text), &word)),
                        None,
                    );
                }
                (None, own.and_then(|own| member_of(own, &word)))
            }
            Some("self") => (own.and_then(|own| member_of(own, &word)), None),
            Some(qualifier) => (
                class_named(qualifier).and_then(|class| member_of(class, &word)),
                None,
            ),
        }
    }

    fn location(&self, entry: &Entry, line: usize, name: &str) -> Value {
        json!({"uri": self.uri_of(&entry.path), "range": self.name_range(&entry.text, line, name)})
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
        match self.forward(id, "textDocument/definition", Kind::Definition, &at, member) {
            Ok(()) => None,
            Err(fallback) => Some(rpc::response(id, fallback.unwrap_or(Value::Null))),
        }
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
