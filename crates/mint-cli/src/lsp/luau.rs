//! The luau-lsp proxy (D138).
//!
//! Mint does not check types (D123). The server runs one `luau-lsp lsp`
//! process per project on the generated modules and maps what it says back
//! to the `.mint` files.
//!
//! * luau-lsp is told the generated text in memory (`didOpen`/`didChange`
//!   with the paths under `out/`), so unsaved `.mint` buffers are type
//!   checked without writing `out/`.
//! * It resolves `require(script.Parent.X)` through a Rojo sourcemap, which
//!   Rojo builds from the files on disk. So type checking needs every
//!   generated file to exist under `out/` (a `mint build` at some point);
//!   when a check produces a file that is not there yet, type checking waits
//!   and the user is told once.
//! * The files this writes are `<cache>/lsp/sourcemap.json` and, under
//!   `typeStrict = true`, `<cache>/lsp/strict.luaurc`.
use super::map::{Pair, Place};
use super::rpc::{self, Frame, Message};
use super::server::{Event as ServerEvent, Server};
use super::text::{self, Encoding};
use super::trace::{self, trace};
use mint_core::build::Check;
use serde_json::{Value, json};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, SyncSender};
use std::time::{Duration, Instant};

static NEXT_SOURCEMAP_TMP: AtomicU64 = AtomicU64::new(0);

/// A forwarded request that luau-lsp has not answered after this long is
/// answered with nothing.
const REQUEST_PATIENCE: Duration = Duration::from_secs(10);
/// luau-lsp must answer `initialize` within this long.
const START_PATIENCE: Duration = Duration::from_secs(30);
/// Three unexpected exits within this window end the restarts.
const CRASH_WINDOW: Duration = Duration::from_secs(60);
const CRASH_LIMIT: usize = 3;
/// `code` of the information diagnostic that says type checking is paused.
pub(super) const PAUSED_CODE: &str = "type-checking-paused";
/// How long luau-lsp gets to exit by itself when the server stops.
const STOP_PATIENCE: Duration = Duration::from_millis(300);

pub enum Event {
    /// A message from the process started as number `.0`.
    Message(u64, Value),
    /// The output of process number `.0` ended.
    Exited(u64),
}

pub(super) fn hash_of(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    // 0 is reserved for "no file".
    hasher.finish().max(1)
}

/// One generated module, as the compiler thread found it after a check.
pub struct SyncFile {
    pub path: PathBuf,
    /// Hash of the file on disk; 0 when there is none.
    pub disk: u64,
    /// The checked text is not what is on disk.
    pub differs: bool,
}

/// What the compiler thread prepared for luau-lsp after a check that compiled.
pub struct Sync {
    /// Why type checking cannot run on this check, if it cannot.
    pub blocked: Option<String>,
    pub program: PathBuf,
    pub arguments: Vec<String>,
    /// Settings luau-lsp asks for with `workspace/configuration`.
    pub settings: Value,
    pub sourcemap: PathBuf,
    pub sourcemap_changed: bool,
    pub files: Vec<SyncFile>,
}

impl Sync {
    /// Nothing for luau-lsp: the in-process engine reads generated modules
    /// from memory and needs no files on disk or sourcemap.
    pub fn in_memory() -> Self {
        Self {
            blocked: None,
            program: PathBuf::new(),
            arguments: Vec::new(),
            settings: Value::Null,
            sourcemap: PathBuf::new(),
            sourcemap_changed: false,
            files: Vec::new(),
        }
    }
}

/// The value of the `rojo` option that uses Mint's own Rojo-compatible
/// sourcemap builder instead of running a `rojo` program.
pub const INTERNAL_ROJO: &str = "internal";

/// The compiler thread's side: it reads `out/` and runs `rojo sourcemap`,
/// both of which may block.
#[derive(Default)]
pub struct Preparer {
    /// What the sourcemap on disk was generated from.
    sourcemap_key: Option<u64>,
    /// Generated modules seen in this server session, so a file a later
    /// check no longer produces can be removed from `out/`.
    outputs_seen: BTreeSet<PathBuf>,
}

pub(super) fn is_module(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "luau" || extension == "lua")
}

/// A generated file that the Rojo sourcemap can list.
fn is_sourcemap_file(path: &Path) -> bool {
    is_module(path)
        || path
            .extension()
            .is_some_and(|extension| extension == "json")
}

/// Output paths recorded by the last `mint build` (manifest.json), joined to
/// `root`. Only safe relative paths under `out/` are returned.
fn manifest_outputs(root: &Path, check: &Check) -> Vec<PathBuf> {
    let manifest = check.cache.join("manifest.json");
    let Ok(bytes) = std::fs::read(&manifest) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for entry in json["outputs"].as_array().into_iter().flatten() {
        let Some(text) = entry.as_str() else {
            continue;
        };
        let relative = Path::new(text);
        if relative.is_absolute()
            || relative
                .components()
                .any(|component| !matches!(component, std::path::Component::Normal(_)))
        {
            continue;
        }
        let path = root.join(relative);
        if path.starts_with(&check.out) && is_sourcemap_file(&path) {
            paths.push(path);
        }
    }
    paths
}

impl Preparer {
    pub fn prepare(&mut self, root: &Path, check: &Check, rojo: &str) -> Option<Sync> {
        if check.failed {
            return None;
        }
        let config = check.config.as_ref()?;
        let mut files = Vec::new();
        let mut write_error: Option<(PathBuf, std::io::Error)> = None;
        for (path, bytes) in &check.outputs {
            if !is_module(path) {
                continue;
            }
            let disk = match std::fs::read(path) {
                Ok(disk) => Some(disk),
                Err(_) => {
                    // Write the generated module so luau-lsp can find it on
                    // disk through the sourcemap. Type checking then does
                    // not need a prior `mint build`.
                    let written = path
                        .parent()
                        .map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|()| std::fs::write(path, bytes));
                    match written {
                        Ok(()) => Some(bytes.clone()),
                        Err(error) => {
                            write_error.get_or_insert((path.clone(), error));
                            None
                        }
                    }
                }
            };
            files.push(SyncFile {
                path: path.clone(),
                disk: disk.as_deref().map_or(0, hash_of),
                differs: disk.as_deref() != Some(bytes.as_slice()),
            });
        }
        // Remove generated modules this check no longer produces, so the
        // sourcemap on disk does not map renamed or deleted classes to stale
        // files. Candidates are files this server wrote or saw earlier and
        // files recorded by the last build's manifest; user files in `out/`
        // are never touched.
        let current: BTreeSet<PathBuf> =
            check.outputs.iter().map(|(path, _)| path.clone()).collect();
        let mut candidates = self.outputs_seen.clone();
        candidates.extend(manifest_outputs(root, check));
        let mut cleanup_error: Option<String> = None;
        let mut failed = BTreeSet::new();
        for path in candidates {
            if current.contains(&path) || !is_sourcemap_file(&path) {
                continue;
            }
            if !path.starts_with(&check.out) {
                continue;
            }
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    cleanup_error.get_or_insert_with(|| {
                        format!(
                            "Mint: type checking is off: cannot remove stale generated module {}: {error}",
                            mint_core::paths::display_path(path.strip_prefix(root).unwrap_or(&path))
                        )
                    });
                    failed.insert(path);
                }
            }
        }
        self.outputs_seen = current;
        self.outputs_seen.extend(failed);

        let program = crate::doctor::analyzer_path(root, &config.analyzer);
        let mut arguments = vec![
            "lsp".to_owned(),
            format!(
                "--definitions=@roblox={}",
                mint_core::paths::display_path(&root.join(&config.definitions))
            ),
        ];
        // `analyzerFlags` from mint.config, as for `mint check`.
        arguments.extend(
            config
                .analyzer_flags
                .iter()
                .map(|(name, value)| format!("--flag:{name}={value}")),
        );
        let sourcemap = check.cache.join("lsp").join("sourcemap.json");
        // `typeStrict = true` from mint.config, as for `mint check`: a base
        // `.luaurc` next to the sourcemap. A changed argument list restarts
        // luau-lsp, so turning the key on or off takes effect on save.
        let base_luaurc = check.cache.join("lsp").join("strict.luaurc");
        if config.type_strict {
            arguments.push("--base-luaurc".to_owned());
            arguments.push(base_luaurc.to_string_lossy().into_owned());
        }
        let relative = sourcemap
            .strip_prefix(root)
            .map_or_else(|_| sourcemap.clone(), Path::to_owned);
        // luau-lsp resolves these two against the workspace URI, so they are
        // written with `/` on every system. (They are settings for a program,
        // not text for a person; `display_path` is for the latter.)
        // (`\` is a separator only on Windows; elsewhere it can be in a name.)
        let portable = |path: &Path| {
            let text = path.to_string_lossy();
            if cfg!(windows) {
                text.replace('\\', "/")
            } else {
                text.into_owned()
            }
        };
        let settings = json!({
            "platform": {"type": "roblox"},
            "sourcemap": {
                "enabled": true,
                "autogenerate": false,
                "sourcemapFile": portable(&relative),
                "rojoProjectFile": portable(&config.project),
            },
            "diagnostics": {"workspace": false, "includeDependents": true},
        });
        let mut sync = Sync {
            blocked: None,
            program,
            arguments,
            settings,
            sourcemap: sourcemap.clone(),
            sourcemap_changed: false,
            files,
        };
        if let Some((path, error)) = write_error {
            sync.blocked = Some(format!(
                "Mint: type checking is off: cannot write {}: {error}",
                mint_core::paths::display_path(path.strip_prefix(root).unwrap_or(&path))
            ));
            return Some(sync);
        }
        if let Some(message) = cleanup_error {
            sync.blocked = Some(message);
            return Some(sync);
        }
        if config.type_strict
            && std::fs::read(&base_luaurc).ok().as_deref()
                != Some(crate::check::STRICT_LUAURC.as_bytes())
        {
            let written = base_luaurc
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&base_luaurc, crate::check::STRICT_LUAURC));
            if let Err(error) = written {
                sync.blocked = Some(format!(
                    "Mint: type checking is off: cannot write {}: {error}",
                    mint_core::paths::display_path(&base_luaurc)
                ));
                return Some(sync);
            }
        }
        // The sourcemap depends on which files exist and on the Rojo project.
        let project = root.join(&config.project);
        let mut hasher = DefaultHasher::new();
        for file in &sync.files {
            file.path.hash(&mut hasher);
        }
        if let Ok(meta) = std::fs::metadata(&project) {
            meta.len().hash(&mut hasher);
            meta.modified().ok().hash(&mut hasher);
        }
        let key = hasher.finish();
        if self.sourcemap_key != Some(key) || !sourcemap.is_file() {
            if let Some(parent) = sourcemap.parent()
                && let Err(error) = std::fs::create_dir_all(parent)
            {
                sync.blocked = Some(format!(
                    "Mint: type checking is off: cannot create {}: {error}",
                    mint_core::paths::display_path(parent)
                ));
                return Some(sync);
            }
            let temp_sourcemap = sourcemap.with_file_name(format!(
                "sourcemap.json.tmp.{}.{}",
                std::process::id(),
                NEXT_SOURCEMAP_TMP.fetch_add(1, Ordering::Relaxed)
            ));
            if rojo == INTERNAL_ROJO {
                match mint_core::rojo_sourcemap::generate_json(&project) {
                    Ok(json) => match std::fs::write(&temp_sourcemap, json)
                        .and_then(|()| std::fs::rename(&temp_sourcemap, &sourcemap))
                    {
                        Ok(()) => {
                            self.sourcemap_key = Some(key);
                            sync.sourcemap_changed = true;
                        }
                        Err(error) => {
                            let _ = std::fs::remove_file(&temp_sourcemap);
                            sync.blocked = Some(format!(
                                "Mint: type checking is off: cannot write {}: {error}",
                                mint_core::paths::display_path(&sourcemap)
                            ));
                        }
                    },
                    Err(error) => {
                        let _ = std::fs::remove_file(&temp_sourcemap);
                        sync.blocked = Some(format!(
                            "Mint: type checking is off: cannot build the Rojo sourcemap inside Mint: {error}"
                        ));
                    }
                }
            } else {
                let ran = Command::new(rojo)
                    .arg("sourcemap")
                    .arg(&project)
                    .arg("--output")
                    .arg(&temp_sourcemap)
                    .current_dir(root)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .output();
                match ran {
                    Ok(output) if output.status.success() => {
                        if let Err(error) = std::fs::rename(&temp_sourcemap, &sourcemap) {
                            let _ = std::fs::remove_file(&temp_sourcemap);
                            sync.blocked = Some(format!(
                                "Mint: type checking is off: cannot write {}: {error}",
                                mint_core::paths::display_path(&sourcemap)
                            ));
                        } else {
                            self.sourcemap_key = Some(key);
                            sync.sourcemap_changed = true;
                        }
                    }
                    Ok(output) => {
                        let _ = std::fs::remove_file(&temp_sourcemap);
                        sync.blocked = Some(format!(
                            "Mint: type checking is off: `rojo sourcemap` failed: {}",
                            String::from_utf8_lossy(&output.stderr).trim()
                        ));
                    }
                    Err(error) => {
                        let _ = std::fs::remove_file(&temp_sourcemap);
                        sync.blocked = Some(format!(
                            "Mint: type checking is off: cannot run `{rojo} sourcemap` ({error}). luau-lsp needs the Rojo sourcemap to find modules; install Rojo (run `mint setup` for instructions) or set `rojo` in the server options. Mint's own diagnostics are not affected."
                        ));
                    }
                }
            }
        }
        Some(sync)
    }
}

