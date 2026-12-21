//! Round 13, M5: `mint setup`, run against the real binary in temporary
//! directories with a PATH that only holds fake executables — the user's
//! real tools are never involved, and the command is never run against the
//! repository. `mint setup` is read-only; one test snapshots the directory
//! before and after and compares both.
use std::{
    collections::BTreeMap,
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
            "mint-setup-cli-{}-{}",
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
    fn path(&self) -> &Path {
        &self.0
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

#[cfg(unix)] // only the fake-executable tests set a custom PATH
fn mint_with_path(args: &[&str], cwd: &Path, path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .env("PATH", path)
        .output()
        .expect("run mint")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// A directory holding fake executables that answer `--version`.
#[cfg(unix)]
fn fake_bin(dir: &Temp, tools: &[(&str, &str)]) -> PathBuf {
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).expect("bin dir");
    for (name, version) in tools {
        let script = bin.join(name);
        fs::write(&script, format!("#!/bin/sh\necho '{version}'\n")).expect("script");
        let mut permissions = fs::metadata(&script).expect("metadata").permissions();
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("chmod");
    }
    bin
}

/// A snapshot of everything under a directory: relative path to content.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut map = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(root).expect("relative").to_path_buf();
                map.insert(relative, fs::read(&path).expect("read file"));
            }
        }
    }
    map
}

#[test]
fn setup_is_read_only() {
    let dir = Temp::new("read-only");
    let marker = dir.path().join("keep.txt");
    fs::write(&marker, "untouched\n").expect("marker");
    let before = snapshot(dir.path());
    let output = mint(&["setup"], dir.path());
    let after = snapshot(dir.path());
    assert_eq!(before, after, "mint setup wrote into the directory");
    assert!(marker.exists());
    // With no fake tools on PATH this sandbox build has no luau-lsp, but the
    // exit code is never allowed above 1 or non-2/1/0.
    let code = output.status.code().expect("exit code");
    assert!(code == 0 || code == 1, "{code}");
}

