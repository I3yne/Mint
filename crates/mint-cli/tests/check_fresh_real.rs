//! Round 10, M2 and M3: a project made by the real `mint init`, checked by the
//! real `mint check` with the real luau-lsp. Ignored by default (CI has no
//! luau-lsp); `scripts/check-all.sh` runs it:
//!
//! ```sh
//! cargo test -p mint-cli --test check_fresh_real -- --ignored --nocapture
//! ```
//!
//! It needs luau-lsp (`MINT_SNIPPET_LUAU_LSP`, else `tools/luau-lsp`, else
//! the one on `PATH`) and `rojo` (in `tools/` or on `PATH`). The project uses
//! the definitions `mint init` copies, as a user's project does.
mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::TempProject;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn program(name: &str, variable: &str) -> PathBuf {
    let mut path = vec![repository().join("tools")];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::var_os(variable)
        .map(PathBuf::from)
        .or_else(|| {
            path.iter()
                .map(|directory| directory.join(name))
                .find(|candidate| candidate.is_file())
        })
        .unwrap_or_else(|| panic!("FAIL: no {name} in tools/ or on PATH; set {variable}"))
}

/// `mint <args>` in `root`, with luau-lsp and rojo first on `PATH`: a project
/// of `mint init` names its analyzer as `luau-lsp`.
fn mint(root: &Path, args: &[&str]) -> Output {
    let mut path = vec![
        program("luau-lsp", "MINT_SNIPPET_LUAU_LSP")
            .parent()
            .expect("a folder")
            .to_owned(),
        program("rojo", "MINT_SNIPPET_ROJO")
            .parent()
            .expect("a folder")
            .to_owned(),
    ];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(args)
        .current_dir(root)
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("NO_COLOR", "1")
        .output()
        .expect("mint runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A directory in which the real `mint init` ran.
fn fresh(tag: &str) -> TempProject {
    let project = TempProject::empty(tag);
    let output = mint(&project.0, &["init"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    project
}

fn document(root: &Path, extra: &[&str]) -> (Option<i32>, serde_json::Value) {
    let mut args = vec!["check", ".", "--message-format", "json"];
    args.extend(extra);
    let output = mint(root, &args);
    let stdout = text(&output.stdout);
    let value = serde_json::from_str(&stdout)
        .unwrap_or_else(|error| panic!("JSON ({error}): {stdout}\n{}", text(&output.stderr)));
    (output.status.code(), value)
}

/// The item of the docs-site round: `mint check --deny-warnings` exited 1 on
/// a project nobody had touched, because of the vendored SignalPlus.
#[test]
#[ignore = "needs luau-lsp and rojo"]
fn a_fresh_project_passes_check_with_deny_warnings() {
    let project = fresh("fresh-deny");
    let output = mint(&project.0, &["check", ".", "--deny-warnings"]);
    let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
    assert_eq!(output.status.code(), Some(0), "{stdout}\n{stderr}");
    assert_eq!(stdout, "Mint check passed.\n");
    // One line says what is not reported, and why.
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(
        stderr.starts_with("note: 15 known type errors in the unmodified vendored SignalPlus ("),
        "{stderr}"
    );
    assert!(
        stderr.contains("SignalPlus.luau) are not reported; see decisions D018 and D021"),
        "{stderr}"
    );

    // The same without the flag, and in JSON: no diagnostic, the count apart.
    let plain = mint(&project.0, &["check", "."]);
    assert_eq!(plain.status.code(), Some(0));
    assert_eq!(text(&plain.stderr), stderr);
    let (code, value) = document(&project.0, &["--deny-warnings"]);
    assert_eq!(code, Some(0), "{value}");
    assert_eq!(
        value["diagnostics"].as_array().map(Vec::len),
        Some(0),
        "{value}"
    );
    assert_eq!(value["known_vendor"][0]["library"], "SignalPlus", "{value}");
    assert_eq!(value["known_vendor"][0]["count"], 15, "{value}");
}

/// Negative control: a warning in the author's own code is still a warning,
/// and `--deny-warnings` still fails on it. One from Mint (the lint
/// `yield-in-init`), one from luau-lsp (an unused local).
#[test]
#[ignore = "needs luau-lsp and rojo"]
fn a_real_warning_in_user_code_still_fails_deny_warnings() {
    for (tag, source, code) in [
        (
            "fresh-lint",
            "--!strict\nclassName Slow\n\nfunc _init()\n    task.wait(1)\nend\n",
            "MINT0420",
        ),
        (
            "fresh-luau",
            "--!strict\nclassName Sloppy\n\nfunc Run()\n    local unused = 1\nend\n",
            "Luau.LocalUnused",
        ),
    ] {
        let project = fresh(tag);
        project.write("Extra.mint", source);
        let (code_plain, value) = document(&project.0, &[]);
        let list = value["diagnostics"].as_array().expect("a list").clone();
        assert_eq!(list.len(), 1, "{tag}: {value}");
        assert_eq!(list[0]["code"], code, "{tag}: {value}");
        assert_eq!(list[0]["severity"], "warning", "{tag}: {value}");
        assert!(
            list[0]["file"]
                .as_str()
                .unwrap_or("")
                .ends_with("Extra.mint"),
            "{tag}: {value}"
        );
        // Without the flag a warning does not fail; with it, it does.
        assert_eq!(code_plain, Some(0), "{tag}: {value}");
        let (code_deny, _) = document(&project.0, &["--deny-warnings"]);
        assert_eq!(code_deny, Some(1), "{tag}");
        // The vendored findings are still named apart, not mixed in.
        assert_eq!(value["known_vendor"][0]["count"], 15, "{tag}: {value}");
    }
}

/// M3 (D177): the file is gone, `mint check` builds first, so it is back and
/// the check reports what it reported before: 15 known findings, which is the
/// strict count (without the file and without `typeStrict` it is 5).
#[test]
#[ignore = "needs luau-lsp and rojo"]
fn check_reports_the_same_after_out_luaurc_was_deleted() {
    let project = fresh("fresh-luaurc");
    let (code, before) = document(&project.0, &[]);
    assert_eq!(code, Some(0), "{before}");
    assert_eq!(before["known_vendor"][0]["count"], 15, "{before}");
    std::fs::remove_dir_all(project.0.join("out")).unwrap();
    let (code, after) = document(&project.0, &["--deny-warnings"]);
    assert_eq!(code, Some(0), "{after}");
    assert_eq!(after, before);
    assert_eq!(
        std::fs::read_to_string(project.0.join("out/.luaurc")).unwrap(),
        "{\"languageMode\":\"strict\"}\n"
    );

    // Negative control: this is what the file and the key are for. With
    // strict mode switched off and no file, luau-lsp finds less.
    let config = std::fs::read_to_string(project.0.join("mint.config")).unwrap();
    std::fs::write(
        project.0.join("mint.config"),
        config.replace("typeStrict = true", "typeStrict = false"),
    )
    .unwrap();
    std::fs::remove_file(project.0.join("out/.luaurc")).unwrap();
    let (code, loose) = document(&project.0, &[]);
    assert_eq!(code, Some(0), "{loose}");
    assert_eq!(loose["known_vendor"][0]["count"], 5, "{loose}");
    assert!(!project.0.join("out/.luaurc").exists());
}
