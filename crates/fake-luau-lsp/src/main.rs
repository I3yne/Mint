//! A stand-in for luau-lsp (and for `rojo sourcemap`), for the language
//! server tests in `crates/mint-cli/tests`.
//!
//! CI has no luau-lsp, and a real one would make the tests depend on its
//! version. This program speaks enough of the protocol for `mint lsp` to
//! drive it, and what it reports is decided by marker words in the text it
//! is given, so a test controls it by what it types into a `.mint` file:
//!
//! * `TypeErrorHere` (and every word in `FAKE_LUAU_WORDS`, comma separated):
//!   a `TypeError` diagnostic on the word.
//! * `UnusedHere`: a `LocalUnused` warning on the word.
//! * `CrashHere`: exit with status 3 as soon as the text arrives. With
//!   `FAKE_LUAU_CRASHES=<file>` the file holds how many more times to crash.
//! * hover on a word answers `fake: <word>` with the word's range; hover on
//!   `HangHere` never answers.
//! * definition answers where the word is declared in the document: a
//!   `local`, a parameter, else a member of the generated type, else the first
//!   mention; nothing when that is the asked position itself.
//!
//! * completion answers with what it was asked: the item `asked: <the line up
//!   to the cursor>`. After `.` or `:` it adds `memberOne` and `memberTwo`;
//!   elsewhere every name after `local ` in the document, `print`, `self`,
//!   `_G`, and the keywords `local` and `true`. Then, always, the items the
//!   server has to judge: `__generated` (a generated name), `ImportMe` (with
//!   `additionalTextEdits`), `EditHere` (a `textEdit` over the typed word),
//!   `EditLine` (a `textEdit` from the start of the line), `EditElsewhere`
//!   (a `textEdit` on line 1) and `WithCommand` (a snippet with `command`
//!   and `data`). A document that contains `CompletionHangHere` gets no
//!   answer; one that contains `CompletionCrashHere` ends the process.
//!
//! * signature help answers `asked: <the line, with `|` at the cursor>` as
//!   the one signature when a `(` stands before the cursor on its line, and
//!   no signature otherwise. A document that contains `CompletionHangHere`
//!   gets no answer.
//!
//! * inlay hints are made from the text of the document alone, and only the
//!   kinds that the client's answer to `workspace/configuration` switches on
//!   under `inlayHints` (none without that answer, as in luau-lsp):
//!   `variableTypes`: `: TypeOf_<name>` after the name of every `local`, as
//!   label parts of which the second has a `location`, with `data`, and with
//!   `textEdits` unless `makeInsertable` is `false`; `parameterNames` =
//!   `"all"`: `arg:` after every `(` that follows a name and is not followed
//!   by `)`, except in a `function` signature (when the line ends with the
//!   `(`, the hint stands where the next line begins); `functionReturnTypes`:
//!   `: Returns` after the `)` of every `function` parameter list;
//!   `parameterTypes`: `: Param` after every parameter without a type of a
//!   `function(` value. The range of the request is ignored: the hints of
//!   the whole document are sent, which is what luau-lsp 1.70.1 does. A
//!   document that contains `HintHangHere` gets no answer; one that contains
//!   `HintCrashHere` ends the process.
//!
//! `FAKE_LUAU_LOG=<file>` records the arguments and every message received,
//! one JSON value per line. A process whose client announces completion (the
//! one `mint lsp` starts for completion in function bodies) records its
//! messages in `<file>.completion` instead, so that a test can tell what
//! each of the two was given. `FAKE_LUAU_ENCODING=utf-16` makes it decline
//! utf-8 positions, as an older luau-lsp would. When the input ends and no
//! `shutdown` came first, the log gets a line `{"end": ...}`: the real
//! luau-lsp prints `terminate called without an active exception` there.
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};

/// The client announced completion in `initialize`.
static FOR_COMPLETION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn log(value: &Value) {
    let Ok(mut path) = std::env::var("FAKE_LUAU_LOG") else {
        return;
    };
    if FOR_COMPLETION.load(std::sync::atomic::Ordering::Relaxed) {
        path.push_str(".completion");
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{value}");
    }
}

fn send(message: &Value) {
    let body = message.to_string();
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "Content-Length: {}\r\n\r\n{body}", body.len());
    let _ = out.flush();
}

fn read(input: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0; length?];
    input.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Whole-word occurrences of `word`: (line, start byte, end byte), 0-based.
