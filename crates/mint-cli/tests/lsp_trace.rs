//! The opt-in trace (`crates/mint-cli/src/lsp/trace.rs`, docs/LSP.md).
//!
//! The trace exists so that a person can show what an editor really sent:
//! `step_3_in_the_trace` plays step 3 of the owner's second Zed sitting
//! (see `lsp_step3.rs`) and checks that the trace tells the story: the
//! document events, each check with its number of errors, and which files
//! the server has compiled text for.
mod support;

use serde_json::json;
use std::path::{Path, PathBuf};
use support::{Client, TempProject, build, fake_luau_lsp, uri};

const TYPED: &str = "className TypeMismatch\n\nvar hp: number = 100\n\nfunc Label(): string\n    local TypeErrorHere = hp\n    return \"x\"\nend\n";
const BROKEN: &str = "className BrokenOne\n\nfunc First(): number\n    return Missing.Value\nend\n";

fn project(tag: &str) -> TempProject {
    let project = TempProject::new(
        tag,
        &format!("analyzer = {}\n", fake_luau_lsp().display()),
        &[("TypeMismatch.mint", TYPED)],
    );
    build(&project.0);
    project
}

fn options(trace: Option<&Path>) -> serde_json::Value {
    let mut options = json!({"debounceMs": 20, "rojo": fake_luau_lsp().display().to_string()});
    if let Some(trace) = trace {
        options["trace"] = json!(trace.display().to_string());
    }
    options
}

/// The trace's lines without their time stamps.
fn lines(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let line = line.trim_start();
            let (stamp, rest) = line.split_once(' ').unwrap_or(("", line));
            assert!(
                stamp.parse::<f64>().is_ok(),
                "a line starts with the seconds since the start: {line:?}"
            );
            rest.to_owned()
        })
        .collect()
}

/// Every needle is found, in this order, each in a line after the last.
fn in_order(lines: &[String], needles: &[&str]) {
    let mut from = 0;
    for needle in needles {
        match lines[from..].iter().position(|line| line.contains(needle)) {
            Some(at) => from += at + 1,
            None => panic!(
                "the trace has no line with {needle:?} after line {from}:\n{}",
                lines.join("\n")
            ),
        }
    }
}

fn watched(client: &mut Client, path: &Path, kind: u8) {
    client.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": uri(path), "type": kind}]}),
    );
    client.settle();
}

fn trace_file(project: &TempProject) -> PathBuf {
    // Outside `src`, so the compiler never sees it.
    project.0.join("trace.log")
}

