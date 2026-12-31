//! Inlay hints (Round 8 M4, D157).
//!
//! luau-lsp makes the hints: the type of a `local`, the name of the
//! parameter an argument is passed for. It makes them for the generated
//! module, so every one is placed in the `.mint` file before it is shown,
//! and one that has no place there is dropped. Mint adds no hints of its
//! own.
//!
//! A hint is one position with a label. It is kept when the text it
//! belongs to is text the author wrote:
//!
//! * a type hint stands after a name (`local left`, a `for` variable, a
//!   parameter of a function value) or after the `)` of a function value.
//!   The name must map back by the word rule (`map.rs`), and what stands
//!   between the name and the hint must stand after the name in the source
//!   too.
//! * a parameter name stands before an argument. The first word of the
//!   argument must map back, with the same text between; an argument that
//!   Mint put `self.` or `self:` in front of (`Heal(hp)` is
//!   `self:Heal(self.hp)`) is found by the word after it. The name of the
//!   called function must be the author's as well: a call Mint replaced by
//!   another one has other parameters.
//!
//! Nothing else decides. A line Mint rewrote (`var`, `func`, `signal`, the
//! `className` line, an annotation) has no word that maps back by the word
//! rule: the map gives the declaration as a whole, never a column. So a
//! hint there is dropped by the same test, and so is one on line 1 or
//! below the last source line. A `local` statement at the top level is
//! plain Luau, is copied, and keeps its hints.
use super::luau::{Kind, Pending};
use super::map::{Pair, Place};
use super::rpc;
use super::server::Server;
use super::text::{self, Encoding};
use super::trace::{self, trace};
use mint_core::build::DeclHintKind;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;

/// Parameter-name inlay hint verbosity (`"all" | "literals" | "none"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterNames {
    All,
    Literals,
    None,
}

impl ParameterNames {
    fn as_luau_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Literals => "literals",
            Self::None => "none",
        }
    }

    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Bool(true) => Some(Self::All),
            Value::Bool(false) => Some(Self::None),
            Value::String(s) => match s.as_str() {
                "all" => Some(Self::All),
                "literals" => Some(Self::Literals),
                "none" => Some(Self::None),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Server-side inlay-hint switches (`initializationOptions.inlayHints` and
/// `workspace/didChangeConfiguration`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HintSettings {
    pub enabled: bool,
    pub variable_types: bool,
    pub field_types: Option<bool>,
    pub parameter_names: ParameterNames,
    pub parameter_types: bool,
    pub function_return_types: bool,
    pub type_hint_max_length: Option<usize>,
    patched: bool,
    had_custom_max_length: bool,
}

impl Default for HintSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            variable_types: true,
            field_types: None,
            parameter_names: ParameterNames::All,
            parameter_types: true,
            function_return_types: true,
            type_hint_max_length: None,
            patched: false,
            had_custom_max_length: false,
        }
    }
}

impl HintSettings {
    pub(super) fn from_init_value(value: &Value) -> Self {
        let mut settings = Self::default();
        let _ = settings.apply_patch_inner(value, false);
        settings
    }

    pub(super) fn was_patched(&self) -> bool {
        self.patched
    }

    pub(super) fn effective_field_types(&self) -> bool {
        self.field_types.unwrap_or(self.variable_types)
    }

    /// Apply a boolean or object patch. Returns `true` if any recognized key
    /// was present and changed `self`.
    pub(super) fn apply_patch(&mut self, value: &Value) -> bool {
        self.apply_patch_inner(value, true)
    }

    fn apply_patch_inner(&mut self, value: &Value, mark_patched: bool) -> bool {
        let before = (
            self.enabled,
            self.variable_types,
            self.field_types,
            self.parameter_names,
            self.parameter_types,
            self.function_return_types,
            self.type_hint_max_length,
        );
        match value {
            Value::Bool(b) => {
                self.enabled = *b;
            }
            Value::Object(map) => {
                if let Some(b) = map.get("enabled").and_then(Value::as_bool) {
                    self.enabled = b;
                }
                if let Some(b) = map.get("variableTypes").and_then(Value::as_bool) {
                    self.variable_types = b;
                }
                if let Some(v) = map.get("fieldTypes") {
                    if v.is_null() {
                        self.field_types = None;
                    } else if let Some(b) = v.as_bool() {
                        self.field_types = Some(b);
                    }
                }
                if let Some(p) = map
                    .get("parameterNames")
                    .and_then(ParameterNames::from_value)
                {
                    self.parameter_names = p;
                }
                if let Some(b) = map.get("parameterTypes").and_then(Value::as_bool) {
                    self.parameter_types = b;
                }
                if let Some(b) = map.get("functionReturnTypes").and_then(Value::as_bool) {
                    self.function_return_types = b;
                }
                if let Some(v) = map.get("typeHintMaxLength") {
                    if v.is_null() {
                        self.type_hint_max_length = None;
                    } else if let Some(len) = v.as_u64().and_then(|n| usize::try_from(n).ok()) {
                        self.type_hint_max_length = Some(len);
                        self.had_custom_max_length = true;
                    }
                }
            }
            _ => return false,
        }
        let after = (
            self.enabled,
            self.variable_types,
            self.field_types,
            self.parameter_names,
            self.parameter_types,
            self.function_return_types,
            self.type_hint_max_length,
        );
        let changed = after != before;
        if changed && mark_patched {
            self.patched = true;
        }
        changed
    }