fn occurrences(text: &str, word: &str) -> Vec<(usize, usize, usize)> {
    let mut found = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let mut from = 0;
        while let Some(at) = line[from..].find(word) {
            let start = from + at;
            let end = start + word.len();
            let before = line[..start].chars().next_back().is_some_and(is_word);
            let after = line[end..].chars().next().is_some_and(is_word);
            if !before && !after {
                found.push((number, start, end));
            }
            from = end;
        }
    }
    found
}

struct Fake {
    utf8: bool,
    documents: HashMap<String, (i64, String)>,
    /// `inlayHints` of the client's answer to `workspace/configuration`.
    hints: Value,
}

impl Fake {
    /// A byte offset in a line as a position in the negotiated encoding.
    fn character(&self, line: &str, byte: usize) -> usize {
        if self.utf8 {
            byte
        } else {
            line[..byte].encode_utf16().count()
        }
    }

    fn byte(&self, line: &str, character: usize) -> usize {
        if self.utf8 {
            return character.min(line.len());
        }
        let mut units = 0;
        for (at, ch) in line.char_indices() {
            if units >= character {
                return at;
            }
            units += ch.len_utf16();
        }
        line.len()
    }

    fn range(&self, text: &str, (line, start, end): (usize, usize, usize)) -> Value {
        let content = text.lines().nth(line).unwrap_or("");
        json!({
            "start": {"line": line, "character": self.character(content, start)},
            "end": {"line": line, "character": self.character(content, end)},
        })
    }

    fn word_at(&self, uri: &str, position: &Value) -> Option<(String, (usize, usize, usize))> {
        let (_, text) = self.documents.get(uri)?;
        let line = position["line"].as_u64()? as usize;
        let content = text.lines().nth(line)?;
        let at = self.byte(content, position["character"].as_u64()? as usize);
        if !content.is_char_boundary(at) {
            return None;
        }
        let start = content[..at]
            .char_indices()
            .rev()
            .take_while(|(_, ch)| is_word(*ch))
            .last()
            .map_or(at, |(index, _)| index);
        let end = at
            + content[at..]
                .chars()
                .take_while(|ch| is_word(*ch))
                .map(char::len_utf8)
                .sum::<usize>();
        (end > start).then(|| (content[start..end].to_owned(), (line, start, end)))
    }

