//! The server proper: one thread owns all state and handles one event at a
//! time. Events are messages from the editor, results from a project's
//! compiler thread, and messages from a project's luau-lsp process.
//!
//! Nothing here blocks on a compile. A change marks the project stale, sets
//! the cancel flag of the check that is running, and (re)starts a timer; when
//! the timer runs out the newest text is sent to the project's compiler
//! thread. A result that arrives for text that has since changed is dropped.
use super::convert::{self, Client};
use super::rpc::{self, Frame, Message};
use super::text::{self, Encoding};
use super::trace::{self, trace};
use mint_core::build::{BuildTarget, Check, Session};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Stack for a project's compiler thread; see `COMPILER_STACK` in `main.rs`.
const COMPILER_STACK: usize = 256 * 1024 * 1024;

/// How many projects stay loaded with no document open (D152). A project
/// keeps its compiler thread, its luau-lsp process and the last check that
/// compiled, so that closing a tab and opening it again does not start from
/// nothing. Beyond this number the project that has been without a document
/// for the longest is let go.
const KEPT_WITHOUT_DOCUMENTS: usize = 2;

/// When `mint lsp` delivers diagnostics reported by `luau-lsp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LuauDiagnostics {
    /// Deliver `luau-lsp` diagnostics on unsaved edits as well as saves.
    Live,
    /// Deliver `luau-lsp` diagnostics on opened/saved files; withhold on dirty
    /// unsaved buffers until `didSave` (default).
    #[default]
    OnSave,
    /// Suppress `luau-lsp` diagnostics in `mint lsp`; only `mint check` /
    /// `mint build` report them.
    BuildOnly,
}

impl LuauDiagnostics {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::OnSave => "on-save",
            Self::BuildOnly => "build-only",
        }
    }
}

/// Settings from `initializationOptions`.
#[derive(Clone, Debug)]
pub struct Options {
    /// Quiet time after the last change before a check starts.
    pub debounce: Duration,
    /// Show `compile` and `post-compile` lints for unsaved text too.
    pub on_change_all: bool,
    /// Run `mint build` (write `out/`) after a save that compiles.
    pub build_on_save: bool,
    /// Start luau-lsp for type checking, hover and go-to-definition.
    pub luau: bool,
    /// Deliver luau-lsp diagnostics on save, live, or only in CLI builds.
    pub luau_diagnostics: LuauDiagnostics,
    /// Ask a second luau-lsp for completion and signature help in expressions and declaration initializers (D153).
    pub body_completion: bool,
    /// Use the optional in-process Luau analysis engine for type diagnostics
    /// instead of the external luau-lsp process (`luauEngine: "internal"`).
    pub internal_engine: bool,
    /// Answer inlay hint requests with Mint declaration hints and luau-lsp body hints.
    pub inlay_hints: super::hints::HintSettings,
    /// The Rojo program for `rojo sourcemap`, or `"internal"` to build the
    /// sourcemap inside Mint without a `rojo` program.
    pub rojo: String,
    /// Where to write the trace (`trace.rs`): a file path, or `stderr`.
    pub trace: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            debounce: Duration::from_millis(150),
            on_change_all: false,
            build_on_save: false,
            luau: true,
            luau_diagnostics: LuauDiagnostics::OnSave,
            body_completion: true,
            internal_engine: false,
            inlay_hints: super::hints::HintSettings::default(),
            rojo: super::luau::INTERNAL_ROJO.to_owned(),
            trace: None,
        }
    }
}

impl Options {
    fn validate_luau_diagnostics(value: Option<&Value>) -> Option<String> {
        let value = value?;
        match value.get("luauDiagnostics") {
            None | Some(Value::Null) => None,
            Some(Value::String(mode))
                if matches!(mode.as_str(), "live" | "on-save" | "build-only") =>
            {
                None
            }
            Some(Value::String(other)) => Some(format!(
                "Mint: unknown initializationOptions.luauDiagnostics value {other:?}; expected \"live\", \"on-save\" or \"build-only\" (using default \"on-save\")"
            )),
            Some(other) => Some(format!(
                "Mint: invalid initializationOptions.luauDiagnostics value {other}; expected \"live\", \"on-save\" or \"build-only\" (using default \"on-save\")"
            )),
        }
    }

    /// Unknown keys and values of the wrong type are ignored: an editor
    /// configuration written for a newer server must not stop this one.
    fn from_json(value: Option<&Value>) -> Self {
        let mut options = Self::default();
        let Some(value) = value else {
            return options;
        };
        if let Some(ms) = value.get("debounceMs").and_then(Value::as_u64) {
            options.debounce = Duration::from_millis(ms.min(10_000));
        }
        if let Some(mode) = value.get("onChange").and_then(Value::as_str) {
            options.on_change_all = mode == "all";
        }
        if let Some(build) = value.get("buildOnSave").and_then(Value::as_bool) {
            options.build_on_save = build;
        }
        if let Some(luau) = value.get("luauLsp").and_then(Value::as_bool) {
            options.luau = luau;
        }
        if let Some(mode) = value.get("luauDiagnostics").and_then(Value::as_str) {
            options.luau_diagnostics = match mode {
                "live" => LuauDiagnostics::Live,
                "build-only" => LuauDiagnostics::BuildOnly,
                _ => LuauDiagnostics::OnSave,
            };
        }
        if let Some(body) = value.get("bodyCompletion").and_then(Value::as_bool) {
            options.body_completion = body;
        }
        if value.get("luauEngine").and_then(Value::as_str) == Some("internal") {
            options.internal_engine = true;
        }
        if let Some(hints) = value.get("inlayHints") {
            options.inlay_hints = super::hints::HintSettings::from_init_value(hints);
        }
        if let Some(rojo) = value.get("rojo").and_then(Value::as_str)
            && !rojo.is_empty()
        {
            options.rojo = rojo.to_owned();
        }
        if let Some(target) = value.get("trace").and_then(Value::as_str)
            && !target.is_empty()
        {
            options.trace = Some(target.to_owned());
        }
        options
    }
}

/// Everything the main loop can be woken by.
pub enum Event {
    /// A frame from the editor.
    Frame(Frame),
    /// A project's compiler thread finished a job.
    Checked(Checked),
    /// Something from a project's luau-lsp process.
    Luau(PathBuf, super::luau::Event),
    /// A project's compiler thread finished a completion probe (D153).
    Probed(Probed),
    /// Something from a project's second luau-lsp process, the one that
    /// answers completion.
    Body(PathBuf, super::luau::Event),
}

/// What a completion probe found: the check of the first copy that
/// compiled, what luau-lsp needs to follow it, and which copy it was.
pub(super) struct Probed {
    pub(super) root: PathBuf,
    pub(super) number: u64,
    pub(super) found: Option<(Box<Check>, super::luau::Sync, usize)>,
}

pub struct Checked {
    root: PathBuf,
    generation: u64,
    save: bool,
    outcome: Outcome,
    /// What luau-lsp needs to follow this check, when it compiled.
    luau: Option<super::luau::Sync>,
}

enum Outcome {
    Done(Box<Check>),
    Cancelled,
    Panicked(String),
}

