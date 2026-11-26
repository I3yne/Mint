//! Round 7.1 M1: what happens to luau-lsp's findings while the project does
//! not compile.
//!
//! The owner saw, in Zed, a type error that did not show while two other
//! files had Mint errors, although a scripted session over the same project
//! kept it. `scene` plays the editor sequences that could differ between the
//! two, one variation at a time, against the stand-in luau-lsp
//! (`crates/fake-luau-lsp`). Every scene ends in the same state: `Typed.mint`
//! (which has a type error) is unchanged, `Broken.mint` has a Mint error, so
//! the project does not compile.
mod support;

use serde_json::{Value, json};
use std::path::PathBuf;
use support::{Client, TempProject, build, fake_luau_lsp, uri};

/// A class with a type error only luau-lsp sees, on line 5 (the marker).
const TYPED: &str = "className Typed\n\nvar hp: number = 100\n\nfunc Label(): string\n    local TypeErrorHere = hp\n    return \"x\"\nend\n";
const OTHER: &str = "className Other\n\nvar count: number = 0\n";
/// `Undeclared` is not a name: MINT0320, and nothing is generated.
const BROKEN: &str = "className Broken\n\nfunc Run()\n    Undeclared(1)\nend\n";
/// The same file, mended.
const MENDED: &str = "className Broken\n\nfunc Run()\n    print(1)\nend\n";

struct Scene {
    project: TempProject,
    client: Client,
    typed: PathBuf,
    other: PathBuf,
    broken: PathBuf,
}

impl Scene {
    /// A built project with `Typed.mint` and `Other.mint`. With `broken`,
    /// `Broken.mint` is on disk before the server starts.
    fn new(tag: &str, broken_from_the_start: bool) -> Self {
        let fake = fake_luau_lsp();
        let project = TempProject::new(
            tag,
            &format!("analyzer = {}\n", fake.display()),
            &[("Typed.mint", TYPED), ("Other.mint", OTHER)],
        );
        build(&project.0);
        if broken_from_the_start {
            project.write("Broken.mint", BROKEN);
        }
        let mut client = Client::start();
        client.initialize(
            json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": true}}}),
            json!({"debounceMs": 20, "rojo": fake.display().to_string()}),
        );
        Self {
            typed: project.path("Typed.mint"),
            other: project.path("Other.mint"),
            broken: project.path("Broken.mint"),
            project,
            client,
        }
    }

    fn open(&mut self, path: &PathBuf) {
        let text = std::fs::read_to_string(path).unwrap();
        self.client.open(path, &text);
        self.client.settle();
    }

    fn close(&mut self, path: &PathBuf) {
        self.client.close(path);
        self.client.settle();
    }

    /// The editor tells the server that a watched file changed on disk.
    fn watched(&mut self, path: &PathBuf, kind: u8) {
        self.client.notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri(path), "type": kind}]}),
        );
        self.client.settle();
    }

    fn write_broken(&mut self, text: &str) {
        self.project.write("Broken.mint", text);
    }

    fn luau(&self, path: &PathBuf) -> Vec<Value> {
        from(&self.client.shown(path), "luau-lsp")
    }

    fn paused(&self, path: &PathBuf) -> Vec<Value> {
        self.client
            .shown(path)
            .into_iter()
            .filter(|diagnostic| diagnostic["code"] == PAUSED)
            .collect()
    }

    fn mint_errors(&self, path: &PathBuf) -> Vec<Value> {
        self.client
            .shown(path)
            .into_iter()
            .filter(|diagnostic| diagnostic["source"] == "mint" && diagnostic["severity"] == 1)
            .collect()
    }
}

const PAUSED: &str = "type-checking-paused";

fn from(list: &[Value], source: &str) -> Vec<Value> {
    list.iter()
        .filter(|diagnostic| diagnostic["source"] == source)
        .cloned()
        .collect()
}

/// What the editor shows for `Typed.mint` at the end of a scene.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    /// luau-lsp's type error is shown.
    type_error: bool,
    /// The note that type checking is paused is shown.
    paused: bool,
}

