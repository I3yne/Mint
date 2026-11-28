//! Lint levels through the real `mint` binary (Round 5 M5): exit codes, the
//! `mint lints` listing, and the lint fields of the JSON output. The level
//! rules themselves are tested case by case in `mint-core/tests/lints.rs`.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const CONFIG: &str = "src = src\nout = out\nproject = default.project.json\ncache = .mint\ndefaultSide = shared\nbootstrap = false\n";
const PROJECT: &str = r#"{"name":"L","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;
const HERO: &str = "className Hero\nvar hp: number = 1\nfunc _init()\n    task.wait()\nend\n";

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn project(extra_config: &str, hero: &str) -> Project {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-lints-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), format!("{CONFIG}{extra_config}")).unwrap();
    fs::write(root.join("default.project.json"), PROJECT).unwrap();
    fs::write(root.join("src/Hero.mint"), hero).unwrap();
    Project(root)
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

#[test]
fn a_warning_passes_the_build_and_a_denied_lint_fails_it_with_exit_1() {
    let dir = project("", HERO);
    let warned = mint(&["build", "."], &dir.0);
    let stderr = text(&warned.stderr);
    assert_eq!(warned.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains("MINT0420"), "{stderr}");
    assert!(
        stderr.contains("lint `lifecycle::yield-in-init` is `warn` (the default)"),
        "{stderr}"
    );
    assert!(dir.0.join("out/shared/Hero.luau").is_file());

    let dir = project("lint.yield-in-init = deny\n", HERO);
    let denied = mint(&["build", "."], &dir.0);
    let stderr = text(&denied.stderr);
    assert_eq!(denied.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains(
            "lint `lifecycle::yield-in-init` is `deny` (`lint.yield-in-init` in mint.config)"
        ),
        "{stderr}"
    );
    assert!(!dir.0.join("out/shared/Hero.luau").exists());

    let dir = project("lint.yield-in-init = allow\n", HERO);
    let allowed = mint(&["build", "."], &dir.0);
    assert_eq!(allowed.status.code(), Some(0));
    assert_eq!(text(&allowed.stderr), "", "an allowed lint prints nothing");
}