/// One check for a compiler thread.
pub(super) struct Job {
    generation: u64,
    /// Buffers to set (`Some`) or drop (`None`) before checking.
    changes: Vec<(PathBuf, Option<String>)>,
    cancel: Arc<AtomicBool>,
    /// The check is for saved text: all lints are reported, and luau-lsp is
    /// brought up to date.
    save: bool,
    /// Write the build output after a check that compiles.
    build: bool,
    /// Test hook: panic inside the check.
    panic: bool,
    /// Prepare the check for luau-lsp, with this Rojo program.
    luau: Option<String>,
}

/// A probe for completion or signature help (D153): compile copies of one
/// buffer in which the word at the cursor is a marker, until one compiles.
pub(super) struct ProbeJob {
    pub(super) number: u64,
    /// What it is for. A newer probe replaces an older one of its kind.
    pub(super) want: super::body::Want,
    pub(super) path: PathBuf,
    /// Buffers to set or drop first, as for a check.
    pub(super) changes: Vec<(PathBuf, Option<String>)>,
    /// The buffer as the editor has it, put back when the probe is over.
    pub(super) buffer: String,
    pub(super) copies: Vec<String>,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) rojo: String,
    /// Prepare files and sourcemap for luau-lsp; false when the in-process
    /// engine answers (it reads generated modules from memory).
    pub(super) prepare_luau: bool,
}

pub(super) enum Work {
    Check(Job),
    Probe(ProbeJob),
}

/// Where framed messages for the editor go. Shared with nothing that writes
/// anything else: stdout carries protocol frames only.
#[derive(Clone)]
pub struct Outbox(Arc<Mutex<Box<dyn Write + Send>>>);

impl Outbox {
    pub fn new(output: Box<dyn Write + Send>) -> Self {
        Self(Arc::new(Mutex::new(output)))
    }

    /// A write error means the editor is gone; the read side notices and the
    /// server exits, so there is nothing to do with the error here.
    pub fn send(&self, message: &Value) {
        let mut output = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = rpc::write_frame(&mut *output, message);
    }
}

/// LSP `MessageType`.
const LOG_ERROR: u8 = 1;
const LOG_WARNING: u8 = 2;
const LOG_INFO: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lifecycle {
    Uninitialized,
    Running,
    ShuttingDown,
}

pub(super) struct Document {
    pub(super) path: PathBuf,
    pub(super) root: Option<PathBuf>,
    pub(super) version: Value,
    pub(super) text: String,
    /// Hash of the normalised text when opened or last saved.
    pub(super) saved_hash: u64,
    /// Changed since it was opened or last saved (`hash != saved_hash`).
    pub(super) dirty: bool,
}

pub(super) struct Project {
    pub(super) jobs: Sender<Work>,
    /// Counts every change to the project's text. A result is used only if
    /// it was computed for the current generation.
    generation: u64,
    /// The cancel flag of the job that was sent last.
    cancel: Arc<AtomicBool>,
    /// State of the optional in-process Luau analysis engine (feature
    /// `internal-luau`).
    #[cfg(feature = "internal-luau")]
    pub(super) internal: Option<super::luau::InternalState>,
    /// When to send the next job; `None` when nothing changed since the last.
    deadline: Option<Instant>,
    /// A job for the current generation was sent and has not come back.
    in_flight: bool,
    save: bool,
    build: bool,
    panic: bool,
    pub(super) pending: Vec<(PathBuf, Option<String>)>,
    /// Mint's diagnostics by file, as last computed.
    pub(super) mint: BTreeMap<PathBuf, Vec<Value>>,
    /// The lints that wait for a save (D137), by file, from the last check of
    /// saved text. They stay on files that have not been edited since.
    saved_lints: BTreeMap<PathBuf, Vec<Value>>,
    /// Jobs sent, results dropped because newer text existed, checks that
    /// stopped early because they were cancelled.
    stats: [u64; 3],
    /// luau-lsp's diagnostics by `.mint` file, mapped back.
    pub(super) luau_findings: BTreeMap<PathBuf, Vec<Value>>,
    /// What the editor was last told, by file: the list and the document
    /// version it was stamped with (`null` for a file that is not open).
    published: BTreeMap<PathBuf, (Vec<Value>, Value)>,
    /// The last check that ran to the end.
    pub(super) last: Option<Arc<Check>>,
    /// The last check that compiled: generated text and maps for navigation.
    pub(super) compiled: Option<Arc<Check>>,
    pub(super) luau: super::luau::Proxy,
    /// The second luau-lsp, for completion inside function bodies.
    pub(super) body: super::body::Body,
    /// Set by `workspace/didChangeWatchedFiles` until a check finishes at the
    /// latest generation, so completion re-reads disk sources before the
    /// background check lands.
    pub(super) watched_pending: bool,
    /// When the project's last document closed; `None` while one is open.
    idle_since: Option<Instant>,
}

pub struct Server {
    out: Outbox,
    pub(super) events: SyncSender<Event>,
    lifecycle: Lifecycle,
    pub(super) encoding: Encoding,
    pub(super) options: Options,
    pub(super) client: Client,
    /// The editor takes snippets in completion items.
    pub(super) snippets: bool,
    watch_registration: bool,
    /// The editor takes `workspace/inlayHint/refresh`.
    pub(super) hint_refresh: bool,
    /// `initializationOptions` as the editor sent them, for the line logged
    /// at start.
    options_text: String,
    pub(super) documents: HashMap<String, Document>,
    pub(super) projects: BTreeMap<PathBuf, Project>,
    /// The project index last built for each project, reused while the check
    /// and the open documents do not change (see `features::CachedIndex`).
    pub(super) index_cache: std::cell::RefCell<HashMap<PathBuf, super::features::CachedIndex>>,
    next_request: i64,
    test_hooks: bool,
    /// Messages already shown with `window/showMessage`, so each is shown once.
    shown: Vec<String>,
    /// Test hook: `mint/debug/settled` requests waiting for every check to
    /// finish.
    settle: Vec<Value>,
    /// Set when the server should exit, with the process exit code.
    pub exit: Option<u8>,
}

/// A path as the compiler names it: the directory resolved (symbolic links,
/// case on Windows), the file name kept, because the file may not exist yet.
fn canonical_file(path: &Path) -> PathBuf {
    if let Ok(found) = mint_core::paths::canonical(path) {
        return found;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => mint_core::paths::canonical(parent)
            .map(|parent| parent.join(name))
            .unwrap_or_else(|_| path.to_owned()),
        _ => path.to_owned(),
    }
}

/// The project a file belongs to: the nearest directory above it that holds
/// a `mint.config`.
fn project_root(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .find(|ancestor| ancestor.join("mint.config").is_file())
        .map(Path::to_owned)
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap_or_else(|| "unknown panic".to_owned())
}

/// The panic behind the `mint/debug/panic*` test hooks.
fn test_panic(method: &str) -> ! {
    panic!("requested by {method}")
}

