//! Round 7.2: the owner's second sitting in Zed 1.29.3.
//!
//! Step 3 of that sitting: `TypeMismatch.mint` is the one Mint file open in
//! a tab. The two broken files are removed (the project compiles), the tab
//! is closed, the two files are added again, the tab is opened. Zed showed
//! the "type checking is paused" entry and no type error: the server let a
//! project go when its last document closed, and with it everything that
//! had compiled. It now stays loaded (D152).
//!
//! `replay` plays the sitting as the owner ran it, with what the sitting's
//! script does on disk (`scripts/zed-sitting.py add|remove`: copy or delete
//! the file, then run `mint build`) and with the messages Zed 1.29.3 sends
//! (read from Zed's source at tag `v1.29.3`, `crates/project/src`):
//!
//! * a tab that closes sends `textDocument/didClose`
//!   (`lsp_store.rs`, `register_buffer_with_language_servers`, the release
//!   of the last handle);
//! * a file created or deleted on disk by another program sends
//!   `workspace/didChangeWatchedFiles` to a running server that registered a
//!   matching watcher, which `mint lsp` does
//!   (`lsp_store.rs`, `update_local_worktree_language_servers`);
//! * a file deleted on disk while its tab is open keeps its tab
//!   (`close_on_file_delete` is `false` by default) and sends no `didClose`
//!   (`buffer_store.rs`, `local_worktree_entry_changed`: the path is the
//!   same, so no `BufferChangedFilePath`);
//! * the server process is not stopped by the closing of its last tab
//!   (the release of the last handle sends `didClose` and stops nothing).
//!   Zed does stop a server that no open buffer uses when its settings, the
//!   active toolchain or a manifest file change (`refresh_server_tree`);
//!   the sitting's steps do none of that. A server stopped there starts
//!   again from nothing, which is step 4.
//!
//! None of this has been seen in a trace of a real Zed; `MINT_LSP_TRACE`
//! (docs/LSP.md) records one. Each test changes one thing in the replay.
mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Client, TempProject, build, fake_luau_lsp, uri};

/// The sitting's `TypeMismatch.mint`: valid Mint, wrong types. The stand-in
/// luau-lsp reports the marker on line 6.
const TYPED: &str = "--!strict\nclassName TypeMismatch\n\nvar hp: number = 100\n\nfunc Label(): string\n    local TypeErrorHere = hp\n    return \"x\"\nend\n";
/// A file of the project that the sitting never opens.
const OTHER: &str = "className Combatant\n\nvar count: number = 0\n";
/// The sitting's two broken files: one `MINT0320` each, on line 5.
const BROKEN: [(&str, &str); 2] = [
    (
        "BrokenOne.mint",
        "--!strict\nclassName BrokenOne\n\nfunc First(): number\n    return Missing.Value\nend\n",
    ),
    (
        "BrokenTwo.mint",
        "--!strict\nclassName BrokenTwo\n\nfunc Second()\n    Undeclared(1)\nend\n",
    ),
];
const PAUSED: &str = "type-checking-paused";

/// What the editor does with the two broken files' tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tabs {
    /// Never opened: the owner added and removed the files "without
    /// touching tabs".
    Never,
    /// Opened in step 2 and closed before the files are removed.
    Closed,
    /// Opened in step 2 and still open when the files are removed. Zed keeps
    /// such a tab and sends no `didClose`.
    LeftOpen,
}

/// One way of running the sitting.
#[derive(Clone, Copy, Debug)]
struct How {
    /// The editor reports files created and deleted by the script.
    watched: bool,
    /// The script runs `mint build` after each file it adds or removes.
    builds: bool,
    broken_tabs: Tabs,
    /// Another Mint file of the project is open in a tab all the time.
    other_open: bool,
    /// Step 3: the tab is closed before the two files are removed, not after.
    close_first: bool,
}

/// Step 3 as the owner ran it.
const OWNER: How = How {
    watched: true,
    builds: true,
    broken_tabs: Tabs::Never,
    other_open: false,
    close_first: false,
};

/// What the editor shows for `TypeMismatch.mint`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Seen {
    type_error: bool,
    paused: bool,
}

/// The type error on line 8 of the sitting's file (line 7 here).
const SHOWN: Seen = Seen {
    type_error: true,
    paused: false,
};
/// Only the information entry: what the owner saw in step 3 (before D152)
/// and in step 4.
const PAUSED_NOTE: Seen = Seen {
    type_error: false,
    paused: true,
};

