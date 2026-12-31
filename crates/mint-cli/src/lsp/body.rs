//! Completion inside function bodies: the second luau-lsp (D153, D154).
//!
//! A line that is being typed does not compile, so there is no generated
//! text for it, and only the compiler knows what the line means there (a
//! bare field is `self.field`). For a completion request in a function body
//! the server therefore:
//!
//! 1. builds copies of the buffer in which the word at the cursor is a
//!    marker and the line is closed (`mint_core::complete::probe`);
//! 2. has the project's compiler thread compile them until one compiles
//!    (`ProbeJob` in `server.rs`), which also gives it what luau-lsp needs
//!    to follow that check;
//! 3. takes the marker out of the generated module again and gives the
//!    modules to a luau-lsp process that is used for nothing else. The
//!    process that reports type errors is not given this text: it is not the
//!    text of any check, and its diagnostics would be about code nobody
//!    wrote. (To use one process instead, this is the place: give
//!    `Prepared` to `Project::luau` and hold back what it publishes until
//!    the next check has been given to it.)
//! 4. asks it for completion where the marker stood, keeps the items whose
//!    place in the `.mint` file is certain (`keep_item`), and adds them to
//!    Mint's own.
//!
//! Whenever a step gives nothing (no copy compiles because another file has
//! an error, luau-lsp is missing, it does not answer in time, it exits) the
//! answer is Mint's own items. Nothing is guessed.
use super::features::At;
use super::luau::{self, Event, Spawned, Sync};
use super::rpc::{self, Message};
use super::server::{Event as ServerEvent, ProbeJob, Probed, Server, Work};
use super::text::{self, Encoding};
use super::trace::{self, trace};
use mint_core::build::Check;
use mint_core::complete::probe::{self, Place, Probe};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, SyncSender};
use std::time::{Duration, Instant};

/// A request that has no answer from luau-lsp after this long is answered
/// with Mint's own items. Same as the first luau-lsp's `REQUEST_PATIENCE`:
/// the first completion of a new process waits for it to load the Roblox
/// definitions, which took 4 to 6 seconds on a slower machine.
const ASK_PATIENCE: Duration = Duration::from_secs(10);
/// luau-lsp must answer `initialize` within this long.
const START_PATIENCE: Duration = Duration::from_secs(30);
/// Three unexpected exits within this window end the starts.
const CRASH_WINDOW: Duration = Duration::from_secs(60);
const CRASH_LIMIT: usize = 3;

/// LSP `CompletionItemKind` of a keyword.
const KEYWORD: u64 = 14;
/// The Luau keywords that are values or start one. The words that start a
/// statement are Mint's to offer (`mint_core::complete`), because not every
/// Luau statement is a Mint statement.
const VALUE_WORDS: [&str; 7] = ["true", "false", "nil", "not", "and", "or", "function"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// No process is running; one is started when it is needed.
    Idle,
    /// Started; `initialize` not answered yet.
    Starting,
    Ready,
    /// The program could not be started.
    Missing,
    /// It exited unexpectedly too often.
    GaveUp,
    /// Stopped on purpose (shutdown, or the project was let go).
    Stopped,
}

/// What luau-lsp was asked.
struct Asked {
    id: i64,
    /// 0-based line of the cursor in the generated module, and the line.
    line: usize,
    generated_line: String,
    /// 1-based column of the cursor in it, in characters.
    column: usize,
}

/// What the editor asked for at a position in a function body.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Want {
    Completion,
    /// `textDocument/signatureHelp`: luau-lsp's answer has no positions in
    /// it, so it is passed on as it is.
    Signature,
}

/// A request that waits: for the compiler thread, then for luau-lsp.
struct Ask {
    editor_id: Value,
    want: Want,
    /// The number the compiler thread answers under.
    number: u64,
    cancel: Arc<AtomicBool>,
    /// Mint's own items: the whole answer when luau-lsp adds nothing.
    mint: Vec<Value>,
    probe: Probe,
    path: PathBuf,
    /// The cursor in the source: 1-based line and column, and the line.
    line: usize,
    column: usize,
    source_line: String,
    original_line: String,
    canonical_text: String,
    map: Option<mint_core::syntax::SyntaxMap>,
    /// Every word of the buffer.
    words: HashSet<String>,
    deadline: Instant,
    asked: Option<Asked>,
}

/// The modules of a probe that compiled, ready for luau-lsp.
struct Prepared {
    check: Box<Check>,
    sync: Sync,
    /// The module the cursor is in, and the cursor in it.
    output: PathBuf,
    place: Place,
}

pub(super) struct Body {
    root: PathBuf,
    state: State,
    /// Counts started processes; events of an older one are ignored.
    epoch: u64,
    child: Option<Child>,
    writer: Option<Sender<Vec<u8>>>,
    command: Option<(PathBuf, Vec<String>)>,
    started: Instant,
    initialize_id: i64,
    encoding: Encoding,
    next_id: i64,
    /// What luau-lsp is told when it asks for its configuration.
    settings: Value,
    /// The modules luau-lsp holds as open documents: version, hash of text.
    open: BTreeMap<PathBuf, (i64, u64)>,
    /// Disk hash of each module as luau-lsp was last told (or first saw it).
    disk_seen: HashMap<PathBuf, u64>,
    /// The requests that wait: at most one of each kind.
    asks: Vec<Ask>,
    /// What to give luau-lsp and ask as soon as it has started, at most one
    /// of each kind: the modules, the number of the request, the trigger
    /// character.
    waiting: Vec<(Prepared, u64, Option<char>, Want)>,
    crashes: Vec<Instant>,
    numbers: u64,
    /// Processes started, requests sent, items received and kept: for the
    /// debug state.
    stats: [u64; 4],
}

impl Drop for Body {
    /// However the server ends, luau-lsp does not outlive it.
    fn drop(&mut self) {
        self.kill();
    }
}