#[test]
fn step_3_in_the_trace() {
    let project = project("trace-step3");
    let file = trace_file(&project);
    let typed = project.path("TypeMismatch.mint");
    let broken = project.path("BrokenOne.mint");
    let mut client = Client::start_with(&[("MINT_LSP_TRACE", file.to_str().unwrap())]);
    client.initialize(
        json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": true}}}),
        options(None),
    );
    // Step 1.
    client.open(&typed, TYPED);
    client.settle();
    // Step 2.
    project.write("BrokenOne.mint", BROKEN);
    watched(&mut client, &broken, 1);
    // Step 3.
    std::fs::remove_file(&broken).unwrap();
    watched(&mut client, &broken, 3);
    client.close(&typed);
    client.settle();
    project.write("BrokenOne.mint", BROKEN);
    watched(&mut client, &broken, 1);
    client.open(&typed, TYPED);
    client.settle();
    assert_eq!(client.shutdown(), 0);

    let lines = lines(&file);
    let name = |name: &str| mint_core::paths::display_path(&Path::new("src").join(name));
    let (typed, broken) = (name("TypeMismatch.mint"), name("BrokenOne.mint"));
    // The project folder as the server spells it (drive letters and
    // prefixes differ between systems): taken from the first `didOpen` line.
    let root = lines
        .iter()
        .find_map(|line| {
            let rest = line.strip_prefix("didOpen ")?;
            let rest = &rest[rest.find("; project ")? + "; project ".len()..];
            Some(rest[..rest.find(": 1 document(s) open")?].to_owned())
        })
        .expect("a didOpen line that names the project");
    assert!(
        root.contains("trace-step3"),
        "the project folder is named: {root}"
    );
    let module =
        mint_core::paths::display_path(&Path::new("out").join("shared").join("TypeMismatch.luau"));
    let story = [
        "trace started by MINT_LSP_TRACE: mint ".to_owned(),
        "initialize: editor (no name) ; it can register file watchers: true; options: {".to_owned(),
        "initialized: the editor is asked to report changes to **/*.mint".to_owned(),
        // Step 1: the file opens, the project compiles, luau-lsp reports.
        format!(
            "didOpen {typed} version 1, {} bytes; project {root}: 1 document(s) open, loaded now (nothing has compiled yet)",
            TYPED.len()
        ),
        format!("check start: {root} generation 1, saved text"),
        format!("check end: {root} generation 1: compiled, 0 error(s), 1 .mint file(s)"),
        "luau-lsp start: ".to_owned(),
        format!(
            "state {root}: last check compiled; compiled text: from generation 1, 1 file(s) [{typed}]; luau-lsp Starting, holds []; open documents: [{typed}: nothing from luau-lsp yet]"
        ),
        "luau-lsp is ready".to_owned(),
        format!("luau-lsp is given {module} (didOpen, "),
        format!("luau-lsp reports on {module}: 1 finding(s)"),
        format!("publish {typed}: Luau.TypeError line 6"),
        // Step 2: the broken file appears; the compiled text is kept.
        format!("didChangeWatchedFiles: created {broken}"),
        format!("  loaded projects checked again: [{root}]"),
        format!(
            "check end: {root} generation 2: does not compile, 1 error(s) (first: MINT0320 {broken}:4), 2 .mint file(s)"
        ),
        format!(
            "state {root}: last check does not compile; compiled text: from generation 1, 1 file(s) [{typed}]; luau-lsp Ready, holds [{module}]; open documents: [{typed}: 1 finding(s) of luau-lsp]"
        ),
        format!("publish {broken} (not open): MINT0320 line 4"),
        // Step 3: removed, the tab closed, added again, the tab opened.
        format!("didChangeWatchedFiles: deleted {broken}"),
        format!("check end: {root} generation 3: compiled, 0 error(s), 1 .mint file(s)"),
        format!("publish {broken} (not open): nothing"),
        format!("didClose {typed}; project {root}: 0 document(s) still open"),
        format!(
            "  the project stays loaded with no document open: {root} (its compiled text is kept)"
        ),
        format!("publish {typed} (not open): nothing"),
        format!("luau-lsp lets go of {module} (didClose: its .mint file is not open)"),
        format!(
            "state {root}: last check compiled; compiled text: from generation 4, 1 file(s) [{typed}]; luau-lsp Ready, holds []; open documents: []"
        ),
        format!("didChangeWatchedFiles: created {broken}"),
        format!("  loaded projects checked again: [{root}]"),
        format!(
            "check end: {root} generation 5: does not compile, 1 error(s) (first: MINT0320 {broken}:4), 2 .mint file(s)"
        ),
        format!(
            "didOpen {typed} version 1, {} bytes; project {root}: 1 document(s) open, already loaded",
            TYPED.len()
        ),
        format!(
            "check end: {root} generation 6: does not compile, 1 error(s) (first: MINT0320 {broken}:4), 2 .mint file(s)"
        ),
        format!("luau-lsp is given {module} (didOpen, "),
        format!(
            "state {root}: last check does not compile; compiled text: from generation 4, 1 file(s) [{typed}]; luau-lsp Ready, holds [{module}]; open documents: [{typed}: nothing from luau-lsp yet]"
        ),
        format!("luau-lsp reports on {module}: 1 finding(s)"),
        format!("publish {typed}: Luau.TypeError line 6"),
        "shutdown".to_owned(),
        "exit".to_owned(),
    ];
    let story: Vec<&str> = story.iter().map(String::as_str).collect();
    in_order(&lines, &story);
    // One luau-lsp process served the whole session.
    let starts = lines
        .iter()
        .filter(|line| line.starts_with("luau-lsp start: "))
        .count();
    assert_eq!(starts, 1, "{}", lines.join("\n"));
    assert!(
        !lines.iter().any(|line| line.contains("project let go")),
        "{}",
        lines.join("\n")
    );
    // The trace goes to its file only: stdout carried the protocol (the
    // session above worked), and stderr has no trace lines.
    assert!(!client.log().contains("trace"), "{}", client.log());
}

#[test]
fn the_trace_is_off_unless_asked_for() {
    let project = project("trace-off");
    let typed = project.path("TypeMismatch.mint");
    let mut client = Client::start();
    client.initialize(json!({}), options(None));
    client.open(&typed, TYPED);
    client.settle();
    assert_eq!(client.shutdown(), 0);
    assert!(!client.log().contains("trace"), "{}", client.log());
    assert!(!trace_file(&project).exists());
}

#[test]
fn the_initialization_option_switches_the_trace_on() {
    let project = project("trace-option");
    let file = trace_file(&project);
    let typed = project.path("TypeMismatch.mint");
    let mut client = Client::start();
    client.initialize(json!({}), options(Some(&file)));
    client.open(&typed, TYPED);
    client.settle();
    assert_eq!(client.shutdown(), 0);
    let lines = lines(&file);
    in_order(
        &lines,
        &[
            "trace started by initializationOptions.trace: mint ",
            "initialize: editor",
            "the editor cannot register file watchers",
            "didOpen ",
            "check end: ",
            "state ",
        ],
    );
}