/// What a replay found.
#[derive(Debug)]
struct Found {
    step1: Seen,
    step2: Seen,
    /// `MINT0320` entries shown for the two files after the script removed
    /// them from disk.
    errors_after_removal: usize,
    /// Projects the server has loaded while the tab is closed.
    projects_while_closed: usize,
    /// Whether the last check before the tab is opened again compiled.
    compiled_before_reopening: Option<bool>,
    /// Checks the server ran between closing the tab and opening it again
    /// (the two files are added in between).
    checks_while_closed: u64,
    step3: Seen,
}

struct Sitting {
    project: TempProject,
    client: Client,
    typed: PathBuf,
    other: PathBuf,
}

fn start_server() -> Client {
    let fake = fake_luau_lsp();
    let mut client = Client::start();
    // Zed says it can register file watchers; the server asks for them.
    client.initialize(
        json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": true}}}),
        json!({"debounceMs": 20, "rojo": fake.display().to_string()}),
    );
    client
}

impl Sitting {
    /// `zed-sitting.py prepare` and `add TypeMismatch`: a built project.
    fn new(tag: &str) -> Self {
        let fake = fake_luau_lsp();
        let project = TempProject::new(
            tag,
            &format!("analyzer = {}\n", fake.display()),
            &[("TypeMismatch.mint", TYPED), ("Combatant.mint", OTHER)],
        );
        build(&project.0);
        Self {
            typed: project.path("TypeMismatch.mint"),
            other: project.path("Combatant.mint"),
            client: start_server(),
            project,
        }
    }

    fn open(&mut self, path: &Path) {
        let text = std::fs::read_to_string(path).unwrap();
        self.client.open(path, &text);
        self.client.settle();
    }

    fn close(&mut self, path: &Path) {
        self.client.close(path);
        self.client.settle();
    }

    fn broken(&self, index: usize) -> PathBuf {
        self.project.path(BROKEN[index].0)
    }

    /// `mint build`, as the sitting's script runs it. It fails while a
    /// broken file is on disk.
    fn script_build(&self) -> bool {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .current_dir(&self.project.0)
            .output()
            .expect("mint runs")
            .status
            .success()
    }

    /// What `zed-sitting.py add BrokenOne`, `add BrokenTwo` (or `remove`)
    /// does on disk: each copies or deletes one file and runs `mint build`.
    fn on_disk(&self, how: How, add: bool) {
        for (index, (name, text)) in BROKEN.iter().enumerate() {
            if add {
                self.project.write(name, text);
            } else {
                std::fs::remove_file(self.project.path(name)).unwrap();
            }
            if how.builds {
                let broken_on_disk = add || index == 0;
                assert_eq!(
                    self.script_build(),
                    !broken_on_disk,
                    "mint build after {name}"
                );
            }
        }
    }

    /// The script, and the editor telling the server what it did.
    fn script(&mut self, how: How, add: bool) {
        self.on_disk(how, add);
        if how.watched {
            // 1 = created, 3 = deleted.
            let kind = if add { 1 } else { 3 };
            for (name, _) in BROKEN {
                self.client.notify(
                    "workspace/didChangeWatchedFiles",
                    json!({"changes": [{"uri": uri(&self.project.path(name)), "type": kind}]}),
                );
            }
        }
        self.client.settle();
    }

    fn seen(&self) -> Seen {
        let shown = self.client.shown(&self.typed);
        let luau: Vec<&Value> = shown
            .iter()
            .filter(|diagnostic| diagnostic["source"] == "luau-lsp")
            .collect();
        for finding in &luau {
            assert_eq!(finding["range"]["start"]["line"], 6, "{finding:#}");
        }
        Seen {
            type_error: !luau.is_empty(),
            paused: shown.iter().any(|diagnostic| diagnostic["code"] == PAUSED),
        }
    }

    fn mint_errors(&self, path: &Path) -> usize {
        self.client
            .shown(path)
            .iter()
            .filter(|diagnostic| diagnostic["code"] == "MINT0320")
            .count()
    }