impl Body {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            state: State::Idle,
            epoch: 0,
            child: None,
            writer: None,
            command: None,
            started: Instant::now(),
            initialize_id: 0,
            encoding: Encoding::Utf16,
            next_id: 0,
            settings: Value::Null,
            open: BTreeMap::new(),
            disk_seen: HashMap::new(),
            asks: Vec::new(),
            waiting: Vec::new(),
            crashes: Vec::new(),
            numbers: 0,
            stats: [0; 4],
        }
    }

    /// Kill the process, then close its input: in that order. A luau-lsp
    /// that reads the end of its input without a `shutdown` before it ends
    /// through `std::terminate`, prints `terminate called without an active
    /// exception` and aborts (its message thread is never joined:
    /// `src/main.cpp` and `LanguageServer.cpp` of 1.70.1; seen in a run).
    /// With the pipe closed first there was a moment in which it could do
    /// that before the kill arrived. That moment was not hit in 65 restarts
    /// here; the order removes it.
    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.writer = None;
    }

    /// Stop for good. Nothing of value is lost with this process, so it is
    /// not asked first. Returns the answers to the requests that were
    /// waiting, for the caller to send: an editor may wait without limit.
    #[must_use]
    pub(super) fn stop(&mut self) -> Vec<Value> {
        if self.child.is_some() {
            trace!("completion: the second luau-lsp is stopped");
        }
        self.state = State::Stopped;
        self.waiting.clear();
        self.kill();
        std::mem::take(&mut self.asks)
            .into_iter()
            .map(|ask| {
                ask.cancel.store(true, Ordering::Relaxed);
                rpc::response(
                    &ask.editor_id,
                    match ask.want {
                        Want::Completion => reply(ask.mint, false),
                        Want::Signature => Value::Null,
                    },
                )
            })
            .collect()
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        let starting = (self.state == State::Starting).then(|| self.started + START_PATIENCE);
        self.asks
            .iter()
            .map(|ask| ask.deadline)
            .chain(starting)
            .min()
    }

    /// Something is still on its way (test hook `mint/debug/settled`).
    pub(super) fn busy(&self) -> bool {
        !self.asks.is_empty() || self.state == State::Starting
    }

    pub(super) fn state(&self) -> Value {
        json!({
            "state": format!("{:?}", self.state),
            "open": self.open.len(),
            "started": self.stats[0],
            "asked": self.stats[1],
            "received": self.stats[2],
            "kept": self.stats[3],
        })
    }

    fn write(&self, message: &Value) {
        if let Some(writer) = &self.writer {
            let mut frame = Vec::new();
            if rpc::write_frame(&mut frame, message).is_ok() {
                // A failed send means the process is gone; the reader
                // thread reports that.
                let _ = writer.send(frame);
            }
        }
    }

    fn notify(&self, method: &str, params: Value) {
        self.write(&rpc::notification(method, params));
    }

    /// Start the process and send `initialize`. `Err` is why it did not
    /// start.
    fn start(
        &mut self,
        events: &SyncSender<ServerEvent>,
        command: (PathBuf, Vec<String>),
        snippets: bool,
    ) -> Result<(), String> {
        self.kill();
        self.open.clear();
        self.disk_seen.clear();
        self.epoch += 1;
        trace!(
            "completion: a second luau-lsp is started: {} {}",
            mint_core::paths::display_path(&command.0),
            command.1.join(" ")
        );
        let spawned = luau::spawn(&self.root, &command, self.epoch, events, ServerEvent::Body);
        self.command = Some(command);
        let Spawned { child, writer } = match spawned {
            Ok(spawned) => spawned,
            Err(reason) => {
                self.state = State::Missing;
                return Err(reason);
            }
        };
        self.child = Some(child);
        self.writer = Some(writer);
        self.state = State::Starting;
        self.started = Instant::now();
        self.stats[0] += 1;
        self.next_id += 1;
        self.initialize_id = self.next_id;
        self.write(&rpc::request(
            self.initialize_id,
            "initialize",
            luau::initialize_params(&self.root, Some(snippets)),
        ));
        Ok(())
    }

    /// Bring luau-lsp's documents in line with a probe that compiled: the
    /// cursor's module as `place` has it, every other module whose checked
    /// text is not what is on disk, and nothing else.
    fn give(&mut self, prepared: &Prepared) {
        let mut settings = prepared.sync.settings.clone();
        // Automatic imports edit the top of the generated module, which has
        // no place in the `.mint` file (D154).
        //
        // Fragment autocomplete answers from the module as it was last
        // checked in full, plus the statement at the cursor. A probe often
        // adds a `require` at the top of the module (the first mention of
        // another class), which that misses: measured with luau-lsp 1.70.1,
        // `Enemy.` then gets no items at all.
        settings["completion"] =
            json!({"imports": {"enabled": false}, "enableFragmentAutocomplete": false});
        self.settings = settings;
        let first = self.disk_seen.is_empty();
        let mut changed_on_disk = Vec::new();
        let mut listed: HashSet<&Path> = HashSet::new();
        for file in &prepared.sync.files {
            listed.insert(&file.path);
            let uri = text::path_to_uri(&file.path);
            if !first {
                let prev = self.disk_seen.get(&file.path).copied().unwrap_or(0);
                if prev != file.disk {
                    let change_type = match (prev, file.disk) {
                        (0, _) => 1,
                        (_, 0) => 3,
                        _ => 2,
                    };
                    changed_on_disk.push(json!({"uri": uri, "type": change_type}));
                }
            }
            self.disk_seen.insert(file.path.clone(), file.disk);
        }
        let gone_disk: Vec<(PathBuf, u64)> = self
            .disk_seen
            .iter()
            .filter(|(path, _)| !listed.contains(path.as_path()))
            .map(|(path, disk)| (path.clone(), *disk))
            .collect();
        for (path, prev_disk) in gone_disk {
            self.disk_seen.remove(&path);
            if !first && prev_disk != 0 {
                changed_on_disk.push(json!({"uri": text::path_to_uri(&path), "type": 3}));
            }
        }
        if !changed_on_disk.is_empty() {
            self.notify(
                "workspace/didChangeWatchedFiles",
                json!({"changes": changed_on_disk}),
            );
        }
        if prepared.sync.sourcemap_changed || first {
            self.notify(
                "workspace/didChangeWatchedFiles",
                json!({"changes": [{"uri": text::path_to_uri(&prepared.sync.sourcemap), "type": 2}]}),
            );
        }
        for file in &prepared.sync.files {
            let content = if file.path == prepared.output {
                Some(prepared.place.text.as_str())
            } else if file.differs {
                prepared
                    .check
                    .output(&file.path)
                    .and_then(|bytes| std::str::from_utf8(bytes).ok())
            } else {
                None
            };
            let uri = text::path_to_uri(&file.path);
            match content {
                Some(content) => {
                    let hash = luau::hash_of(content.as_bytes());
                    match self.open.get_mut(&file.path) {
                        None => {
                            self.open.insert(file.path.clone(), (1, hash));
                            self.notify(
                                "textDocument/didOpen",
                                json!({"textDocument": {"uri": uri, "languageId": "luau", "version": 1, "text": content}}),
                            );
                        }
                        Some((version, held)) if *held != hash => {
                            *version += 1;
                            *held = hash;
                            let version = *version;
                            self.notify(
                                "textDocument/didChange",
                                json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": content}]}),
                            );
                        }
                        Some(_) => {}
                    }
                }
                None if self.open.remove(&file.path).is_some() => {
                    self.notify(
                        "textDocument/didClose",
                        json!({"textDocument": {"uri": uri}}),
                    );
                }
                None => {}
            }
        }
        let gone: Vec<PathBuf> = self
            .open
            .keys()
            .filter(|path| !listed.contains(path.as_path()))
            .cloned()
            .collect();
        for path in gone {
            self.open.remove(&path);
            self.notify(
                "textDocument/didClose",
                json!({"textDocument": {"uri": text::path_to_uri(&path)}}),
            );
        }
    }

    /// Ask for completion at the cursor of `prepared`. Returns what was
    /// asked.
    fn request(&mut self, prepared: &Prepared, member: Option<char>, want: Want) -> Asked {
        self.next_id += 1;
        self.stats[1] += 1;
        let line = prepared.place.line - 1;
        let generated_line = prepared
            .place
            .text
            .split('\n')
            .nth(line)
            .unwrap_or("")
            .to_owned();
        trace!(
            "{} in a body: luau-lsp is asked at line {} column {} of {}: `{}`",
            match want {
                Want::Completion => "completion",
                Want::Signature => "signature help",
            },
            prepared.place.line,
            prepared.place.column,
            trace::shown(&prepared.output, Some(&self.root)),
            generated_line.trim()
        );
        let mut params = json!({
            "textDocument": {"uri": text::path_to_uri(&prepared.output)},
            "position": text::position(
                line,
                text::character(&generated_line, prepared.place.column, self.encoding),
            ),
        });
        let method = match want {
            Want::Completion => {
                params["context"] = match member {
                    Some(ch) => json!({"triggerKind": 2, "triggerCharacter": ch.to_string()}),
                    None => json!({"triggerKind": 1}),
                };
                "textDocument/completion"
            }
            Want::Signature => "textDocument/signatureHelp",
        };
        self.write(&rpc::request(self.next_id, method, params));
        Asked {
            id: self.next_id,
            line,
            generated_line,
            column: prepared.place.column,
        }
    }
}