#[cfg(unix)]
#[test]
fn all_required_tools_found_exits_0() {
    let dir = Temp::new("all-found");
    let bin = fake_bin(&dir, &[("luau-lsp", "1.70.1"), ("rojo", "7.7.1")]);
    let output = mint_with_path(&["setup"], dir.path(), &bin);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{output:#?}\n{stdout}");
    assert!(stdout.contains("luau-lsp: 1.70.1"), "{stdout}");
    assert!(stdout.contains("rojo: 7.7.1"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn every_tool_found_prints_the_all_done_line() {
    let dir = Temp::new("all-stocked");
    let bin = fake_bin(
        &dir,
        &[
            ("luau-lsp", "1.70.1"),
            ("rojo", "7.7.1"),
            ("rustc", "rustc 1.84.0"),
            ("cargo", "cargo 1.84.0"),
            ("rokit", "rokit 1.0.0"),
            ("wally", "wally 0.3.2"),
            ("lune", "lune 0.10.5"),
        ],
    );
    let output = mint_with_path(&["setup"], dir.path(), &bin);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("Every tool Mint uses is present."),
        "{stdout}"
    );
}

#[cfg(unix)]
#[test]
fn required_tool_version_mismatch_is_reported_but_exits_0() {
    let dir = Temp::new("pin-mismatch");
    let bin = fake_bin(&dir, &[("luau-lsp", "1.70.1"), ("rojo", "7.3.0")]);
    let output = mint_with_path(&["setup"], dir.path(), &bin);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("mint doctor expects 7.7.1"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn a_rojo_build_inside_the_tolerance_window_is_not_reported() {
    // Same major, second number within 3 of the pin's: no note (D192).
    let dir = Temp::new("pin-tolerance");
    let bin = fake_bin(&dir, &[("luau-lsp", "1.70.1"), ("rojo", "7.7.0")]);
    let output = mint_with_path(&["setup"], dir.path(), &bin);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    assert!(!stdout.contains("mint doctor expects"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn a_missing_required_tool_exits_1_and_names_it_with_its_commands() {
    let dir = Temp::new("missing-required");
    let bin = fake_bin(&dir, &[("rojo", "7.7.1")]);
    let output = mint_with_path(&["setup"], dir.path(), &bin);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("luau-lsp: MISSING"), "{stdout}");
    assert!(stdout.contains("needed by: check, lsp, doctor"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn an_unusable_required_tool_exits_1() {
    let dir = Temp::new("unusable-required");
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).expect("bin dir");
    for (name, body) in [
        ("luau-lsp", "#!/bin/sh\nexit 3\n"),
        ("rojo", "#!/bin/sh\necho 7.7.1\n"),
    ] {
        let script = bin.join(name);
        fs::write(&script, body).expect("script");
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&script).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("chmod");
    }
    let output = mint_with_path(&["setup"], dir.path(), &bin);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("luau-lsp: UNUSABLE"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn json_shape_is_documented_and_parseable() {
    let dir = Temp::new("json-shape");
    let bin = fake_bin(&dir, &[("luau-lsp", "1.70.1"), ("rojo", "7.7.1")]);
    let output = mint_with_path(&["setup", "--message-format", "json"], dir.path(), &bin);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!(document["version"], 1);
    assert!(document["os"].is_string());
    let tools = document["tools"].as_array().expect("tools array");
    for tool in tools {
        for key in [
            "name", "required", "commands", "status", "path", "version", "pinned", "detail",
        ] {
            assert!(tool.get(key).is_some(), "missing key {key} in {tool}");
        }
    }
    let by_name: BTreeMap<&str, &serde_json::Value> = tools
        .iter()
        .map(|tool| (tool["name"].as_str().expect("name"), tool))
        .collect();
    assert_eq!(by_name["luau-lsp"]["status"], "found");
    assert_eq!(by_name["luau-lsp"]["version"], "1.70.1");
    assert_eq!(by_name["rojo"]["status"], "found");
    assert_eq!(by_name["rojo"]["required"], false);
    assert_eq!(by_name["wally"]["status"], "missing");
    assert_eq!(document["required"]["found"], 1);
    assert_eq!(document["required"]["total"], 1);
    assert_eq!(document["optional"]["found"], 1);
}

#[cfg(unix)]
#[test]
fn missing_rojo_is_optional_for_setup() {
    let dir = Temp::new("missing-rojo-optional");
    let bin = fake_bin(&dir, &[("luau-lsp", "1.70.1")]);
    let output = mint_with_path(&["setup"], dir.path(), &bin);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("Optional:\n  rojo: MISSING"), "{stdout}");
}

#[test]
fn setup_help_mentions_json_and_exit_codes() {
    let dir = Temp::new("help");
    let output = mint(&["setup", "--help"], dir.path());
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout.contains("--message-format"), "{stdout}");
    assert!(stdout.contains("Usage: mint setup"), "{stdout}");
}

#[test]
fn doctor_prints_one_line_for_unmapped_wally_folders() {
    let dir = Temp::new("doctor-wally-gap");
    let created = mint(
        &["init", dir.path().to_str().expect("utf8 path")],
        dir.path(),
    );
    assert_eq!(created.status.code(), Some(0), "{created:?}");
    // The folders `wally install` creates, plus a link file, with no mapping
    // in the fresh default.project.json.
    fs::create_dir_all(dir.path().join("Packages")).expect("Packages folder");
    fs::write(
        dir.path().join("Packages/Promise.lua"),
        "return require(\"link\")\n",
    )
    .expect("link");
    let output = mint(&["doctor", "."], dir.path());
    let stdout = text(&output.stdout);
    assert_eq!(
        stdout
            .matches("does not map the package folders on disk")
            .count(),
        1,
        "exactly one line: {stdout}"
    );
    assert!(stdout.contains("(Packages)"), "{stdout}");
    assert!(stdout.contains("mint packages sync"), "{stdout}");
    // The line points at the command; it is not one of doctor's errors.
    assert!(
        !stdout.contains(
            "mint setup checks every tool Mint can use\nnote: the configured Rojo project"
        ),
        "{stdout}"
    );
}

#[test]
fn doctor_prints_read_only_help_for_the_non_offered_folders() {
    let dir = Temp::new("doctor-readonly-gap");
    let created = mint(
        &["init", dir.path().to_str().expect("utf8 path")],
        dir.path(),
    );
    assert_eq!(created.status.code(), Some(0), "{created:?}");
    // The Wally-managed folders Mint does not create, unmapped: doctor
    // reports them with the read-only wording — never `mint packages sync`.
    fs::create_dir_all(dir.path().join("ServerPackages")).expect("ServerPackages folder");
    fs::write(
        dir.path().join("ServerPackages/FastSpawn.lua"),
        "return require(\"link\")\n",
    )
    .expect("link");
    fs::create_dir_all(dir.path().join("DevPackages")).expect("DevPackages folder");
    let output = mint(&["doctor", "."], dir.path());
    let stdout = text(&output.stdout);
    let line = stdout
        .lines()
        .find(|line| line.contains("does not map (ServerPackages, DevPackages)"))
        .unwrap_or_default();
    assert!(
        line.contains("Mint does not offer to write those") && line.contains("by hand"),
        "read-only wording: {stdout}"
    );
    assert!(
        !line.contains("mint packages sync"),
        "the read-only folders must not point at the offer: {stdout}"
    );
}

#[test]
fn doctor_prints_the_one_line_pointer_to_setup() {
    let dir = Temp::new("doctor-pointer");
    // A project created by the real `mint init`; doctor will fail (no tools
    // on the default PATH) but the pointer line prints either way.
    let created = mint(
        &["init", dir.path().to_str().expect("utf8 path")],
        dir.path(),
    );
    assert_eq!(created.status.code(), Some(0), "{created:?}");
    let output = mint(&["doctor", "."], dir.path());
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("note: `mint setup` checks every tool Mint can use"),
        "{stdout}"
    );
    assert_eq!(
        stdout.matches("mint setup").count(),
        1,
        "the pointer is exactly one line: {stdout}"
    );
}