/// Compile the copies of a probe in turn; the first that compiles is the
/// answer. The buffer is put back whatever happens.
fn run_probe(
    root: &Path,
    session: &mut Session,
    preparer: &mut super::luau::Preparer,
    probe: &ProbeJob,
) -> Option<(Box<Check>, super::luau::Sync, usize)> {
    let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for (index, copy) in probe.copies.iter().enumerate() {
            if probe.cancel.load(Ordering::Relaxed) {
                return None;
            }
            session.set_overlay(&probe.path, copy);
            match session.check(Some(probe.cancel.clone())) {
                Ok(check) if !check.failed => return Some((check, index)),
                Ok(_) => {}
                // Cancelled.
                Err(_) => return None,
            }
        }
        None
    }))
    .unwrap_or(None);
    session.set_overlay(&probe.path, &probe.buffer);
    let (check, index) = found?;
    let sync = if probe.prepare_luau {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            preparer.prepare(root, &check, &probe.rojo)
        }))
        .unwrap_or(None)?
    } else {
        super::luau::Sync::in_memory()
    };
    Some((Box::new(check), sync, index))
}

/// The compiler thread of one project: it owns the `Session`.
fn compiler(root: PathBuf, jobs: Receiver<Work>, events: SyncSender<Event>) {
    let mut session = Session::new(&root, BuildTarget::Roblox, None);
    let mut preparer = super::luau::Preparer::default();
    // The second luau-lsp is told about the sourcemap by itself, so what it
    // has seen of it is kept apart from the first one's.
    let mut probe_preparer = super::luau::Preparer::default();
    while let Ok(first) = jobs.recv() {
        // Only the newest check and the newest probe of each kind matter,
        // but every job's buffers do.
        let mut job: Option<Job> = None;
        // One probe of each kind (completion, signature help).
        let mut probes: Vec<ProbeJob> = Vec::new();
        let mut stale: Vec<u64> = Vec::new();
        let mut next = Some(first);
        while let Some(work) = next {
            let (changes, asked) = match work {
                Work::Check(mut check) => {
                    let changes = std::mem::take(&mut check.changes);
                    job = Some(check);
                    (changes, None)
                }
                // Its own buffers are part of what it is about.
                Work::Probe(mut asked) => (std::mem::take(&mut asked.changes), Some(asked)),
            };
            for (path, text) in changes {
                // The buffer a waiting probe is about has changed: its
                // answer would be about text that is gone.
                probes.retain(|older| {
                    let same = older.path == path;
                    if same {
                        stale.push(older.number);
                    }
                    !same
                });
                match text {
                    Some(text) => session.set_overlay(&path, &text),
                    None => session.clear_overlay(&path),
                }
            }
            if let Some(asked) = asked {
                probes.retain(|older| {
                    let same = older.want == asked.want;
                    if same {
                        stale.push(older.number);
                    }
                    !same
                });
                probes.push(asked);
            }
            next = jobs.try_recv().ok();
        }
        for number in stale {
            let _ = events.send(Event::Probed(Probed {
                root: root.clone(),
                number,
                found: None,
            }));
        }
        // The probe first: somebody is waiting for a menu.
        for probe in probes {
            let found = run_probe(&root, &mut session, &mut probe_preparer, &probe);
            let sent = events.send(Event::Probed(Probed {
                root: root.clone(),
                number: probe.number,
                found,
            }));
            if sent.is_err() {
                return;
            }
        }
        let Some(job) = job else {
            continue;
        };
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if job.panic {
                test_panic("mint/debug/panicInCheck");
            }
            let check = session.check(Some(job.cancel.clone()));
            if let Ok(check) = &check
                && job.build
                && !check.failed
                && let Err(errors) = session.build()
            {
                // The check passed on the buffers; the files on disk did not.
                for error in errors.0 {
                    eprintln!("mint lsp: build on save: {}: {}", error.code, error.message);
                }
            }
            check
        }));
        let mut luau = None;
        let outcome = match outcome {
            Ok(Ok(check)) => {
                // Reading `out/` and running `rojo sourcemap` may block, so
                // it happens here, not on the server's thread. A newer edit
                // makes it pointless.
                if let Some(rojo) = &job.luau
                    && !job.cancel.load(Ordering::Relaxed)
                {
                    luau = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        preparer.prepare(&root, &check, rojo)
                    }))
                    .unwrap_or(None);
                }
                Outcome::Done(Box::new(check))
            }
            Ok(Err(_)) => Outcome::Cancelled,
            Err(payload) => Outcome::Panicked(panic_text(payload.as_ref())),
        };
        let sent = events.send(Event::Checked(Checked {
            root: root.clone(),
            generation: job.generation,
            save: job.save,
            outcome,
            luau,
        }));
        if sent.is_err() {
            return;
        }
    }
}

impl Server {
    /// Whether the in-process engine answers requests in this build.
    pub(super) fn internal_answers(&self) -> bool {
        self.options.internal_engine && cfg!(feature = "internal-luau")
    }

    pub fn new(out: Outbox, events: SyncSender<Event>) -> Self {
        Self {
            out,
            events,
            lifecycle: Lifecycle::Uninitialized,
            encoding: Encoding::Utf16,
            options: Options::default(),
            client: Client::default(),
            snippets: false,
            watch_registration: false,
            hint_refresh: false,
            options_text: String::new(),
            documents: HashMap::new(),
            projects: BTreeMap::new(),
            index_cache: std::cell::RefCell::new(HashMap::new()),
            next_request: 0,
            test_hooks: std::env::var_os("MINT_LSP_TEST_HOOKS").is_some(),
            shown: Vec::new(),
            settle: Vec::new(),
            exit: None,
        }
    }

    pub(super) fn send(&self, message: &Value) {
        self.out.send(message);
    }

    /// Logs go to stderr (the editor's server log) and, from warnings up, to
    /// the editor as `window/logMessage`. Never to stdout.
    pub(super) fn log(&self, level: u8, message: &str) {
        eprintln!("mint lsp: {message}");
        if self.lifecycle != Lifecycle::Uninitialized && level <= LOG_WARNING {
            self.send(&rpc::notification(
                "window/logMessage",
                json!({"type": level, "message": message}),
            ));
        }
    }

    /// Tell the user something once per server run.
    pub(super) fn show_once(&mut self, level: u8, message: &str) {
        if self.shown.iter().any(|shown| shown == message) {
            return;
        }
        self.shown.push(message.to_owned());
        eprintln!("mint lsp: {message}");
        self.send(&rpc::notification(
            "window/showMessage",
            json!({"type": level, "message": message}),
        ));
    }

    pub(super) fn info_once(&mut self, message: &str) {
        self.show_once(LOG_INFO, message);
    }

    pub(super) fn next_id(&mut self) -> i64 {
        self.next_request += 1;
        self.next_request
    }

