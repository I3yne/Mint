//! The path-display convention is only worth having if nothing bypasses it.
//!
//! These are source-level tests, which is unusual. They exist because the bug they
//! guard is invisible on Linux: `fs::canonicalize` returns a `\\?\` verbatim path
//! only on Windows, so a new call site added on a Linux machine looks correct and
//! ships a regression that only the owner's Windows machine can see. A grep-style
//! test is the only check that runs everywhere and fails at the moment the call is
//! written rather than at the moment someone builds on Windows.

use std::fs;
use std::path::{Path, PathBuf};

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file under a crate's `src/`, including nested modules.
fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display())) {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every crate's `src/` tree in this workspace.
fn workspace_sources() -> Vec<PathBuf> {
    // `CARGO_MANIFEST_DIR` is `crates/mint-core`, so the crates live one level up.
    let crates_dir = crate_root().join("..");
    let mut sources = Vec::new();
    let mut crates = Vec::new();
    for entry in fs::read_dir(&crates_dir).expect("crates dir") {
        let path = entry.expect("entry").path();
        if path.join("Cargo.toml").is_file() && path.join("src").is_dir() {
            crates.push(path);
        }
    }
    assert!(
        crates.len() >= 2,
        "expected mint-core and mint-cli, found {crates:?}"
    );
    for krate in crates {
        rust_sources(&krate.join("src"), &mut sources);
    }
    sources
}

#[test]
fn nothing_calls_canonicalize_directly() {
    // `std::fs::canonicalize` hands back a `\\?\C:\...` path on Windows, and every
    // caller that then displays it, stores it in a diagnostic, a source map, the IR
    // or a cache path, or compares it to a path a user typed, gets that prefix. The
    // one legitimate user is `paths::canonical`, which strips it.
    let mut offenders = Vec::new();
    for source in workspace_sources() {
        if source.ends_with("paths.rs") {
            continue;
        }
        let text = fs::read_to_string(&source).expect("read source");
        // Comments explain the rule and are allowed to name the function; code is
        // not. Dropping comment lines keeps the guard from failing on its own docs.
        let code_lines: Vec<(usize, &str)> = text
            .lines()
            .enumerate()
            .filter(|(_, line)| {
                let trimmed = line.trim_start();
                !trimmed.starts_with("//") && !trimmed.starts_with("//!")
            })
            .collect();
        for (index, line) in code_lines {
            if line.contains("fs::canonicalize") {
                offenders.push(format!(
                    "{}:{}: {}",
                    source.display(),
                    index + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "use `mint_core::paths::canonical` instead of `fs::canonicalize` (D082):\n{}",
        offenders.join("\n")
    );
}

#[test]
fn every_crate_that_displays_paths_uses_the_helper() {
    // `Path::display()` is fine for an `io::Error` message about a path the user
    // just typed, but it is not the convention for a path that came out of
    // `canonicalize`. This checks the three crates that do the latter.
    let core = crate_root().join("src");
    let mut sources = Vec::new();
    rust_sources(&core, &mut sources);
    let diagnostics = fs::read_to_string(core.join("diagnostics.rs")).expect("diagnostics.rs");
    assert!(
        diagnostics.contains("crate::paths::display_path"),
        "Diagnostic::file must be born through `paths::display_path`"
    );
    let parser = fs::read_to_string(core.join("parser.rs")).expect("parser.rs");
    assert!(
        parser.contains("crate::paths::display_path"),
        "`schema.file` must be born through `paths::display_path`"
    );
    let cli = crate_root().join("../mint-cli/src");
    let main = fs::read_to_string(cli.join("main.rs")).expect("main.rs");
    assert!(
        main.contains("paths::display_path"),
        "`mint map` and `mint build` must print through `paths::display_path`"
    );
}

#[test]
fn a_diagnostic_about_a_verbatim_path_shows_a_clean_one() {
    // The symptom the owner hit: `fs::canonicalize` yields `\\?\C:\...` on Windows
    // and the prefix reached the diagnostic. This drives a real diagnostic with a
    // verbatim file path and asserts on what it prints, so the rule is checked at
    // its destination rather than only in the helper.
    use mint_core::diagnostics::{Diagnostic, Span};
    let path = r"\\?\C:\Users\w\proj\src\Enemy.mint";
    let source = "var hp := 1\n";
    let diagnostic = Diagnostic::error(
        "MINT0311",
        path,
        source,
        Span {
            start: 4,
            end: 6,
            line: 1,
            column: 5,
        },
        "message",
        "fix",
    );
    assert_eq!(
        diagnostic.file, r"C:\Users\w\proj\src\Enemy.mint",
        "the verbatim prefix must not reach Diagnostic::file"
    );
    // `Display` prints the stored file, so it must be clean too.
    let rendered = diagnostic.to_string();
    assert!(
        !rendered.contains(r"\\?\"),
        "no verbatim prefix in rendered output: {rendered}"
    );
    assert!(
        rendered.contains(r"C:\Users\w\proj\src\Enemy.mint"),
        "the path is still there, just clean: {rendered}"
    );
}

#[test]
fn a_diagnostic_path_never_mixes_separators() {
    use mint_core::diagnostics::{Diagnostic, Span};
    // A Windows root joined with a config literal is exactly this shape.
    let path = r"C:\proj\src/Warrior.mint";
    let diagnostic = Diagnostic::error(
        "MINT0311",
        path,
        "x",
        Span {
            start: 0,
            end: 1,
            line: 1,
            column: 1,
        },
        "message",
        "fix",
    );
    // On Linux the input is not rewritten (`\` is a legal filename character), so
    // this only pins the Windows form. The `#[cfg]` keeps the assertion honest on
    // both hosts instead of asserting a rewrite that does not happen there.
    #[cfg(windows)]
    assert_eq!(diagnostic.file, r"C:\proj\src\Warrior.mint");
    #[cfg(not(windows))]
    assert_eq!(diagnostic.file, path);
    // The prefix rule holds everywhere regardless of platform.
    assert!(!diagnostic.file.contains(r"\\?\"));
}
