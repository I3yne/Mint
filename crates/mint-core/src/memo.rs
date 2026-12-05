//! What a long-lived `build::Session` remembers between checks, and how a
//! check is cancelled.
//!
//! A `Session` installs its memo on the thread that runs a check. Only *pure*
//! per-file work is remembered: a parse depends on nothing but the path, the
//! text and the project configuration, and a compiled class depends on nothing
//! but its cache key (the same key the on-disk artifact cache uses). Everything
//! that looks across files runs again on every check, so a memo hit can never
//! change a diagnostic. With no memo installed every function here computes
//! directly, which is what the unit tests of the individual stages do.
use crate::config::Side;
use crate::diagnostics::{Diagnostic, Diagnostics, Result};
use crate::parser::Header;
use crate::skeleton::ParsedClass;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

/// The payload a cancelled check unwinds with. `Session::check` catches it;
/// it is raised with `resume_unwind`, so the panic hook does not run.
pub struct Cancelled;

struct Parsed {
    source: String,
    side: Option<Side>,
    plugin_count: usize,
    header: Option<Result<(Header, Diagnostics)>>,
    class: Option<Result<(ParsedClass, Diagnostics)>>,
}

/// One compiled class, as `emit_classes` produced it.
#[derive(Clone)]
pub(crate) struct Emitted {
    pub warnings: Vec<Diagnostic>,
    pub output: Arc<[u8]>,
    pub map: Arc<[u8]>,
}

struct File {
    length: u64,
    modified: Option<SystemTime>,
    text: Result<String>,
}

/// See the module documentation.
#[derive(Default)]
pub(crate) struct Memo {
    parsed: HashMap<PathBuf, Parsed>,
    emitted: HashMap<PathBuf, ((u64, u64), Emitted)>,
    files: HashMap<PathBuf, File>,
}

impl Memo {
    /// Forget everything that depends on the configuration or the plugins.
    pub(crate) fn clear_derived(&mut self) {
        self.parsed.clear();
        self.emitted.clear();
    }

    /// Forget every file that is not part of the project any more.
    pub(crate) fn retain(&mut self, sources: &[(PathBuf, String)], outputs: &[PathBuf]) {
        let keep: std::collections::HashSet<&Path> =
            sources.iter().map(|(path, _)| path.as_path()).collect();
        self.parsed.retain(|path, _| keep.contains(path.as_path()));
        self.files.retain(|path, _| keep.contains(path.as_path()));
        let keep: std::collections::HashSet<&Path> = outputs.iter().map(PathBuf::as_path).collect();
        self.emitted.retain(|path, _| keep.contains(path.as_path()));
    }

    /// How many entries of each kind are held (for the cost report).
    pub(crate) fn sizes(&self) -> (usize, usize, usize) {
        (self.parsed.len(), self.emitted.len(), self.files.len())
    }
}

/// A memo shared between a `Session` and the thread running its check.
pub(crate) type Shared = Arc<Mutex<Memo>>;

struct Active {
    memo: Shared,
    cancel: Option<Arc<AtomicBool>>,
    /// Whether compiled classes are worth keeping: not for a one-shot build.
    keep: bool,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// Uninstalls the memo when the check ends, also when it unwinds.
pub(crate) struct Installed(());
impl Drop for Installed {
    fn drop(&mut self) {
        ACTIVE.with(|active| active.borrow_mut().take());
    }
}

pub(crate) fn install(memo: Shared, cancel: Option<Arc<AtomicBool>>, keep: bool) -> Installed {
    ACTIVE.with(|active| *active.borrow_mut() = Some(Active { memo, cancel, keep }));
    Installed(())
}

/// A memo is only ever extended with complete values, so one that was locked
/// while a check unwound is still consistent.
pub(crate) fn lock(memo: &Shared) -> MutexGuard<'_, Memo> {
    memo.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn with<T>(run: impl FnOnce(&mut Memo) -> T) -> Option<T> {
    let memo = ACTIVE.with(|active| active.borrow().as_ref().map(|active| active.memo.clone()))?;
    let mut guard = lock(&memo);
    Some(run(&mut guard))
}

/// Stop here if the check running on this thread was cancelled. Called
/// between stages and once per file in the long loops.
pub(crate) fn checkpoint() {
    let cancelled = ACTIVE.with(|active| {
        active
            .borrow()
            .as_ref()
            .and_then(|active| active.cancel.as_ref())
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    });
    if cancelled {
        std::panic::resume_unwind(Box::new(Cancelled));
    }
}

fn parsed_entry<'a>(
    memo: &'a mut Memo,
    path: &Path,
    source: &str,
    side: Option<Side>,
    plugin_count: usize,
) -> &'a mut Parsed {
    let entry = memo
        .parsed
        .entry(path.to_owned())
        .or_insert_with(|| Parsed {
            source: source.to_owned(),
            side,
            plugin_count,
            header: None,
            class: None,
        });
    if entry.source != source || entry.side != side || entry.plugin_count != plugin_count {
        *entry = Parsed {
            source: source.to_owned(),
            side,
            plugin_count,
            header: None,
            class: None,
        };
    }
    entry
}