    /// What luau-lsp is told about hints (`workspace/configuration`). Every
    /// kind is off in luau-lsp unless it is asked for. `makeInsertable` adds a
    /// text edit that writes the type into the generated file.
    pub(super) fn luau_json(&self) -> Value {
        if !self.enabled {
            return json!({
                "parameterNames": "none",
                "variableTypes": false,
                "parameterTypes": false,
                "functionReturnTypes": false,
                "hideHintsForErrorTypes": true,
                "makeInsertable": false,
            });
        }
        let mut obj = json!({
            "parameterNames": self.parameter_names.as_luau_str(),
            "variableTypes": self.variable_types,
            "parameterTypes": self.parameter_types,
            "functionReturnTypes": self.function_return_types,
            "hideHintsForErrorTypes": true,
            "makeInsertable": false,
        });
        if let Some(max_len) = self.type_hint_max_length {
            obj["typeHintMaxLength"] = json!(max_len);
        } else if self.had_custom_max_length {
            obj["typeHintMaxLength"] = json!(50);
        }
        obj
    }

    fn allows_decl(&self, kind: DeclHintKind) -> bool {
        if !self.enabled {
            return false;
        }
        match kind {
            DeclHintKind::FieldType => self.effective_field_types(),
            DeclHintKind::VariableType => self.variable_types,
            DeclHintKind::ParameterType => self.parameter_types,
            DeclHintKind::FunctionReturnType => self.function_return_types,
            DeclHintKind::ParameterName { literal_arg } => match self.parameter_names {
                ParameterNames::All => true,
                ParameterNames::Literals => literal_arg,
                ParameterNames::None => false,
            },
        }
    }

    fn format_decl_label(&self, label: &str, kind: DeclHintKind) -> String {
        if !matches!(
            kind,
            DeclHintKind::FieldType | DeclHintKind::VariableType | DeclHintKind::ParameterType
        ) {
            return label.to_owned();
        }
        let max_len = self.type_hint_max_length.unwrap_or(50);
        if max_len == 0 {
            return label.to_owned();
        }
        if let Some(ty) = label.strip_prefix(": ")
            && ty.chars().count() > max_len
        {
            let prefix: String = ty.chars().take(max_len).collect();
            return format!(": {prefix}... *TRUNCATED*");
        }
        label.to_owned()
    }
}

/// A stretch of a `.mint` file: 1-based lines and scalar columns, both ends
/// included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Span {
    pub(super) from: (usize, usize),
    pub(super) to: (usize, usize),
}

impl Span {
    const ALL: Self = Self {
        from: (1, 1),
        to: (usize::MAX, usize::MAX),
    };

    /// The range of a request; the whole file when it has none.
    fn of(text: &str, range: &Value, encoding: Encoding) -> Self {
        let starts = text::line_starts(text);
        let end = |position: &Value| -> Option<(usize, usize)> {
            let line = usize::try_from(position["line"].as_u64()?).ok()?;
            let character = position["character"].as_u64()?;
            let content = text::line_text(text, &starts, line);
            Some((
                line.checked_add(1)?,
                text::column(content, character, encoding),
            ))
        };
        match (end(&range["start"]), end(&range["end"])) {
            (Some(from), Some(to)) => Self { from, to },
            _ => Self::ALL,
        }
    }

