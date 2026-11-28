//! `MINT1216` (`replicated-read-before-ready`), Round 9 M1.3, on the fixture
//! `tests/fixtures/r9-early-read`.
//!
//! The fact behind the lint is a runtime one and is tested where the runtime
//! is: `tests/runtime/replication.test.luau` runs a generated facade and
//! asserts that a literal default is visible before readiness and that any
//! other initial value reads as `nil`. This file tests what the compiler
//! reports for it, and that every condition of the report is needed.
use mint_core::{
    build::{BuildTarget, build_report},
    diagnostics::Severity,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

const CODE: &str = "MINT1216";

/// A copy of the fixture, so a test can change it.
fn fixture() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/r9-early-read");
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-early-read-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    for name in ["mint.config", "default.project.json"] {
        fs::copy(source.join(name), root.join(name)).unwrap();
    }
    for entry in fs::read_dir(source.join("src")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), root.join("src").join(entry.file_name())).unwrap();
    }
    root
}

/// Replace `from` (which must occur exactly once) by `to` in a source file.
fn edit(root: &Path, file: &str, from: &str, to: &str) {
    let path = root.join("src").join(file);
    let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    assert_eq!(text.matches(from).count(), 1, "{file}: {from:?}");
    fs::write(path, text.replace(from, to)).unwrap();
}

fn configure(root: &Path, line: &str) {
    let path = root.join("mint.config");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(path, format!("{text}{line}\n")).unwrap();
}

/// The `MINT1216` reports of a build as `file:line:column`, with whether the
/// build succeeded.
fn reports(root: &Path) -> (Vec<String>, bool) {
    let (found, built) = match build_report(root, BuildTarget::Roblox) {
        Ok(report) => (report.warnings, true),
        Err(errors) => (errors.0, false),
    };
    let mut rows = found
        .iter()
        .filter(|d| d.code == CODE)
        .map(|d| {
            let file = Path::new(&d.file)
                .strip_prefix(root.join("src"))
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| d.file.clone());
            // A warning unless the level was raised.
            assert_eq!(d.severity == Severity::Error, !built, "{d}");
            format!("{file}:{}:{}", d.span.line, d.span.column)
        })
        .collect::<Vec<_>>();
    rows.sort();
    (rows, built)
}

/// What the unchanged fixture reports.
const BASELINE: [&str; 3] = ["Hud.mint:20:13", "Hud.mint:8:11", "Summary.mint:3:35"];

#[test]
fn the_fixture_reports_the_three_unguarded_reads_and_nothing_else() {
    let root = fixture();
    let report = build_report(&root, BuildTarget::Roblox).expect("the fixture builds");
    // Only this lint fires in the fixture, so the list is the whole output.
    let all = report.warnings.iter().map(|d| d.code).collect::<Vec<_>>();
    assert_eq!(all, [CODE; 3], "{:?}", report.warnings);
    assert_eq!(reports(&root), (BASELINE.map(String::from).to_vec(), true));
}

#[test]
fn the_report_names_the_field_its_type_and_possible_causes_and_no_fix() {
    let root = fixture();
    let report = build_report(&root, BuildTarget::Roblox).unwrap();
    let hud = report
        .warnings
        .iter()
        .find(|d| d.span.line == 8)
        .expect("Hud.mint:8");
    assert_eq!(
        hud.message,
        "'ScoreBoard.startedAt' is nil on a client until ScoreBoard is ready, although its type is 'number'"
    );
    // The span is the whole `ScoreBoard.startedAt`.
    assert_eq!(hud.span.end - hud.span.start, "ScoreBoard.startedAt".len());
    assert_eq!(hud.certainty, mint_core::diagnostics::Certainty::Possible);
    assert_eq!(hud.fix, "");
    assert_eq!(hud.causes.len(), 2);
    let text = hud.to_string();
    assert!(
        text.contains("= possible causes (Mint cannot tell which applies; check each):"),
        "{text}"
    );
    assert!(!text.contains("help"), "{text}");
    let names = report
        .warnings
        .iter()
        .find(|d| d.span.line == 20)
        .expect("Hud.mint:20");
    assert!(
        names.message.ends_with("although its type is '{ string }'"),
        "{}",
        names.message
    );
}

