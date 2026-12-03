//! Round 13 follow-up, item 1: the owner's regression — a fresh `mint init`
//! project with a Wally-style `Packages/` tree, `mint packages sync` having
//! run, and one class declaring `package Promise` used to fail `mint check`
//! with `MINT0602` ("Packages/Promise.lua is not mapped by the Rojo project"),
//! because `mint init`'s `default.project.json` maps only the output folders.
//!
//! This test is the failing-first regression for that report. It is ignored
//! by default (it needs real `rojo` and `luau-lsp`); `scripts/check-all.sh`
//! runs it:
//!
//! ```sh
//! cargo test -p mint-cli --test packages_rojo_mapping -- --ignored --nocapture
//! ```
//!
//! It reproduces the owner's failure **before** any mapping exists, asserts
//! the exact remedy the diagnostic now prints, and asserts the check passes
//! once that mapping is in place (the developer's or, after item 3, the
//! offered write).
mod support;

use std::fs;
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
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// A fresh `mint init` project with a hand-made Wally layout for one shared
/// package (`Promise`, the Wally README's own example; the fixture is not the
/// real package), `mint packages sync` having written `mint-packages.json`,
/// and one class declaring `package Promise`.
fn fresh_wally_project(tag: &str) -> TempProject {
    let project = TempProject::empty(tag);
    let output = mint(&project.0, &["init"]);
    assert!(
        output.status.success(),
        "mint init: {}",
        text(&output.stderr)
    );
    // The Wally install layout, read from the installer source (see
    // docs/PACKAGES_SPIKE.md P1 and tests/fixtures/packages): the realm folder
    // under the project root, `<Realm>/_Index/<scope>_<name>@<version>/<name>/`
    // for the contents, `<Realm>/<Alias>.lua` as a root link.
    fs::write(
        project.0.join("wally.toml"),
        "[package]\nname = \"example/mint-item-1\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n",
    )
    .expect("wally.toml");
    fs::create_dir_all(
        project
            .0
            .join("Packages/_Index/evaera_promise@2.0.1/promise"),
    )
    .expect("package contents");
    fs::write(
        project.0.join("Packages/Promise.lua"),
        "return require(script.Parent._Index[\"evaera_promise@2.0.1\"].promise)\n",
    )
    .expect("link file");
    fs::write(
        project.0.join("Packages/_Index/evaera_promise@2.0.1/promise/init.luau"),
        "--!strict\n-- Hand-made stand-in; not the real package.\nlocal Promise = {}\nPromise.__index = Promise\n\nfunction Promise.resolve(value: number): number\n\treturn value\nend\n\nreturn Promise\n",
    )
    .expect("package body");
    let output = mint(&project.0, &["packages", "sync"]);
    assert!(
        output.status.success(),
        "mint packages sync: {}\n{}",
        text(&output.stdout),
        text(&output.stderr)
    );
    assert!(
        project.0.join("mint-packages.json").is_file(),
        "sync writes the mapping file"
    );
    project.write(
        "src/PromiseUser.mint",
        "--!strict\nclassName PromiseUser\npackage Promise\n\nfunc Resolve(value: number): number\n    return Promise.resolve(value)\nend\n",
    );
    project
}

/// Before the mapping exists: `mint check` fails with MINT0602 naming the
/// unmapped package module, and the diagnostic prints the exact JSON snippet
/// for the configured Rojo project plus the command that offers to write it.
#[test]
#[ignore = "needs luau-lsp and rojo"]
fn check_fails_with_the_snippet_until_the_rojo_mapping_exists() {
    let project = fresh_wally_project("unmapped");
    let output = mint(&project.0, &["check", "."]);
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("MINT0602"), "{stderr}");
    assert!(stderr.contains("Promise.lua"), "{stderr}");
    // The exact snippet, the parent it belongs under, the file it belongs in,
    // and the command that offers to write it (never written silently).
    assert!(
        stderr.contains("\"Packages\": { \"$path\": \"Packages\" }"),
        "{stderr}"
    );
    assert!(stderr.contains("ReplicatedStorage"), "{stderr}");
    assert!(stderr.contains("default.project.json"), "{stderr}");
    assert!(stderr.contains("mint packages sync"), "{stderr}");
}

/// And once the mapping the diagnostic printed is in the configured Rojo
/// project, the same project passes its own `mint check`.
#[test]
#[ignore = "needs luau-lsp and rojo"]
fn check_passes_once_the_rojo_mapping_exists() {
    let project = fresh_wally_project("mapped");
    let project_file = project.0.join("default.project.json");
    let text_json = fs::read_to_string(&project_file).expect("project file");
    let patched = text_json.replace(
        "\"ReplicatedStorage\": { \"MintShared\": { \"$path\": \"out/shared\" } },",
        "\"ReplicatedStorage\": { \"MintShared\": { \"$path\": \"out/shared\" }, \"Packages\": { \"$path\": \"Packages\" } },",
    );
    assert_ne!(patched, text_json, "the scaffold layout changed");
    fs::write(&project_file, patched).expect("project file");
    let output = mint(&project.0, &["check", "."]);
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
}
