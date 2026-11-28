//! Round 9 M2: what a debug class module records for `Mint/Explain`, and
//! that a release build has none of it.
//!
//! The engine itself and the facts of a plain class are tested in Lune
//! (`tests/runtime/explain.test.luau`, `tests/fixtures/r9-errors`). The facts
//! that need the replication plugin (`getById`, a replicated System field
//! that is late on a client) are tested here, on the Luau the compiler
//! writes.
use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::Mode,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

const PROJECT: &str = r#"{"name":"Facts","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;
const CONFIG: &str = "src = src\nout = out\nproject = default.project.json\ncache = .mint\nbootstrap = false\ndefaultSide = shared\nplugins = replication\n";

const BOARD: &str = "@server\nextends System\nclassName Board\n@replicated var round: number = 0\n@replicated var startedAt: number = os.time()\n";
const MOB: &str = "@server\n@replicated\nclassName Mob\n@replicated var hp: number = 10\n";
const GATE: &str = "@server\nclassName Gate\n@remote\nstatic func Open(player: Player, amount: number)\n    print(amount + 1)\nend\n";
const VIEW: &str = "@client\nclassName View\nvar note: string? = nil\nfunc Show(id: number): number\n    local mob = Mob.getById(id)\n    -- Mob.getById(id) in a comment and \"View.cast(x)\" in a string are not calls\n    return mob.hp + Board.startedAt + Board.round\nend\nfunc Other(value): any\n    local view = View.cast(value)\n    note = \"written\"\n    return view, `{note}`\nend\n";

fn project(files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-explain-facts-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), CONFIG).unwrap();
    fs::write(root.join("default.project.json"), PROJECT).unwrap();
    for (name, text) in files {
        fs::write(root.join("src").join(name), text).unwrap();
    }
    root
}

fn build(root: &Path, mode: Mode) {
    if let Err(errors) = build_report_with_mode(root, BuildTarget::Roblox, Some(mode)) {
        panic!(
            "{}",
            errors
                .0
                .iter()
                .map(|d| d.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

/// The registration statement of a generated module.
fn registration(root: &Path, module: &str) -> String {
    let text = fs::read_to_string(root.join("out").join(module)).unwrap();
    let mut lines = text.lines().rev();
    let last = lines.next().unwrap();
    let call = lines.next().unwrap();
    let marker = lines.next().unwrap();
    assert!(last.starts_with("return "), "{module}: {last}");
    assert_eq!(marker, "-- [mint:explain]", "{module}");
    assert!(
        call.starts_with("do local g: any = _G; if type(g) == \"table\" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, \"s\")] = {class=")
            && call.ends_with("} end end"),
        "{module}: {call}"
    );
    call.to_owned()
}

fn all() -> PathBuf {
    project(&[
        ("Board.mint", BOARD),
        ("Mob.mint", MOB),
        ("Gate.mint", GATE),
        ("View.mint", VIEW),
    ])
}

#[test]
fn a_debug_client_class_records_replica_lookups_and_late_system_fields() {
    let root = all();
    build(&root, Mode::Debug);
    let view = registration(&root, "client/View.luau");
    assert!(
        view.contains("class=\"View\",file=\"src/View.mint\",side=\"client\",lines=13,parent=nil"),
        "{view}"
    );
    // `Mob.getById(id)` on line 5: the call, not the comment on line 6.
    assert!(view.contains("\"g\",\"Mob\",\"5\""), "{view}");
    assert_eq!(view.matches("\"g\",").count(), 1, "{view}");
    // `startedAt = os.time()` exists only on the server until the first
    // Create; `round = 0` is a literal the facade already holds.
    assert!(view.contains("\"s\",\"Board.startedAt\",\"7\""), "{view}");
    assert!(!view.contains("Board.round"), "{view}");
    // `View.cast(value)` on line 10; the one inside a string is not a call.
    assert!(view.contains("\"c\",\"View\",\"10\""), "{view}");
    assert_eq!(view.matches("\"c\",").count(), 1, "{view}");
    // `note = "written"` on line 11 is a write; the read is in the
    // interpolated string on line 12.
    assert!(view.contains("\"o\",\"note\",\"12\""), "{view}");
    assert!(!view.contains("\"o\",\"note\",\"11\""), "{view}");
    // An untyped parameter, with the method's own range.
    assert!(
        view.contains("{\"Other\",\"9\",\"13\",\"a\",\"value\",\"\","),
        "{view}"
    );
    assert!(view.contains("fields={note=\"string?\"}"), "{view}");
}

/// A remote's parameters are always typed (`MINT1004` rejects `any`, and the
/// runtime validates what arrives), so a remote handler has no unchecked
/// parameter to point at.
#[test]
fn a_remote_handler_with_typed_parameters_records_nothing() {
    let root = all();
    build(&root, Mode::Debug);
    let gate = registration(&root, "server/Gate.luau");
    assert!(gate.contains("{\"Open\",\"4\",\"6\"}"), "{gate}");
}

#[test]
fn the_server_side_of_a_system_does_not_call_its_own_fields_late() {
    let root = all();
    build(&root, Mode::Debug);
    let board = registration(&root, "server/Board.luau");
    assert!(!board.contains("\"s\","), "{board}");
}

#[test]
fn a_release_build_has_no_explain_module_and_no_registration() {
    let root = all();
    build(&root, Mode::Debug);
    assert!(root.join("out/shared/Mint/Explain.luau").exists());
    // Built over the debug output, so a stale file would be found.
    build(&root, Mode::Release);
    assert!(!root.join("out/shared/Mint/Explain.luau").exists());
    let mut pending = vec![root.join("out")];
    let mut seen = 0;
    let mut hooks = 0;
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "luau") {
                seen += 1;
                let text = fs::read_to_string(&path).unwrap();
                // No facts, no require of the engine, no report text.
                for word in [
                    "[mint:explain]",
                    "__mintFacts",
                    "Parent.Explain",
                    "/Explain\"",
                    "possible causes",
                ] {
                    assert!(!text.contains(word), "{}: {word}", path.display());
                }
                // A runtime module keeps its hook line as written: a function
                // that reports nothing (R9 M3).
                for line in text
                    .lines()
                    .filter(|line| line.contains("[mint:explain-hook]"))
                {
                    hooks += 1;
                    assert!(
                        line.starts_with("local caught: ")
                            && line
                                .ends_with("= function() return false end -- [mint:explain-hook]"),
                        "{}: {line}",
                        path.display()
                    );
                }
            }
        }
    }
    assert!(seen > 4, "the release build wrote modules: {seen}");
    assert!(
        hooks >= 2,
        "the release build has runtime modules with the hook line: {hooks}"
    );
}

#[test]
fn switching_the_mode_rebuilds_the_class_instead_of_reusing_the_other_modes_artifact() {
    let root = all();
    build(&root, Mode::Release);
    let release = fs::read_to_string(root.join("out/client/View.luau")).unwrap();
    build(&root, Mode::Debug);
    registration(&root, "client/View.luau");
    build(&root, Mode::Release);
    assert_eq!(
        fs::read_to_string(root.join("out/client/View.luau")).unwrap(),
        release
    );
}