/// The reply for a completion request.
fn reply(items: Vec<Value>, incomplete: bool) -> Value {
    json!({"isIncomplete": incomplete, "items": items})
}

fn chars_between(line: &str, from: usize, to: usize) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    (from >= 1 && from <= to && to <= chars.len() + 1)
        .then(|| chars[from - 1..to - 1].iter().collect())
}

/// What is kept of one of luau-lsp's completion items (D154). Its items are
/// about the generated module; one is shown in the `.mint` file only when
/// what it does there is certain:
///
/// * a label that starts with `__` is a name Mint generated: dropped;
/// * `additionalTextEdits` edit some other place of the generated module:
///   dropped;
/// * a `textEdit` is kept when its range lies on the cursor's line, around
///   the cursor, and the text it covers is the same in the source line; the
///   range is then the same distance from the cursor there. Otherwise the
///   item is dropped;
/// * where a free name is typed (not a member after `.` or `:`), a name is
///   kept when the compiler resolves it in a `.mint` body too: it is a word
///   of the buffer, `self`, or a global Mint knows. Of the keywords only
///   those that are values stay;
/// * `command` (a VS Code command) and `data` (luau-lsp has no resolve) are
///   removed.
fn keep_item(
    item: &Value,
    ask: &Ask,
    asked: &Asked,
    luau: Encoding,
    editor: Encoding,
) -> Option<Value> {
    let label = item["label"].as_str()?;
    if label.starts_with("__") {
        return None;
    }
    if item
        .get("additionalTextEdits")
        .and_then(Value::as_array)
        .is_some_and(|edits| !edits.is_empty())
    {
        return None;
    }
    if !ask.probe.member {
        if label == "self" && !ask.probe.allow_self {
            return None;
        }
        if item["kind"].as_u64() == Some(KEYWORD) {
            if !VALUE_WORDS.contains(&label) {
                return None;
            }
        } else if label != "self"
            && !mint_core::complete::known_global(label)
            && !ask.words.contains(label)
        {
            return None;
        }
    }
    let mut kept = item.clone();
    if let Some(edit) = item.get("textEdit").filter(|edit| !edit.is_null()) {
        let range = edit.get("range")?;
        let (start, end) = (&range["start"], &range["end"]);
        if start["line"].as_u64() != Some(asked.line as u64)
            || end["line"].as_u64() != Some(asked.line as u64)
        {
            return None;
        }
        let from = text::column(&asked.generated_line, start["character"].as_u64()?, luau);
        let to = text::column(&asked.generated_line, end["character"].as_u64()?, luau);
        // A position past the end of the line, or inside a character, is
        // not a place in the text that was given.
        if json!(text::character(&asked.generated_line, from, luau)) != start["character"]
            || json!(text::character(&asked.generated_line, to, luau)) != end["character"]
        {
            return None;
        }
        if from > asked.column || to < asked.column {
            return None;
        }
        let (before, after) = (asked.column - from, to - asked.column);
        let source_from = ask
            .column
            .checked_sub(before)
            .filter(|column| *column >= 1)?;
        let source_to = ask.column + after;
        let generated = chars_between(&asked.generated_line, from, to)?;
        let source = chars_between(&ask.source_line, source_from, source_to)?;
        if generated != source {
            return None;
        }
        let (out_line, out_from, out_to, out_text) = match &ask.map {
            Some(map) => {
                let (first_line, from) =
                    map.original_position(&ask.canonical_text, ask.line, source_from);
                let (_, to) = map.original_position(&ask.canonical_text, ask.line, source_to);
                (first_line, from, to, ask.original_line.as_str())
            }
            None => (ask.line, source_from, source_to, ask.source_line.as_str()),
        };
        kept["textEdit"]["range"] = json!({
            "start": text::position(out_line - 1, text::character(out_text, out_from, editor)),
            "end": text::position(out_line - 1, text::character(out_text, out_to, editor)),
        });
    }
    if let Some(fields) = kept.as_object_mut() {
        fields.remove("command");
        fields.remove("data");
    }
    // After Mint's own items, in luau-lsp's order.
    kept["sortText"] = json!(format!("1{}", item["sortText"].as_str().unwrap_or(label)));
    Some(kept)
}