#[test]
fn check_json_names_the_lint_and_the_setting_behind_an_error() {
    let dir = project("lint.lifecycle = deny\n", HERO);
    let output = mint(&["check", ".", "--message-format", "json"], &dir.0);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(document["schema_version"], 2);
    let diagnostics = document["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1, "{document}");
    let found = &diagnostics[0];
    assert_eq!(found["code"], "MINT0420");
    assert_eq!(found["severity"], "error");
    assert_eq!(
        (found["line"].as_u64(), found["column"].as_u64()),
        (Some(4), Some(5))
    );
    assert_eq!(
        found["lint"],
        serde_json::json!({"name": "yield-in-init", "category": "lifecycle"})
    );
    assert_eq!(
        found["notes"],
        serde_json::json!([
            "lint `lifecycle::yield-in-init` is `deny` (`lint.lifecycle` in mint.config)"
        ])
    );

    // A hard error has no `lint` field.
    let dir = project("", "className Hero\nfunc Go()\n    local x = = 1\nend\n");
    let output = mint(&["check", ".", "--message-format", "json"], &dir.0);
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(document["diagnostics"][0]["code"], "MINT0301");
    assert!(document["diagnostics"][0].get("lint").is_none());
    assert!(document["diagnostics"][0].get("notes").is_none());
}

#[test]
fn mint_lints_lists_levels_for_the_project_and_defaults_elsewhere() {
    let dir = project(
        "lints = strict\nlint.lifecycle = forbid\nlint.MINT0410 = allow\n",
        HERO,
    );
    let output = mint(&["lints", "."], &dir.0);
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(stdout.starts_with("Lint levels for this project (mint.config).\nPreset: strict\n"));
    for line in [
        "  forbid MINT0420  yield-in-init  [compile; `lint.lifecycle` in mint.config]\n",
        "  allow  MINT0410  uninitialized-field  [compile; `lint.MINT0410` in mint.config]\n",
        "  deny   MINT1101  remote-default-limit  [compile; `lints = strict` in mint.config]\n",
        "  warn   MINT0711  yield-in-frame-handler  [compile; the default]\n",
    ] {
        assert!(stdout.contains(line), "missing {line:?} in\n{stdout}");
    }
    // The project directory may be given as an argument.
    let elsewhere = mint(
        &["lints", dir.0.to_str().unwrap()],
        &mint_core::paths::canonical(&std::env::temp_dir()).unwrap(),
    );
    assert_eq!(text(&elsewhere.stdout), stdout);

    // Outside a project: the defaults, said plainly.
    let empty = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-lints-cli-empty-{}", std::process::id()));
    fs::create_dir_all(&empty).unwrap();
    let output = mint(&["lints"], &empty);
    let defaults = text(&output.stdout);
    fs::remove_dir_all(&empty).unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(defaults.starts_with(
        "Lint levels by default (no mint.config in this directory).\nPreset: default\n"
    ));
    assert!(defaults.contains("  warn   MINT0420  yield-in-init  [compile; the default]\n"));

    let json = mint(&["lints", ".", "--message-format", "json"], &dir.0);
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let init = value["lints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|lint| lint["code"] == "MINT0420")
        .unwrap();
    assert_eq!(
        (init["level"].as_str(), init["default"].as_str()),
        (Some("forbid"), Some("warn"))
    );
}

#[test]
fn mint_lints_reports_a_bad_lint_setting_and_rejects_bad_arguments() {
    let dir = project("lint.netwrok = deny\n", HERO);
    let output = mint(&["lints", "."], &dir.0);
    let stderr = text(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(text(&output.stdout), "");
    assert!(stderr.contains("MINT0005"), "{stderr}");
    assert!(
        stderr.contains("unknown lint or lint category 'netwrok'"),
        "{stderr}"
    );
    assert!(stderr.contains("did you mean 'network'?"), "{stderr}");
    // The build reports the same thing.
    let build = mint(&["build", "."], &dir.0);
    assert_eq!(build.status.code(), Some(1));
    assert!(text(&build.stderr).contains("did you mean 'network'?"));

    for arguments in [
        &["lints", "--bogus"][..],
        &["lints", ".", "extra"],
        &["lints", "--message-format", "xml"],
    ] {
        let output = mint(arguments, &dir.0);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert!(
            text(&output.stderr).contains("usage: mint lints"),
            "{arguments:?}"
        );
    }
}

/// The `type` category holds Mint-only lints. Luau type checking is luau-lsp's
/// job; `analyzerFlags` only forwards Luau flags to it.
#[cfg(unix)]
#[test]
fn analyzer_flags_are_forwarded_to_luau_lsp_unchanged_and_in_order() {
    use std::os::unix::fs::PermissionsExt;
    let run = |extra: &str| {
        let dir = project(
            &format!("analyzer = bin/luau-lsp\n{extra}"),
            "className Hero\nvar hp: number = 1\n",
        );
        let bin = dir.0.join("bin");
        fs::create_dir(&bin).unwrap();
        for (name, script) in [
            ("rojo", "#!/bin/sh\necho '{}'\n".to_owned()),
            (
                "luau-lsp",
                format!(
                    "#!/bin/sh\nfor arg do printf '%s\\n' \"$arg\"; done > '{}'\nexit 0\n",
                    dir.0.join("args.txt").display()
                ),
            ),
        ] {
            let path = bin.join(name);
            fs::write(&path, script).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .args(["check", "."])
            .current_dir(&dir.0)
            .env("PATH", &bin)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let arguments = fs::read_to_string(dir.0.join("args.txt")).unwrap();
        arguments
            .lines()
            .filter(|line| line.starts_with("--flag"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        run("analyzerFlags = LuauSolverV2=true, LuauTypeInferRecursionLimit=300\n"),
        vec![
            "--flag:LuauSolverV2=true",
            "--flag:LuauTypeInferRecursionLimit=300"
        ]
    );
    // Negative control: without the key, Mint sets no flag of its own.
    assert_eq!(run(""), Vec::<String>::new());
}

/// `typeStrict = true` hands luau-lsp a base `.luaurc` that says strict.
/// Mint adds no check of its own (D123, D161): the stand-in records what it
/// was given, and the file's content at the time of the call.
#[cfg(unix)]
#[test]
fn type_strict_hands_luau_lsp_a_base_luaurc_and_removes_it_afterwards() {
    use std::os::unix::fs::PermissionsExt;
    let run = |extra: &str| {
        let dir = project(
            &format!("analyzer = bin/luau-lsp\n{extra}"),
            "className Hero\nvar hp: number = 1\n",
        );
        let bin = dir.0.join("bin");
        fs::create_dir(&bin).unwrap();
        let args = dir.0.join("args.txt");
        let seen = dir.0.join("seen.luaurc");
        for (name, script) in [
            ("rojo", "#!/bin/sh\necho '{}'\n".to_owned()),
            (
                "luau-lsp",
                format!(
                    "#!/bin/sh\nfor arg do printf '%s\\n' \"$arg\"; done > '{args}'\nwhile [ $# -gt 0 ]; do if [ \"$1\" = --base-luaurc ]; then while IFS= read -r line; do printf '%s\\n' \"$line\"; done < \"$2\" > '{seen}'; fi; shift; done\nexit 0\n",
                    args = args.display(),
                    seen = seen.display()
                ),
            ),
        ] {
            let path = bin.join(name);
            fs::write(&path, script).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .args(["check", "."])
            .current_dir(&dir.0)
            .env("PATH", &bin)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let arguments: Vec<String> = fs::read_to_string(&args)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        let base = arguments
            .iter()
            .position(|argument| argument == "--base-luaurc")
            .map(|at| PathBuf::from(&arguments[at + 1]));
        (base, fs::read_to_string(&seen).ok())
    };
    let (base, seen) = run("typeStrict = true\n");
    let base = base.expect("--base-luaurc and a path");
    let seen = seen.expect("the stand-in read the file");
    let parsed: serde_json::Value = serde_json::from_str(&seen).expect("JSON");
    assert_eq!(parsed, serde_json::json!({"languageMode": "strict"}));
    assert!(!base.exists(), "the temporary file is removed: {base:?}");
    // Negative controls: off, and absent.
    assert_eq!(run("typeStrict = false\n"), (None, None));
    assert_eq!(run(""), (None, None));
}