/// A started luau-lsp: the process, and where frames for it are put.
pub(super) struct Spawned {
    pub(super) child: Child,
    pub(super) writer: Sender<Vec<u8>>,
}

/// The reason [`spawn`] gives when the process started without pipes.
pub(super) const NO_PIPES: &str = "no pipes";

/// Start `command` in `root` with pipes. A thread writes the frames put into
/// `writer`; another reads what the process says and hands each message to
/// the server as the event `wrap` makes of it, with `epoch` to tell this
/// process from an earlier one. `Err` is the reason it did not start.
pub(super) fn spawn(
    root: &Path,
    command: &(PathBuf, Vec<String>),
    epoch: u64,
    events: &SyncSender<ServerEvent>,
    wrap: fn(PathBuf, Event) -> ServerEvent,
) -> Result<Spawned, String> {
    let mut child = Command::new(&command.0)
        .args(&command.1)
        .current_dir(root)
        .stdin(Stdio::piped())
        // Never inherited: this server's stdout carries protocol frames.
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| error.to_string())?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(NO_PIPES.to_owned());
    };
    let (writer, frames) = std::sync::mpsc::channel::<Vec<u8>>();
    let _ = std::thread::Builder::new()
        .name("mint-luau-write".to_owned())
        .spawn(move || {
            for frame in frames {
                if stdin.write_all(&frame).is_err() || stdin.flush().is_err() {
                    return;
                }
            }
        });
    let events = events.clone();
    let root = root.to_owned();
    let _ = std::thread::Builder::new()
        .name("mint-luau-read".to_owned())
        .spawn(move || {
            let mut input = BufReader::new(stdout);
            loop {
                let event = match rpc::read_frame(&mut input) {
                    Frame::Body(body) => match serde_json::from_slice::<Value>(&body) {
                        Ok(value) => Event::Message(epoch, value),
                        Err(_) => continue,
                    },
                    Frame::Malformed(_) => continue,
                    Frame::End(_) => Event::Exited(epoch),
                };
                let last = matches!(event, Event::Exited(_));
                if events.send(wrap(root.clone(), event)).is_err() || last {
                    return;
                }
            }
        });
    Ok(Spawned { child, writer })
}

