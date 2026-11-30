//! Round 11, M1: characterization tests. They pin the behaviour of the
//! command line as it is today (D180, `docs/CLI_BEHAVIOUR_BEFORE.md`), for
//! every command and for every invocation the callers in `docs/` rely on.
//! They run the real binary in temporary directories; nothing here runs in
//! the repository or in the home directory.
//!
//! Round 11 M2 flipped three assertions (the `mint init --help` bug,
//! `mint help`, and the bare-invocation output); the edits are marked in
//! place. Every other assertion must keep holding through the round.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn workspace() -> PathBuf {
    mint_core::paths::canonical(&std::env::temp_dir())
        .expect("temp dir")
        .join(format!(
            "mint-cli-characterization-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
}

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let root = workspace().join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp dir");
        Temp(root)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mint(args: &[&str], cwd: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .output()
        .expect("run mint")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn init(dir: &Temp, name: &str) -> PathBuf {
    let output = mint(&["init", name], &dir.0);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    dir.0.join(name)
}

#[test]
fn version_prints_the_exact_name_and_version() {
    let dir = Temp::new("version");
    for args in [&["--version"][..], &["-V"][..]] {
        let output = mint(args, &dir.0);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            text(&output.stdout),
            format!("Mint {}\n", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(text(&output.stderr), "");
    }
}

#[test]
fn a_bare_mint_prints_the_overview_to_stderr_and_an_unknown_word_fails() {
    // flipped in M2 (section 3, rules 1, 4 and 7): a bare `mint` prints the
    // grouped overview to standard error and exits with the usage-error code;
    // an unknown word names itself and exits with the same code.
    let dir = Temp::new("unknown");
    let bare = mint(&[], &dir.0);
    assert_eq!(bare.status.code(), Some(2));
    assert_eq!(text(&bare.stdout), "");
    let overview = text(&bare.stderr);
    assert!(overview.contains("Usage: mint"), "{overview}");
    assert!(overview.contains("mint help"), "{overview}");
    let output = mint(&["--definitely-not-a-command"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert!(
        text(&output.stderr).contains("unknown command `--definitely-not-a-command`"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn an_unknown_flag_never_becomes_a_path_for_build() {
    let dir = Temp::new("unknown-flag-build");
    // today and after Round 11 M2: a `-`-prefixed word is never a path.
    let output = mint(&["build", "--definitely-not-a-dir"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert!(
        text(&output.stderr).contains("mint build"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn lsp_with_a_bogus_argument_is_an_empty_stdout_usage_error() {
    let dir = Temp::new("lsp-bogus");
    // the pin in lsp_session.rs, from the outside: nothing but protocol
    // bytes may ever reach stdout, and the failure is a usage error.
    let output = mint(&["lsp", "--bogus"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert!(
        text(&output.stderr).contains("mint lsp"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn mint_help_prints_the_overview_with_exit_0() {
    // flipped in M2 (section 3, rule 2): `mint help` is the overview.
    let dir = Temp::new("help-now");
    let output = mint(&["help"], &dir.0);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stderr), "");
    let stdout = text(&output.stdout);
    assert!(stdout.contains("Usage: mint"), "{stdout}");
    assert!(stdout.contains("--help"), "{stdout}");
}

#[test]
fn init_help_prints_help_and_creates_nothing() {
    // flipped in M2 (section 3, rules 3 and 6): `-`-prefixed words are flags,
    // `--help` asks for help, and the invocation writes nothing.
    let dir = Temp::new("init-help-now");
    let output = mint(&["init", "--help"], &dir.0);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("Usage: mint init"));
    assert_eq!(
        fs::read_dir(&dir.0).expect("list temp dir").count(),
        0,
        "nothing is written"
    );
}

#[test]
fn init_writes_the_project_layout_and_never_overwrites() {
    let dir = Temp::new("init-project");
    let project = init(&dir, "game");
    for expected in [
        "mint.config",
        "default.project.json",
        "src/Hello.mint",
        "out/.luaurc",
        ".gitignore",
        "definitions/globalTypes.d.luau",
    ] {
        assert!(project.join(expected).is_file(), "missing {expected}");
    }
    // A second run refuses and leaves the project untouched.
    let before = fs::read(project.join("src/Hello.mint")).expect("read");
    let output = mint(&["init", "game"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        fs::read(project.join("src/Hello.mint")).expect("read"),
        before
    );
}

#[test]
fn build_a_fresh_project_prints_the_file_list_and_exits_0() {
    let dir = Temp::new("build-fresh");
    let project = init(&dir, "game");
    let output = mint(&["build", "."], &project);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(stdout.contains("Built "), "{stdout}");
    assert!(project.join("out/shared/Hello.luau").is_file());
}

#[test]
fn schema_of_a_fresh_file_is_json_with_the_class() {
    let dir = Temp::new("schema-fresh");
    let project = init(&dir, "game");
    let output = mint(&["schema", "src/Hello.mint"], &project);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("schema is JSON");
    assert_eq!(json["schemaVersion"], 1);
    assert_eq!(json["name"], "Hello");
    assert_eq!(json["className"], "Hello");
}

#[test]
fn lints_json_lists_every_lint_with_the_replica_key() {
    let dir = Temp::new("lints-json");
    let project = init(&dir, "game");
    let output = mint(&["lints", "--message-format", "json"], &project);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("lints JSON");
    let rows = json["lints"].as_array().expect("lints array");
    assert!(!rows.is_empty());
    for row in rows {
        assert!(row["code"].is_string(), "{row}");
        assert!(row["stage"].is_string(), "{row}");
        assert!(row["level"].is_string(), "{row}");
        assert!(row["default"].is_string(), "{row}");
    }
    assert!(
        rows.iter()
            .any(|row| row["stage"] == "runtime" && row["code"] == "MINT2101"),
        "no runtime lint in the listing"
    );
}

#[test]
fn explain_a_runtime_lint_names_release_builds_and_possible_causes() {
    let dir = Temp::new("explain-runtime");
    let output = mint(&["explain", "MINT2101"], &dir.0);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("A release build"), "{stdout}");
    assert!(stdout.contains("Possible causes"), "{stdout}");
    assert!(stdout.contains("category"), "{stdout}");
}

#[test]
fn explain_an_unknown_code_is_a_usage_error() {
    let dir = Temp::new("explain-unknown");
    let output = mint(&["explain", "MINT9999"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert!(
        text(&output.stderr).contains("MINT9999"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn map_a_position_in_generated_code_points_back_to_the_source() {
    let dir = Temp::new("map-source");
    let project = init(&dir, "game");
    let build = mint(&["build", "."], &project);
    assert_eq!(build.status.code(), Some(0), "{}", text(&build.stderr));
    let output = mint(&["map", "out/shared/Hello.luau:5:1"], &project);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.trim_end().ends_with(".mint:5:1"), "{stdout}");
}

#[test]
fn map_a_bad_location_is_a_usage_error() {
    let dir = Temp::new("map-bad");
    let output = mint(&["map", "out/x.luau:not-a-line"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn the_site_contract_init_then_release_build_exits_0() {
    // the shape scripts/site_snippets.py and scripts/site_firstrun.py rely on
    let dir = Temp::new("site-contract");
    let project = init(&dir, "snippet");
    let output = mint(
        &["build", &project.to_string_lossy(), "--mode", "release"],
        &dir.0,
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}