impl Server {
    /// Whether completion in a body may ask an analyzer at all in this
    /// project.
    fn body_possible(&self, root: &Path) -> bool {
        if !(self.options.luau && self.options.body_completion) {
            return false;
        }
        let Some(project) = self.projects.get(root) else {
            return false;
        };
        #[cfg(feature = "internal-luau")]
        if self.options.internal_engine {
            return project.internal.is_some();
        }
        !project.luau.unavailable()
            && !matches!(
                project.body.state,
                State::Missing | State::GaveUp | State::Stopped
            )
    }

    /// Completion or signature help in a body from the in-process engine
    /// (`luauEngine: "internal"`): give it the probe's generated module, ask
    /// at the cursor, and restore the module the last check produced.
    #[cfg(feature = "internal-luau")]
    fn body_internal(&mut self, root: &Path, number: u64, prepared: Prepared) {
        let output = prepared.output.clone();
        let name = output.to_string_lossy().into_owned();
        let original = prepared
            .check
            .output(&output)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or("")
            .to_owned();
        let line0 = (prepared.place.line.saturating_sub(1)) as u32;
        let starts = text::line_starts(&prepared.place.text);
        let generated_line = text::line_text(
            &prepared.place.text,
            &starts,
            prepared.place.line.saturating_sub(1),
        )
        .to_owned();
        let byte_column = u32::try_from(text::character(
            &generated_line,
            prepared.place.column,
            Encoding::Utf8,
        ))
        .unwrap_or(0);
        let Some((want, word, typed)) = self.projects.get(root).and_then(|project| {
            project
                .body
                .asks
                .iter()
                .find(|ask| ask.number == number)
                .map(|ask| (ask.want, ask.probe.word.clone(), ask.probe.typed))
        }) else {
            return;
        };
        let mut items = Vec::new();
        let mut signature = None;
        if !self
            .projects
            .get(root)
            .is_some_and(|project| project.internal.is_some())
        {
            self.body_finish(root, number, None, false);
            return;
        }
        {
            let Some(project) = self.projects.get_mut(root) else {
                return;
            };
            let Some(state) = project.internal.as_mut() else {
                return;
            };
            for (path, bytes) in &prepared.check.outputs {
                if !luau::is_module(path) {
                    continue;
                }
                let module = path.to_string_lossy().into_owned();
                let text = if *path == output {
                    prepared.place.text.as_str()
                } else {
                    std::str::from_utf8(bytes).unwrap_or("")
                };
                let node = state.nodes.get(&module).cloned().unwrap_or_default();
                state.engine.set_module(&module, text, &node);
            }
            match want {
                Want::Signature => {
                    signature = state.engine.signature_help(&name, line0, byte_column);
                }
                Want::Completion => {
                    let entries = state.engine.completion(&name, line0, byte_column);
                    let start_char = prepared.place.column.saturating_sub(typed);
                    let end_char = start_char + word.chars().count();
                    let start_units = text::character(&generated_line, start_char, Encoding::Utf8);
                    let end_units = text::character(&generated_line, end_char, Encoding::Utf8);
                    let edit = json!({
                        "range": {
                            "start": {"line": line0, "character": start_units},
                            "end": {"line": line0, "character": end_units},
                        },
                        "newText": "",
                    });
                    for (index, entry) in entries.iter().enumerate() {
                        let kind = match entry.kind.as_str() {
                            "property"
                                if entry.detail.starts_with('(') || entry.detail.contains("->") =>
                            {
                                2
                            }
                            "property" => 5,
                            "binding" => 6,
                            "keyword" => 14,
                            "string" => 12,
                            "type" => 25,
                            "module" | "require" => 9,
                            "generated" => 3,
                            _ => 5,
                        };
                        let mut item = json!({
                            "label": entry.label,
                            "kind": kind,
                            "detail": entry.detail,
                            "sortText": format!("{index:04}"),
                            "filterText": entry.label,
                            "insertTextFormat": 1,
                            "textEdit": edit,
                        });
                        item["textEdit"]["newText"] = json!(entry.insert_text);
                        if entry.deprecated {
                            item["tags"] = json!([1]);
                        }
                        items.push(item);
                    }
                }
            }
            let node = state.nodes.get(&name).cloned().unwrap_or_default();
            state.engine.set_module(&name, &original, &node);
        }
        let asked = (want == Want::Signature && signature.is_some()) || (want == Want::Completion);
        if asked
            && let Some(project) = self.projects.get_mut(root)
            && let Some(ask) = project
                .body
                .asks
                .iter_mut()
                .find(|ask| ask.number == number)
        {
            ask.asked = Some(Asked {
                id: 0,
                line: line0 as usize,
                generated_line,
                column: prepared.place.column,
            });
        }
        match want {
            Want::Completion => {
                let result = Value::Array(items);
                self.body_finish(root, number, Some(&result), false);
            }
            Want::Signature => {
                self.body_finish(root, number, signature.as_ref(), false);
            }
        }
    }

