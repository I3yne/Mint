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
//! `FAKE_LUAU_LOG=<file>` records the arguments and every message received,
//! one JSON value per line. `FAKE_LUAU_ENCODING=utf-16` makes it decline
//! utf-8 positions, as an older luau-lsp would.
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};

fn log(value: &Value) {
    let Ok(path) = std::env::var("FAKE_LUAU_LOG") else {
        return;
    };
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
        for place in occurrences(text, "UnusedHere") {
            diagnostics.push(json!({
                "range": self.range(text, place),
                "severity": 2,
                "code": 7,
                "source": "Luau",
                "message": "LocalUnused: Variable 'UnusedHere' is never used; prefix with '_' to silence",
                "tags": [1],
            }));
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
        if std::env::var("FAKE_ROJO_FAILS").is_ok() {
            eprintln!("fake rojo: the project file is broken");
            std::process::exit(1);
        }
        let output = arguments
            .iter()
            .position(|argument| argument == "--output")
            .and_then(|at| arguments.get(at + 1));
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
    };
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut shut_down = false;
    while let Some(message) = read(&mut input) {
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
                }}));
            }
            Some("initialized") => send(&json!({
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
            Some("shutdown") => {
                shut_down = true;
                reply(Value::Null);
            }
            Some("exit") => std::process::exit(if shut_down { 0 } else { 1 }),
            // Other requests are answered with nothing; notifications and
            // responses need no answer.
            Some(_) => reply(Value::Null),
            None => {}
        }
    }
}
