//! An opt-in trace of what the server is told and what it does with it.
//!
//! Off by default. Two switches, either is enough (docs/LSP.md, "Trace"):
//!
//! * the environment variable `MINT_LSP_TRACE`, read when the server starts;
//! * the key `trace` in `initializationOptions`, read at `initialize`.
//!
//! The value is the path of a file to append to, or `stderr`.
//!
//! The trace is for a person who reports "the editor showed X": one line per
//! document event, per check (start, and end with the number of errors),
//! per message to luau-lsp about a document, and per list of diagnostics
//! sent to the editor. After every check a `state` line says which files
//! the server has compiled text for. It never writes to stdout, which
//! carries protocol frames.
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

pub(super) const VARIABLE: &str = "MINT_LSP_TRACE";

enum Sink {
    File(File),
    Stderr,
}

struct Trace {
    sink: Sink,
    started: Instant,
    /// Where it goes and which switch started it, for `state`.
    described: String,
}

static TRACE: OnceLock<Mutex<Trace>> = OnceLock::new();
/// Why the trace was not started, when a switch asked for one.
static FAILED: OnceLock<String> = OnceLock::new();

/// Start tracing to `target` (a file path, or `stderr`). The first switch
/// that is set wins; a second call does nothing. A file that cannot be
/// opened is reported on stderr and tracing stays off.
pub(super) fn start(target: &str, switch: &str) {
    if target.is_empty() || TRACE.get().is_some() {
        return;
    }
    let sink = if target == "stderr" {
        Sink::Stderr
    } else {
        match File::options().create(true).append(true).open(target) {
            Ok(file) => Sink::File(file),
            Err(error) => {
                eprintln!("mint lsp: cannot open the trace file {target}: {error}");
                let _ = FAILED.set(format!(
                    "not started: cannot open the trace file {target} ({switch}): {error}"
                ));
                return;
            }
        }
    };
    let trace = Trace {
        sink,
        started: Instant::now(),
        described: format!("written to {target} ({switch})"),
    };
    if TRACE.set(Mutex::new(trace)).is_ok() {
        line(&format!(
            "trace started by {switch}: mint {} pid {}",
            env!("CARGO_PKG_VERSION"),
            std::process::id()
        ));
    }
}

/// Read the environment switch. Called once, before the first message.
pub(super) fn start_from_environment() {
    if let Some(target) = std::env::var_os(VARIABLE) {
        start(&target.to_string_lossy(), VARIABLE);
    }
}

pub(super) fn on() -> bool {
    TRACE.get().is_some()
}

/// Whether the trace is written and where, or why it is not: for the line
/// the server logs to the editor when it starts.
pub(super) fn state() -> String {
    if let Some(trace) = TRACE.get() {
        return trace
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .described
            .clone();
    }
    FAILED.get().cloned().unwrap_or_else(|| "off".to_owned())
}

/// Write one line, stamped with the seconds since the trace started.
pub(super) fn line(text: &str) {
    let Some(trace) = TRACE.get() else {
        return;
    };
    let mut trace = trace
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let stamp = trace.started.elapsed().as_secs_f64();
    let line = format!("{stamp:9.3} {text}\n");
    // A trace that cannot be written must not stop the server.
    match &mut trace.sink {
        Sink::File(file) => {
            let _ = file.write_all(line.as_bytes());
            let _ = file.flush();
        }
        Sink::Stderr => eprint!("mint lsp trace: {line}"),
    }
}

/// `path` as the trace shows it: relative to the project when it is inside.
pub(super) fn shown(path: &Path, root: Option<&Path>) -> String {
    let relative = root.and_then(|root| path.strip_prefix(root).ok());
    mint_core::paths::display_path(relative.unwrap_or(path))
}

/// Up to `LISTED` names, then how many more there are.
pub(super) fn list(mut names: Vec<String>) -> String {
    const LISTED: usize = 12;
    names.sort();
    let more = names.len().saturating_sub(LISTED);
    names.truncate(LISTED);
    let mut text = names.join(", ");
    if more > 0 {
        text.push_str(&format!(", and {more} more"));
    }
    format!("[{text}]")
}

/// Write a line when the trace is on. The arguments are not evaluated when
/// it is off.
macro_rules! trace {
    ($($argument:tt)*) => {
        if $crate::lsp::trace::on() {
            $crate::lsp::trace::line(&format!($($argument)*));
        }
    };
}
pub(super) use trace;