    /// A completion request in a function body: have the compiler thread
    /// probe it. `mint` are Mint's own items for the position. Returns them
    /// back when nothing is asked; otherwise the request is answered later.
    pub(super) fn body_ask(
        &mut self,
        id: &Value,
        at: &At,
        buffer: String,
        probe: Probe,
        mint: Vec<Value>,
        want: Want,
    ) -> Option<Vec<Value>> {
        if !self.body_possible(&at.root) {
            return Some(mint);
        }
        // One request of a kind at a time: the editor has no use for the
        // older one.
        let older = self.projects.get(&at.root).and_then(|project| {
            project
                .body
                .asks
                .iter()
                .find(|ask| ask.want == want)
                .map(|ask| ask.number)
        });
        if let Some(older) = older {
            self.body_finish(&at.root, older, None, false);
        }
        let rojo = self.options.rojo.clone();
        let prepare_luau = !self.internal_answers();
        let Some(project) = self.projects.get_mut(&at.root) else {
            return Some(mint);
        };
        let body = &mut project.body;
        body.numbers += 1;
        let number = body.numbers;
        let cancel = Arc::new(AtomicBool::new(false));
        let job = ProbeJob {
            number,
            want,
            path: at.path.clone(),
            changes: std::mem::take(&mut project.pending),
            buffer,
            copies: probe.copies.iter().map(|copy| copy.text.clone()).collect(),
            cancel: cancel.clone(),
            rojo,
            prepare_luau,
        };
        if project.jobs.send(Work::Probe(job)).is_err() {
            return Some(mint);
        }
        trace!(
            "{} in a body: {} line {} column {}, {} copies to compile",
            match want {
                Want::Completion => "completion",
                Want::Signature => "signature help",
            },
            trace::shown(&at.path, Some(&at.root)),
            at.line,
            at.column,
            probe.copies.len()
        );
        let starts = text::line_starts(&at.text);
        let original_line = text::line_text(
            &at.original_text,
            &text::line_starts(&at.original_text),
            at.line - 1,
        )
        .to_owned();
        let canonical_text = at.text.clone();
        let mut words = HashSet::new();
        let mut word = String::new();
        for ch in at.text.chars().chain(std::iter::once(' ')) {
            if ch.is_alphanumeric() || ch == '_' {
                word.push(ch);
            } else if !word.is_empty() {
                words.insert(std::mem::take(&mut word));
            }
        }
        body.asks.push(Ask {
            editor_id: id.clone(),
            want,
            number,
            cancel,
            mint,
            probe,
            path: at.path.clone(),
            line: at.line,
            column: at.column,
            source_line: text::line_text(&at.text, &starts, at.line - 1).to_owned(),
            original_line,
            canonical_text,
            map: at.map.clone(),
            words,
            deadline: Instant::now() + ASK_PATIENCE,
            asked: None,
        });
        None
    }

    /// Answer the waiting request `number`: completion with Mint's own items
    /// and, when luau-lsp answered, what is kept of its items; signature
    /// help with luau-lsp's answer or nothing. `incomplete` asks the editor
    /// to ask again at the next keystroke.
    fn body_finish(&mut self, root: &Path, number: u64, result: Option<&Value>, incomplete: bool) {
        let editor = self.encoding;
        let internal = self.internal_answers();
        let Some(project) = self.projects.get_mut(root) else {
            return;
        };
        let body = &mut project.body;
        let Some(index) = body.asks.iter().position(|ask| ask.number == number) else {
            return;
        };
        let ask = body.asks.swap_remove(index);
        ask.cancel.store(true, Ordering::Relaxed);
        if ask.want == Want::Signature {
            // Text about the call, and which parameter the cursor is at:
            // nothing in it is a position in the generated module.
            let answer = match (result, &ask.asked) {
                (Some(result), Some(_))
                    if result["signatures"]
                        .as_array()
                        .is_some_and(|list| !list.is_empty()) =>
                {
                    result.clone()
                }
                (None, Some(asked)) => {
                    body.notify("$/cancelRequest", json!({"id": asked.id}));
                    Value::Null
                }
                _ => Value::Null,
            };
            self.send(&rpc::response(&ask.editor_id, answer));
            return;
        }
        let mut items = Vec::new();
        match (result, &ask.asked) {
            (Some(result), Some(asked)) => {
                let received: &[Value] = result
                    .as_array()
                    .or_else(|| result["items"].as_array())
                    .map_or(&[], Vec::as_slice);
                let luau_encoding = if internal {
                    Encoding::Utf8
                } else {
                    body.encoding
                };
                let mut luau_kept = Vec::new();
                for item in received {
                    if let Some(kept) = keep_item(item, &ask, asked, luau_encoding, editor) {
                        luau_kept.push(kept);
                    }
                }
                // For `.` / `:` member access, put luau-lsp's items first so its
                // resolved types and snippet formatting (`Count()$0`) win on matching
                // labels, then append any Mint-known members not already present.
                let mut labels: HashSet<String> = HashSet::new();
                if ask.probe.member {
                    let mut kept_count = 0usize;
                    for kept in luau_kept {
                        if let Some(label) = kept["label"].as_str()
                            && labels.insert(label.to_owned())
                        {
                            items.push(kept);
                            kept_count += 1;
                        }
                    }
                    let mut mint_added = 0usize;
                    for mint_item in &ask.mint {
                        if let Some(label) = mint_item["label"].as_str()
                            && labels.insert(label.to_owned())
                        {
                            items.push(mint_item.clone());
                            mint_added += 1;
                        }
                    }
                    body.stats[2] += received.len() as u64;
                    body.stats[3] += kept_count as u64;
                    trace!(
                        "completion in a body: luau-lsp gave {} item(s), {} kept, {} of Mint's own",
                        received.len(),
                        kept_count,
                        mint_added
                    );
                } else {
                    items.extend(ask.mint.iter().cloned());
                    for item in &items {
                        if let Some(label) = item["label"].as_str() {
                            labels.insert(label.to_owned());
                        }
                    }
                    let mint_count = items.len();
                    for kept in luau_kept {
                        if let Some(label) = kept["label"].as_str()
                            && labels.insert(label.to_owned())
                        {
                            items.push(kept);
                        }
                    }
                    let kept_count = items.len() - mint_count;
                    body.stats[2] += received.len() as u64;
                    body.stats[3] += kept_count as u64;
                    trace!(
                        "completion in a body: luau-lsp gave {} item(s), {} kept, {} of Mint's own",
                        received.len(),
                        kept_count,
                        mint_count
                    );
                }
            }
            (_, Some(asked)) => {
                // Asked, and no answer will be used.
                items.extend(ask.mint);
                body.notify("$/cancelRequest", json!({"id": asked.id}));
            }
            _ => {
                items.extend(ask.mint);
            }
        }
        self.send(&rpc::response(&ask.editor_id, reply(items, incomplete)));
    }