fn seen(scene: &Scene) -> Seen {
    let luau = scene.luau(&scene.typed);
    for finding in &luau {
        assert_eq!(finding["range"]["start"]["line"], 5, "{finding:#}");
    }
    Seen {
        type_error: !luau.is_empty(),
        paused: !scene.paused(&scene.typed).is_empty(),
    }
}

const SHOWN: Seen = Seen {
    type_error: true,
    paused: false,
};
const PAUSED_NOTE: Seen = Seen {
    type_error: false,
    paused: true,
};
/// A file that is not open in the editor is not type checked (docs/LSP.md).
const NOTHING: Seen = Seen {
    type_error: false,
    paused: false,
};

/// The scripted session of `scripts/zed-sitting.py expect`: the file with the
/// type error is open before the project breaks.
#[test]
fn scene_a_open_before_the_project_breaks() {
    let mut scene = Scene::new("paused-a", false);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.open(&typed);
    assert_eq!(seen(&scene), SHOWN);
    scene.write_broken(BROKEN);
    scene.watched(&broken, 1);
    scene.open(&broken);
    assert_eq!(scene.mint_errors(&broken).len(), 1);
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// As A, but the editor does not report the new file: only `didOpen`.
#[test]
fn scene_b_no_watched_file_notification() {
    let mut scene = Scene::new("paused-b", false);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.open(&typed);
    scene.write_broken(BROKEN);
    scene.open(&broken);
    assert_eq!(scene.mint_errors(&broken).len(), 1);
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// As A, but the broken file is never opened: only the watched-file
/// notification tells the server.
#[test]
fn scene_c_broken_file_not_opened() {
    let mut scene = Scene::new("paused-c", false);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.open(&typed);
    scene.write_broken(BROKEN);
    scene.watched(&broken, 1);
    assert_eq!(scene.mint_errors(&broken).len(), 1);
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// As A, and `out/` disappears while the project is broken.
#[test]
fn scene_d_out_folder_removed_while_broken() {
    let mut scene = Scene::new("paused-d", false);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.open(&typed);
    scene.write_broken(BROKEN);
    scene.watched(&broken, 1);
    std::fs::remove_dir_all(scene.project.0.join("out")).unwrap();
    scene.watched(&broken, 2);
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// A preview tab: the file with the type error is closed and opened again
/// while the project is broken.
#[test]
fn scene_e_closed_and_reopened_while_broken() {
    let mut scene = Scene::new("paused-e", false);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.open(&typed);
    scene.write_broken(BROKEN);
    scene.watched(&broken, 1);
    scene.open(&broken);
    scene.close(&typed);
    assert_eq!(seen(&scene), NOTHING);
    scene.open(&typed);
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// A preview tab, the other order: the file with the type error is closed
/// while the project still compiles, the project breaks, and then the file
/// is opened again. Before the fix the type error did not come back.
#[test]
fn scene_f_closed_before_the_project_breaks_and_opened_after() {
    let mut scene = Scene::new("paused-f", false);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.open(&typed);
    assert_eq!(seen(&scene), SHOWN);
    scene.close(&typed);
    assert_eq!(seen(&scene), NOTHING);
    scene.write_broken(BROKEN);
    scene.watched(&broken, 1);
    scene.open(&broken);
    assert_eq!(seen(&scene), NOTHING);
    scene.open(&typed);
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// The file with the type error is opened for the first time while the
/// project is broken; the session has compiled before. Before the fix the
/// type error was not shown, and nothing said why.
#[test]
fn scene_g_first_opened_while_broken() {
    let mut scene = Scene::new("paused-g", false);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.write_broken(BROKEN);
    scene.watched(&broken, 1);
    scene.open(&broken);
    scene.open(&typed);
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// The server starts while the project is broken (Zed's "restart language
/// server", or opening the project in that state). Nothing has compiled in
/// this session, so there is no Luau to check: the file says so.
#[test]
fn scene_h_server_started_while_broken() {
    let mut scene = Scene::new("paused-h", true);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.open(&broken);
    scene.open(&typed);
    assert_eq!(scene.mint_errors(&broken).len(), 1);
    assert_eq!(seen(&scene), PAUSED_NOTE);
    // Every open file of the project says it, the broken one too.
    assert_eq!(scene.paused(&other).len(), 1);
    assert_eq!(scene.paused(&broken).len(), 1);
    let note = &scene.paused(&typed)[0];
    assert_eq!(note["severity"], 3, "{note:#}");
    assert_eq!(note["source"], "mint");
    assert_eq!(note["range"]["start"]["line"], 0);
    let message = note["message"].as_str().unwrap();
    assert!(message.contains("type checking is paused"), "{message}");
    assert!(message.contains("1 error"), "{message}");
    assert!(message.contains("Broken.mint:4"), "{message}");

    // The broken file is removed: the note goes and the type error comes.
    scene.close(&broken);
    std::fs::remove_file(&broken).unwrap();
    scene.watched(&broken, 3);
    assert_eq!(seen(&scene), SHOWN);
    assert!(scene.paused(&other).is_empty());
    assert_eq!(scene.client.shutdown(), 0);
}

/// The text of the open file itself changed since the project last
/// compiled: its old findings would sit on the wrong lines, so they are
/// withheld, and the file says that type checking is paused.
#[test]
fn scene_i_the_file_itself_changed_while_broken() {
    let mut scene = Scene::new("paused-i", false);
    let (typed, other, broken) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.open(&typed);
    scene.write_broken(BROKEN);
    scene.watched(&broken, 1);
    assert_eq!(seen(&scene), SHOWN);
    let moved = TYPED.replace(
        "var hp: number = 100",
        "var hp: number = 100\nvar more: number = 1",
    );
    scene.client.change(&typed, 2, &moved);
    scene.client.settle();
    assert_eq!(seen(&scene), PAUSED_NOTE);
    // Files whose findings are still shown do not carry the note.
    assert!(
        scene.paused(&other).is_empty(),
        "Other.mint has nothing withheld"
    );
    // Back to the text that compiled: shown again, note gone.
    scene.client.change(&typed, 3, TYPED);
    scene.client.settle();
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// The project compiles, but a file was added that `mint build` has not
/// written to `out/` yet. luau-lsp finds modules on disk, so the new state
/// cannot be given to it. Files it already knows keep their type errors
/// (also one opened only now); the new file says type checking is paused.
#[test]
fn scene_j_waiting_for_a_build() {
    let mut scene = Scene::new("paused-j", false);
    let (typed, other, added) = (
        scene.typed.clone(),
        scene.other.clone(),
        scene.broken.clone(),
    );
    scene.open(&other);
    scene.write_broken(MENDED);
    scene.watched(&added, 1);
    scene.open(&typed);
    assert_eq!(seen(&scene), SHOWN);
    assert!(scene.paused(&other).is_empty());
    scene.open(&added);
    let notes = scene.paused(&added);
    assert_eq!(notes.len(), 1, "{:#?}", scene.client.shown(&added));
    let message = notes[0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("type checking is waiting for a build."),
        "{message}"
    );
    assert!(
        message.ends_with("Type errors are not shown for this file until then."),
        "{message}"
    );
    assert!(message.contains("mint build"), "{message}");
    assert_eq!(notes[0]["severity"], 3);

    // After `mint build` the note goes.
    build(&scene.project.0);
    scene.watched(&added, 2);
    assert!(
        scene.paused(&added).is_empty(),
        "{:#?}",
        scene.client.shown(&added)
    );
    assert_eq!(seen(&scene), SHOWN);
    assert_eq!(scene.client.shutdown(), 0);
}

/// With type checking switched off there is nothing to pause.
#[test]
fn no_note_when_luau_lsp_is_switched_off() {
    let project = TempProject::new(
        "paused-off",
        "",
        &[("Typed.mint", TYPED), ("Broken.mint", BROKEN)],
    );
    let mut client = Client::start();
    client.initialize(json!({}), json!({"debounceMs": 20, "luauLsp": false}));
    let typed = project.path("Typed.mint");
    client.open(&typed, TYPED);
    client.settle();
    assert!(
        client.shown(&typed).is_empty(),
        "{:#?}",
        client.shown(&typed)
    );
    assert_eq!(client.shutdown(), 0);
}