    /// The hints of a document; `None` when no answer is to be sent.
    fn inlay_hints(&self, uri: &str) -> Option<Vec<Value>> {
        let Some((_, text)) = self.documents.get(uri) else {
            return Some(Vec::new());
        };
        if !occurrences(text, "HintCrashHere").is_empty() {
            std::process::exit(3);
        }
        if !occurrences(text, "HintHangHere").is_empty() {
            return None;
        }
        let on = |key: &str| self.hints[key] == true;
        let insertable = self.hints["makeInsertable"] != false;
        let mut hints = Vec::new();
        let all: Vec<&str> = text.lines().collect();
        for (number, line) in all.iter().copied().enumerate() {
            let at = |byte: usize| json!({"line": number, "character": self.character(line, byte)});
            let word_end = |start: usize| {
                start
                    + line[start..]
                        .chars()
                        .take_while(|ch| is_word(*ch))
                        .map(char::len_utf8)
                        .sum::<usize>()
            };
            if on("variableTypes") {
                for (found, _) in line.match_indices("local ") {
                    let start = found + "local ".len();
                    let end = word_end(start);
                    let name = &line[start..end];
                    if name.is_empty() || name == "function" {
                        continue;
                    }
                    let mut hint = json!({
                        "kind": 1,
                        "position": at(end),
                        "label": [
                            {"value": ": "},
                            {"value": format!("TypeOf_{name}"), "location": {
                                "uri": uri,
                                "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}},
                            }},
                        ],
                        "paddingLeft": false,
                        "paddingRight": false,
                        "data": {"fake": true},
                    });
                    if insertable {
                        hint["textEdits"] = json!([{
                            "range": {"start": at(end), "end": at(end)},
                            "newText": format!(": TypeOf_{name}"),
                        }]);
                    }
                    hints.push(hint);
                }
            }
            if self.hints["parameterNames"] == "all" {
                for (byte, _) in line.match_indices('(') {
                    let named = line[..byte].chars().next_back().is_some_and(is_word);
                    let empty = line[byte + 1..].starts_with(')');
                    // The argument: behind the bracket, or where the next
                    // line begins when the line ends with the bracket.
                    let position = match all.get(number + 1) {
                        Some(next) if line[byte + 1..].trim().is_empty() => {
                            let indent = next.len() - next.trim_start().len();
                            json!({"line": number + 1, "character": self.character(next, indent)})
                        }
                        _ => at(byte + 1),
                    };
                    if named && !empty && !line[..byte].contains("function") {
                        hints.push(json!({
                            "kind": 2,
                            "position": position,
                            "label": [{"value": "arg:"}],
                            "paddingLeft": false,
                            "paddingRight": true,
                        }));
                    }
                }
            }
            for (found, _) in line.match_indices("function") {
                let Some(open) = line[found..].find('(').map(|at| found + at) else {
                    continue;
                };
                let mut depth = 0;
                let close = line[open..].char_indices().find_map(|(index, ch)| {
                    match ch {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    (depth == 0).then_some(open + index)
                });
                let Some(close) = close else {
                    continue;
                };
                if on("functionReturnTypes") {
                    hints.push(json!({
                        "kind": 1,
                        "position": at(close + 1),
                        "label": [{"value": ": "}, {"value": "Returns"}],
                        "paddingLeft": false,
                        "paddingRight": false,
                    }));
                }
                // A function value: `function(` with nothing between.
                if on("parameterTypes") && open == found + "function".len() {
                    let mut start = open + 1;
                    for part in line[open + 1..close].split(',') {
                        let name = part.trim();
                        let lead = part.len() - part.trim_start().len();
                        if !name.is_empty() && name.chars().all(is_word) {
                            hints.push(json!({
                                "kind": 1,
                                "position": at(start + lead + name.len()),
                                "label": [{"value": ": "}, {"value": "Param"}],
                                "paddingLeft": false,
                                "paddingRight": false,
                            }));
                        }
                        start += part.len() + 1;
                    }
                }
            }
        }
        Some(hints)
    }

    /// The items for a position; `None` when no answer is to be sent.
    fn completion(&self, uri: &str, position: &Value) -> Option<Vec<Value>> {
        let Some((_, text)) = self.documents.get(uri) else {
            return Some(vec![]);
        };
        if !occurrences(text, "CompletionCrashHere").is_empty() {
            std::process::exit(3);
        }
        if !occurrences(text, "CompletionHangHere").is_empty() {
            return None;
        }
        let line = position["line"].as_u64().unwrap_or(0) as usize;
        let content = text.lines().nth(line).unwrap_or("");
        let at = self.byte(
            content,
            position["character"].as_u64().unwrap_or(0) as usize,
        );
        let before = &content[..at];
        let start = before
            .char_indices()
            .rev()
            .take_while(|(_, ch)| is_word(*ch))
            .last()
            .map_or(at, |(index, _)| index);
        let mut items =
            vec![json!({"label": format!("asked: {}", before.trim_start()), "kind": 1})];
        if before[..start].ends_with(['.', ':']) {
            items.push(json!({"label": "memberOne", "kind": 5, "sortText": "0"}));
            items.push(json!({"label": "memberTwo", "kind": 2, "sortText": "1"}));
        } else {
            for (number, other) in text.lines().enumerate() {
                let mut rest = other;
                while let Some(found) = rest.find("local ") {
                    rest = &rest[found + 6..];
                    let name: String = rest.chars().take_while(|ch| is_word(*ch)).collect();
                    if !name.is_empty() && number != line {
                        items.push(json!({"label": name, "kind": 6}));
                    }
                }
            }
            for name in ["print", "self", "_G"] {
                items.push(json!({"label": name, "kind": 6}));
            }
            for word in ["local", "true"] {
                items.push(json!({"label": word, "kind": 14}));
            }
        }
        let here = |from: usize| {
            json!({
                "start": {"line": line, "character": self.character(content, from)},
                "end": {"line": line, "character": self.character(content, at)},
            })
        };
        items.push(json!({"label": "__generated", "kind": 6}));
        items.push(json!({
            "label": "ImportMe",
            "kind": 9,
            "additionalTextEdits": [{
                "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}},
                "newText": "local ImportMe = require(script.Parent.ImportMe)\n",
            }],
        }));
        items.push(json!({
            "label": "EditHere",
            "kind": 6,
            "textEdit": {"range": here(start), "newText": "EditHere"},
        }));
        items.push(json!({
            "label": "EditLine",
            "kind": 6,
            "textEdit": {"range": here(content.len() - content.trim_start().len()), "newText": "EditLine"},
        }));
        items.push(json!({
            "label": "EditElsewhere",
            "kind": 6,
            "textEdit": {
                "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}},
                "newText": "EditElsewhere",
            },
        }));
        items.push(json!({
            "label": "WithCommand",
            "kind": 3,
            "insertText": "WithCommand($1)",
            "insertTextFormat": 2,
            "command": {"title": "", "command": "editor.action.triggerParameterHints"},
            "data": {"from": "luau-lsp"},
        }));
        Some(items)
    }

    fn publish(&self, uri: &str) {
        let Some((version, text)) = self.documents.get(uri) else {
            return;
        };
        if !occurrences(text, "CrashHere").is_empty() {
            let budget = std::env::var("FAKE_LUAU_CRASHES").ok();
            let left = match &budget {
                Some(path) => std::fs::read_to_string(path)
                    .ok()
                    .and_then(|n| n.trim().parse::<u32>().ok())
                    .unwrap_or(0),
                None => 1,
            };
            if left > 0 {
                if let Some(path) = &budget {
                    let _ = std::fs::write(path, (left - 1).to_string());
                }
                std::process::exit(3);
            }
        }
        let mut words = vec!["TypeErrorHere".to_owned()];
        if let Ok(extra) = std::env::var("FAKE_LUAU_WORDS") {
            words.extend(
                extra
                    .split(',')
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned),
            );
        }
        let mut diagnostics = Vec::new();
        for word in &words {
            for place in occurrences(text, word) {
                diagnostics.push(json!({
                    "range": self.range(text, place),
                    "severity": 1,
                    "code": 1000,
                    "source": "Luau",
                    "message": format!("TypeError: Type 'string' could not be converted into 'number' ({word})"),
                }));
            }
        }
        let mut unused_words = vec!["UnusedHere".to_owned()];
        if let Ok(extra) = std::env::var("FAKE_LUAU_UNUSED_WORDS") {
            unused_words.extend(
                extra
                    .split(',')
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned),
            );
        }
        for word in &unused_words {
            let pattern = format!("local {word}");
            for (line, start, end) in occurrences(text, &pattern) {
                let content = text.lines().nth(line).unwrap_or("");
                let after = content.get(end..).and_then(|rest| rest.chars().next());
                if after.is_some_and(is_word) {
                    continue;
                }
                let word_start = start + "local ".len();
                diagnostics.push(json!({
                    "range": self.range(text, (line, word_start, end)),
                    "severity": 2,
                    "code": 7,
                    "source": "Luau",
                    "message": format!("LocalUnused: Variable '{word}' is never used; prefix with '_' to silence"),
                    "tags": [1],
                }));
            }
        }
        let message = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {"uri": uri, "version": version, "diagnostics": diagnostics},
        });
        // The real one publishes twice after a change.
        send(&message);
        send(&message);
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    log(&json!({"argv": arguments}));
    if arguments.first().map(String::as_str) == Some("sourcemap") {
        // `rojo sourcemap <project> --output <file>`.
        let output = arguments
            .iter()
            .position(|argument| argument == "--output")
            .and_then(|at| arguments.get(at + 1));
        if std::env::var("FAKE_ROJO_FAILS").is_ok() {
            eprintln!("fake rojo: the project file is broken");
            std::process::exit(1);
        }
        if let Ok(marker) = std::env::var("FAKE_ROJO_FAILS_FILE")
            && std::path::Path::new(&marker).exists()
        {
            if let Some(path) = output {
                let _ = std::fs::write(path, "TRUNCATED");
            }
            eprintln!("fake rojo: failed mid-write");
            std::process::exit(1);
        }
        match output {
            Some(path)
                if std::fs::write(
                    path,
                    r#"{"name":"fake","className":"DataModel","children":[]}"#,
                )
                .is_ok() =>
            {
                return;
            }
            _ => std::process::exit(1),
        }
    }
    let mut fake = Fake {
        utf8: false,
        documents: HashMap::new(),
        hints: Value::Null,
    };
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut shut_down = false;
    while let Some(message) = read(&mut input) {
        if message["method"] == "initialize"
            && message["params"]["capabilities"]["textDocument"]["completion"].is_object()
        {
            FOR_COMPLETION.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        log(&message);
        let id = message.get("id").cloned();
        let params = &message["params"];
        let uri = params["textDocument"]["uri"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let reply = |result: Value| {
            if let Some(id) = &id {
                send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
            }
        };
        match message["method"].as_str() {
            Some("initialize") => {
                let offered = params["capabilities"]["general"]["positionEncodings"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|name| name == "utf-8"));
                fake.utf8 =
                    offered && std::env::var("FAKE_LUAU_ENCODING").as_deref() != Ok("utf-16");
                reply(json!({"capabilities": {
                    "positionEncoding": if fake.utf8 { "utf-8" } else { "utf-16" },
                    "textDocumentSync": 1,
                    "hoverProvider": true,
                    "definitionProvider": true,
                    "completionProvider": {"triggerCharacters": [".", ":"]},
                    "signatureHelpProvider": {"triggerCharacters": ["(", ","]},
                    "inlayHintProvider": true,
                }}));
            }
            Some("initialized" | "workspace/didChangeConfiguration") => send(&json!({
                "jsonrpc": "2.0",
                "id": "configuration",
                "method": "workspace/configuration",
                "params": {"items": [{"section": "luau-lsp"}]},
            })),
            Some("textDocument/didOpen") => {
                let document = &params["textDocument"];
                fake.documents.insert(
                    uri.clone(),
                    (
                        document["version"].as_i64().unwrap_or(0),
                        document["text"].as_str().unwrap_or("").to_owned(),
                    ),
                );
                fake.publish(&uri);
            }
            Some("textDocument/didChange") => {
                let text = params["contentChanges"][0]["text"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                fake.documents.insert(
                    uri.clone(),
                    (
                        params["textDocument"]["version"].as_i64().unwrap_or(0),
                        text,
                    ),
                );
                fake.publish(&uri);
            }
            Some("textDocument/didClose") => {
                fake.documents.remove(&uri);
            }
            Some("textDocument/hover") => match fake.word_at(&uri, &params["position"]) {
                Some((word, _)) if word == "HangHere" => {}
                Some((word, place)) => {
                    let text = &fake.documents[&uri].1;
                    reply(json!({
                        "contents": {"kind": "markdown", "value": format!("fake: {word}")},
                        "range": fake.range(text, place),
                    }));
                }
                None => reply(Value::Null),
            },
            Some("textDocument/definition") => {
                let found = fake
                    .word_at(&uri, &params["position"])
                    .and_then(|(word, asked)| {
                        let text = &fake.documents[&uri].1;
                        let all = occurrences(text, &word);
                        let line =
                            |place: &(usize, usize, usize)| text.lines().nth(place.0).unwrap_or("");
                        // A `local` or a parameter first, then a member in the
                        // generated type, then the first mention. Its own
                        // position is not a definition.
                        let declared = all.iter().find(|place| {
                            line(place)[..place.1].ends_with("local ")
                                || line(place).starts_with("function ")
                        });
                        let typed = all
                            .iter()
                            .find(|place| line(place).starts_with("export type "));
                        let place = *declared.or(typed).or(all.first())?;
                        (place != asked)
                            .then(|| json!([{"uri": uri, "range": fake.range(text, place)}]))
                    });
                reply(found.unwrap_or(Value::Null));
            }
            Some("textDocument/completion") => {
                // No answer for a document that says so.
                if let Some(items) = fake.completion(&uri, &params["position"]) {
                    reply(json!({"isIncomplete": false, "items": items}));
                }
            }
            Some("textDocument/signatureHelp") => {
                let found = fake.documents.get(&uri).and_then(|(_, text)| {
                    let line = params["position"]["line"].as_u64()? as usize;
                    let content = text.lines().nth(line)?;
                    let at = fake.byte(content, params["position"]["character"].as_u64()? as usize);
                    Some((
                        content.get(..at)?.trim_start().to_owned(),
                        content.get(at..)?.to_owned(),
                        !occurrences(text, "CompletionHangHere").is_empty(),
                    ))
                });
                match found {
                    // No answer.
                    Some((_, _, true)) => {}
                    Some((before, after, _)) if before.contains('(') => reply(json!({
                        "signatures": [{
                            "label": format!("asked: {before}|{after}"),
                            "parameters": [{"label": [0, 5]}],
                        }],
                        "activeSignature": 0,
                        "activeParameter": 0,
                    })),
                    _ => {
                        reply(json!({"signatures": [], "activeSignature": 0, "activeParameter": 0}))
                    }
                }
            }
            Some("textDocument/inlayHint") => {
                // No answer for a document that says so.
                if let Some(hints) = fake.inlay_hints(&uri) {
                    reply(Value::Array(hints));
                }
            }
            Some("shutdown") => {
                shut_down = true;
                reply(Value::Null);
            }
            Some("exit") => std::process::exit(if shut_down { 0 } else { 1 }),
            // Other requests are answered with nothing; notifications and
            // responses need no answer.
            Some(_) => reply(Value::Null),
            // The answer to the configuration request.
            None if message["id"] == "configuration" => {
                fake.hints = message["result"][0]["inlayHints"].clone();
            }
            None => {}
        }
    }
    // The input ended. The real luau-lsp ends through `std::terminate` here
    // when no `shutdown` came first, and prints `terminate called without an
    // active exception`; a test can see that it would have.
    if !shut_down {
        log(&json!({"end": "the input closed without a shutdown"}));
    }
}