    fn holds(&self, at: (usize, usize)) -> bool {
        self.from <= at && at <= self.to
    }
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// The longest run of punctuation between a hint and the word it is
/// placed by (`)` after a parameter list, `-` or `#` or `"` before a value).
const REACH: usize = 4;

/// How many lines above a hint the `(` of its call is looked for.
const CALL_LINES: usize = 40;

/// The innermost bracket that is open at column `column` of generated line
/// `line`: its line and column. Strings and comments are skipped; a string
/// or comment that runs over several lines is not known here, which can
/// only lose a hint.
fn open_bracket(pair: &Pair, line: usize, column: usize) -> Option<(usize, usize, char)> {
    let mut open: Vec<(usize, usize, char)> = Vec::new();
    for number in line.saturating_sub(CALL_LINES).max(1)..=line {
        let chars: Vec<char> = pair.generated_line(number).chars().collect();
        let end = if number == line {
            (column - 1).min(chars.len())
        } else {
            chars.len()
        };
        let mut at = 0;
        while at < end {
            let ch = chars[at];
            match ch {
                '"' | '\'' | '`' => {
                    at += 1;
                    while at < end && chars[at] != ch {
                        if chars[at] == '\\' {
                            at += 1;
                        }
                        at += 1;
                    }
                }
                '-' if chars.get(at + 1) == Some(&'-') => break,
                '(' | '[' | '{' => open.push((number, at + 1, ch)),
                ')' | ']' | '}' => {
                    open.pop();
                }
                _ => {}
            }
            at += 1;
        }
    }
    open.pop()
}

/// The source place of a generated position, when the word there is the
/// author's.
fn exact(pair: &Pair, line: usize, column: usize) -> Option<(usize, usize)> {
    match pair.to_source(line, column) {
        Place::Exact(source_line, source_column) => Some((source_line, source_column)),
        Place::Declaration(_) | Place::Nowhere => None,
    }
}

/// A type hint at `column` of generated line `line`: after a name, or
/// after the punctuation that follows one.
fn after_name(pair: &Pair, line: usize, column: usize) -> Option<(usize, usize)> {
    let generated: Vec<char> = pair.generated_line(line).chars().collect();
    let at = column - 1;
    if at > generated.len() {
        return None;
    }
    // `end` is how many characters stand before the end of the name.
    let mut end = at;
    while end > 0 && !is_word(generated[end - 1]) {
        if generated[end - 1].is_whitespace() || at - end >= REACH {
            return None;
        }
        end -= 1;
    }
    if end == 0 {
        return None;
    }
    let between = &generated[end..at];
    // The last character of the name is column `end`.
    let (source_line, last) = exact(pair, line, end)?;
    let source: Vec<char> = pair.source_line(source_line).chars().collect();
    (source.get(last..last + between.len()) == Some(between))
        .then_some((source_line, last + 1 + between.len()))
}

/// A parameter name at `column` of generated line `line`: before an
/// argument of a call.
fn before_argument(pair: &Pair, line: usize, column: usize) -> Option<(usize, usize)> {
    // The call: `name(`, with a name the author wrote.
    let (call_line, bracket, kind) = open_bracket(pair, line, column)?;
    if kind != '(' || bracket < 2 {
        return None;
    }
    let before_bracket = pair
        .generated_line(call_line)
        .chars()
        .nth(bracket - 2)
        .is_some_and(is_word);
    if !before_bracket {
        return None;
    }
    exact(pair, call_line, bracket - 1)?;

    let generated: Vec<char> = pair.generated_line(line).chars().collect();
    let at = column - 1;
    let first_ch = *generated.get(at)?;
    if first_ch.is_whitespace() || matches!(first_ch, ')' | ']' | '}' | ',' | ';') {
        return None;
    }
    if let Some(direct) = exact(pair, line, column) {
        return Some(direct);
    }
    // The first word of the argument, and the punctuation before it.
    let mut start = at;
    while start < generated.len() && !is_word(generated[start]) {
        let ch = generated[start];
        if ch.is_whitespace() || matches!(ch, ')' | ']' | '}' | ',') || start - at >= REACH {
            return None;
        }
        start += 1;
    }
    if start >= generated.len() {
        return None;
    }
    let between = &generated[at..start];
    let (source_line, first) = match exact(pair, line, start + 1) {
        Some(found) => found,
        None => {
            // `self.` or `self:`, put there for a member written bare.
            let inserted: String = generated[start..].iter().take(5).collect();
            if inserted != "self." && inserted != "self:" {
                return None;
            }
            if !generated.get(start + 5).copied().is_some_and(is_word) {
                return None;
            }
            exact(pair, line, start + 6)?
        }
    };
    let source: Vec<char> = pair.source_line(source_line).chars().collect();
    let begin = (first - 1).checked_sub(between.len())?;
    (source.get(begin..first - 1) == Some(between)).then_some((source_line, begin + 1))
}

/// Where a hint of the generated module stands in the source: the line and
/// the column it is shown before.
pub(super) fn place(
    pair: &Pair,
    line: usize,
    column: usize,
    parameter: bool,
) -> Option<(usize, usize)> {
    if line == 0 || column == 0 {
        return None;
    }
    // A word that maps to a column maps to the same line: the generated
    // module keeps the lines of the source (`SourceMap::lookup`).
    if parameter {
        before_argument(pair, line, column)
    } else {
        after_name(pair, line, column)
    }
}

/// The text of a hint's label: a string, or parts. A part can carry a
/// `location` in a generated file; only its text is kept.
fn label(hint: &Value) -> Option<String> {
    let text = match &hint["label"] {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["value"].as_str())
            .collect(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn source_char_before(source_line: &str, scalar_col: usize) -> Option<char> {
    let idx = scalar_col.checked_sub(2)?;
    source_line.chars().nth(idx)
}

fn source_starts_with_literal(source_line: &str, scalar_col: usize) -> bool {
    let idx = scalar_col.saturating_sub(1);
    let rest: String = source_line.chars().skip(idx).collect();
    let trimmed = rest.trim_start();
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    if first.is_ascii_digit() || matches!(first, '"' | '\'') {
        return true;
    }
    if first == '-' {
        return trimmed
            .chars()
            .nth(1)
            .is_some_and(|ch| ch.is_ascii_digit() || ch == '.');
    }
    for kw in ["true", "false", "nil"] {
        if let Some(after) = trimmed.strip_prefix(kw)
            && !after.chars().next().is_some_and(is_word)
        {
            return true;
        }
    }
    false
}

fn is_function_param_position(pair: &Pair, line: usize, column: usize) -> bool {
    let Some((open_line, open_col, '(')) = open_bracket(pair, line, column) else {
        return false;
    };
    let head: String = pair
        .generated_line(open_line)
        .chars()
        .take(open_col.saturating_sub(1))
        .collect();
    let trimmed = head.trim_end();
    if let Some(before_fn) = trimmed.strip_suffix("function") {
        return !before_fn.chars().next_back().is_some_and(is_word);
    }
    let without_name = trimmed.trim_end_matches(|ch: char| is_word(ch) || ch == '.' || ch == ':');
    let without_ws = without_name.trim_end();
    if let Some(before_fn) = without_ws.strip_suffix("function") {
        return !before_fn.chars().next_back().is_some_and(is_word);
    }
    false
}

/// luau-lsp's hints for a generated module as hints for its `.mint` file:
/// `(given, kept)` counts and the list.
#[cfg(test)]
pub(super) fn translate(
    pair: &Pair,
    span: Span,
    result: &Value,
    luau: Encoding,
    editor: Encoding,
) -> (usize, Vec<Value>) {
    translate_filtered(
        pair,
        span,
        result,
        luau,
        editor,
        &HintSettings::default(),
        &BTreeSet::new(),
    )
}

pub(super) fn translate_filtered(
    pair: &Pair,
    span: Span,
    result: &Value,
    luau: Encoding,
    editor: Encoding,
    settings: &HintSettings,
    error_lines0: &BTreeSet<u64>,
) -> (usize, Vec<Value>) {
    let Some(list) = result.as_array() else {
        return (0, Vec::new());
    };
    if !settings.enabled {
        return (list.len(), Vec::new());
    }
    let mut hints = Vec::new();
    for hint in list {
        // 1 is a type, 2 a parameter name. A hint of no kind says nothing
        // about which side of it its text is on.
        let parameter = match hint["kind"].as_u64() {
            Some(1) => false,
            Some(2) => true,
            _ => continue,
        };
        let Some(line) = hint["position"]["line"]
            .as_u64()
            .and_then(|line| usize::try_from(line).ok())
            .and_then(|line| line.checked_add(1))
        else {
            continue;
        };
        let Some(character) = hint["position"]["character"].as_u64() else {
            continue;
        };
        let column = text::column(pair.generated_line(line), character, luau);
        let Some(found) = place(pair, line, column, parameter) else {
            continue;
        };
        let line0 = (found.0 - 1) as u64;
        if error_lines0.contains(&line0) || !span.holds(found) {
            continue;
        }
        let source_line = pair.source_line(found.0);
        if parameter {
            match settings.parameter_names {
                ParameterNames::All => {}
                ParameterNames::Literals => {
                    if !source_starts_with_literal(source_line, found.1) {
                        continue;
                    }
                }
                ParameterNames::None => continue,
            }
        } else if source_char_before(source_line, found.1) == Some(')') {
            if !settings.function_return_types {
                continue;
            }
        } else if is_function_param_position(pair, line, column) {
            if !settings.parameter_types {
                continue;
            }
        } else if !settings.variable_types {
            continue;
        }
        let Some(label) = label(hint) else {
            continue;
        };
        let mut mapped = json!({
            "position": text::position(
                found.0 - 1,
                text::character(source_line, found.1, editor),
            ),
            "label": label,
            "kind": hint["kind"],
        });
        for key in ["paddingLeft", "paddingRight"] {
            if let Some(value) = hint[key].as_bool() {
                mapped[key] = json!(value);
            }
        }
        // `textEdits` and `data` are not passed on: the edits are for the
        // generated file, and there is no `inlayHint/resolve` here.
        hints.push(mapped);
    }
    (list.len(), hints)
}

fn collect_error_lines0(list: &[Value], out: &mut BTreeSet<u64>) {
    for diag in list {
        if diag["severity"].as_u64() != Some(1) {
            continue;
        }
        let Some(start) = diag["range"]["start"]["line"].as_u64() else {
            continue;
        };
        let end = diag["range"]["end"]["line"].as_u64().unwrap_or(start);
        for line in start..=end.max(start) {
            out.insert(line);
        }
    }
}

impl Server {
    /// Handle `workspace/didChangeConfiguration`: update `inlayHints` settings
    /// when present, forward to running `luau-lsp` children, and ask the editor
    /// to refresh inlay hints.
    pub(super) fn did_change_configuration(&mut self, params: &Value) {
        let patch = params
            .get("settings")
            .and_then(|s| {
                s.get("inlayHints")
                    .or_else(|| s.get("mint").and_then(|m| m.get("inlayHints")))
                    .or_else(|| s.get("luau-lsp").and_then(|l| l.get("inlayHints")))
            })
            .or_else(|| params.get("inlayHints"));
        let Some(patch) = patch else {
            return;
        };
        if !self.options.inlay_hints.apply_patch(patch) {
            return;
        }
        let mut waiting_on_luau = false;
        for project in self.projects.values_mut() {
            if project.luau.is_ready() {
                project.luau.config_pending = Some(std::time::Instant::now());
                project
                    .luau
                    .notify("workspace/didChangeConfiguration", json!({"settings": {}}));
                waiting_on_luau = true;
            }
        }
        if !waiting_on_luau && self.hint_refresh {
            trace!(
                "inlay hints: settings changed; asking editor to refresh (workspace/inlayHint/refresh)"
            );
            let id = self.next_id();
            self.send(
                &json!({"jsonrpc": "2.0", "id": id, "method": "workspace/inlayHint/refresh"}),
            );
        }
    }

    /// `textDocument/inlayHint`. `None` when luau-lsp was asked; the answer
    /// is sent when it replies (`hints_answer`).
    pub(super) fn inlay_hints(&mut self, id: &Value, params: &Value) -> Option<Value> {
        if !self.options.luau {
            return Some(rpc::response(id, Value::Null));
        }
        if !self.options.inlay_hints.enabled {
            let empty_or_null = if self.options.inlay_hints.was_patched() {
                json!([])
            } else {
                Value::Null
            };
            return Some(rpc::response(id, empty_or_null));
        }
        let nothing = Some(rpc::response(id, json!([])));
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return nothing;
        };
        let Some(document) = self.documents.get(uri) else {
            return nothing;
        };
        let Some(root) = document.root.clone() else {
            return nothing;
        };
        let path = document.path.clone();
        let original = mint_core::paths::normalise_text(&document.text);
        let text = super::syntax::canonical_text(&root, &path, &original);
        let span = Span::of(&text, &params["range"], self.encoding);
        // With the in-process engine there are no Luau body hints yet; Mint's
        // own declaration hints do not depend on the engine and are shown for
        // the text of the last check that compiled.
        #[cfg(feature = "internal-luau")]
        if self.options.internal_engine {
            let Some(project) = self.projects.get(&root) else {
                return nothing;
            };
            let Some(check) = project.compiled.clone() else {
                return nothing;
            };
            let Some(source) = check
                .sources
                .iter()
                .find(|source| source.path == path && source.text == text)
            else {
                return nothing;
            };
            let output = source.output.clone();
            let module = output.to_string_lossy().into_owned();
            let internal_hints = project
                .internal
                .as_ref()
                .filter(|state| state.modules.contains(&module))
                .map(|state| state.engine.inlay_hints(&module))
                .unwrap_or_else(|| json!([]));
            let pending = Pending::new(
                id.clone(),
                Kind::Hints(span),
                check,
                output,
                Some(json!([])),
                String::new(),
            );
            let answer = self.hints_answer(&root, &pending, span, &internal_hints, Encoding::Utf8);
            return Some(rpc::response(id, answer));
        }
        let Some(project) = self.projects.get_mut(&root) else {
            return nothing;
        };
        let proxy = &mut project.luau;
        // The hints are for the text that was compiled; while the buffer
        // is other text, or luau-lsp has not been given the module, there
        // are none to show.
        let in_step = proxy
            .is_ready()
            .then(|| proxy.check().cloned())
            .flatten()
            .and_then(|check| {
                let source = check.sources.iter().find(|source| source.path == path)?;
                let output = source.output.clone();
                (source.text == text && proxy.holds(&output)).then_some((check, output))
            });
        let Some((check, output)) = in_step else {
            trace!(
                "inlay hints for {}: none now (luau-lsp does not hold the text of the buffer); the editor is told when it does",
                trace::shown(&path, Some(&root))
            );
            proxy.hints_owed.insert(path);
            return nothing;
        };
        trace!(
            "inlay hints for {}, lines {} to {}: luau-lsp is asked",
            trace::shown(&path, Some(&root)),
            span.from.0,
            span.to.0.min(text.split('\n').count())
        );
        proxy.hints[0] += 1;
        // Whole lines: the columns of the range are source columns.
        let last = span.to.0.min(text.split('\n').count());
        proxy.ask(
            "textDocument/inlayHint",
            json!({
                "textDocument": {"uri": text::path_to_uri(&output)},
                "range": {
                    "start": text::position(span.from.0 - 1, 0),
                    "end": text::position(last, 0),
                },
            }),
            Pending::new(
                id.clone(),
                Kind::Hints(span),
                check,
                output,
                Some(json!([])),
                String::new(),
            ),
        );
        None
    }

    /// luau-lsp's answer to a hint request, for the editor.
    pub(super) fn hints_answer(
        &mut self,
        root: &Path,
        pending: &Pending,
        span: Span,
        result: &Value,
        luau: Encoding,
    ) -> Value {
        let check = &pending.check;
        let settings = self.options.inlay_hints.clone();
        let found = check
            .sources
            .iter()
            .find(|source| source.output == pending.output)
            .and_then(|source| {
                let mut error_lines0 = BTreeSet::new();
                if let Some(project) = self.projects.get(root) {
                    if let Some(mint_diags) = project.mint.get(&source.path) {
                        collect_error_lines0(mint_diags, &mut error_lines0);
                    }
                    if let Some(luau_diags) = project.luau_findings.get(&source.path) {
                        collect_error_lines0(luau_diags, &mut error_lines0);
                    }
                    if let Some(mapped_list) = project.luau.mapped_diagnostics(&pending.output) {
                        collect_error_lines0(mapped_list, &mut error_lines0);
                    }
                }
                let map = check.map(&source.output)?;
                let generated = std::str::from_utf8(check.output(&source.output)?).ok()?;
                let pair = Pair::new(&map, &source.text, generated);
                let (given, mut hints) = translate_filtered(
                    &pair,
                    span,
                    result,
                    luau,
                    self.encoding,
                    &settings,
                    &error_lines0,
                );
                let mut decl_shown = 0usize;
                for decl in &source.decl_hints {
                    if !settings.allows_decl(decl.kind) {
                        continue;
                    }
                    let line0 = (decl.line - 1) as u64;
                    if error_lines0.contains(&line0) {
                        continue;
                    }
                    let source_line = pair.source_line(decl.line);
                    let scalar_col = 1 + source_line
                        .get(..decl.byte_col)
                        .map_or(0, |head| head.chars().count());
                    let at = (decl.line, scalar_col);
                    if !span.holds(at) {
                        continue;
                    }
                    let char_pos = text::character(source_line, scalar_col, self.encoding);
                    let (lsp_kind, pad_right) = match decl.kind {
                        DeclHintKind::ParameterName { .. } => (2u64, true),
                        _ => (1u64, false),
                    };
                    let formatted_label = settings.format_decl_label(&decl.label, decl.kind);
                    let item = json!({
                        "position": text::position(decl.line - 1, char_pos),
                        "label": formatted_label,
                        "kind": lsp_kind,
                        "paddingLeft": false,
                        "paddingRight": pad_right,
                    });
                    let target = (line0, char_pos);
                    if let Some(dup_idx) = hints.iter().position(|existing| {
                        existing["position"]["line"].as_u64() == Some(target.0)
                            && existing["position"]["character"].as_u64() == Some(target.1)
                            && existing["kind"].as_u64() == Some(lsp_kind)
                    }) {
                        if hints[dup_idx]["label"]
                            .as_str()
                            .is_some_and(|l| l.starts_with(": TypeOf_"))
                        {
                            hints[dup_idx] = item;
                            decl_shown += 1;
                        }
                        continue;
                    }
                    decl_shown += 1;
                    let idx = hints.partition_point(|existing| {
                        let eline = existing["position"]["line"].as_u64().unwrap_or(0);
                        let echar = existing["position"]["character"].as_u64().unwrap_or(0);
                        eline < target.0 || (eline == target.0 && echar < target.1)
                    });
                    hints.insert(idx, item);
                }
                Some(((given, decl_shown, hints), source.path.clone()))
            });
        let Some(((given, decl_shown, hints), path)) = found else {
            return json!([]);
        };
        trace!(
            "inlay hints for {}: luau-lsp gave {given}, mint added {decl_shown}, {} are shown",
            trace::shown(&path, Some(root)),
            hints.len()
        );
        if let Some(project) = self.projects.get_mut(root) {
            project.luau.hints[1] += given as u64;
            project.luau.hints[2] += hints.len() as u64;
        }
        Value::Array(hints)
    }

    /// Ask the editor to ask for its hints again, when a request that got
    /// nothing because luau-lsp was behind the buffer can be answered now.
    pub(super) fn hints_refresh(&mut self, root: &Path) {
        let Some(project) = self.projects.get(root) else {
            return;
        };
        let proxy = &project.luau;
        if proxy.hints_owed.is_empty() {
            return;
        }
        // A file that was closed since is not owed anything.
        let open: Vec<&std::path::PathBuf> = proxy
            .hints_owed
            .iter()
            .filter(|path| self.open_document(path).is_some())
            .collect();
        let able = proxy.is_ready()
            && proxy.check().is_some_and(|check| {
                open.iter().any(|path| {
                    check
                        .sources
                        .iter()
                        .find(|source| &source.path == *path)
                        .is_some_and(|source| {
                            proxy.holds(&source.output)
                                && self.source_text(path).as_deref() == Some(source.text.as_str())
                        })
                })
            });
        let nobody = open.is_empty();
        if !able && !nobody {
            return;
        }
        let ask = able && self.hint_refresh;
        if let Some(project) = self.projects.get_mut(root) {
            project.luau.hints_owed.clear();
            if ask {
                project.luau.hints[3] += 1;
            }
        }
        if ask {
            trace!("inlay hints: the editor is asked to ask again (workspace/inlayHint/refresh)");
            let id = self.next_id();
            self.send(
                &json!({"jsonrpc": "2.0", "id": id, "method": "workspace/inlayHint/refresh"}),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mint_core::{codegen, config::Side};

    const SOURCE: &str = "className Hero\nvar hp: number = math.max(1, 2)\nvar note: string = \"é\"\nfunc Heal(amount: number): number\n    local left = hp + amount\n    Heal(left)\n    Heal(hp)\n    Heal(-left)\n    Heal(#note)\n    print(\"é\", Heal(left))\n    local twice = function(value) return value * 2 end\n    math.max(\n        left,\n        hp)\n    return hp\nend\n";

    struct Fixture {
        map: mint_core::sourcemap::SourceMap,
        generated: String,
    }

    fn fixture() -> Fixture {
        let (generated, class, offsets) =
            codegen::compile_mapped(Path::new("Hero.mint"), SOURCE, Some(Side::Shared))
                .expect("the fixture compiles");
        let map = mint_core::sourcemap::SourceMap::from_offsets(
            "src/Hero.mint".into(),
            SOURCE,
            &generated,
            &offsets,
            &class,
        );
        Fixture { map, generated }
    }

    /// The source place of a hint that stands before (or after) the first
    /// `needle` on generated line `line`.
    fn placed(line: usize, needle: &str, after: bool, parameter: bool) -> Option<(usize, usize)> {
        let fixture = fixture();
        let pair = Pair::new(&fixture.map, SOURCE, &fixture.generated);
        let content = pair.generated_line(line);
        let at = content
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` is not on generated line {line}: {content}"));
        let column =
            content[..at].chars().count() + 1 + if after { needle.chars().count() } else { 0 };
        place(&pair, line, column, parameter)
    }

    /// The column after the first `needle` on a source line (1-based), or
    /// the column it starts at.
    fn source_column(line: usize, needle: &str, after: bool) -> usize {
        let content = SOURCE.split('\n').nth(line - 1).expect("the line");
        let at = content.find(needle).expect("the text");
        content[..at].chars().count() + 1 + if after { needle.chars().count() } else { 0 }
    }

    #[test]
    fn a_type_stands_after_the_name_the_author_wrote() {
        assert_eq!(
            placed(5, "left", true, false),
            Some((5, source_column(5, "left", true)))
        );
        assert_eq!(
            placed(11, "twice", true, false),
            Some((11, source_column(11, "twice", true)))
        );
        // The parameter of a function value, and its result after the `)`.
        assert_eq!(
            placed(11, "(value", true, false),
            Some((11, source_column(11, "(value", true)))
        );
        assert_eq!(
            placed(11, "(value)", true, false),
            Some((11, source_column(11, "(value)", true)))
        );
    }

    #[test]
    fn a_parameter_name_stands_before_the_argument_the_author_wrote() {
        // `Heal(left)` is `self:Heal(left)`.
        assert_eq!(
            placed(6, "left", false, true),
            Some((6, source_column(6, "left", false)))
        );
        // `Heal(hp)` is `self:Heal(self.hp)`: the hint stands before the
        // inserted `self.`, and before `hp` in the source.
        assert_eq!(
            placed(7, "self.hp", false, true),
            Some((7, source_column(7, "hp", false)))
        );
        // Punctuation before the word.
        assert_eq!(
            placed(8, "-left", false, true),
            Some((8, source_column(8, "-left", false)))
        );
        assert_eq!(
            placed(9, "#self.note", false, true),
            Some((9, source_column(9, "#note", false)))
        );
        // After a character of two bytes, inside another call.
        assert_eq!(
            placed(10, "left", false, true),
            Some((10, source_column(10, "left", false)))
        );
        // The `(` of the call stands on a line above.
        assert_eq!(
            placed(13, "left", false, true),
            Some((13, source_column(13, "left", false)))
        );
        assert_eq!(
            placed(14, "self.hp", false, true),
            Some((14, source_column(14, "hp", false)))
        );
    }

    #[test]
    fn what_mint_wrote_gets_no_hint() {
        // The prologue on line 1.
        assert_eq!(placed(1, "Hero", true, false), None);
        // The `func` line: its result after the `)`, and its parameter.
        assert_eq!(placed(4, "number)", true, false), None);
        assert_eq!(placed(4, "amount", true, false), None);
        // A type after `self`, which is not in the source.
        assert_eq!(placed(7, "self", true, false), None);
        // The initial value of a field, which Mint wraps in a function on
        // the same line: no word of a declaration maps to a column.
        let fixture = fixture();
        let pair = Pair::new(&fixture.map, SOURCE, &fixture.generated);
        let line = pair.generated_line(2);
        assert!(
            line.contains("__def_hp() return math.max(1, 2) end"),
            "{line}"
        );
        assert_eq!(placed(2, "math.max(", true, true), None);
        // The result of the function Mint wraps it in.
        assert_eq!(placed(2, "__def_hp()", true, false), None);
        // A parameter name where no call is open, and before a bracket
        // that closes.
        assert_eq!(placed(5, "left", false, true), None);
        assert_eq!(placed(6, ")", false, true), None);
        // The constructor, below the last source line.
        let line = fixture
            .generated
            .lines()
            .position(|line| line.contains("local self ="))
            .expect("the constructor")
            + 1;
        assert!(line > SOURCE.lines().count());
        assert_eq!(placed(line, "self", true, false), None);
        // Positions that are not in the text.
        for (line, column) in [(0, 1), (5, 0), (5, 500), (500, 1), (usize::MAX, usize::MAX)] {
            assert_eq!(place(&pair, line, column, false), None);
            assert_eq!(place(&pair, line, column, true), None);
        }
    }

    /// A `local` at the top level is Luau that Mint copies.
    #[test]
    fn a_local_outside_a_function_keeps_its_hints() {
        let source = "className Hero\nlocal base = math.max(1, 2)\nlocal function twice(value: number)\n    local double = value * 2\n    return double\nend\nvar hp: number = base\nfunc Heal()\n    hp = twice(hp)\nend\n";
        let (generated, class, offsets) =
            codegen::compile_mapped(Path::new("Hero.mint"), source, Some(Side::Shared))
                .expect("the fixture compiles");
        let map = mint_core::sourcemap::SourceMap::from_offsets(
            "src/Hero.mint".into(),
            source,
            &generated,
            &offsets,
            &class,
        );
        let pair = Pair::new(&map, source, &generated);
        assert_eq!(pair.generated_line(2), "local base = math.max(1, 2)");
        // `: number` after `base`, a name before `1`, a result after `)`.
        assert_eq!(place(&pair, 2, 11, false), Some((2, 11)));
        assert_eq!(place(&pair, 2, 23, true), Some((2, 23)));
        assert_eq!(place(&pair, 3, 36, false), Some((3, 36)));
        assert_eq!(place(&pair, 4, 17, false), Some((4, 17)));
        // The field below them is a declaration.
        assert!(
            pair.generated_line(7)
                .contains("__def_hp() return base end")
        );
        for column in 1..=pair.generated_line(7).chars().count() + 1 {
            assert_eq!(place(&pair, 7, column, false), None, "column {column}");
            assert_eq!(place(&pair, 7, column, true), None, "column {column}");
        }
    }

    /// Text that Mint puts next to a name on a line it otherwise copies.
    /// A write to a replicated field is such a line (`hp = left` becomes
    /// `do local ...; self.hp = left; if ... end end`). The test changes
    /// the generated text by hand, behind the words the compiler's map
    /// knows, because a replicated field needs a plugin.
    #[test]
    fn text_mint_put_next_to_a_name_gets_no_hint() {
        let fixture = fixture();
        let wrapped = fixture
            .generated
            .replacen("    self:Heal(left)\n", "    self:Heal(left); end\n", 1)
            .replacen("    self:Heal(-left)\n", "    self:Heal(#left)\n", 1)
            .replacen("    self:Heal(self.hp)\n", "    self:Seal(self.hp)\n", 1);
        assert_ne!(wrapped, fixture.generated);
        let pair = Pair::new(&fixture.map, SOURCE, &wrapped);
        let at = |line: usize, needle: &str| {
            let content = pair.generated_line(line);
            let found = content.find(needle).expect("the text");
            content[..found].chars().count() + 1 + needle.chars().count()
        };
        // After `left` and after `left)`: the author's text. After the `;`
        // that follows: not.
        assert_eq!(place(&pair, 6, at(6, "left"), false), Some((6, 14)));
        assert_eq!(place(&pair, 6, at(6, "left)"), false), Some((6, 15)));
        assert_eq!(place(&pair, 6, at(6, "left);"), false), None);
        // Before `left`: the author wrote `-` there, not `#`.
        assert_eq!(place(&pair, 8, at(8, "Heal("), true), None);
        assert_eq!(place(&pair, 8, at(8, "Heal(#"), true), Some((8, 11)));
        // A call the author did not write: `Seal` has other parameters
        // than `Heal`.
        assert_eq!(place(&pair, 7, at(7, "Seal("), true), None);
    }

    #[test]
    fn a_label_is_text_without_locations() {
        assert_eq!(
            label(&json!({"label": ": number"})),
            Some(": number".to_owned())
        );
        assert_eq!(
            label(
                &json!({"label": [{"value": ": "}, {"value": "Enemy", "location": {"uri": "file:///out/Enemy.luau"}}]})
            ),
            Some(": Enemy".to_owned())
        );
        assert_eq!(label(&json!({"label": []})), None);
        assert_eq!(label(&json!({"label": 3})), None);
        assert_eq!(label(&json!({})), None);
    }

    #[test]
    fn hints_are_translated_and_cut_to_the_asked_range() {
        let fixture = fixture();
        let pair = Pair::new(&fixture.map, SOURCE, &fixture.generated);
        let column = |line: usize, needle: &str| {
            let content = pair.generated_line(line);
            content[..content.find(needle).expect("the text")].len() as u64
        };
        let result = json!([
            {"kind": 1, "position": {"line": 4, "character": column(5, " = self")},
             "label": [{"value": ": "}, {"value": "number", "location": {"uri": "file:///x"}}],
             "textEdits": [{"newText": ": number"}], "data": 1, "paddingLeft": false},
            {"kind": 2, "position": {"line": 6, "character": column(7, "self.hp")},
             "label": "amount:", "paddingRight": true},
            // Line 1, no kind, no position, no label.
            {"kind": 1, "position": {"line": 0, "character": 11}, "label": ": X"},
            {"position": {"line": 4, "character": column(5, " = self")}, "label": ": X"},
            {"kind": 1, "label": ": X"},
            {"kind": 1, "position": {"line": 4, "character": column(5, " = self")}},
            "not a hint",
        ]);
        let (given, hints) = translate(&pair, Span::ALL, &result, Encoding::Utf8, Encoding::Utf16);
        assert_eq!(given, 7);
        assert_eq!(
            hints,
            vec![
                json!({"position": {"line": 4, "character": 14}, "label": ": number", "kind": 1, "paddingLeft": false}),
                json!({"position": {"line": 6, "character": 9}, "label": "amount:", "kind": 2, "paddingRight": true}),
            ]
        );
        // Only the second is in lines 6 to 8 (1-based 7 to 9).
        let span = Span {
            from: (7, 1),
            to: (9, 1),
        };
        let (_, hints) = translate(&pair, span, &result, Encoding::Utf8, Encoding::Utf16);
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0]["label"], "amount:");
        // The end of a range is included, the column before its start is not.
        let span = Span {
            from: (5, 15),
            to: (7, 10),
        };
        assert_eq!(
            translate(&pair, span, &result, Encoding::Utf8, Encoding::Utf16)
                .1
                .len(),
            2
        );
        let span = Span {
            from: (5, 16),
            to: (7, 9),
        };
        assert_eq!(
            translate(&pair, span, &result, Encoding::Utf8, Encoding::Utf16)
                .1
                .len(),
            0
        );
        // Not a list.
        assert_eq!(
            translate(
                &pair,
                Span::ALL,
                &Value::Null,
                Encoding::Utf8,
                Encoding::Utf16
            ),
            (0, vec![])
        );
    }

    #[test]
    fn a_range_is_read_in_the_editors_encoding() {
        let text = "a\n\"é\" b\n";
        let range =
            json!({"start": {"line": 1, "character": 4}, "end": {"line": 5, "character": 0}});
        assert_eq!(
            Span::of(text, &range, Encoding::Utf16),
            Span {
                from: (2, 5),
                to: (6, 1)
            }
        );
        // Four bytes are `"é"`: three characters.
        assert_eq!(Span::of(text, &range, Encoding::Utf8).from, (2, 4));
        assert_eq!(Span::of(text, &Value::Null, Encoding::Utf16), Span::ALL);
        assert_eq!(
            Span::of(text, &json!({"start": {"line": 1}}), Encoding::Utf16),
            Span::ALL
        );
    }
}