    /// When the main loop has to wake up without an event.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.projects
            .values()
            .filter_map(|project| project.deadline)
            .chain(self.projects.values().filter_map(|p| p.luau.deadline()))
            .chain(self.projects.values().filter_map(|p| p.body.deadline()))
            .min()
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Frame(frame) => self.frame(frame),
            Event::Checked(checked) => {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.checked(checked)
                }));
                if let Err(payload) = outcome {
                    self.log(
                        LOG_ERROR,
                        &format!(
                            "internal error while publishing: {}",
                            panic_text(payload.as_ref())
                        ),
                    );
                }
            }
            Event::Probed(probed) => {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.body_probed(probed)
                }));
                if let Err(payload) = outcome {
                    self.log(
                        LOG_ERROR,
                        &format!(
                            "internal error in completion: {}",
                            panic_text(payload.as_ref())
                        ),
                    );
                }
            }
            Event::Body(root, event) => {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.body_event(&root, event)
                }));
                if let Err(payload) = outcome {
                    self.log(
                        LOG_ERROR,
                        &format!(
                            "internal error in completion: {}",
                            panic_text(payload.as_ref())
                        ),
                    );
                }
            }
            Event::Luau(root, event) => {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.luau_event(&root, event)
                }));
                if let Err(payload) = outcome {
                    self.log(
                        LOG_ERROR,
                        &format!(
                            "internal error in the luau-lsp proxy: {}",
                            panic_text(payload.as_ref())
                        ),
                    );
                }
            }
        }
    }

    fn frame(&mut self, frame: Frame) {
        let body = match frame {
            Frame::Body(body) => body,
            Frame::Malformed(reason) => {
                self.log(LOG_ERROR, &format!("malformed message: {reason}"));
                self.send(&rpc::error(&Value::Null, rpc::PARSE_ERROR, reason));
                return;
            }
            Frame::End(_) => {
                // The editor closed the pipe. That is a clean exit only after
                // `shutdown`.
                self.exit = Some(u8::from(self.lifecycle != Lifecycle::ShuttingDown));
                return;
            }
        };
        match rpc::parse(&body) {
            Err(reason) => {
                self.log(LOG_ERROR, &format!("malformed message: {reason}"));
                self.send(&rpc::error(&Value::Null, rpc::PARSE_ERROR, reason));
            }
            Ok(Message::Invalid { id, reason }) => {
                self.send(&rpc::error(&id, rpc::INVALID_REQUEST, reason));
            }
            Ok(Message::Request { id, method, params }) => {
                // A handler that panics answers with an error and the server
                // carries on: one bad request must not take the editor's
                // diagnostics away.
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.request(&id, &method, &params)
                }));
                match outcome {
                    Ok(Some(reply)) => self.send(&reply),
                    Ok(None) => {}
                    Err(payload) => {
                        let text = panic_text(payload.as_ref());
                        self.log(LOG_ERROR, &format!("internal error in {method}: {text}"));
                        self.send(&rpc::error(
                            &id,
                            rpc::INTERNAL_ERROR,
                            format!("internal error in {method}: {text}"),
                        ));
                    }
                }
            }
            Ok(Message::Notification { method, params }) => {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.notification(&method, &params)
                }));
                if let Err(payload) = outcome {
                    self.log(
                        LOG_ERROR,
                        &format!(
                            "internal error in {method}: {}",
                            panic_text(payload.as_ref())
                        ),
                    );
                }
            }
            // Answers to the requests this server sends
            // (`client/registerCapability`, `workspace/inlayHint/refresh`);
            // nothing depends on them.
            Ok(Message::Response { .. }) => {}
        }
    }

    /// Handle a request. `Some` is the reply; `None` means the reply is sent
    /// later (a request forwarded to luau-lsp).
    fn request(&mut self, id: &Value, method: &str, params: &Value) -> Option<Value> {
        match (self.lifecycle, method) {
            (Lifecycle::Uninitialized, "initialize") => Some(self.initialize(id, params)),
            (Lifecycle::Uninitialized, _) => Some(rpc::error(
                id,
                rpc::SERVER_NOT_INITIALIZED,
                "the server has not been initialized",
            )),
            (Lifecycle::ShuttingDown, _) => Some(rpc::error(
                id,
                rpc::INVALID_REQUEST,
                "the server is shutting down",
            )),
            (Lifecycle::Running, "initialize") => Some(rpc::error(
                id,
                rpc::INVALID_REQUEST,
                "the server is already initialized",
            )),
            (Lifecycle::Running, "shutdown") => {
                trace!("shutdown");
                self.lifecycle = Lifecycle::ShuttingDown;
                let mut unanswered: Vec<Value> = Vec::new();
                for project in self.projects.values_mut() {
                    project.cancel.store(true, Ordering::Relaxed);
                    project.deadline = None;
                    project.luau.stop();
                    unanswered.extend(project.body.stop());
                }
                for answer in unanswered {
                    self.send(&answer);
                }
                Some(rpc::response(id, Value::Null))
            }
            (Lifecycle::Running, "textDocument/documentSymbol") => {
                Some(rpc::response(id, self.document_symbols(params)))
            }
            (Lifecycle::Running, "textDocument/definition") => self.definition(id, params),
            (Lifecycle::Running, "textDocument/hover") => self.hover(id, params),
            (Lifecycle::Running, "textDocument/completion") => self.completion(id, params),
            (Lifecycle::Running, "textDocument/signatureHelp") => self.signature_help(id, params),
            (Lifecycle::Running, "textDocument/inlayHint") => self.inlay_hints(id, params),
            (Lifecycle::Running, "textDocument/references") => {
                Some(rpc::response(id, self.references(params)))
            }
            (Lifecycle::Running, "textDocument/documentHighlight") => {
                Some(rpc::response(id, self.document_highlight(params)))
            }
            (Lifecycle::Running, "textDocument/formatting") => {
                Some(rpc::response(id, self.formatting(params)))
            }
            (Lifecycle::Running, "textDocument/codeAction") => {
                Some(rpc::response(id, self.code_actions(params)))
            }
            (Lifecycle::Running, "textDocument/semanticTokens/full") => {
                Some(rpc::response(id, self.semantic_tokens(params)))
            }
            (Lifecycle::Running, "textDocument/prepareRename") => Some(rpc::response(
                id,
                self.prepare_rename(params).unwrap_or(Value::Null),
            )),
            (Lifecycle::Running, "textDocument/rename") => Some(self.rename(id, params)),
            (Lifecycle::Running, "mint/debug/panic") if self.test_hooks => {
                test_panic("mint/debug/panic")
            }
            (Lifecycle::Running, "mint/debug/panicInCheck") if self.test_hooks => {
                for project in self.projects.values_mut() {
                    project.panic = true;
                }
                let roots: Vec<PathBuf> = self.projects.keys().cloned().collect();
                for root in roots {
                    self.schedule(&root, true, Duration::ZERO);
                }
                Some(rpc::response(id, Value::Null))
            }
            (Lifecycle::Running, "mint/debug/settled") if self.test_hooks => {
                self.settle.push(id.clone());
                None
            }
            (Lifecycle::Running, "mint/debug/state") if self.test_hooks => {
                Some(rpc::response(id, self.debug_state()))
            }
            (Lifecycle::Running, _) => Some(rpc::error(
                id,
                rpc::METHOD_NOT_FOUND,
                format!("method not supported: {method}"),
            )),
        }
    }

    fn debug_state(&self) -> Value {
        json!({
            "luauDiagnostics": self.options.luau_diagnostics.as_str(),
            "documents": self.documents.len(),
            "projects": self.projects.iter().map(|(root, project)| json!({
                "root": mint_core::paths::display_path(root),
                "generation": project.generation,
                "checksStarted": project.stats[0],
                "resultsDropped": project.stats[1],
                "checksCancelled": project.stats[2],
                "published": project.published.len(),
                "lastFailed": project.last.as_ref().map(|check| check.failed),
                "documents": self.open_in(root),
                "luau": project.luau.state(),
                "body": project.body.state(),
                "hints": project.luau.hints_state(),
            })).collect::<Vec<_>>(),
        })
    }

    fn initialize(&mut self, id: &Value, params: &Value) -> Value {
        let capabilities = &params["capabilities"];
        self.encoding = Encoding::negotiate(capabilities["general"].get("positionEncodings"));
        self.client.related_information =
            capabilities["textDocument"]["publishDiagnostics"]["relatedInformation"]
                .as_bool()
                .unwrap_or(false);
        self.watch_registration =
            capabilities["workspace"]["didChangeWatchedFiles"]["dynamicRegistration"]
                .as_bool()
                .unwrap_or(false);
        self.hint_refresh = capabilities["workspace"]["inlayHint"]["refreshSupport"]
            .as_bool()
            .unwrap_or(false);
        self.options = Options::from_json(params.get("initializationOptions"));
        self.options_text = params
            .get("initializationOptions")
            .filter(|options| !options.is_null())
            .map_or_else(|| "none".to_owned(), Value::to_string);
        if let Some(target) = &self.options.trace {
            trace::start(target, "initializationOptions.trace");
        }
        trace!(
            "initialize: editor {} {}; it can register file watchers: {}; options: {}",
            params["clientInfo"]["name"].as_str().unwrap_or("(no name)"),
            params["clientInfo"]["version"].as_str().unwrap_or(""),
            self.watch_registration,
            params
                .get("initializationOptions")
                .filter(|options| !options.is_null())
                .map_or_else(|| "none".to_owned(), Value::to_string),
        );
        self.lifecycle = Lifecycle::Running;
        if let Some(warning) =
            Options::validate_luau_diagnostics(params.get("initializationOptions"))
        {
            trace!("{warning}");
            self.show_once(LOG_WARNING, &warning);
            self.log(LOG_WARNING, &warning);
        }
        self.snippets =
            capabilities["textDocument"]["completion"]["completionItem"]["snippetSupport"]
                .as_bool()
                .unwrap_or(false);
        let in_bodies = self.options.luau && self.options.body_completion;
        let triggers = if in_bodies {
            json!(["@", ".", ":", " "])
        } else {
            json!(["@", ":", " "])
        };
        let mut capabilities = json!({
            "positionEncoding": self.encoding.name(),
            "textDocumentSync": {
                "openClose": true,
                // 2 = incremental
                "change": 2,
                "save": {"includeText": false},
            },
            "hoverProvider": true,
            "definitionProvider": true,
            "referencesProvider": true,
            "documentHighlightProvider": true,
            "documentFormattingProvider": true,
            "codeActionProvider": {"codeActionKinds": ["quickfix"]},
            "semanticTokensProvider": {
                "legend": {"tokenTypes": super::semantic::TOKEN_TYPES, "tokenModifiers": []},
                "full": true,
            },
            "renameProvider": {"prepareProvider": true},
            "documentSymbolProvider": true,
            // `@` starts an annotation; `.` and `:` start a member
            // in a function body, which luau-lsp is asked about.
            // Everything else starts with a letter, where editors
            // ask by themselves.
            "completionProvider": {"triggerCharacters": triggers},
        });
        if in_bodies {
            // Answered by luau-lsp alone: not announced without it.
            capabilities["signatureHelpProvider"] = json!({"triggerCharacters": ["(", ","]});
        }
        if self.options.luau && self.options.inlay_hints.enabled {
            // luau-lsp's hints, placed in the `.mint` file (`hints.rs`).
            capabilities["inlayHintProvider"] = json!(true);
        }
        rpc::response(
            id,
            json!({
                "capabilities": capabilities,
                "serverInfo": {"name": "mint", "version": env!("CARGO_PKG_VERSION")},
            }),
        )
    }

    fn notification(&mut self, method: &str, params: &Value) {
        if method == "exit" {
            trace!("exit");
            self.exit = Some(u8::from(self.lifecycle != Lifecycle::ShuttingDown));
            return;
        }
        if self.lifecycle != Lifecycle::Running {
            // Before `initialize` and after `shutdown` notifications are dropped.
            return;
        }
        match method {
            "initialized" => {
                // One line for the editor's log, so that a person can see
                // there which program runs, whether the editor passed its
                // settings on, and where the trace is. Not through `log`:
                // that keeps information out of the editor's log.
                self.send(&rpc::notification(
                    "window/logMessage",
                    json!({"type": LOG_INFO, "message": format!(
                        "mint lsp {} started, pid {}. initializationOptions: {}. Trace: {}.",
                        env!("CARGO_PKG_VERSION"),
                        std::process::id(),
                        self.options_text,
                        trace::state(),
                    )}),
                ));
                trace!(
                    "initialized: {}",
                    if self.watch_registration {
                        "the editor is asked to report changes to **/*.mint, **/mint.config and **/plugin.config"
                    } else {
                        "the editor cannot register file watchers, so it is not asked to report file changes"
                    }
                );
                if self.watch_registration {
                    let id = self.next_id();
                    self.send(&rpc::request(
                        id,
                        "client/registerCapability",
                        json!({"registrations": [{
                            "id": "mint-watch",
                            "method": "workspace/didChangeWatchedFiles",
                            "registerOptions": {"watchers": [
                                {"globPattern": "**/*.mint"},
                                {"globPattern": "**/mint.config"},
                                {"globPattern": "**/plugin.config"},
                            ]},
                        }]}),
                    ));
                }
            }
            "textDocument/didOpen" => self.did_open(params),
            "textDocument/didChange" => self.did_change(params),
            "textDocument/didSave" => self.did_save(params),
            "textDocument/didClose" => self.did_close(params),
            "workspace/didChangeWatchedFiles" => {
                // Something changed on disk outside the editor: every loaded
                // project is checked again (file texts are re-read by
                // modification time, so this is cheap when nothing changed).
                let roots: Vec<PathBuf> = self.projects.keys().cloned().collect();
                if trace::on() {
                    for change in params["changes"].as_array().into_iter().flatten() {
                        let kind = match change["type"].as_u64() {
                            Some(1) => "created",
                            Some(2) => "changed",
                            Some(3) => "deleted",
                            _ => "?",
                        };
                        let path = change["uri"].as_str().and_then(text::uri_to_path);
                        let root = path.as_deref().and_then(project_root);
                        trace!(
                            "didChangeWatchedFiles: {kind} {}",
                            path.as_deref().map_or_else(
                                || change["uri"].to_string(),
                                |path| trace::shown(path, root.as_deref())
                            )
                        );
                    }
                    trace!(
                        "  loaded projects checked again: {}",
                        if roots.is_empty() {
                            "none (no project is loaded)".to_owned()
                        } else {
                            trace::list(
                                roots
                                    .iter()
                                    .map(|root| mint_core::paths::display_path(root))
                                    .collect(),
                            )
                        }
                    );
                }
                for root in roots {
                    if let Some(project) = self.projects.get_mut(&root) {
                        project.watched_pending = true;
                    }
                    self.schedule(&root, true, Duration::ZERO);
                }
            }
            "$/cancelRequest" => self.cancel_request(params),
            "workspace/didChangeConfiguration" => self.did_change_configuration(params),
            // `$/setTrace` and anything newer than this server: a notification
            // is never answered.
            _ => {}
        }
    }

    fn project(&mut self, root: &Path) -> &mut Project {
        let events = self.events.clone();
        self.projects
            .entry(root.to_owned())
            .or_insert_with_key(|root| {
                let (jobs, receiver) = std::sync::mpsc::channel();
                let thread_root = root.clone();
                let spawned = std::thread::Builder::new()
                    .name("mint-check".to_owned())
                    .stack_size(COMPILER_STACK)
                    .spawn(move || compiler(thread_root, receiver, events));
                if let Err(error) = spawned {
                    // The receiver is gone with the closure, so sends fail
                    // and `run_due` never waits for an answer.
                    eprintln!("mint lsp: cannot start a compiler thread: {error}");
                }
                Project {
                    jobs,
                    generation: 0,
                    cancel: Arc::new(AtomicBool::new(false)),
                    #[cfg(feature = "internal-luau")]
                    internal: None,
                    deadline: None,
                    in_flight: false,
                    save: false,
                    build: false,
                    panic: false,
                    pending: Vec::new(),
                    mint: BTreeMap::new(),
                    saved_lints: BTreeMap::new(),
                    stats: [0; 3],
                    luau_findings: BTreeMap::new(),
                    published: BTreeMap::new(),
                    last: None,
                    compiled: None,
                    luau: super::luau::Proxy::new(root),
                    body: super::body::Body::new(root),
                    watched_pending: false,
                    idle_since: None,
                }
            })
    }

    /// Mark a project stale and (re)start its timer. The check in flight, if
    /// any, is cancelled: its answer would be about text that is gone.
    fn schedule(&mut self, root: &Path, save: bool, delay: Duration) {
        let Some(project) = self.projects.get_mut(root) else {
            return;
        };
        project.generation += 1;
        project.cancel.store(true, Ordering::Relaxed);
        project.save = save;
        project.deadline = Some(Instant::now() + delay);
    }

    /// Send a job for every project whose timer ran out.
    pub fn run_due(&mut self) {
        let now = Instant::now();
        let luau =
            (self.options.luau && !self.internal_answers()).then(|| self.options.rojo.clone());
        for (root, project) in &mut self.projects {
            if project.deadline.is_none_or(|deadline| deadline > now) {
                continue;
            }
            trace!(
                "check start: {} generation {}, {}",
                mint_core::paths::display_path(root),
                project.generation,
                if project.save {
                    "saved text"
                } else {
                    "unsaved text"
                }
            );
            project.deadline = None;
            project.cancel = Arc::new(AtomicBool::new(false));
            let job = Job {
                generation: project.generation,
                changes: std::mem::take(&mut project.pending),
                cancel: project.cancel.clone(),
                save: project.save,
                build: std::mem::take(&mut project.build),
                panic: std::mem::take(&mut project.panic),
                luau: luau.clone(),
            };
            // A send fails only if the compiler thread is gone; the next
            // event for the project reports that.
            project.in_flight = project.jobs.send(Work::Check(job)).is_ok();
            project.stats[0] += 1;
        }
        let roots: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for root in roots {
            self.luau_tick(&root);
            self.body_tick(&root);
        }
        self.answer_settled();
    }

    /// Answer `mint/debug/settled` once no check is waiting or running.
    fn answer_settled(&mut self) {
        if self.settle.is_empty() {
            return;
        }
        let busy = self.projects.values().any(|project| {
            project.deadline.is_some()
                || project.in_flight
                || project.luau.busy()
                || project.body.busy()
        });
        if !busy {
            for id in std::mem::take(&mut self.settle) {
                self.send(&rpc::response(&id, Value::Null));
            }
        }
    }

    /// Stop everything the server started and hand back the exit code.
    pub fn stop(&mut self, code: u8) -> u8 {
        for project in self.projects.values_mut() {
            project.cancel.store(true, Ordering::Relaxed);
            project.luau.stop();
            // The editor is gone or going: nobody reads the answer.
            let _ = project.body.stop();
        }
        code
    }

    fn set_buffer(&mut self, root: &Path, path: &Path, text: Option<String>) {
        let project = self.project(root);
        project.pending.retain(|(pending, _)| pending != path);
        project.pending.push((path.to_owned(), text));
    }

    fn did_open(&mut self, params: &Value) {
        let document = &params["textDocument"];
        let (Some(uri), Some(text)) = (document["uri"].as_str(), document["text"].as_str()) else {
            self.log(LOG_WARNING, "didOpen without a uri or text; ignored");
            return;
        };
        let Some(path) = text::uri_to_path(uri) else {
            // Not a file (an untitled buffer, a diff view): nothing to check.
            return;
        };
        let path = canonical_file(&path);
        let is_mint = path
            .extension()
            .is_some_and(|extension| extension == "mint");
        let root = project_root(&path).filter(|_| is_mint);
        if is_mint && root.is_none() {
            self.log(
                LOG_INFO,
                &format!(
                    "{} is not inside a Mint project (no mint.config above it); not checked",
                    mint_core::paths::display_path(&path)
                ),
            );
        }
        let saved_hash = super::luau::hash_of(mint_core::paths::normalise_text(text).as_bytes());
        self.documents.insert(
            uri.to_owned(),
            Document {
                path: path.clone(),
                root: root.clone(),
                version: document["version"].clone(),
                text: text.to_owned(),
                saved_hash,
                dirty: false,
            },
        );
        if trace::on() {
            let loaded = root
                .as_ref()
                .is_some_and(|root| self.projects.contains_key(root));
            trace!(
                "didOpen {} version {}, {} bytes; {}",
                trace::shown(&path, root.as_deref()),
                document["version"],
                text.len(),
                match &root {
                    Some(root) => format!(
                        "project {}: {} document(s) open, {}",
                        mint_core::paths::display_path(root),
                        self.open_in(root),
                        if loaded {
                            "already loaded"
                        } else {
                            "loaded now (nothing has compiled yet)"
                        }
                    ),
                    None => "not in a Mint project".to_owned(),
                }
            );
        }
        if let Some(root) = root {
            self.set_buffer(&root, &path, Some(text.to_owned()));
            self.project(&root).idle_since = None;
            // Opening shows the file as it is on disk: a save-stage check.
            self.schedule(&root, true, Duration::ZERO);
        }
    }

    fn did_change(&mut self, params: &Value) {
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return;
        };
        let encoding = self.encoding;
        let Some(document) = self.documents.get_mut(uri) else {
            self.log(
                LOG_WARNING,
                &format!("didChange for a document that is not open: {uri}"),
            );
            return;
        };
        let changes = params["contentChanges"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let applied = text::apply_changes(&mut document.text, &changes, encoding);
        document.version = params["textDocument"]["version"].clone();
        let current_hash =
            super::luau::hash_of(mint_core::paths::normalise_text(&document.text).as_bytes());
        document.dirty = current_hash != document.saved_hash;
        trace!(
            "didChange {} version {}",
            trace::shown(&document.path, document.root.as_deref()),
            document.version
        );
        let (path, root, text) = (
            document.path.clone(),
            document.root.clone(),
            document.text.clone(),
        );
        if !applied {
            self.log(
                LOG_ERROR,
                &format!("didChange for {uri} has a change this server cannot apply; the document may be out of step until it is reopened"),
            );
        }
        if let Some(root) = root {
            self.set_buffer(&root, &path, Some(text));
            let debounce = self.options.debounce;
            self.schedule(&root, false, debounce);
        }
    }

    fn did_save(&mut self, params: &Value) {
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return;
        };
        let Some(document) = self.documents.get_mut(uri) else {
            return;
        };
        let saved_text = params["text"].as_str().map(str::to_owned);
        if let Some(ref text) = saved_text {
            document.text.clone_from(text);
        }
        document.saved_hash =
            super::luau::hash_of(mint_core::paths::normalise_text(&document.text).as_bytes());
        document.dirty = false;
        let (path, root) = (document.path.clone(), document.root.clone());
        trace!("didSave {}", trace::shown(&path, root.as_deref()));
        if let Some(text) = saved_text
            && let Some(root) = &root
        {
            self.set_buffer(root, &path, Some(text));
        }
        match root {
            Some(root) => {
                self.luau_refresh(&root);
                self.publish_changes(&root);
                let build = self.options.build_on_save;
                self.project(&root).build |= build;
                self.schedule(&root, true, Duration::ZERO);
            }
            // `mint.config`, a plugin file or the Rojo project was saved:
            // every loaded project it may belong to is checked again.
            None => {
                let roots: Vec<PathBuf> = self
                    .projects
                    .keys()
                    .filter(|root| path.starts_with(root))
                    .cloned()
                    .collect();
                for root in roots {
                    self.schedule(&root, true, Duration::ZERO);
                }
            }
        }
    }

    fn did_close(&mut self, params: &Value) {
        let Some(uri) = params["textDocument"]["uri"].as_str() else {
            return;
        };
        let Some(document) = self.documents.remove(uri) else {
            return;
        };
        let Some(root) = document.root else {
            trace!(
                "didClose {}: not in a Mint project",
                trace::shown(&document.path, None)
            );
            return;
        };
        let still_open = self
            .documents
            .values()
            .any(|other| other.root.as_deref() == Some(root.as_path()));
        trace!(
            "didClose {}; project {}: {} document(s) still open",
            trace::shown(&document.path, Some(&root)),
            mint_core::paths::display_path(&root),
            self.open_in(&root)
        );
        // The file is read from disk again, and the project is checked.
        self.set_buffer(&root, &document.path, None);
        self.schedule(&root, true, Duration::ZERO);
        if still_open {
            return;
        }
        // The last document of the project closed. The project stays loaded
        // (D152): the owner's Zed sitting closed the one open Mint tab and
        // opened it again while another file was broken, and a project that
        // is loaded anew has compiled nothing, so the type errors were gone.
        // Nothing it reported stays on screen (`publish_changes` shows
        // nothing for a project without a document), and it is still checked
        // when the editor reports a file change, so that its compiled text
        // follows the disk.
        trace!(
            "  the project stays loaded with no document open: {} (its compiled text is kept)",
            mint_core::paths::display_path(&root)
        );
        if let Some(project) = self.projects.get_mut(&root) {
            project.idle_since = Some(Instant::now());
        }
        self.publish_changes(&root);
        self.let_go_of_idle_projects();
    }

    /// Keep at most `KEPT_WITHOUT_DOCUMENTS` projects that have no document
    /// open; let the ones that have been idle longest go. A project's
    /// compiler thread ends when its job channel is dropped.
    fn let_go_of_idle_projects(&mut self) {
        loop {
            let mut idle: Vec<(Instant, PathBuf)> = self
                .projects
                .iter()
                .filter_map(|(root, project)| Some((project.idle_since?, root.clone())))
                .collect();
            if idle.len() <= KEPT_WITHOUT_DOCUMENTS {
                return;
            }
            idle.sort();
            let root = idle.swap_remove(0).1;
            if let Some(mut project) = self.projects.remove(&root) {
                self.index_cache.borrow_mut().remove(&root);
                trace!(
                    "project let go: {} (its compiled text is dropped, luau-lsp is stopped; {} other projects have no document open)",
                    mint_core::paths::display_path(&root),
                    KEPT_WITHOUT_DOCUMENTS
                );
                project.cancel.store(true, Ordering::Relaxed);
                project.luau.stop();
                for answer in project.body.stop() {
                    self.send(&answer);
                }
                for path in project.published.keys() {
                    self.publish(path, Vec::new());
                }
            }
        }
    }

    /// How many documents of a project are open in the editor.
    fn open_in(&self, root: &Path) -> usize {
        self.documents
            .values()
            .filter(|document| document.root.as_deref() == Some(root))
            .count()
    }

    /// The URI and version the editor knows a file by, when it is open.
    pub(super) fn open_document(&self, path: &Path) -> Option<(&String, &Document)> {
        self.documents
            .iter()
            .find(|(_, document)| document.path == path)
    }

    /// The text of a file as the compiler read it: the editor's buffer when
    /// the file is open, else the file on disk.
    pub(super) fn source_text(&self, path: &Path) -> Option<String> {
        match self.open_document(path) {
            Some((_, document)) => Some(mint_core::paths::normalise_text(&document.text)),
            None => mint_core::paths::read_text(path).ok(),
        }
    }

    fn publish(&self, path: &Path, diagnostics: Vec<Value>) {
        if trace::on() {
            let entries: Vec<String> = diagnostics
                .iter()
                .map(|diagnostic| {
                    format!(
                        "{} line {}",
                        diagnostic["code"].as_str().unwrap_or("?"),
                        diagnostic["range"]["start"]["line"].as_u64().unwrap_or(0) + 1
                    )
                })
                .collect();
            let root = project_root(path);
            trace!(
                "publish {}{}: {}",
                trace::shown(path, root.as_deref()),
                if self.open_document(path).is_some() {
                    ""
                } else {
                    " (not open)"
                },
                if entries.is_empty() {
                    "nothing".to_owned()
                } else {
                    entries.join("; ")
                }
            );
        }
        let mut params = json!({"diagnostics": diagnostics});
        match self.open_document(path) {
            Some((uri, document)) => {
                params["uri"] = json!(uri);
                if document.version.is_number() {
                    params["version"] = document.version.clone();
                }
            }
            None => params["uri"] = json!(text::path_to_uri(path)),
        }
        self.send(&rpc::notification(
            "textDocument/publishDiagnostics",
            params,
        ));
    }

    /// Tell the editor about every file whose diagnostics changed, including
    /// files that have none any more.
    ///
    /// An open document that still has diagnostics is told again whenever its
    /// version moved on, even if the list is the same: the editor shifts the
    /// marks it holds as the user types, so only a list stamped with the
    /// current version is known to sit where the server means it to.
    pub(super) fn publish_changes(&mut self, root: &Path) {
        let Some(project) = self.projects.get(root) else {
            return;
        };
        let mut wanted: BTreeMap<PathBuf, (Vec<Value>, Value)> = BTreeMap::new();
        // A project with no document open shows nothing (D152).
        let shown = self.open_in(root) > 0;
        for (path, list) in project.mint.iter().chain(&project.luau_findings) {
            if list.is_empty() || !shown {
                continue;
            }
            let entry = wanted.entry(path.clone()).or_insert_with(|| {
                let version = self
                    .open_document(path)
                    .map_or(Value::Null, |(_, document)| document.version.clone());
                (Vec::new(), version)
            });
            entry.0.extend(list.iter().cloned());
        }
        let mut changed: Vec<(PathBuf, Vec<Value>)> = Vec::new();
        for (path, entry) in &wanted {
            if project.published.get(path) != Some(entry) {
                changed.push((path.clone(), entry.0.clone()));
            }
        }
        for path in project.published.keys() {
            if !wanted.contains_key(path) {
                changed.push((path.clone(), Vec::new()));
            }
        }
        for (path, diagnostics) in changed {
            self.publish(&path, diagnostics);
        }
        if let Some(project) = self.projects.get_mut(root) {
            project.published = wanted;
        }
    }

    fn checked(&mut self, checked: Checked) {
        let Checked {
            root,
            generation,
            save,
            outcome,
            luau,
        } = checked;
        let Some(project) = self.projects.get(&root) else {
            return;
        };
        if project.generation != generation {
            trace!(
                "check result dropped: {} generation {generation} is not the newest ({})",
                mint_core::paths::display_path(&root),
                project.generation
            );
            // The text changed while this ran; a newer job is on its way.
            if let Some(project) = self.projects.get_mut(&root) {
                project.stats[1] += 1;
                project.stats[2] += u64::from(matches!(outcome, Outcome::Cancelled));
            }
            return;
        }
        if let Some(project) = self.projects.get_mut(&root) {
            project.in_flight = false;
        }
        let check = match outcome {
            Outcome::Done(check) => Arc::new(*check),
            // Cancelled, yet nothing newer was scheduled: cannot happen (the
            // flag is only set together with a new generation), but if it
            // does the project is simply checked again.
            Outcome::Cancelled => {
                self.schedule(&root, save, Duration::ZERO);
                return;
            }
            Outcome::Panicked(text) => {
                // A bug in the compiler. Say so once, keep what is on screen,
                // and keep serving: the next edit may well not hit it.
                trace!(
                    "check end: {}: the compiler panicked",
                    mint_core::paths::display_path(&root)
                );
                let message = format!(
                    "Mint internal compiler error: {text}. This is a bug in Mint, not in your project. The language server keeps running; diagnostics may be out of date until the next edit."
                );
                self.log(LOG_ERROR, &message);
                self.show_once(LOG_ERROR, &message);
                return;
            }
        };
        if trace::on() {
            let errors: Vec<&mint_core::diagnostics::Diagnostic> = check
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == mint_core::diagnostics::Severity::Error)
                .collect();
            trace!(
                "check end: {} generation {generation}: {}, {} error(s){}, {} .mint file(s)",
                mint_core::paths::display_path(&root),
                if check.failed {
                    "does not compile"
                } else {
                    "compiled"
                },
                errors.len(),
                errors.first().map_or_else(String::new, |first| format!(
                    " (first: {} {}:{})",
                    first.code,
                    trace::shown(&convert::file_of(first, &root), Some(&root)),
                    first.span.line
                )),
                check.sources.len()
            );
        }
        let all = save || self.options.on_change_all;
        let mut mint: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
        let mut waiting: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
        let mut texts: HashMap<PathBuf, Option<String>> = HashMap::new();
        for diagnostic in &check.diagnostics {
            let waits = convert::waits_for_save(diagnostic);
            if waits && !all {
                continue;
            }
            let path = convert::file_of(diagnostic, &root);
            let source = texts
                .entry(path.clone())
                .or_insert_with(|| self.source_text(&path));
            let value = convert::to_lsp(
                diagnostic,
                source.as_deref(),
                &root,
                self.encoding,
                self.client,
            );
            if waits {
                waiting.entry(path.clone()).or_default().push(value.clone());
            }
            mint.entry(path).or_default().push(value);
        }
        if !all {
            // Unsaved text: the lints that wait for a save stay as the last
            // save left them, except in files edited since, where their
            // positions no longer mean anything.
            let kept: Vec<(PathBuf, Vec<Value>)> = self
                .projects
                .get(&root)
                .map(|project| {
                    project
                        .saved_lints
                        .iter()
                        .filter(|(path, _)| {
                            !self
                                .open_document(path)
                                .is_some_and(|(_, document)| document.dirty)
                        })
                        .map(|(path, lints)| (path.clone(), lints.clone()))
                        .collect()
                })
                .unwrap_or_default();
            for (path, lints) in kept {
                mint.entry(path).or_default().extend(lints);
            }
        }
        if let Some(project) = self.projects.get_mut(&root) {
            project.mint = mint;
            if save {
                project.saved_lints = waiting;
            }
            if !check.failed {
                project.compiled = Some(check.clone());
            }
            project.last = Some(check.clone());
            project.watched_pending = false;
        }
        self.luau_after_check(&root, &check, luau, generation);
        self.trace_state(&root);
        self.publish_changes(&root);
    }

    /// One trace line that says what the server holds for a project: whether
    /// the last check compiled, which files it has compiled text for, what
    /// luau-lsp holds, and what each open document shows from luau-lsp.
    fn trace_state(&self, root: &Path) {
        if !trace::on() {
            return;
        }
        let Some(project) = self.projects.get(root) else {
            return;
        };
        let documents: Vec<String> = self
            .documents
            .values()
            .filter(|document| document.root.as_deref() == Some(root))
            .map(|document| {
                let findings = project.luau_findings.get(&document.path);
                let count = |source: &str| {
                    findings.map_or(0, |list| {
                        list.iter()
                            .filter(|finding| finding["source"] == source)
                            .count()
                    })
                };
                let shows = match (count("luau-lsp"), count("mint")) {
                    (0, 0) => "nothing from luau-lsp yet".to_owned(),
                    (0, _) => "the paused entry".to_owned(),
                    (found, _) => format!("{found} finding(s) of luau-lsp"),
                };
                format!("{}: {shows}", trace::shown(&document.path, Some(root)))
            })
            .collect();
        trace!(
            "state {}: last check {}; {}; open documents: {}",
            mint_core::paths::display_path(root),
            match project.last.as_ref().map(|check| check.failed) {
                Some(true) => "does not compile",
                Some(false) => "compiled",
                None => "none",
            },
            project.luau.trace_state(),
            trace::list(documents)
        );
    }
}