    /// The compiler thread finished a probe.
    pub(super) fn body_probed(&mut self, probed: Probed) {
        let root = probed.root;
        let events = self.events.clone();
        let snippets = self.snippets;
        let Some(project) = self.projects.get_mut(&root) else {
            return;
        };
        let body = &mut project.body;
        let Some(ask) = body.asks.iter().find(|ask| ask.number == probed.number) else {
            // Answered already: a newer request took its place, or the
            // editor cancelled it.
            return;
        };
        let prepared = probed.found.and_then(|(check, sync, copy)| {
            if sync.blocked.is_some() {
                return None;
            }
            let output = check
                .sources
                .iter()
                .find(|source| source.path == ask.path)?
                .output
                .clone();
            let generated = std::str::from_utf8(check.output(&output)?).ok()?;
            let place = probe::place(generated, &ask.probe, ask.probe.copies.get(copy)?)?;
            Some(Prepared {
                check,
                sync,
                output,
                place,
            })
        });
        let Some(prepared) = prepared else {
            trace!(
                "completion in a body: no copy compiles, or the cursor is not found in the generated module; luau-lsp is not asked"
            );
            self.body_finish(&root, probed.number, None, false);
            return;
        };
        #[cfg(feature = "internal-luau")]
        if self.options.internal_engine {
            self.body_internal(&root, probed.number, prepared);
            return;
        }
        // The character that brought the request, when nothing is typed
        // after it yet.
        let member = ask
            .probe
            .member
            .then(|| {
                ask.source_line
                    .chars()
                    .nth(ask.probe.start.saturating_sub(2))
            })
            .flatten()
            .filter(|_| ask.probe.typed == 0);
        let want = ask.want;
        let command = (
            prepared.sync.program.clone(),
            prepared.sync.arguments.clone(),
        );
        // Changed flags or a changed program: start again.
        if body.command.as_ref() != Some(&command) && body.child.is_some() {
            body.kill();
            body.state = State::Idle;
        }
        let mut failure = None;
        if body.state == State::Idle {
            failure = body.start(&events, command, snippets).err();
        }
        match body.state {
            State::Ready => {
                body.give(&prepared);
                let asked = body.request(&prepared, member, want);
                if let Some(ask) = body.asks.iter_mut().find(|ask| ask.number == probed.number) {
                    ask.asked = Some(asked);
                }
            }
            State::Starting => {
                // Asked as soon as luau-lsp has started. The editor waits
                // (measured: two seconds for the first answer), or sends a
                // newer request when more is typed.
                body.waiting.retain(|(_, _, _, other)| *other != want);
                body.waiting.push((prepared, probed.number, member, want));
            }
            State::Idle | State::Missing | State::GaveUp | State::Stopped => {
                self.body_finish(&root, probed.number, None, false);
            }
        }
        if let Some(reason) = failure {
            // The process that checks types has said so to the user, or
            // will: the program is the same.
            self.log(
                2,
                &format!("completion: luau-lsp could not be started ({reason})"),
            );
        }
    }

    pub(super) fn body_event(&mut self, root: &Path, event: Event) {
        let Some(project) = self.projects.get_mut(root) else {
            return;
        };
        let body = &mut project.body;
        let current = body.epoch;
        match event {
            Event::Exited(epoch) if epoch == current => self.body_exited(root),
            Event::Message(epoch, value) if epoch == current => match rpc::classify(value) {
                Message::Request { id, method, params } => {
                    let result = match method.as_str() {
                        "workspace/configuration" => {
                            let items = params["items"].as_array().map_or(1, Vec::len);
                            Value::Array(
                                (0..items)
                                    .map(|index| {
                                        let section = params["items"][index]["section"].as_str();
                                        if section.is_none() || section == Some("luau-lsp") {
                                            body.settings.clone()
                                        } else {
                                            Value::Null
                                        }
                                    })
                                    .collect(),
                            )
                        }
                        _ => Value::Null,
                    };
                    body.write(&rpc::response(&id, result));
                }
                // Diagnostics for text nobody wrote, and chatter.
                Message::Notification { .. } | Message::Invalid { .. } => {}
                Message::Response { id, result, .. } => {
                    let Some(id) = id.as_i64() else {
                        return;
                    };
                    let result = result.unwrap_or(Value::Null);
                    if body.state == State::Starting && id == body.initialize_id {
                        body.encoding = match result["capabilities"]["positionEncoding"].as_str() {
                            Some("utf-8") => Encoding::Utf8,
                            Some("utf-32") => Encoding::Utf32,
                            _ => Encoding::Utf16,
                        };
                        body.state = State::Ready;
                        trace!("completion: the second luau-lsp is ready");
                        body.notify("initialized", json!({}));
                        // What the request that started it was about. When
                        // that request has been answered meanwhile, it is
                        // asked all the same, so that luau-lsp has read the
                        // project before the next one.
                        for (prepared, number, member, want) in std::mem::take(&mut body.waiting) {
                            body.give(&prepared);
                            let asked = body.request(&prepared, member, want);
                            if let Some(ask) = body.asks.iter_mut().find(|ask| ask.number == number)
                            {
                                ask.asked = Some(asked);
                            }
                        }
                        return;
                    }
                    let answered = body
                        .asks
                        .iter()
                        .find(|ask| ask.asked.as_ref().is_some_and(|asked| asked.id == id))
                        .map(|ask| ask.number);
                    if let Some(number) = answered {
                        self.body_finish(root, number, Some(&result), false);
                    }
                }
            },
            // From a process that has been replaced.
            Event::Exited(_) | Event::Message(..) => {}
        }
    }