/// Each condition of the lint, removed in turn: the report it caused goes
/// away, and only that one.
#[test]
fn every_condition_is_needed() {
    let without = |gone: &[&str]| {
        BASELINE
            .iter()
            .filter(|row| !gone.contains(row))
            .map(|row| row.to_string())
            .collect::<Vec<_>>()
    };

    // The initial value is a literal: the client facade has it from the start.
    let root = fixture();
    edit(
        &root,
        "ScoreBoard.mint",
        "startedAt: number = os.time()",
        "startedAt: number = 0",
    );
    assert_eq!(
        reports(&root).0,
        without(&["Hud.mint:8:11", "Summary.mint:3:35"])
    );

    // The initial value is a member of a shared enum: also copied.
    let root = fixture();
    edit(
        &root,
        "ScoreBoard.mint",
        "names: { string } = {}",
        "names: Phase = Phase.Playing",
    );
    edit(
        &root,
        "ScoreBoard.mint",
        "    table.insert(names, name)\n    replicate(names)\n",
        "",
    );
    edit(&root, "Hud.mint", "return #ScoreBoard.names", "return 0");
    edit(
        &root,
        "Hud.mint",
        "print(#ScoreBoard.names, ScoreBoard.startedAt)",
        "print(ScoreBoard.names, ScoreBoard.startedAt)",
    );
    edit(
        &root,
        "Hud.mint",
        "shown = #ScoreBoard.names",
        "print(ScoreBoard.names)",
    );
    assert_eq!(reports(&root).0, without(&["Hud.mint:20:13"]));

    // The type says the value may be nil: luau-lsp takes over from there.
    let root = fixture();
    edit(
        &root,
        "ScoreBoard.mint",
        "startedAt: number = os.time()",
        "startedAt: number? = os.time()",
    );
    edit(&root, "Judge.mint", "ScoreBoard.startedAt", "0");
    assert_eq!(
        reports(&root).0,
        without(&["Hud.mint:8:11", "Summary.mint:3:35"])
    );

    // The reader runs on the server only, where the name is the System.
    let root = fixture();
    edit(
        &root,
        "Summary.mint",
        "className Summary",
        "@server\nclassName Summary",
    );
    assert_eq!(reports(&root).0, without(&["Summary.mint:3:35"]));

    // The name is a local of the body, not the System.
    let root = fixture();
    edit(
        &root,
        "Hud.mint",
        "    print(ScoreBoard.startedAt + 1)\n",
        "    local ScoreBoard = { startedAt = 1 }\n    print(ScoreBoard.startedAt + 1)\n",
    );
    // The local hides the System for the rest of that body; the report in
    // the other method stays, one line further down.
    assert_eq!(
        reports(&root).0,
        ["Hud.mint:21:13", "Summary.mint:3:35"].map(String::from)
    );
}

/// The other direction: a read the fixture guards is reported as soon as the
/// guard is gone.
#[test]
fn removing_a_guard_brings_the_report_back() {
    let with = |extra: &[&str]| {
        let mut rows = BASELINE.map(String::from).to_vec();
        rows.extend(extra.iter().map(|row| row.to_string()));
        rows.sort();
        rows
    };

    // `onReady(function() ... end)` becomes a plain block.
    let root = fixture();
    edit(&root, "Hud.mint", "ScoreBoard.onReady(function()", "do");
    edit(
        &root,
        "Hud.mint",
        "ScoreBoard.startedAt)\n    end)",
        "ScoreBoard.startedAt)\n    end",
    );
    assert_eq!(
        reports(&root).0,
        with(&["Hud.mint:10:16", "Hud.mint:10:34"])
    );

    // The early return no longer returns.
    let root = fixture();
    edit(
        &root,
        "Hud.mint",
        "    if not ScoreBoard.isReady() then\n        return\n    end\n",
        "    if not ScoreBoard.isReady() then\n        print(1)\n    end\n",
    );
    assert_eq!(reports(&root).0, with(&["Hud.mint:17:14"]));

    // The loop waits for something else.
    let root = fixture();
    edit(
        &root,
        "Hud.mint",
        "while not ScoreBoard.isReady() do",
        "while not shown do",
    );
    assert_eq!(reports(&root).0, with(&["Hud.mint:26:12"]));

    // `if isReady()` becomes `if true`.
    let root = fixture();
    edit(
        &root,
        "Summary.mint",
        "if ScoreBoard.isReady() then",
        "if true then",
    );
    assert_eq!(reports(&root).0, with(&["Summary.mint:7:39"]));
}

#[test]
fn the_lint_follows_the_levels_and_an_inline_allow() {
    for setting in [
        "lint.replicated-read-before-ready = allow",
        "lint.MINT1216 = allow",
        "lint.type = allow",
        // Certainty `possible`: the relaxed preset turns it off.
        "lints = relaxed",
    ] {
        let root = fixture();
        configure(&root, setting);
        assert_eq!(reports(&root), (Vec::new(), true), "{setting}");
    }

    // The strict preset never makes a lint that may be a false alarm an error.
    let root = fixture();
    configure(&root, "lints = strict");
    assert_eq!(reports(&root), (BASELINE.map(String::from).to_vec(), true));

    // `deny` does: the same three places, as errors, and the build fails.
    let root = fixture();
    configure(&root, "lint.replicated-read-before-ready = deny");
    assert_eq!(reports(&root), (BASELINE.map(String::from).to_vec(), false));

    // An inline allow with a reason covers its line only.
    let root = fixture();
    edit(
        &root,
        "Hud.mint",
        "print(ScoreBoard.startedAt + 1)",
        "print(ScoreBoard.startedAt + 1) -- mint:allow(replicated-read-before-ready, \"called after the join screen\")",
    );
    assert_eq!(
        reports(&root).0,
        ["Hud.mint:20:13", "Summary.mint:3:35"].map(String::from)
    );
}