/// The `initialize` request for a luau-lsp started in `root`. `completion`
/// is `Some` for the process that answers completion (D153), with whether
/// the editor takes snippets.
pub(super) fn initialize_params(root: &Path, completion: Option<bool>) -> Value {
    let root_uri = text::path_to_uri(root);
    let mut documents = json!({
        "publishDiagnostics": {"versionSupport": true},
        "hover": {"contentFormat": ["markdown", "plaintext"]},
        "definition": {"linkSupport": false},
        "inlayHint": {},
    });
    if let Some(snippets) = completion {
        documents["completion"] = json!({
            "completionItem": {
                "snippetSupport": snippets,
                "documentationFormat": ["markdown", "plaintext"],
                "labelDetailsSupport": true,
            },
        });
    }
    json!({
        "processId": std::process::id(),
        "clientInfo": {"name": "mint lsp", "version": env!("CARGO_PKG_VERSION")},
        "rootUri": root_uri,
        "workspaceFolders": [{"uri": root_uri, "name": "mint"}],
        "capabilities": {
            "general": {"positionEncodings": ["utf-8", "utf-16", "utf-32"]},
            "workspace": {
                "configuration": true,
                "didChangeWatchedFiles": {"dynamicRegistration": true},
            },
            "textDocument": documents,
        },
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// No process has been started.
    Idle,
    /// Started; `initialize` not answered yet.
    Starting,
    Ready,
    /// Exited unexpectedly; will be started again at `restart_at`.
    Restarting,
    /// The program could not be started.
    Missing,
    /// It exited unexpectedly too often.
    GaveUp,
    /// Stopped on purpose (shutdown, or the project was let go).
    Stopped,
}

struct OpenDoc {
    version: i64,
    /// Hash of the text luau-lsp holds.
    hash: u64,
    /// luau-lsp has reported on this version.
    answered: bool,
    since: Instant,
    /// Its findings for the version it last reported on.
    raw: Vec<Value>,
    /// The `.mint` file and the findings mapped to it, and the hash of the
    /// source text the mapping is right for.
    mapped: Option<(PathBuf, Vec<Value>, u64)>,
}

pub(super) enum Kind {
    Hover,
    Definition,
    /// Inlay hints for a stretch of the `.mint` file (`hints.rs`).
    Hints(super::hints::Span),
}

pub(super) struct Pending {
    pub(super) editor_id: Value,
    pub(super) kind: Kind,
    /// The check the request's position was mapped with.
    pub(super) check: Arc<Check>,
    /// The generated module the request is about.
    pub(super) output: PathBuf,
    /// What to answer when luau-lsp has nothing precise.
    pub(super) fallback: Option<Value>,
    /// The name the request is about, to find it on a declaration line.
    pub(super) word: String,
    deadline: Instant,
}

impl Pending {
    pub(super) fn new(
        editor_id: Value,
        kind: Kind,
        check: Arc<Check>,
        output: PathBuf,
        fallback: Option<Value>,
        word: String,
    ) -> Self {
        Self {
            editor_id,
            kind,
            check,
            output,
            fallback,
            word,
            deadline: Instant::now() + REQUEST_PATIENCE,
        }
    }
}

struct Target {
    check: Arc<Check>,
    sync: Sync,
    /// The project generation the check was made for (for the trace).
    generation: u64,
}

pub struct Proxy {
    root: PathBuf,
    state: State,
    /// Counts started processes; events of an older one are ignored.
    epoch: u64,
    child: Option<Child>,
    writer: Option<Sender<Vec<u8>>>,
    command: Option<(PathBuf, Vec<String>)>,
    started: Instant,
    initialize_id: i64,
    pub(super) encoding: Encoding,
    next_id: i64,
    target: Option<Target>,
    /// The target has been sent to luau-lsp.
    synced: bool,
    /// Why the last check that compiled could not be given to luau-lsp
    /// (generated files missing on disk, no Rojo sourcemap).
    blocked: Option<String>,
    open: BTreeMap<PathBuf, OpenDoc>,
    /// Disk hash of each module as luau-lsp was last told (or first saw it).
    disk_seen: HashMap<PathBuf, u64>,
    pending: HashMap<i64, Pending>,
    crashes: Vec<Instant>,
    restart_at: Option<Instant>,
    /// Requests sent, for the debug state.
    restarts: u64,
    /// The `.mint` files whose hint request was answered with nothing
    /// because luau-lsp did not hold the buffer's text (`hints_refresh`).
    pub(super) hints_owed: BTreeSet<PathBuf>,
    /// Hint requests sent to luau-lsp, hints it gave, hints shown, and how
    /// often the editor was asked to ask again.
    pub(super) hints: [u64; 4],
    /// Waiting for luau-lsp to re-fetch `workspace/configuration` after
    /// `workspace/didChangeConfiguration`.
    pub(super) config_pending: Option<Instant>,
}

impl Drop for Proxy {
    /// However the server ends, luau-lsp does not outlive it.
    fn drop(&mut self) {
        self.kill();
    }
}

impl Proxy {
    pub fn new(root: &Path) -> Self {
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
            target: None,
            synced: false,
            blocked: None,
            open: BTreeMap::new(),
            disk_seen: HashMap::new(),
            pending: HashMap::new(),
            crashes: Vec::new(),
            restart_at: None,
            restarts: 0,
            hints_owed: BTreeSet::new(),
            hints: [0; 4],
            config_pending: None,
        }
    }

    /// The hint counters, for the debug state.
    pub fn hints_state(&self) -> Value {
        json!({
            "asked": self.hints[0],
            "given": self.hints[1],
            "shown": self.hints[2],
            "refreshes": self.hints[3],
            "owed": self.hints_owed.len(),
        })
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
        self.config_pending = None;
    }

    /// Stop for good: ask it to shut down, and kill it if it has not gone
    /// within a moment.
    pub fn stop(&mut self) {
        let asked = matches!(self.state, State::Ready | State::Starting);
        if self.child.is_some() {
            trace!("luau-lsp stopped");
        }
        self.state = State::Stopped;
        self.restart_at = None;
        if asked && self.child.is_some() {
            self.next_id += 1;
            self.write(&rpc::request(self.next_id, "shutdown", Value::Null));
            self.notify("exit", Value::Null);
            let until = Instant::now() + STOP_PATIENCE;
            while let Some(child) = &mut self.child {
                if !matches!(child.try_wait(), Ok(None)) || Instant::now() >= until {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.kill();
    }

    pub fn deadline(&self) -> Option<Instant> {
        let starting = (self.state == State::Starting).then(|| self.started + START_PATIENCE);
        let config_wait = self.config_pending.map(|at| at + START_PATIENCE);
        self.pending
            .values()
            .map(|pending| pending.deadline)
            .chain(self.restart_at)
            .chain(starting)
            .chain(config_wait)
            .min()
    }

    /// Something is still on its way (test hook `mint/debug/settled`).
    pub fn busy(&self) -> bool {
        match self.state {
            State::Starting | State::Restarting => true,
            State::Ready => {
                (self.target.is_some() && !self.synced)
                    || !self.pending.is_empty()
                    || self
                        .config_pending
                        .is_some_and(|since| since.elapsed() < START_PATIENCE)
                    || self
                        .open
                        .values()
                        .any(|doc| !doc.answered && doc.since.elapsed() < START_PATIENCE)
            }
            State::Idle | State::Missing | State::GaveUp | State::Stopped => false,
        }
    }

    pub fn state(&self) -> Value {
        let name = |path: &Path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        json!({
            "state": format!("{:?}", self.state),
            "open": self.open.len(),
            "restarts": self.restarts,
            "encoding": self.encoding.name(),
            // The `.mint` files of the check luau-lsp is given text from:
            // the last one that compiled and could be handed over.
            "compiled": self.target.as_ref().map(|target| {
                target.check.sources.iter().map(|source| name(&source.path)).collect::<Vec<_>>()
            }),
            // The generated modules luau-lsp holds as open documents.
            "held": self.open.keys().map(|path| name(path)).collect::<Vec<_>>(),
        })
    }

    /// What is held for luau-lsp, for the trace's `state` line.
    pub(super) fn trace_state(&self) -> String {
        let name = |path: &Path| trace::shown(path, Some(&self.root));
        let compiled = match &self.target {
            Some(target) => format!(
                "compiled text: from generation {}, {} file(s) {}",
                target.generation,
                target.check.sources.len(),
                trace::list(
                    target
                        .check
                        .sources
                        .iter()
                        .map(|source| name(&source.path))
                        .collect()
                )
            ),
            None => "compiled text: none".to_owned(),
        };
        format!(
            "{compiled}; luau-lsp {:?}, holds {}{}",
            self.state,
            trace::list(self.open.keys().map(|path| name(path)).collect()),
            match &self.blocked {
                Some(reason) => format!("; not given the last check: {reason}"),
                None => String::new(),
            }
        )
    }

    /// luau-lsp cannot be used in this session: it did not start, or it
    /// exited too often.
    pub(super) fn unavailable(&self) -> bool {
        matches!(self.state, State::Missing | State::GaveUp)
    }

    pub(super) fn is_ready(&self) -> bool {
        self.state == State::Ready && self.synced
    }

    /// The check luau-lsp was last brought up to date with.
    pub(super) fn check(&self) -> Option<&Arc<Check>> {
        self.target.as_ref().map(|target| &target.check)
    }

    fn write(&self, message: &Value) {
        if let Some(writer) = &self.writer {
            let mut frame = Vec::new();
            if rpc::write_frame(&mut frame, message).is_ok() {
                // A failed send means the writer thread ended because the
                // process is gone; the reader reports that.
                let _ = writer.send(frame);
            }
        }
    }

    pub(super) fn notify(&self, method: &str, params: Value) {
        self.write(&rpc::notification(method, params));
    }

    pub(super) fn mapped_diagnostics(&self, output: &Path) -> Option<&[Value]> {
        let doc = self.open.get(output)?;
        if !doc.answered {
            return None;
        }
        doc.mapped.as_ref().map(|(_, list, _)| list.as_slice())
    }

    /// Start the process and send `initialize`. `Err` is a message for the user.
    fn start(
        &mut self,
        events: &SyncSender<ServerEvent>,
        command: (PathBuf, Vec<String>),
    ) -> Result<(), String> {
        self.kill();
        self.open.clear();
        self.disk_seen.clear();
        self.synced = false;
        self.restart_at = None;
        self.epoch += 1;
        let epoch = self.epoch;
        let program = mint_core::paths::display_path(&command.0);
        trace!("luau-lsp start: {program} {}", command.1.join(" "));
        let spawned = spawn(&self.root, &command, epoch, events, ServerEvent::Luau);
        self.command = Some(command);
        let Spawned { child, writer } = match spawned {
            Ok(spawned) => spawned,
            Err(reason) => {
                self.state = State::Missing;
                return Err(if reason == NO_PIPES {
                    format!("Mint: luau-lsp could not be started ({program}: no pipes).")
                } else {
                    format!(
                        "Mint: luau-lsp could not be started ({program}: {reason}). Type checking, and hover and go-to-definition inside function bodies, are off. Mint's own diagnostics still work. Set `analyzer` in mint.config to the luau-lsp program."
                    )
                });
            }
        };
        self.child = Some(child);
        self.writer = Some(writer);
        self.state = State::Starting;
        self.started = Instant::now();
        self.next_id += 1;
        self.initialize_id = self.next_id;
        self.write(&rpc::request(
            self.initialize_id,
            "initialize",
            initialize_params(&self.root, None),
        ));
        Ok(())
    }

    /// Bring luau-lsp's documents in line with the target. `open_sources`
    /// are the `.mint` files open in the editor.
    fn flush(&mut self, open_sources: &HashSet<PathBuf>, editor: Encoding) {
        if self.state != State::Ready || self.synced {
            return;
        }
        let Some(target) = self.target.take() else {
            return;
        };
        let check = &target.check;
        let first = self.disk_seen.is_empty();
        let mut changed_on_disk = Vec::new();
        let mut listed: HashSet<&Path> = HashSet::new();
        for file in &target.sync.files {
            listed.insert(&file.path);
            if !first {
                let prev = self.disk_seen.get(&file.path).copied().unwrap_or(0);
                if prev != file.disk {
                    let change_type = match (prev, file.disk) {
                        (0, _) => 1,
                        (_, 0) => 3,
                        _ => 2,
                    };
                    changed_on_disk
                        .push(json!({"uri": text::path_to_uri(&file.path), "type": change_type}));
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
        if target.sync.sourcemap_changed || first {
            self.notify(
                "workspace/didChangeWatchedFiles",
                json!({"changes": [{"uri": text::path_to_uri(&target.sync.sourcemap), "type": 2}]}),
            );
        }
        for file in &target.sync.files {
            let source_open = check
                .sources
                .iter()
                .any(|source| source.output == file.path && open_sources.contains(&source.path));
            let content = (file.differs || source_open)
                .then(|| check.output(&file.path))
                .flatten()
                .and_then(|bytes| std::str::from_utf8(bytes).ok());
            match content {
                Some(content) => {
                    let hash = hash_of(content.as_bytes());
                    let uri = text::path_to_uri(&file.path);
                    match self.open.get_mut(&file.path) {
                        None => {
                            self.open.insert(
                                file.path.clone(),
                                OpenDoc {
                                    version: 1,
                                    hash,
                                    answered: false,
                                    since: Instant::now(),
                                    raw: Vec::new(),
                                    mapped: None,
                                },
                            );
                            trace!(
                                "luau-lsp is given {} (didOpen, {} bytes)",
                                trace::shown(&file.path, Some(&self.root)),
                                content.len()
                            );
                            self.notify(
                                "textDocument/didOpen",
                                json!({"textDocument": {"uri": uri, "languageId": "luau", "version": 1, "text": content}}),
                            );
                        }
                        Some(doc) if doc.hash != hash => {
                            doc.version += 1;
                            doc.hash = hash;
                            doc.answered = false;
                            doc.since = Instant::now();
                            let version = doc.version;
                            trace!(
                                "luau-lsp is given {} (didChange, version {version})",
                                trace::shown(&file.path, Some(&self.root))
                            );
                            self.notify(
                                "textDocument/didChange",
                                json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": content}]}),
                            );
                        }
                        Some(doc) => {
                            // Same output; the source may still have changed
                            // (a comment, say), so map again.
                            if doc.answered {
                                doc.mapped = map_findings(
                                    check,
                                    &file.path,
                                    &doc.raw,
                                    self.encoding,
                                    editor,
                                );
                            }
                        }
                    }
                }
                None if self.open.remove(&file.path).is_some() => {
                    trace!(
                        "luau-lsp lets go of {} (didClose: its .mint file is not open)",
                        trace::shown(&file.path, Some(&self.root))
                    );
                    self.notify(
                        "textDocument/didClose",
                        json!({"textDocument": {"uri": text::path_to_uri(&file.path)}}),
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
            trace!(
                "luau-lsp lets go of {} (didClose: no longer generated)",
                trace::shown(&path, Some(&self.root))
            );
            self.notify(
                "textDocument/didClose",
                json!({"textDocument": {"uri": text::path_to_uri(&path)}}),
            );
        }
        // Said once; the same target may be flushed again (`luau_after_check`).
        let mut target = target;
        target.sync.sourcemap_changed = false;
        self.target = Some(target);
        self.synced = true;
    }

    /// Send a request to luau-lsp about a position in a generated file.
    pub(super) fn forward(
        &mut self,
        method: &str,
        output: &Path,
        line: usize,
        column: usize,
        generated_line: &str,
        pending: Pending,
    ) {
        let params = json!({
            "textDocument": {"uri": text::path_to_uri(output)},
            "position": text::position(line - 1, text::character(generated_line, column, self.encoding)),
        });
        self.ask(method, params, pending);
    }

    /// Send a request to luau-lsp; its answer goes to the editor request
    /// in `pending`.
    pub(super) fn ask(&mut self, method: &str, params: Value, pending: Pending) {
        self.next_id += 1;
        let id = self.next_id;
        self.pending.insert(id, pending);
        self.write(&rpc::request(id, method, params));
    }

    /// Whether luau-lsp holds this generated file as an answered document.
    pub(super) fn holds(&self, output: &Path) -> bool {
        self.open.contains_key(output)
    }

    /// Tell luau-lsp the editor no longer wants an answer.
    pub(super) fn cancel(&mut self, editor_id: &Value) -> bool {
        let found = self
            .pending
            .iter()
            .find(|(_, pending)| &pending.editor_id == editor_id)
            .map(|(id, _)| *id);
        match found {
            Some(id) => {
                self.pending.remove(&id);
                self.notify("$/cancelRequest", json!({"id": id}));
                true
            }
            None => false,
        }
    }
}

/// `"TypeError: text"` as (`Luau.TypeError`, `text`).
fn code_and_message(diagnostic: &Value) -> (String, String) {
    let message = diagnostic["message"].as_str().unwrap_or("");
    if let Some((kind, rest)) = message.split_once(": ")
        && !kind.is_empty()
        && kind.chars().all(|ch| ch.is_ascii_alphanumeric())
    {
        return (format!("Luau.{kind}"), rest.to_owned());
    }
    let code = match &diagnostic["code"] {
        Value::String(code) => format!("Luau.{code}"),
        Value::Number(code) => format!("Luau.{code}"),
        _ => "Luau".to_owned(),
    };
    (code, message.to_owned())
}

/// The 1-based scalar column of a UTF-8 byte offset on a line (clamped to a
/// character boundary).
#[cfg(feature = "internal-luau")]
fn scalar_column(line: &str, byte: usize) -> usize {
    let mut byte = byte.min(line.len());
    while byte > 0 && !line.is_char_boundary(byte) {
        byte -= 1;
    }
    line[..byte].chars().count() + 1
}

/// A generated LSP position as a 1-based (line, scalar column).
fn generated_position(pair: &Pair, position: &Value, encoding: Encoding) -> (usize, usize) {
    let line = position["line"].as_u64().unwrap_or(0) as usize + 1;
    let character = position["character"].as_u64().unwrap_or(0);
    (
        line,
        text::column(pair.generated_line(line), character, encoding),
    )
}

/// The LSP range of the source columns `from..to` (1-based, `to` exclusive).
fn source_range(pair: &Pair, line: usize, from: usize, to: usize, editor: Encoding) -> Value {
    let content = pair.source_line(line);
    json!({
        "start": text::position(line - 1, text::character(content, from, editor)),
        "end": text::position(line - 1, text::character(content, to, editor)),
    })
}

/// The LSP range of a whole source line, without its indentation.
pub(super) fn line_range(pair: &Pair, line: usize, editor: Encoding) -> Value {
    let content = pair.source_line(line);
    let indent = content.chars().take_while(|ch| ch.is_whitespace()).count();
    let length = content.trim_end().chars().count();
    source_range(pair, line, indent + 1, length.max(indent) + 1, editor)
}

/// The source range of a generated range, when both ends are text the
/// author wrote on one line.
pub(super) fn exact_range(
    pair: &Pair,
    range: &Value,
    luau: Encoding,
    editor: Encoding,
) -> Option<Value> {
    let (line, column) = generated_position(pair, &range["start"], luau);
    let (end_line, end_column) = generated_position(pair, &range["end"], luau);
    let Place::Exact(source_line, source_column) = pair.to_source(line, column) else {
        return None;
    };
    // The end is exclusive: map the last marked character and step past it.
    let width = if end_line == line && end_column > column {
        match pair.to_source(line, end_column - 1) {
            Place::Exact(last_line, last_column)
                if last_line == source_line && last_column >= source_column =>
            {
                last_column - source_column + 1
            }
            // The range runs on into generated text: mark its first character.
            _ => 1,
        }
    } else if end_line > line {
        // Several lines: to the end of the first.
        pair.source_line(source_line)
            .chars()
            .count()
            .saturating_sub(source_column - 1)
            .max(1)
    } else {
        0
    };
    Some(source_range(
        pair,
        source_line,
        source_column,
        source_column + width,
        editor,
    ))
}

/// The findings luau-lsp reported for one generated module, as diagnostics
/// on its `.mint` file. `None` when the module is not generated from a
/// `.mint` file (Mint's runtime, the class list): those are not shown.
fn map_findings(
    check: &Check,
    output: &Path,
    raw: &[Value],
    luau: Encoding,
    editor: Encoding,
) -> Option<(PathBuf, Vec<Value>, u64)> {
    let source = check
        .sources
        .iter()
        .find(|source| source.output == output)?;
    let map = check.map(output)?;
    let generated = std::str::from_utf8(check.output(output)?).ok()?;
    let pair = Pair::new(&map, &source.text, generated);
    let shown = mint_core::paths::display_path(output.strip_prefix(&check.out).unwrap_or(output));
    let file_stem = source
        .path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("");
    let mut findings = Vec::new();
    for diagnostic in raw {
        let (code, raw_message) = code_and_message(diagnostic);
        let (line, column) = generated_position(&pair, &diagnostic["range"]["start"], luau);
        if let Some(alias) = mint_core::codegen::filtered_alias_unused_artefact(
            file_stem,
            generated,
            line,
            column,
            &code,
            &raw_message,
        ) {
            trace!(
                "filtered translation-artefact diagnostic on {}: {code} for System className alias '{alias}' ({shown}:{line}:{column})",
                trace::shown(&source.path, Some(&check.out))
            );
            continue;
        }
        let message = mint_core::codegen::humanize_mint_type_aliases(generated, &raw_message);
        let exact = exact_range(&pair, &diagnostic["range"], luau, editor);
        let mut data = json!({"luau": {"file": shown, "line": line, "column": column}});
        let (range, text) = match exact {
            Some(range) => {
                // The author's own line: luau-lsp's verdict stands, and a fix
                // is offered only for the messages `luau_fix` recognises.
                let mut text = message.clone();
                data["certainty"] = json!("definite");
                data["causes"] = json!([]);
                data["generated"] = json!(false);
                match crate::check::luau_fix(&code, &message) {
                    Some(fix) => {
                        text.push_str("\nhelp: ");
                        text.push_str(&fix);
                        data["fix"] = json!(fix);
                        data["applicability"] = json!("maybe_incorrect");
                    }
                    None => data["applicability"] = json!("none"),
                }
                (range, text)
            }
            None => {
                // Generated code: Mint cannot tell whose mistake it is. The
                // finding goes on the declaration the code was generated
                // for, or on the class when the map names none.
                let class = pair.class_line();
                let (at, place) = match pair.to_source(line, column) {
                    Place::Exact(at, _) | Place::Declaration(at) if at != class => {
                        (at, "this declaration")
                    }
                    _ => (class, "this class"),
                };
                let mut text = message.clone();
                text.push_str("\npossible causes (Mint cannot tell which applies; check each):");
                for cause in crate::check::GENERATED_CAUSES {
                    text.push_str("\n- ");
                    text.push_str(cause);
                }
                text.push_str(&format!(
                    "\nnote: luau-lsp reported this in the code Mint generates for {place} ({shown}:{line}:{column}), not in text you wrote"
                ));
                data["certainty"] = json!("possible");
                data["applicability"] = json!("none");
                data["causes"] = json!(crate::check::GENERATED_CAUSES);
                data["generated"] = json!(true);
                (line_range(&pair, at, editor), text)
            }
        };
        let mut finding = json!({
            "range": range,
            "severity": diagnostic["severity"].as_u64().unwrap_or(1),
            "code": code,
            "source": "luau-lsp",
            "message": text,
            "data": data,
        });
        if let Some(tags) = diagnostic
            .get("tags")
            .filter(|tags| tags.as_array().is_some_and(|tags| !tags.is_empty()))
        {
            finding["tags"] = tags.clone();
        }
        if !findings.contains(&finding) {
            findings.push(finding);
        }
    }
    Some((
        source.path.clone(),
        findings,
        hash_of(source.text.as_bytes()),
    ))
}

/// One project's in-process analysis engine and the generated modules it
/// currently holds.
#[cfg(feature = "internal-luau")]
pub struct InternalState {
    pub(super) engine: super::analysis::Engine,
    pub(super) modules: BTreeSet<String>,
    /// Module name (the output path) to the node path used by the resolver,
    /// for example `game/ServerScriptService/ServerCode/Shop`.
    pub(super) nodes: BTreeMap<String, String>,
    key: String,
    /// The findings of the last check that compiled, each with the `.mint`
    /// file and the hash of the source text it was mapped for.
    mapped: Vec<(PathBuf, Vec<Value>, u64)>,
}

/// A `.mint` position mapped to the generated module the in-process engine
/// holds.
#[cfg(feature = "internal-luau")]
struct InternalPlace {
    check: Arc<Check>,
    output: PathBuf,
    source_text: String,
    module: String,
    /// 1-based generated line.
    line: usize,
    /// The cursor's 0-based UTF-8 byte column on that line.
    byte_column: u32,
}

/// Map each generated module (relative to the project root) to the node path
/// used by the internal analysis resolver, for example
/// `out/server/Shop.luau` -> `game/ServerScriptService/ServerCode/Shop`.
/// The mapping comes from the project tree's `$path` entries, so it works
/// when no generated module is on disk (the internal engine keeps them in
/// memory and writes none).
#[cfg(feature = "internal-luau")]
fn sourcemap_node_paths(
    root: &Path,
    project: &Path,
    outputs: &[PathBuf],
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(mapping) = mint_core::rojo_sourcemap::node_paths(&root.join(project)) else {
        return out;
    };
    for output in outputs {
        let key = output.strip_prefix(root).map_or_else(
            |_| output.to_string_lossy().into_owned(),
            |relative| relative.to_string_lossy().replace('\\', "/"),
        );
        let mut best: Option<(&Path, &str)> = None;
        for (base, node) in &mapping {
            if base == output {
                best = Some((base.as_path(), node.as_str()));
                break;
            }
            let deeper = best.is_none_or(|(current, _)| {
                base.components().count() > current.components().count()
            });
            if output.starts_with(base) && deeper {
                best = Some((base.as_path(), node.as_str()));
            }
        }
        let Some((base, prefix)) = best else {
            continue;
        };
        if base == output {
            out.insert(key, prefix.to_owned());
            continue;
        }
        let Ok(relative) = output.strip_prefix(base) else {
            continue;
        };
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        let Some((last, parents)) = parts.split_last() else {
            continue;
        };
        let mut stem = last.as_str();
        for extension in [".luau", ".lua"] {
            if let Some(rest) = stem.strip_suffix(extension) {
                stem = rest;
                break;
            }
        }
        for suffix in [".server", ".client", ".plugin"] {
            if let Some(rest) = stem.strip_suffix(suffix) {
                stem = rest;
                break;
            }
        }
        let mut node = prefix.to_owned();
        for parent in parents {
            node.push('/');
            node.push_str(parent);
        }
        if stem != "init" && !stem.is_empty() {
            node.push('/');
            node.push_str(stem);
        }
        out.insert(key, node);
    }
    out
}

#[cfg(feature = "internal-luau")]
impl Server {
    /// The generated place of a `.mint` position, when the in-process engine
    /// holds the module of the text the buffer has.
    fn internal_place(&self, at: &super::features::At) -> Option<InternalPlace> {
        let project = self.projects.get(&at.root)?;
        let state = project.internal.as_ref()?;
        let check = project.compiled.clone()?;
        let source = check.sources.iter().find(|source| source.path == at.path)?;
        if source.text != at.text {
            return None;
        }
        let module = source.output.to_string_lossy().into_owned();
        if !state.modules.contains(&module) {
            return None;
        }
        let map = check.map(&source.output)?;
        let generated = std::str::from_utf8(check.output(&source.output)?).ok()?;
        let pair = Pair::new(&map, &source.text, generated);
        let (line, column) = pair
            .to_generated(at.line, at.column)
            .or_else(|| pair.parameter_to_generated(at.line, at.column))?;
        let generated_line = pair.generated_line(line).to_owned();
        let byte_column =
            u32::try_from(text::character(&generated_line, column, Encoding::Utf8)).ok()?;
        Some(InternalPlace {
            check: check.clone(),
            output: source.output.clone(),
            source_text: source.text.clone(),
            module,
            line,
            byte_column,
        })
    }

    fn place_pair<'a>(
        place: &'a InternalPlace,
        map: &'a mint_core::sourcemap::SourceMap,
        generated: &'a str,
    ) -> Pair<'a> {
        Pair::new(map, &place.source_text, generated)
    }

    /// Hover from the in-process engine, mapped back to `.mint` text.
    pub(super) fn internal_hover(&self, at: &super::features::At) -> Option<Value> {
        let place = self.internal_place(at)?;
        let project = self.projects.get(&at.root)?;
        let engine = &project.internal.as_ref()?.engine;
        let hover = engine.hover(
            &place.module,
            u32::try_from(place.line.saturating_sub(1)).ok()?,
            place.byte_column,
        )?;
        let contents = json!({
            "kind": "markdown",
            "value": format!("```luau\n{}\n```", hover.type_text),
        });
        let mut answer = json!({"contents": contents});
        if let Some(range) = hover.range {
            let raw = json!({
                "start": {"line": range.start_line, "character": range.start_column},
                "end": {"line": range.end_line, "character": range.end_column},
            });
            let map = place.check.map(&place.output)?;
            let generated = std::str::from_utf8(place.check.output(&place.output)?).ok()?;
            let pair = Self::place_pair(&place, &map, generated);
            if let Some(mapped) = exact_range(&pair, &raw, Encoding::Utf8, self.encoding) {
                answer["range"] = mapped;
            }
        }
        Some(answer)
    }

    /// Go-to-definition from the in-process engine, mapped back to `.mint`
    /// text. `word` is the name at the cursor, for a declaration line. A
    /// target in another loaded module is mapped through that module's
    /// sourcemap; a class member whose generated property lives in the type
    /// header comes from the Mint schema; a target in the definitions file is
    /// the definitions file itself.
    pub(super) fn internal_definition(
        &self,
        at: &super::features::At,
        word: &str,
    ) -> Option<Value> {
        let place = self.internal_place(at)?;
        let project = self.projects.get(&at.root)?;
        let engine = &project.internal.as_ref()?.engine;
        let targets = engine.definition(
            &place.module,
            u32::try_from(place.line.saturating_sub(1)).ok()?,
            place.byte_column,
        );
        if targets.is_empty() {
            return None;
        }
        let map = place.check.map(&place.output)?;
        let generated = std::str::from_utf8(place.check.output(&place.output)?).ok()?;
        let pair = Self::place_pair(&place, &map, generated);
        let mut locations: Vec<Value> = Vec::new();
        let mut push = |uri: String, range: Value| {
            let location = json!({"uri": uri, "range": range});
            if !locations.contains(&location) {
                locations.push(location);
            }
        };
        for target in &targets {
            if target.module == place.module {
                let raw = json!({
                    "start": {"line": target.range.start_line, "character": target.range.start_column},
                    "end": {"line": target.range.end_line, "character": target.range.end_column},
                });
                let mapped = match exact_range(&pair, &raw, Encoding::Utf8, self.encoding) {
                    Some(mapped) => Some(mapped),
                    None => {
                        let line = target.range.start_line as usize + 1;
                        match pair.to_source(line, 1) {
                            Place::Exact(at_line, _) | Place::Declaration(at_line) => {
                                self.find_name(&place.source_text, at_line, word)
                            }
                            Place::Nowhere => None,
                        }
                    }
                };
                if let Some(mapped) = mapped {
                    push(text::path_to_uri(&at.path), mapped);
                    continue;
                }
            } else if target.module == super::analysis::DEFINITIONS_MODULE {
                if let Some((uri, mapped)) =
                    self.definitions_location(&at.root, &place.check, &target.range)
                {
                    push(uri, mapped);
                    continue;
                }
            } else if let Some((uri, mapped)) =
                self.map_generated_range(&place.check, &target.module, &target.range)
            {
                push(uri, mapped);
                continue;
            }
            if !target.owner.is_empty()
                && let Some((uri, mapped)) = self.symbol_declaration(at, Some(&target.owner), word)
            {
                push(uri, mapped);
            }
        }
        (!locations.is_empty()).then_some(Value::Array(locations))
    }

    /// A definition range inside the project's definitions file, whose Luau
    /// locations are byte offsets in that file.
    fn definitions_location(
        &self,
        root: &Path,
        check: &Check,
        range: &super::analysis::GeneratedRange,
    ) -> Option<(String, Value)> {
        let config = check.config.as_ref()?;
        let path = root.join(&config.definitions);
        let source = std::fs::read_to_string(&path).ok()?;
        let starts = text::line_starts(&source);
        let start_row = usize::try_from(range.start_line).ok()?;
        let end_row = usize::try_from(range.end_line).ok()?;
        let start_line = text::line_text(&source, &starts, start_row);
        let end_line = text::line_text(&source, &starts, end_row);
        let mapped = json!({
            "start": text::position(
                start_row,
                text::character(
                    start_line,
                    scalar_column(start_line, range.start_column as usize),
                    self.encoding,
                ),
            ),
            "end": text::position(
                end_row,
                text::character(
                    end_line,
                    scalar_column(end_line, range.end_column as usize),
                    self.encoding,
                ),
            ),
        });
        Some((self.uri_of(&path), mapped))
    }

    /// Map one generated range of a checked module back to its `.mint` file
    /// and range, with the editor URI and encoding.
    fn map_generated_range(
        &self,
        check: &Check,
        module: &str,
        range: &super::analysis::GeneratedRange,
    ) -> Option<(String, Value)> {
        let source = check
            .sources
            .iter()
            .find(|source| source.output.to_string_lossy() == module)?;
        let map = check.map(&source.output)?;
        let generated = std::str::from_utf8(check.output(&source.output)?).ok()?;
        let pair = Pair::new(&map, &source.text, generated);
        let raw = json!({
            "start": {"line": range.start_line, "character": range.start_column},
            "end": {"line": range.end_line, "character": range.end_column},
        });
        let mapped = exact_range(&pair, &raw, Encoding::Utf8, self.encoding)?;
        Some((self.uri_of(&source.path), mapped))
    }

    /// References of the local variable or parameter at a `.mint` position, or
    /// of a member declared in a project module (across loaded modules): the
    /// declaration when it maps to `.mint`, and the mapped uses with their
    /// file URIs. `owner` is the member's owning table type name, for a class
    /// member declaration that lives in the type header.
    pub(super) fn internal_symbol_references(
        &self,
        at: &super::features::At,
    ) -> Option<SymbolReferences> {
        let place = self.internal_place(at)?;
        let project = self.projects.get(&at.root)?;
        let engine = &project.internal.as_ref()?.engine;
        let line = u32::try_from(place.line.saturating_sub(1)).ok()?;
        if let Some(member) = engine.member_references(&place.module, line, place.byte_column) {
            let mut declaration = None;
            let mut uses: Vec<(String, Value)> = Vec::new();
            for (index, entry) in member.ranges.iter().enumerate() {
                let Some(mapped) =
                    self.map_generated_range(&place.check, &entry.module, &entry.range)
                else {
                    continue;
                };
                if index == 0 {
                    declaration = Some(mapped);
                } else if !uses.contains(&mapped) {
                    uses.push(mapped);
                }
            }
            if let Some(declaration) = &declaration {
                uses.retain(|use_| use_ != declaration);
            }
            return Some(SymbolReferences {
                owner: Some(member.owner),
                declaration,
                uses,
            });
        }
        let ranges = engine.references(&place.module, line, place.byte_column);
        if ranges.is_empty() {
            return None;
        }
        let mut declaration = None;
        let mut uses: Vec<(String, Value)> = Vec::new();
        for (index, range) in ranges.iter().enumerate() {
            let Some(mapped) = self.map_generated_range(&place.check, &place.module, range) else {
                continue;
            };
            if index == 0 {
                declaration = Some(mapped);
            } else if !uses.contains(&mapped) {
                uses.push(mapped);
            }
        }
        if let Some(declaration) = &declaration {
            uses.retain(|use_| use_ != declaration);
        }
        (declaration.is_some() || !uses.is_empty()).then_some(SymbolReferences {
            owner: None,
            declaration,
            uses,
        })
    }

    /// Uses of a class member named `member` across every loaded module, for
    /// a cursor on its declaration line (where no generated position exists).
    /// The declaration range is left for the caller to fill from the schema.
    pub(super) fn internal_declaration_references(
        &self,
        at: &super::features::At,
        class: &str,
        member: &str,
    ) -> Option<SymbolReferences> {
        let project = self.projects.get(&at.root)?;
        let check = project.compiled.clone()?;
        let engine = &project.internal.as_ref()?.engine;
        let found = engine.class_member_references(class, member)?;
        let mut uses: Vec<(String, Value)> = Vec::new();
        for entry in &found.ranges {
            if let Some(mapped) = self.map_generated_range(&check, &entry.module, &entry.range)
                && !uses.contains(&mapped)
            {
                uses.push(mapped);
            }
        }
        Some(SymbolReferences {
            owner: Some(found.owner),
            declaration: None,
            uses,
        })
    }
}

#[cfg(feature = "internal-luau")]
pub(super) struct SymbolReferences {
    pub owner: Option<String>,
    pub declaration: Option<(String, Value)>,
    pub uses: Vec<(String, Value)>,
}

impl Server {
    fn open_sources(&self, root: &Path) -> HashSet<PathBuf> {
        self.documents
            .values()
            .filter(|document| document.root.as_deref() == Some(root))
            .map(|document| document.path.clone())
            .collect()
    }

    /// Type-check the generated modules of a successful check with the
    /// in-process Luau analysis engine and publish diagnostics mapped back to
    /// `.mint` files. In this mode the engine also answers hover, definition,
    /// completion, signature help, inlay hints and local references/rename;
    /// no luau-lsp process is started.
    #[cfg(feature = "internal-luau")]
    fn internal_after_check(&mut self, root: &Path, check: &Arc<Check>) {
        if self.options.luau_diagnostics == super::server::LuauDiagnostics::BuildOnly {
            if let Some(project) = self.projects.get_mut(root) {
                project.luau_findings.clear();
            }
            return;
        }
        if check.failed {
            let notes = self.paused_notes(root);
            let mut findings: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
            for (path, note) in notes {
                findings.entry(path).or_default().push(note);
            }
            if let Some(project) = self.projects.get_mut(root) {
                project.luau_findings = findings;
            }
            return;
        }
        let Some(config) = check.config.clone() else {
            return;
        };
        let definitions_path = root.join(&config.definitions);
        let Ok(definitions) = std::fs::read_to_string(&definitions_path) else {
            self.info_once(&format!(
                "Mint: the internal Luau engine cannot read definitions file {}.",
                mint_core::paths::display_path(&config.definitions)
            ));
            return;
        };
        let key = format!(
            "{}:{}:{}",
            definitions_path.display(),
            definitions.len(),
            config.type_strict
        );
        let editor = self.encoding;
        let outputs: Vec<PathBuf> = check.outputs.iter().map(|(path, _)| path.clone()).collect();
        let node_paths = sourcemap_node_paths(root, &config.project, &outputs);
        let current: BTreeSet<String> = check
            .outputs
            .iter()
            .filter(|(path, _)| is_module(path))
            .map(|(path, _)| path.to_string_lossy().into_owned())
            .collect();
        let mut mapped_results: Vec<(PathBuf, Vec<Value>, u64)> = Vec::new();
        let mut engine_error = None;
        {
            let Some(project) = self.projects.get_mut(root) else {
                return;
            };
            if project
                .internal
                .as_ref()
                .is_none_or(|state| state.key != key)
            {
                let new_solver = !config
                    .analyzer_flags
                    .iter()
                    .any(|(name, value)| name == "LuauSolverV2" && value == "false");
                match super::analysis::Engine::new(
                    super::analysis::DEFINITIONS_MODULE,
                    &definitions,
                    config.type_strict,
                    false,
                    new_solver,
                ) {
                    Some(engine) => {
                        project.internal = Some(InternalState {
                            engine,
                            modules: BTreeSet::new(),
                            nodes: BTreeMap::new(),
                            key: key.clone(),
                            mapped: Vec::new(),
                        });
                    }
                    None => {
                        project.internal = None;
                        engine_error = Some(format!(
                            "Mint: the internal Luau engine could not load definitions file {}.",
                            mint_core::paths::display_path(&config.definitions)
                        ));
                    }
                }
            }
            if let Some(state) = project.internal.as_mut() {
                for old in state.modules.difference(&current) {
                    state.engine.remove_module(old);
                    state.nodes.remove(old);
                }
                // Put every module in the engine before checking any of them,
                // so a require of a module later in the list resolves.
                for (path, bytes) in &check.outputs {
                    if !is_module(path) {
                        continue;
                    }
                    let name = path.to_string_lossy().into_owned();
                    let relative = path.strip_prefix(root).map_or_else(
                        |_| path.to_string_lossy().into_owned(),
                        |relative| relative.to_string_lossy().replace('\\', "/"),
                    );
                    let node = node_paths.get(&relative).cloned().unwrap_or_default();
                    state.nodes.insert(name.clone(), node.clone());
                    let text = std::str::from_utf8(bytes).unwrap_or("");
                    state.engine.set_module(&name, text, &node);
                }
                for (path, _) in &check.outputs {
                    if !is_module(path) {
                        continue;
                    }
                    let name = path.to_string_lossy().into_owned();
                    let diagnostics = state.engine.check(&name);
                    if diagnostics.is_empty() {
                        continue;
                    }
                    let raw: Vec<Value> = diagnostics
                        .iter()
                        .map(|diagnostic| {
                            json!({
                                "range": {
                                    "start": {"line": diagnostic.start_line, "character": diagnostic.start_column},
                                    "end": {"line": diagnostic.end_line, "character": diagnostic.end_column},
                                },
                                "severity": diagnostic.severity,
                                "code": diagnostic.code,
                                "message": format!("{}: {}", diagnostic.code, diagnostic.message),
                            })
                        })
                        .collect();
                    if let Some(mapped) = map_findings(check, path, &raw, Encoding::Utf8, editor) {
                        mapped_results.push(mapped);
                    }
                }
                state.modules = current;
                state.mapped = mapped_results;
            }
        }
        if let Some(message) = engine_error {
            self.info_once(&message);
            if let Some(project) = self.projects.get_mut(root) {
                project.luau_findings.clear();
            }
            return;
        }
        self.luau_refresh(root);
    }

    /// After a check: bring luau-lsp up to date, starting it when needed.
    pub(super) fn luau_after_check(
        &mut self,
        root: &Path,
        check: &Arc<Check>,
        sync: Option<Sync>,
        generation: u64,
    ) {
        if !self.options.luau {
            return;
        }
        if self.options.internal_engine {
            #[cfg(feature = "internal-luau")]
            {
                self.internal_after_check(root, check);
                return;
            }
            #[cfg(not(feature = "internal-luau"))]
            {
                self.info_once(
                    "Mint: luauEngine \"internal\" needs a build with the internal-luau feature; using luau-lsp instead.",
                );
            }
        }
        // What luau-lsp holds is the last check that was given to it. When
        // this one cannot be (Mint reports an error, so nothing was
        // generated; or the generated files are not on disk yet), a file
        // opened since then is given to luau-lsp from that earlier check, so
        // that its type errors do not depend on when its tab was opened
        // (D150). They are shown only while the file's text is the text that
        // was compiled (`luau_refresh`); every other open file says that
        // type checking is paused (`paused_notes`).
        let mut again = check.failed;
        if let Some(sync) = sync {
            if let Some(reason) = &sync.blocked {
                self.info_once(reason);
                if let Some(project) = self.projects.get_mut(root) {
                    project.luau.blocked = Some(reason.clone());
                }
                again = true;
            } else {
                let events = self.events.clone();
                let mut failure = None;
                if let Some(project) = self.projects.get_mut(root) {
                    let proxy = &mut project.luau;
                    proxy.blocked = None;
                    let command = (sync.program.clone(), sync.arguments.clone());
                    // Changed flags or a changed program: start again.
                    let stale = proxy.command.as_ref() != Some(&command)
                        && !matches!(proxy.state, State::Idle | State::Stopped);
                    if stale {
                        proxy.kill();
                        proxy.state = State::Idle;
                        proxy.crashes.clear();
                    }
                    proxy.target = Some(Target {
                        check: check.clone(),
                        sync,
                        generation,
                    });
                    proxy.synced = false;
                    if proxy.state == State::Idle {
                        failure = proxy.start(&events, command).err();
                    }
                }
                if let Some(message) = failure {
                    self.info_once(&message);
                }
                self.luau_flush(root);
            }
        }
        if again {
            if let Some(project) = self.projects.get_mut(root)
                && project.luau.target.is_some()
            {
                project.luau.synced = false;
            }
            self.luau_flush(root);
        }
        self.luau_refresh(root);
    }

    fn luau_flush(&mut self, root: &Path) {
        let open_sources = self.open_sources(root);
        let editor = self.encoding;
        if let Some(project) = self.projects.get_mut(root) {
            project.luau.flush(&open_sources, editor);
        }
        self.hints_refresh(root);
    }

    /// Recompute what luau-lsp's findings show as. A file's findings are
    /// shown while its text is the text they were mapped for; while luau-lsp
    /// is still working on newer text the last ones stay, so that they do
    /// not blink on every pause in typing.
    pub(super) fn luau_refresh(&mut self, root: &Path) {
        let Some(project) = self.projects.get(root) else {
            return;
        };
        if self.options.luau_diagnostics == super::server::LuauDiagnostics::BuildOnly {
            if let Some(project) = self.projects.get_mut(root) {
                project.luau_findings = BTreeMap::new();
            }
            return;
        }
        let mut findings: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
        if self.options.internal_engine {
            #[cfg(feature = "internal-luau")]
            let mapped = project
                .internal
                .as_ref()
                .map(|state| state.mapped.clone())
                .unwrap_or_default();
            #[cfg(not(feature = "internal-luau"))]
            let mapped: Vec<(PathBuf, Vec<Value>, u64)> = Vec::new();
            for (path, list, mapped_for) in &mapped {
                if self.options.luau_diagnostics == super::server::LuauDiagnostics::OnSave
                    && self.documents.values().any(|d| d.path == *path && d.dirty)
                {
                    continue;
                }
                let current = self.source_text(path).map(|text| hash_of(text.as_bytes()));
                if current == Some(*mapped_for) {
                    findings
                        .entry(path.clone())
                        .or_default()
                        .extend(list.iter().cloned());
                }
            }
            for (path, note) in self.paused_notes(root) {
                findings.entry(path).or_default().push(note);
            }
            if let Some(project) = self.projects.get_mut(root) {
                project.luau_findings = findings;
            }
            return;
        }
        for doc in project.luau.open.values() {
            let Some((path, list, mapped_for)) = &doc.mapped else {
                continue;
            };
            if self.options.luau_diagnostics == super::server::LuauDiagnostics::OnSave
                && self.documents.values().any(|d| d.path == *path && d.dirty)
            {
                continue;
            }
            let current = self.source_text(path).map(|text| hash_of(text.as_bytes()));
            if !doc.answered || current == Some(*mapped_for) {
                findings
                    .entry(path.clone())
                    .or_default()
                    .extend(list.iter().cloned());
            }
        }
        for (path, note) in self.paused_notes(root) {
            findings.entry(path).or_default().push(note);
        }
        if let Some(project) = self.projects.get_mut(root) {
            project.luau_findings = findings;
        }
    }

    /// While Mint reports an error nothing is generated, so luau-lsp has
    /// nothing to check. A type error must not go missing without a word
    /// (D150): every open file whose type errors cannot be shown gets one
    /// information diagnostic that says type checking is paused, and why.
    ///
    /// A file's type errors can still be shown when its text is the text of
    /// the last check that compiled and luau-lsp has the module generated
    /// from it; such a file gets no note.
    fn paused_notes(&self, root: &Path) -> Vec<(PathBuf, Value)> {
        if !self.options.luau {
            return Vec::new();
        }
        let Some(project) = self.projects.get(root) else {
            return Vec::new();
        };
        let Some(last) = project.last.as_ref() else {
            return Vec::new();
        };
        let proxy = &project.luau;
        // Type checking is off for another reason, which was shown once.
        if matches!(proxy.state, State::Missing | State::GaveUp) {
            return Vec::new();
        }
        let errors: Vec<&mint_core::diagnostics::Diagnostic> = last
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == mint_core::diagnostics::Severity::Error)
            .collect();
        let (message, count, related_errors) = if last.failed {
            let Some(first) = errors.first() else {
                return Vec::new();
            };
            let first_file = super::convert::file_of(first, root);
            let related_errors: Vec<Value> = if self.client.related_information {
                errors
                    .iter()
                    .take(5)
                    .map(|diag| {
                        let path = super::convert::file_of(diag, root);
                        let line = diag.span.line.saturating_sub(1);
                        let col = diag.span.column.saturating_sub(1) as u64;
                        json!({
                            "location": {
                                "uri": text::path_to_uri(&path),
                                "range": {
                                    "start": text::position(line, col),
                                    "end": text::position(line, col),
                                },
                            },
                            "message": format!("[{}] {}", diag.code, diag.message),
                        })
                    })
                    .collect()
            } else {
                Vec::new()
            };
            (
                format!(
                    "Luau type checking is paused: Mint reports {} in this project (the first is at {}:{}: [{}] {}), so there is no generated Luau for luau-lsp to check. Type errors are not shown for this file until the project compiles again.",
                    if errors.len() == 1 {
                        "1 error".to_owned()
                    } else {
                        format!("{} errors", errors.len())
                    },
                    mint_core::paths::display_path(
                        first_file.strip_prefix(root).unwrap_or(&first_file)
                    ),
                    first.span.line,
                    first.code,
                    first.message,
                ),
                errors.len(),
                related_errors,
            )
        } else if let Some(reason) = &proxy.blocked {
            // The reason as it was shown once, without its "Mint: " prefix.
            let reason = reason.strip_prefix("Mint: ").unwrap_or(reason);
            let stop = if reason.ends_with('.') { "" } else { "." };
            (
                format!("{reason}{stop} Type errors are not shown for this file until then."),
                0,
                Vec::new(),
            )
        } else {
            return Vec::new();
        };
        let compiled = proxy.target.as_ref().map(|target| &target.check);
        let starting = matches!(proxy.state, State::Starting | State::Restarting);
        let mut notes = Vec::new();
        for document in self.documents.values() {
            if document.root.as_deref() != Some(root) {
                continue;
            }
            let text = mint_core::paths::normalise_text(&document.text);
            let covered = compiled.is_some_and(|check| {
                check.sources.iter().any(|source| {
                    source.path == document.path
                        && source.text == text
                        && (starting || proxy.open.contains_key(&source.output))
                })
            });
            if covered {
                continue;
            }
            let (anchor_line, anchor_col, anchor_width) = text
                .lines()
                .enumerate()
                .find(|(_, line)| !line.trim().is_empty())
                .map(|(idx, line)| {
                    let lead = line.chars().take_while(|c| c.is_whitespace()).count();
                    let trimmed_len = line.trim_end().chars().count().saturating_sub(lead).max(1);
                    (idx + 1, lead + 1, trimmed_len)
                })
                .unwrap_or_else(|| {
                    let first_line = text.lines().next().unwrap_or("");
                    (1, 1, first_line.chars().count())
                });
            let mut note = json!({
                "range": text::range(&text, anchor_line, anchor_col, anchor_width, self.encoding),
                "severity": 3,
                "code": PAUSED_CODE,
                "source": "mint",
                "message": message,
                "data": {
                    "certainty": "definite",
                    "applicability": "none",
                    "causes": [],
                    "errors": count,
                },
            });
            if !related_errors.is_empty() {
                note["relatedInformation"] = json!(related_errors);
            }
            notes.push((document.path.clone(), note));
        }
        notes
    }

    /// Timers: a restart that is due, requests luau-lsp never answered, a
    /// start that never completed.
    pub(super) fn luau_tick(&mut self, root: &Path) {
        let now = Instant::now();
        let events = self.events.clone();
        let mut replies = Vec::new();
        let mut failure = None;
        let mut stuck = false;
        let mut expired_config = false;
        if let Some(project) = self.projects.get_mut(root) {
            let proxy = &mut project.luau;
            if proxy
                .config_pending
                .is_some_and(|at| at + START_PATIENCE <= now)
            {
                proxy.config_pending = None;
                expired_config = true;
            }
            let late: Vec<i64> = proxy
                .pending
                .iter()
                .filter(|(_, pending)| pending.deadline <= now)
                .map(|(id, _)| *id)
                .collect();
            for id in late {
                if let Some(pending) = proxy.pending.remove(&id) {
                    proxy.notify("$/cancelRequest", json!({"id": id}));
                    replies.push(rpc::response(
                        &pending.editor_id,
                        pending.fallback.unwrap_or(Value::Null),
                    ));
                }
            }
            if proxy.state == State::Starting && proxy.started + START_PATIENCE <= now {
                // The reader thread reports the exit; that path restarts it.
                proxy.kill();
                stuck = true;
            }
            if proxy.state == State::Restarting
                && proxy.restart_at.is_some_and(|at| at <= now)
                && let Some(command) = proxy.command.clone()
            {
                proxy.restarts += 1;
                failure = proxy.start(&events, command).err();
            }
        }
        for reply in &replies {
            self.send(reply);
        }
        if expired_config
            && self.hint_refresh
            && !self
                .projects
                .values()
                .any(|p| p.luau.config_pending.is_some())
        {
            let refresh_id = self.next_id();
            self.send(&json!({
                "jsonrpc": "2.0",
                "id": refresh_id,
                "method": "workspace/inlayHint/refresh"
            }));
        }
        if stuck {
            self.log(
                2,
                "luau-lsp did not answer `initialize` in time; it was stopped",
            );
        }
        if let Some(message) = failure {
            self.info_once(&message);
        }
    }

    pub(super) fn luau_event(&mut self, root: &Path, event: Event) {
        let Some(project) = self.projects.get(root) else {
            return;
        };
        let current = project.luau.epoch;
        match event {
            Event::Exited(epoch) if epoch == current => self.luau_exited(root),
            Event::Message(epoch, value) if epoch == current => match rpc::classify(value) {
                Message::Request { id, method, params } => {
                    let result = self.luau_request(root, &method, &params);
                    let mut refresh_after_config = false;
                    if let Some(project) = self.projects.get_mut(root) {
                        project.luau.write(&rpc::response(&id, result));
                        if method == "workspace/configuration"
                            && project.luau.config_pending.take().is_some()
                        {
                            refresh_after_config = !self
                                .projects
                                .values()
                                .any(|p| p.luau.config_pending.is_some());
                        }
                    }
                    if refresh_after_config && self.hint_refresh {
                        trace!(
                            "inlay hints: luau-lsp configuration updated; asking editor to refresh (workspace/inlayHint/refresh)"
                        );
                        let refresh_id = self.next_id();
                        self.send(&json!({
                            "jsonrpc": "2.0",
                            "id": refresh_id,
                            "method": "workspace/inlayHint/refresh"
                        }));
                    }
                }
                Message::Notification { method, params } => {
                    self.luau_notification(root, &method, &params)
                }
                Message::Response { id, result, .. } => {
                    self.luau_response(root, &id, result.unwrap_or(Value::Null))
                }
                Message::Invalid { .. } => {}
            },
            // From a process that has been replaced.
            Event::Exited(_) | Event::Message(..) => {}
        }
    }

    /// A request from luau-lsp to its client, which is this server.
    fn luau_request(&mut self, root: &Path, method: &str, params: &Value) -> Value {
        match method {
            "workspace/configuration" => {
                let mut settings = self
                    .projects
                    .get(root)
                    .and_then(|project| project.luau.target.as_ref())
                    .map_or(Value::Null, |target| target.sync.settings.clone());
                // Every kind of hint is off in luau-lsp until it is asked for.
                if (self.options.inlay_hints.enabled || self.options.inlay_hints.was_patched())
                    && settings.is_object()
                {
                    settings["inlayHints"] = self.options.inlay_hints.luau_json();
                }
                let items = params["items"].as_array().map_or(1, Vec::len);
                Value::Array(
                    (0..items)
                        .map(|index| {
                            let section = params["items"][index]["section"].as_str();
                            if section.is_none() || section == Some("luau-lsp") {
                                settings.clone()
                            } else {
                                Value::Null
                            }
                        })
                        .collect(),
                )
            }
            // `client/registerCapability`, progress tokens, refresh requests:
            // acknowledged; this server tells luau-lsp about changes itself.
            _ => Value::Null,
        }
    }

    fn luau_notification(&mut self, root: &Path, method: &str, params: &Value) {
        match method {
            "textDocument/publishDiagnostics" => {
                let editor = self.encoding;
                let Some(path) = params["uri"].as_str().and_then(text::uri_to_path) else {
                    return;
                };
                let Some(project) = self.projects.get_mut(root) else {
                    return;
                };
                let proxy = &mut project.luau;
                let luau = proxy.encoding;
                let Some(check) = proxy.target.as_ref().map(|target| target.check.clone()) else {
                    return;
                };
                // luau-lsp spells paths its own way; find the document by
                // comparing canonical forms.
                let key = proxy
                    .open
                    .keys()
                    .find(|open| same_file(open, &path))
                    .cloned();
                let Some(key) = key else {
                    return;
                };
                let Some(doc) = proxy.open.get_mut(&key) else {
                    return;
                };
                if params["version"]
                    .as_i64()
                    .is_some_and(|version| version != doc.version)
                {
                    // About text that has been replaced since.
                    trace!(
                        "luau-lsp reports on {} version {}: ignored, version {} is current",
                        trace::shown(&key, Some(root)),
                        params["version"],
                        doc.version
                    );
                    return;
                }
                trace!(
                    "luau-lsp reports on {}: {} finding(s)",
                    trace::shown(&key, Some(root)),
                    params["diagnostics"].as_array().map_or(0, Vec::len)
                );
                doc.raw = params["diagnostics"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                doc.answered = true;
                doc.mapped = map_findings(&check, &key, &doc.raw, luau, editor);
                self.luau_refresh(root);
                self.publish_changes(root);
            }
            // Warnings and errors go to this server's log; the rest is chatter.
            "window/logMessage" | "window/showMessage"
                if params["type"].as_u64().is_some_and(|level| level <= 2) =>
            {
                eprintln!(
                    "mint lsp: luau-lsp: {}",
                    params["message"].as_str().unwrap_or("")
                );
            }
            _ => {}
        }
    }

    fn luau_response(&mut self, root: &Path, id: &Value, result: Value) {
        let Some(project) = self.projects.get_mut(root) else {
            return;
        };
        let proxy = &mut project.luau;
        let Some(id) = id.as_i64() else {
            return;
        };
        if proxy.state == State::Starting && id == proxy.initialize_id {
            proxy.encoding = match result["capabilities"]["positionEncoding"].as_str() {
                Some("utf-8") => Encoding::Utf8,
                Some("utf-32") => Encoding::Utf32,
                _ => Encoding::Utf16,
            };
            proxy.state = State::Ready;
            trace!("luau-lsp is ready");
            proxy.notify("initialized", json!({}));
            self.luau_flush(root);
            return;
        }
        let Some(pending) = proxy.pending.remove(&id) else {
            return;
        };
        let reply = self.luau_answer(root, &pending, result);
        self.send(&rpc::response(&pending.editor_id, reply));
    }

    /// The process ended without being asked to.
    fn luau_exited(&mut self, root: &Path) {
        let Some(project) = self.projects.get_mut(root) else {
            return;
        };
        let proxy = &mut project.luau;
        if proxy.state == State::Stopped {
            return;
        }
        proxy.kill();
        proxy.open.clear();
        proxy.disk_seen.clear();
        proxy.synced = false;
        let waiting: Vec<Pending> = proxy.pending.drain().map(|(_, pending)| pending).collect();
        let mut replies = Vec::new();
        for pending in waiting {
            // Hints that were on their way: the editor is told to ask again
            // when the next process holds the text.
            if matches!(pending.kind, Kind::Hints(_))
                && let Some(source) = pending
                    .check
                    .sources
                    .iter()
                    .find(|source| source.output == pending.output)
            {
                proxy.hints_owed.insert(source.path.clone());
            }
            replies.push(rpc::response(
                &pending.editor_id,
                pending.fallback.unwrap_or(Value::Null),
            ));
        }
        let now = Instant::now();
        proxy
            .crashes
            .retain(|at| now.duration_since(*at) < CRASH_WINDOW);
        proxy.crashes.push(now);
        let gave_up = proxy.crashes.len() >= CRASH_LIMIT;
        trace!(
            "luau-lsp exited unexpectedly ({} time(s) within a minute); {}",
            proxy.crashes.len(),
            if gave_up {
                "not started again"
            } else {
                "it is started again"
            }
        );
        if gave_up {
            proxy.state = State::GaveUp;
            proxy.restart_at = None;
        } else {
            proxy.state = State::Restarting;
            let wait = Duration::from_millis(200 << (proxy.crashes.len() - 1));
            proxy.restart_at = Some(now + wait);
        }
        for reply in &replies {
            self.send(reply);
        }
        if gave_up {
            self.show_once(
                2,
                "Mint: luau-lsp exited unexpectedly three times within a minute and was not started again. Type checking, and hover and go-to-definition inside function bodies, are off until the language server is restarted. Mint's own diagnostics still work.",
            );
        } else {
            self.log(2, "luau-lsp exited unexpectedly; starting it again");
        }
        // Its findings went with it; they come back after the restart.
        self.luau_refresh(root);
        self.publish_changes(root);
    }
}

/// Whether two spellings name one file.
pub(super) fn same_file(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (
        mint_core::paths::canonical(left),
        mint_core::paths::canonical(right),
    ) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}