    fn projects(&mut self) -> Vec<Value> {
        self.client.state()["projects"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    fn checks(&mut self) -> u64 {
        self.projects()
            .first()
            .and_then(|project| project["checksStarted"].as_u64())
            .unwrap_or(0)
    }
}

/// Steps 1 to 3 of the owner's sitting.
fn replay(tag: &str, how: How) -> Found {
    let mut sitting = Sitting::new(tag);
    let (typed, other) = (sitting.typed.clone(), sitting.other.clone());
    if how.other_open {
        sitting.open(&other);
    }

    // Step 1: the file is open and the project compiles.
    sitting.open(&typed);
    let step1 = sitting.seen();

    // Step 2: the two broken files are added.
    sitting.script(how, true);
    if how.broken_tabs != Tabs::Never {
        let (one, two) = (sitting.broken(0), sitting.broken(1));
        sitting.open(&one);
        sitting.open(&two);
    }
    let step2 = sitting.seen();

    // Step 3: remove both, close the tab, add both, open the tab.
    if how.broken_tabs == Tabs::Closed {
        let (one, two) = (sitting.broken(0), sitting.broken(1));
        sitting.close(&one);
        sitting.close(&two);
    }
    if how.close_first {
        sitting.close(&typed);
    }
    sitting.script(how, false);
    let errors_after_removal =
        sitting.mint_errors(&sitting.broken(0)) + sitting.mint_errors(&sitting.broken(1));
    if !how.close_first {
        sitting.close(&typed);
    }
    let loaded = sitting.projects();
    let checks = sitting.checks();
    sitting.script(how, true);
    let checks_while_closed = sitting.checks() - checks;
    let compiled_before_reopening = sitting
        .projects()
        .first()
        .and_then(|project| project["lastFailed"].as_bool())
        .map(|failed| !failed);
    sitting.open(&typed);
    let step3 = sitting.seen();
    assert_eq!(sitting.client.shutdown(), 0);
    let found = Found {
        step1,
        step2,
        errors_after_removal,
        projects_while_closed: loaded.len(),
        compiled_before_reopening,
        checks_while_closed,
        step3,
    };
    eprintln!("{tag}: {how:?}\n  {found:?}");
    found
}

/// The owner's step 3, as run: the regression test of D152.
///
/// Before D152 the server forgot a project when its last document closed
/// (0 projects loaded, 0 checks while the tab was closed), so the reopened
/// file had no compiled text and showed the entry only. Now the project
/// stays loaded, the files that come back are checked, and the type error
/// is shown from the last check that compiled.
#[test]
fn step_3_as_the_owner_ran_it() {
    let found = replay("step3-owner", OWNER);
    assert_eq!(found.step1, SHOWN);
    assert_eq!(found.step2, SHOWN);
    assert_eq!(found.errors_after_removal, 0);
    assert_eq!(found.projects_while_closed, 1, "the project stays loaded");
    assert!(found.checks_while_closed >= 1, "{found:?}");
    assert_eq!(found.compiled_before_reopening, Some(false));
    assert_eq!(found.step3, SHOWN, "the owner's step 3");
}

/// One change: another Mint file of the project stays open. This is scene F
/// of `lsp_paused.rs`, the one sequence of this kind that Round 7.1 tested.
#[test]
fn step_3_with_another_mint_file_open() {
    let found = replay(
        "step3-other",
        How {
            other_open: true,
            ..OWNER
        },
    );
    assert_eq!(found.step2, SHOWN);
    assert_eq!(found.projects_while_closed, 1);
    assert!(found.checks_while_closed >= 1, "{found:?}");
    assert_eq!(found.compiled_before_reopening, Some(false));
    assert_eq!(found.step3, SHOWN);
}

/// One change: the editor does not report what the script did on disk. The
/// server then learns of the two files only when the tab opens. The check
/// that ran when the tab closed compiled, and its text is used.
#[test]
fn step_3_without_watched_file_notifications() {
    let found = replay(
        "step3-unwatched",
        How {
            watched: false,
            ..OWNER
        },
    );
    assert_eq!(found.step2, SHOWN);
    assert_eq!(found.projects_while_closed, 1);
    assert_eq!(found.checks_while_closed, 0, "nothing told the server");
    assert_eq!(found.compiled_before_reopening, Some(true));
    assert_eq!(found.step3, SHOWN);
}

/// One change: the script does not run `mint build`.
#[test]
fn step_3_without_the_scripts_build() {
    let found = replay(
        "step3-unbuilt",
        How {
            builds: false,
            ..OWNER
        },
    );
    assert_eq!(found.step2, SHOWN);
    assert_eq!(found.step3, SHOWN);
}

/// One change: the tab is closed before the two files are removed.
#[test]
fn step_3_with_the_tab_closed_before_the_files_are_removed() {
    let found = replay(
        "step3-close-first",
        How {
            close_first: true,
            ..OWNER
        },
    );
    assert_eq!(found.projects_while_closed, 1);
    assert_eq!(found.step3, SHOWN);
}

/// One change: the two broken files were opened in step 2 and their tabs
/// closed before the files were removed.
#[test]
fn step_3_with_the_broken_tabs_opened_and_closed() {
    let found = replay(
        "step3-tabs-closed",
        How {
            broken_tabs: Tabs::Closed,
            ..OWNER
        },
    );
    assert_eq!(found.step2, SHOWN);
    assert_eq!(found.errors_after_removal, 0);
    assert_eq!(found.projects_while_closed, 1);
    assert_eq!(found.step3, SHOWN);
}

/// One change: the two broken files were opened in step 2 and their tabs
/// are still open when the script deletes the files. Zed keeps such a tab
/// and sends no `didClose`, so the server still has the two buffers: it
/// goes on compiling them, the project does not become good, and the two
/// errors stay until the tabs are closed (docs/LSP.md, Limits).
#[test]
fn step_3_with_the_broken_tabs_left_open() {
    let found = replay(
        "step3-tabs-open",
        How {
            broken_tabs: Tabs::LeftOpen,
            ..OWNER
        },
    );
    assert_eq!(found.step2, SHOWN);
    assert_eq!(
        found.errors_after_removal, 2,
        "a deleted file whose tab is open is still compiled from the tab"
    );
    assert_eq!(found.projects_while_closed, 1);
    assert_eq!(found.step3, SHOWN);
}

/// While no document of the project is open nothing is shown, whatever the
/// checks that still run find; and luau-lsp is the same process afterwards.
#[test]
fn a_project_without_an_open_document_shows_nothing_and_keeps_luau_lsp() {
    let mut sitting = Sitting::new("step3-quiet");
    let typed = sitting.typed.clone();
    sitting.open(&typed);
    assert_eq!(sitting.seen(), SHOWN);
    sitting.close(&typed);
    assert!(
        sitting.client.all_codes().is_empty(),
        "{:?}",
        sitting.client.all_codes()
    );
    // The two files appear while the tab is closed: checked, not shown.
    let publishes = sitting.client.publishes.len();
    sitting.script(OWNER, true);
    let state = sitting.projects();
    assert_eq!(state[0]["lastFailed"], true, "{state:#?}");
    assert_eq!(state[0]["documents"], 0);
    assert_eq!(state[0]["published"], 0);
    assert_eq!(
        sitting.client.publishes.len(),
        publishes,
        "nothing is published for a project without an open document"
    );
    assert!(sitting.client.all_codes().is_empty());
    // The tab opens: the two errors and the type error are shown at once.
    sitting.open(&typed);
    assert_eq!(sitting.seen(), SHOWN);
    assert_eq!(sitting.mint_errors(&sitting.broken(0)), 1);
    assert_eq!(sitting.mint_errors(&sitting.broken(1)), 1);
    let state = sitting.projects();
    assert_eq!(state[0]["luau"]["state"], "Ready");
    assert_eq!(state[0]["luau"]["restarts"], 0);
    assert_eq!(sitting.client.shutdown(), 0);
}

/// Two projects stay loaded without a document; a third lets the one that
/// was closed first go. Reopened while it is broken, that one has compiled
/// nothing and shows the entry, as after a restart (step 4).
#[test]
fn the_third_project_without_a_document_lets_the_first_go() {
    let mut first = Sitting::new("step3-first");
    let typed = first.typed.clone();
    first.open(&typed);
    assert_eq!(first.seen(), SHOWN);
    first.close(&typed);
    assert_eq!(first.projects().len(), 1);

    let others: Vec<TempProject> = ["step3-second", "step3-third"]
        .iter()
        .map(|tag| TempProject::new(tag, "", &[("Solo.mint", "className Solo\n")]))
        .collect();
    let solo = |project: &TempProject| project.path("Solo.mint");
    // A second project without a document: both stay.
    first.open(&solo(&others[0]));
    first.close(&solo(&others[0]));
    assert_eq!(first.projects().len(), 2);
    // Opening the first again makes it the one in use; the second is idle.
    first.open(&typed);
    assert_eq!(first.seen(), SHOWN);
    first.close(&typed);
    // A third: the second, idle for the longest, is let go.
    first.open(&solo(&others[1]));
    assert_eq!(first.projects().len(), 3, "one open, two idle");
    first.close(&solo(&others[1]));
    let roots: Vec<String> = first
        .projects()
        .iter()
        .map(|project| project["root"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(roots.len(), 2, "{roots:?}");
    assert!(
        roots.iter().any(|root| root.contains("step3-first"))
            && roots.iter().any(|root| root.contains("step3-third")),
        "{roots:?}"
    );

    // One more idle project pushes the first out; broken and reopened, it
    // starts from nothing.
    first.open(&solo(&others[0]));
    first.close(&solo(&others[0]));
    let roots: Vec<String> = first
        .projects()
        .iter()
        .map(|project| project["root"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert!(
        !roots.iter().any(|root| root.contains("step3-first")),
        "{roots:?}"
    );
    first.on_disk(OWNER, true);
    first.open(&typed);
    assert_eq!(first.seen(), PAUSED_NOTE);
    assert_eq!(first.client.shutdown(), 0);
}

/// Step 4 of the sitting: both files removed, Zed quit, both added, Zed
/// started. A new server process has compiled nothing, so the file shows
/// the entry. The owner accepted this as intended.
#[test]
fn step_4_the_editor_is_restarted_while_the_project_is_broken() {
    let mut sitting = Sitting::new("step4");
    let typed = sitting.typed.clone();
    sitting.open(&typed);
    assert_eq!(sitting.seen(), SHOWN);
    sitting.script(OWNER, true);
    assert_eq!(sitting.seen(), SHOWN);
    sitting.script(OWNER, false);
    assert_eq!(sitting.client.shutdown(), 0);
    sitting.on_disk(OWNER, true);
    sitting.client = start_server();
    sitting.open(&typed);
    assert_eq!(sitting.seen(), PAUSED_NOTE);
    assert_eq!(sitting.client.shutdown(), 0);
}

/// The `.mint` files of the check luau-lsp is given text from, and the
/// generated modules it holds as open documents.
fn kept(sitting: &mut Sitting) -> Option<(Vec<String>, Vec<String>)> {
    let projects = sitting.projects();
    let luau = &projects.first()?["luau"];
    let names = |value: &Value| -> Vec<String> {
        let mut names: Vec<String> = value
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|name| name.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    };
    Some((names(&luau["compiled"]), names(&luau["held"])))
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// What the server keeps for luau-lsp, and when it drops it.
///
/// * The compiled text is kept per project: the whole last check that
///   compiled (every file's generated text and source map). It is replaced
///   by the next check that compiles and is not dropped when tabs close.
/// * luau-lsp holds a generated module as an open document only while its
///   `.mint` file is open in the editor.
#[test]
fn what_is_kept_for_luau_lsp_and_when_it_is_dropped() {
    let mut sitting = Sitting::new("step3-kept");
    let (typed, other) = (sitting.typed.clone(), sitting.other.clone());
    let both = strings(&["Combatant.mint", "TypeMismatch.mint"]);

    // Two tabs: the check compiled, luau-lsp holds both modules.
    sitting.open(&other);
    sitting.open(&typed);
    assert_eq!(
        kept(&mut sitting),
        Some((
            both.clone(),
            strings(&["Combatant.luau", "TypeMismatch.luau"])
        ))
    );

    // A check that fails drops nothing: the compiled text is still that of
    // the last check that compiled (which does not know the broken files).
    sitting.script(OWNER, true);
    assert_eq!(sitting.projects()[0]["lastFailed"], true);
    assert_eq!(
        kept(&mut sitting),
        Some((
            both.clone(),
            strings(&["Combatant.luau", "TypeMismatch.luau"])
        ))
    );

    // A tab that closes while another is open: luau-lsp lets the module go;
    // the project's compiled text still has the file.
    sitting.close(&typed);
    assert_eq!(
        kept(&mut sitting),
        Some((both.clone(), strings(&["Combatant.luau"])))
    );

    // A file that disappears from disk leaves the compiled text with the
    // next check that compiles.
    sitting.script(OWNER, false);
    std::fs::remove_file(&typed).unwrap();
    assert!(sitting.script_build());
    sitting.client.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": uri(&typed), "type": 3}]}),
    );
    sitting.client.settle();
    assert_eq!(sitting.projects()[0]["lastFailed"], false);
    assert_eq!(
        kept(&mut sitting),
        Some((strings(&["Combatant.mint"]), strings(&["Combatant.luau"])))
    );

    // The last tab of the project closes: the project stays loaded with its
    // compiled text (D152; before, the project and all of this was dropped
    // here). luau-lsp lets the module go, as for any tab that closes.
    sitting.close(&other);
    assert_eq!(
        kept(&mut sitting),
        Some((strings(&["Combatant.mint"]), Vec::new()))
    );
    assert_eq!(sitting.client.shutdown(), 0);
}