    /// The process ended without being asked to. It is started again by the
    /// next request, unless it has ended too often.
    fn body_exited(&mut self, root: &Path) {
        let Some(project) = self.projects.get_mut(root) else {
            return;
        };
        let body = &mut project.body;
        if body.state == State::Stopped {
            return;
        }
        body.kill();
        body.open.clear();
        body.disk_seen.clear();
        body.waiting.clear();
        let now = Instant::now();
        body.crashes
            .retain(|at| now.duration_since(*at) < CRASH_WINDOW);
        body.crashes.push(now);
        let gave_up = body.crashes.len() >= CRASH_LIMIT;
        body.state = if gave_up { State::GaveUp } else { State::Idle };
        trace!(
            "completion: the second luau-lsp exited unexpectedly ({} time(s) within a minute); {}",
            body.crashes.len(),
            if gave_up {
                "not started again"
            } else {
                "the next request starts it again"
            }
        );
        // The requests it was working on: nothing is asked of a dead process.
        let mut numbers = Vec::new();
        for ask in &mut body.asks {
            ask.asked = None;
            numbers.push(ask.number);
        }
        for number in numbers {
            self.body_finish(root, number, None, false);
        }
        self.log(
            2,
            if gave_up {
                "the luau-lsp that answers completion exited unexpectedly three times within a minute and is not started again; completion inside function bodies shows Mint's own items only"
            } else {
                "the luau-lsp that answers completion exited unexpectedly; the next request starts it again"
            },
        );
    }

    /// Timers: a request that waited too long, a start that never completed.
    pub(super) fn body_tick(&mut self, root: &Path) {
        let now = Instant::now();
        let Some(project) = self.projects.get_mut(root) else {
            return;
        };
        let body = &mut project.body;
        if body.state == State::Starting && body.started + START_PATIENCE <= now {
            // The reader thread reports the exit.
            body.kill();
        }
        let late: Vec<u64> = body
            .asks
            .iter()
            .filter(|ask| ask.deadline <= now)
            .map(|ask| ask.number)
            .collect();
        // Still starting: the list is not all there is, the editor is to
        // ask again at the next keystroke.
        let starting = body.state == State::Starting;
        for number in late {
            trace!("completion in a body: no answer in time; Mint's own items are sent");
            self.body_finish(root, number, None, starting);
        }
    }