#[test]
fn the_trace_can_go_to_stderr() {
    let project = project("trace-stderr");
    let typed = project.path("TypeMismatch.mint");
    let mut client = Client::start_with(&[("MINT_LSP_TRACE", "stderr")]);
    client.initialize(json!({}), options(None));
    client.open(&typed, TYPED);
    client.settle();
    assert_eq!(client.shutdown(), 0);
    let log = client.log_with("didOpen ");
    assert!(log.contains("mint lsp trace: "), "{log}");
    assert!(log.contains("didOpen "), "{log}");
}

/// A trace file that cannot be opened is said once on stderr; the server
/// works as without a trace.
#[test]
fn a_trace_file_that_cannot_be_opened_does_not_stop_the_server() {
    let project = project("trace-bad");
    let typed = project.path("TypeMismatch.mint");
    let nowhere = project.0.join("no-such-folder").join("trace.log");
    let mut client = Client::start_with(&[("MINT_LSP_TRACE", nowhere.to_str().unwrap())]);
    client.initialize(json!({}), options(None));
    client.open(&typed, TYPED);
    client.settle();
    assert!(
        client
            .shown(&typed)
            .iter()
            .any(|diagnostic| diagnostic["source"] == "luau-lsp"),
        "{:#?}",
        client.shown(&typed)
    );
    assert_eq!(client.shutdown(), 0);
    let log = client.log_with("cannot open the trace file");
    assert!(log.contains("cannot open the trace file"), "{log}");
}

/// The line the server logs to the editor when it starts (`window/logMessage`).
fn start_line(client: &Client) -> String {
    let lines: Vec<&str> = client
        .notifications
        .iter()
        .filter(|note| note["method"] == "window/logMessage" && note["params"]["type"] == 3)
        .filter_map(|note| note["params"]["message"].as_str())
        .filter(|message| message.starts_with("mint lsp "))
        .collect();
    assert_eq!(lines.len(), 1, "one line at start: {lines:?}");
    lines[0].to_owned()
}

/// The owner's Zed gave no trace file and nothing said why. The server now
/// says in the editor's own log what it was given and where its trace goes,
/// so that "the editor did not pass the setting" and "the file could not be
/// opened" can be told apart without the trace.
#[test]
fn the_start_line_says_which_options_arrived_and_where_the_trace_goes() {
    let project = project("trace-start-line");
    let typed = project.path("TypeMismatch.mint");

    // The trace is on through the option.
    let trace = trace_file(&project);
    let mut client = Client::start();
    client.initialize(json!({}), options(Some(&trace)));
    client.open(&typed, TYPED);
    client.settle();
    let line = start_line(&client);
    assert!(
        line.contains(&format!("pid {}.", client.pid())),
        "the process is named: {line}"
    );
    assert!(
        line.contains(&format!("\"trace\":{}", json!(trace.display().to_string()))),
        "the options are shown as they arrived: {line}"
    );
    assert!(
        line.ends_with(&format!(
            "Trace: written to {} (initializationOptions.trace).",
            trace.display()
        )),
        "{line}"
    );
    assert_eq!(client.shutdown(), 0);

    // No options at all, which is what an editor sends that did not apply
    // the user's settings.
    let mut client = Client::start();
    client.initialize(json!({}), serde_json::Value::Null);
    client.open(&typed, TYPED);
    client.settle();
    let line = start_line(&client);
    assert!(
        line.ends_with("initializationOptions: none. Trace: off."),
        "{line}"
    );
    assert_eq!(client.shutdown(), 0);

    // A file that cannot be opened: the reason is in the line.
    let nowhere = project.0.join("no-such-folder").join("trace.log");
    let mut client = Client::start();
    client.initialize(json!({}), options(Some(&nowhere)));
    client.open(&typed, TYPED);
    client.settle();
    let line = start_line(&client);
    assert!(
        line.contains(&format!(
            "Trace: not started: cannot open the trace file {} (initializationOptions.trace): ",
            nowhere.display()
        )),
        "{line}"
    );
    assert_eq!(client.shutdown(), 0);
}

/// The variable is the other switch, and the line names it.
#[test]
fn the_start_line_names_the_variable_when_it_started_the_trace() {
    let project = project("trace-start-variable");
    let typed = project.path("TypeMismatch.mint");
    let trace = trace_file(&project);
    let mut client = Client::start_with(&[("MINT_LSP_TRACE", trace.to_str().unwrap())]);
    client.initialize(json!({}), options(None));
    client.open(&typed, TYPED);
    client.settle();
    let line = start_line(&client);
    assert!(
        line.ends_with(&format!(
            "Trace: written to {} (MINT_LSP_TRACE).",
            trace.display()
        )),
        "{line}"
    );
    assert_eq!(client.shutdown(), 0);
}