/// `parser::parse_header_recovering`, remembered per file text and plugin count.
pub(crate) fn header(
    path: &Path,
    source: &str,
    side: Option<Side>,
    plugin_count: usize,
    compute: impl FnOnce() -> Result<(Header, Diagnostics)>,
) -> Result<(Header, Diagnostics)> {
    if let Some(Some(found)) = with(|memo| {
        parsed_entry(memo, path, source, side, plugin_count)
            .header
            .clone()
    }) {
        return found;
    }
    let computed = compute();
    with(|memo| {
        parsed_entry(memo, path, source, side, plugin_count).header = Some(computed.clone());
    });
    computed
}

/// `skeleton::parse_class_recovering`, remembered per file text and plugin count.
pub(crate) fn class(
    path: &Path,
    source: &str,
    side: Option<Side>,
    plugin_count: usize,
    compute: impl FnOnce() -> Result<(ParsedClass, Diagnostics)>,
) -> Result<(ParsedClass, Diagnostics)> {
    if let Some(Some(found)) = with(|memo| {
        parsed_entry(memo, path, source, side, plugin_count)
            .class
            .clone()
    }) {
        return found;
    }
    let computed = compute();
    with(|memo| {
        parsed_entry(memo, path, source, side, plugin_count).class = Some(computed.clone());
    });
    computed
}

/// Two independent 64-bit hashes of a cache key. The key of one class is tens
/// of kilobytes in a large project (it embeds the configuration and every
/// class name), so the memo keeps 128 bits of it instead of the text.
///
/// `narrow` is hashed with it: the warnings stored next to the output are
/// computed from those names, and the on-disk key does not list them.
fn fingerprint(key: &str, narrow: &[&str]) -> (u64, u64) {
    use std::hash::{Hash, Hasher};
    let mut first = 0xcbf2_9ce4_8422_2325u64;
    let mut second = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut second);
    narrow.hash(&mut second);
    for byte in key
        .bytes()
        .chain(narrow.iter().flat_map(|name| name.bytes().chain([0])))
    {
        first = (first ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    (first, second.finish())
}

/// The compiled class for `target` if it was compiled from exactly `key`.
pub(crate) fn emitted(target: &Path, key: &str, narrow: &[&str]) -> Option<Emitted> {
    let wanted = fingerprint(key, narrow);
    with(|memo| {
        memo.emitted
            .get(target)
            .filter(|(found, _)| *found == wanted)
            .map(|(_, emitted)| emitted.clone())
    })
    .flatten()
}

pub(crate) fn remember_emitted(target: &Path, key: &str, narrow: &[&str], emitted: &Emitted) {
    let wanted = fingerprint(key, narrow);
    with(|memo| {
        memo.emitted
            .insert(target.to_owned(), (wanted, emitted.clone()))
    });
}

/// Whether a `Session` is listening: only then is a compiled class worth
/// keeping in memory.
pub(crate) fn active() -> bool {
    ACTIVE.with(|active| active.borrow().as_ref().is_some_and(|active| active.keep))
}

/// Read one source file, re-reading it only when its size or modification
/// time changed since the last check.
pub(crate) fn source(path: &Path, read: impl FnOnce(&Path) -> Result<String>) -> Result<String> {
    let Ok(meta) = std::fs::metadata(path) else {
        return read(path);
    };
    let (length, modified) = (meta.len(), meta.modified().ok());
    if let Some(Some(found)) = with(|memo| {
        memo.files
            .get(path)
            .filter(|file| file.length == length && file.modified == modified && modified.is_some())
            .map(|file| file.text.clone())
    }) {
        return found;
    }
    let text = read(path);
    with(|memo| {
        memo.files.insert(
            path.to_owned(),
            File {
                length,
                modified,
                text: text.clone(),
            },
        )
    });
    text
}