    /// The editor no longer wants the answer to request `id`.
    pub(super) fn body_cancel(&mut self, id: &Value) -> bool {
        for project in self.projects.values_mut() {
            let body = &mut project.body;
            if let Some(index) = body.asks.iter().position(|ask| &ask.editor_id == id) {
                let ask = body.asks.swap_remove(index);
                ask.cancel.store(true, Ordering::Relaxed);
                if let Some(asked) = &ask.asked {
                    body.notify("$/cancelRequest", json!({"id": asked.id}));
                }
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request at the end of `source_line`, which the compiler turned
    /// into `generated_line`; the cursor there is at its end too.
    fn stage(source_line: &str, generated_line: &str, member: bool) -> (Ask, Asked) {
        let typed = source_line
            .chars()
            .rev()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
            .count();
        let column = source_line.chars().count() + 1;
        let ask = Ask {
            editor_id: json!(1),
            want: Want::Completion,
            number: 1,
            cancel: Arc::new(AtomicBool::new(false)),
            mint: Vec::new(),
            probe: Probe {
                word: source_line.chars().skip(column - 1 - typed).collect(),
                start: column - typed,
                typed,
                member,
                allow_self: true,
                holder: (!member).then_some("math"),
                copies: Vec::new(),
            },
            path: PathBuf::from("/project/src/Hero.mint"),
            line: 9,
            column,
            source_line: source_line.to_owned(),
            words: ["left", "amount", "hp"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            deadline: Instant::now(),
            asked: None,
        };
        let asked = Asked {
            id: 7,
            line: 21,
            generated_line: generated_line.to_owned(),
            column: generated_line.chars().count() + 1,
        };
        (ask, asked)
    }

    fn keep(item: Value, stage: &(Ask, Asked)) -> Option<Value> {
        keep_item(&item, &stage.0, &stage.1, Encoding::Utf16, Encoding::Utf16)
    }

    fn edit(line: u64, from: u64, to: u64, text: &str) -> Value {
        json!({
            "range": {"start": {"line": line, "character": from}, "end": {"line": line, "character": to}},
            "newText": text,
        })
    }

    #[test]
    fn a_plain_member_is_kept_and_sorted_after_mints_items() {
        let stage = stage("    position.", "    self.position.", true);
        let kept = keep(
            json!({"label": "Magnitude", "kind": 5, "sortText": "0003"}),
            &stage,
        )
        .unwrap();
        assert_eq!(
            kept,
            json!({"label": "Magnitude", "kind": 5, "sortText": "10003"})
        );
        // Without a `sortText` the label is what editors sort by.
        let kept = keep(json!({"label": "Unit"}), &stage).unwrap();
        assert_eq!(kept["sortText"], "1Unit");
    }

    #[test]
    fn what_mint_generated_and_what_edits_elsewhere_is_dropped() {
        let stage = stage("    position.", "    self.position.", true);
        assert_eq!(keep(json!({"label": "__signals"}), &stage), None);
        assert_eq!(keep(json!({"kind": 5}), &stage), None);
        assert_eq!(
            keep(
                json!({"label": "Players", "additionalTextEdits": [edit(0, 0, 0, "local Players = 1\n")]}),
                &stage
            ),
            None
        );
        // An empty list of them is none.
        assert!(keep(json!({"label": "X", "additionalTextEdits": []}), &stage).is_some());
    }

    #[test]
    fn command_and_data_are_removed() {
        let stage = stage("    position.", "    self.position.", true);
        let kept = keep(
            json!({
                "label": "Dot",
                "insertText": "Dot($1)$0",
                "insertTextFormat": 2,
                "command": {"title": "", "command": "editor.action.triggerParameterHints"},
                "data": {"anything": 1},
            }),
            &stage,
        )
        .unwrap();
        assert_eq!(
            kept,
            json!({"label": "Dot", "insertText": "Dot($1)$0", "insertTextFormat": 2, "sortText": "1Dot"})
        );
    }

    #[test]
    fn an_edit_over_the_typed_word_moves_to_the_source_line() {
        // `position.Ma` is `self.position.Ma` in the module: five columns on.
        let stage = stage("    position.Ma", "    self.position.Ma", true);
        let kept = keep(
            json!({"label": "Magnitude", "textEdit": edit(21, 18, 20, "Magnitude")}),
            &stage,
        )
        .unwrap();
        assert_eq!(kept["textEdit"], edit(8, 13, 15, "Magnitude"));
        // An empty range at the cursor.
        let kept = keep(
            json!({"label": "Magnitude", "textEdit": edit(21, 20, 20, "gnitude")}),
            &stage,
        )
        .unwrap();
        assert_eq!(kept["textEdit"], edit(8, 15, 15, "gnitude"));
        // `null` is no edit.
        assert!(keep(json!({"label": "Magnitude", "textEdit": null}), &stage).is_some());
    }

    #[test]
    fn an_edit_that_covers_text_the_author_did_not_write_is_dropped() {
        let stage = stage("    position.Ma", "    self.position.Ma", true);
        for (name, edit) in [
            // From `self.`: the source line has `    p` there.
            (
                "into generated text",
                edit(21, 4, 20, "self.position.Magnitude"),
            ),
            // Further left than the source line is long.
            ("from the line's start", edit(21, 0, 20, "x")),
            ("another line", edit(3, 18, 20, "Magnitude")),
            (
                "two lines",
                json!({
                    "range": {"start": {"line": 21, "character": 18}, "end": {"line": 22, "character": 0}},
                    "newText": "Magnitude",
                }),
            ),
            ("before the cursor only", edit(21, 14, 17, "x")),
            ("behind the cursor only", edit(21, 21, 22, "x")),
            ("past the end of the line", edit(21, 18, 40, "x")),
            ("no range", json!({"newText": "x"})),
        ] {
            assert_eq!(
                keep(json!({"label": "Magnitude", "textEdit": edit}), &stage),
                None,
                "{name}"
            );
        }
        // Text of the author's that the compiler copied: kept. `left.Ma` is
        // the same on both lines, also from the name's start.
        let same = self::stage("    left.Ma", "    left.Ma", true);
        let kept = keep(
            json!({"label": "Max", "textEdit": edit(21, 4, 11, "left.Max")}),
            &same,
        )
        .unwrap();
        assert_eq!(kept["textEdit"], edit(8, 4, 11, "left.Max"));
    }

    #[test]
    fn positions_follow_each_sides_encoding() {
        // `é` is two bytes in UTF-8 and one unit in UTF-16.
        let stage = stage(
            "    print(\"é\", position.Ma",
            "    print(\"é\", self.position.Ma",
            true,
        );
        let item = json!({"label": "Magnitude", "textEdit": edit(21, 30, 32, "Magnitude")});
        let kept = keep_item(&item, &stage.0, &stage.1, Encoding::Utf8, Encoding::Utf16).unwrap();
        assert_eq!(kept["textEdit"], edit(8, 24, 26, "Magnitude"));
        let item = json!({"label": "Magnitude", "textEdit": edit(21, 29, 31, "Magnitude")});
        let kept = keep_item(&item, &stage.0, &stage.1, Encoding::Utf16, Encoding::Utf8).unwrap();
        assert_eq!(kept["textEdit"], edit(8, 25, 27, "Magnitude"));
        // A position inside the `é` is none.
        let item = json!({"label": "Magnitude", "textEdit": edit(21, 12, 32, "x")});
        assert_eq!(
            keep_item(&item, &stage.0, &stage.1, Encoding::Utf8, Encoding::Utf16),
            None
        );
    }

    #[test]
    fn a_free_name_is_kept_when_the_compiler_knows_it_too() {
        let stage = stage("    le", "    le", false);
        // A word of the buffer (a local, a parameter), `self`, a global.
        for label in ["left", "amount", "self", "print", "math", "Vector3", "task"] {
            assert!(
                keep(json!({"label": label, "kind": 6}), &stage).is_some(),
                "{label}"
            );
        }
        // Names of the generated module only.
        for label in ["HeroInternal", "Enemy", "_G", "__mint_Object"] {
            assert_eq!(
                keep(json!({"label": label, "kind": 6}), &stage),
                None,
                "{label}"
            );
        }
        // Keywords: Mint offers the statements itself, where they fit.
        for label in ["true", "false", "nil", "not", "and", "or", "function"] {
            assert!(
                keep(json!({"label": label, "kind": 14}), &stage).is_some(),
                "{label}"
            );
        }
        for label in [
            "local", "if", "do", "end", "then", "while", "return", "continue",
        ] {
            assert_eq!(
                keep(json!({"label": label, "kind": 14}), &stage),
                None,
                "{label}"
            );
        }
        // After `.` every member is kept, whatever its name.
        let member = self::stage("    left.", "    left.", true);
        for label in ["HeroInternal", "anything", "end"] {
            assert!(
                keep(json!({"label": label, "kind": 5}), &member).is_some(),
                "{label}"
            );
        }
    }

    #[test]
    fn the_answer_says_whether_the_list_is_complete() {
        assert_eq!(
            reply(vec![json!({"label": "hp"})], false),
            json!({"isIncomplete": false, "items": [{"label": "hp"}]})
        );
        assert_eq!(
            reply(Vec::new(), true),
            json!({"isIncomplete": true, "items": []})
        );
    }
}
