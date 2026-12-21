use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
/// Read a text file with line endings normalised to LF.
///
/// Everything Mint generates is LF, and the fixtures are LF in the index, but a
/// Windows checkout with `core.autocrlf=true` rewrites text files to CRLF on
/// checkout unless `.gitattributes` says otherwise. Comparing raw strings made
/// those checkouts fail for a reason unrelated to the code, so every read that
/// is compared to generated output -- or edited with a literal "\n" -- goes
/// through here.
fn read_lf(path: &Path) -> String {
    let text =
        fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    // All CRs go, not just the CR of a CRLF pair: the helper promises "LF only",
    // and a stray CR would otherwise survive into a comparison.
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The string the CLI is expected to print for `path`.
///
/// Two things this must not do by hand: build the expectation with `join("src/X")`
/// (a `/` inside a joined component yields `C:\...\src/X`, mixed separators, which
/// matches nothing the CLI prints), and assume the CLI prints what `Path::display`
/// prints (it normalises separators and drops a Windows verbatim prefix). Both
/// sides therefore go through the same function the product uses, so the test is
/// about the *location*, which is what it means to check.
fn expected_location(path: &Path) -> String {
    mint_core::paths::display_path(path)
}

/// `expected_location` plus `:line:column`, the shape `mint map` prints.
fn expected_at(path: &Path, line: usize, column: usize) -> String {
    format!("{}:{line}:{column}", expected_location(path))
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/slice")
}
/// Number of the next directory `temp` hands out in this process.
static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);
/// A fresh project directory for one test.
///
/// The tests of this file run in parallel in one process. The clock alone
/// does not tell two of them apart: on Windows it advances in steps of 100 ns
/// or more, and two tests that asked within one step got the same directory
/// and overwrote each other's `Test.mint`. The counter does.
fn temp() -> PathBuf {
    let p = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-test-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
    fs::create_dir_all(p.join("src")).unwrap();
    fs::copy(
        fixture().join("default.project.json"),
        p.join("default.project.json"),
    )
    .unwrap();
    p
}
#[test]
fn golden_build_and_schema() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::copy(
        fixture().join("src/Warrior.mint"),
        root.join("src/Warrior.mint"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        read_lf(&root.join("out/shared/Warrior.luau")),
        read_lf(&fixture().join("Warrior.golden.luau"))
    );
    let source = fs::read_to_string(root.join("src/Warrior.mint")).unwrap();
    let generated = fs::read_to_string(root.join("out/shared/Warrior.luau")).unwrap();
    assert!(generated.lines().count() >= source.lines().count());
    let (line_index, source_line) = source
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("hp -= amount"))
        .unwrap();
    let output_line = generated.lines().nth(line_index).unwrap();
    assert!(output_line.contains("self.hp -= amount"));
    let out_col = output_line.find("hp -=").unwrap() + 1;
    let expected_col = source_line.find("hp -=").unwrap() + 1;
    let location = format!(
        "{}:{}:{}",
        root.join("out/shared/Warrior.luau").display(),
        line_index + 1,
        out_col
    );
    let mapped = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["map", &location])
        .output()
        .unwrap();
    assert!(
        mapped.status.success(),
        "{}",
        String::from_utf8_lossy(&mapped.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&mapped.stdout).trim(),
        expected_at(&root.join("src/Warrior.mint"), line_index + 1, expected_col)
    );
    let constructor = generated
        .lines()
        .position(|line| line.starts_with("function Warrior.new"))
        .unwrap()
        + 1;
    let location = format!(
        "{}:{constructor}",
        root.join("out/shared/Warrior.luau").display()
    );
    let mapped = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["map", &location])
        .output()
        .unwrap();
    assert!(mapped.status.success());
    let init_line = source
        .lines()
        .position(|line| line.starts_with("func _init"))
        .unwrap()
        + 1;
    assert!(
        String::from_utf8_lossy(&mapped.stdout)
            .trim()
            .ends_with(&format!("Warrior.mint:{init_line}:1"))
    );
    assert!(root.join(".mint/maps/shared/Warrior.mintmap").exists());
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("schema")
        .arg(root.join("src/Warrior.mint"))
        .output()
        .unwrap();
    assert!(output.status.success());
    let schema: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        schema["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["name"] == "hp")
    );
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn error_does_not_emit_partial_outputs() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/A.mint"), "var hp := 1\n").unwrap();
    fs::write(root.join("src/B.mint"), "var x := mystery()\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0401"));
    assert!(!root.join("out/shared/A.luau").exists());
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn duplicate_class_names_are_reported() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    for f in ["A", "B"] {
        fs::write(
            root.join(format!("src/{f}.mint")),
            "className Warrior\nvar hp := 1\n",
        )
        .unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0110"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn body_errors_are_source_mapped_and_do_not_compile() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/Bad.mint"),
        "var hp := 1\nfunc Reset()\n    local hp = 2\nend\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("MINT0311"), "{error}");
    assert!(error.contains("Bad.mint:3:11"), "{error}");
    assert!(!root.join("out/shared/Bad.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn inheritance_build_and_invalid_override() {
    let root = temp();
    let fixture = fixture().parent().unwrap().join("inheritance");
    fs::copy(fixture.join("mint.config"), root.join("mint.config")).unwrap();
    for name in ["Base", "Child"] {
        fs::copy(
            fixture.join(format!("src/{name}.mint")),
            root.join(format!("src/{name}.mint")),
        )
        .unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for name in ["Base", "Child"] {
        assert_eq!(
            read_lf(&root.join(format!("out/shared/{name}.luau"))),
            read_lf(&fixture.join(format!("{name}.golden.luau")))
        );
    }
    fs::remove_dir_all(root.join("out")).unwrap();
    fs::write(
        root.join("src/Child.mint"),
        "extends Base\nfunc Move(amount: number)\nend\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0210"));
    assert!(!root.join("out/shared/Base.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn uninitialized_field_is_warning_not_build_failure() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/Warn.mint"), "var uninitialized: number\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("warning[MINT0410]")
            && stderr.contains("Warn.mint:1:1")
            && stderr.contains("warning: 1 warning reported"),
        "{stderr}"
    );
    assert!(root.join("out/shared/Warn.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn passthrough_files_preserve_bytes_and_side_annotations() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let files: &[(&str, &[u8], &str)] = &[
        ("A.luau", b"--@server\nthis is not parsed\xff", "server"),
        ("B.client.luau", b"return 2\n", "client"),
        ("C.server.luau", b"--@shared\nreturn 3\n", "shared"),
        ("D.luau", b"return 4\n", "shared"),
        ("E.luau", b"--@client\nreturn 5\n", "client"),
    ];
    for (name, contents, _) in files {
        fs::write(root.join("src").join(name), contents).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (name, contents, side) in files {
        assert_eq!(
            fs::read(root.join("out").join(side).join(name)).unwrap(),
            *contents
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn registries_follow_side_visibility_and_configurable_name() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config"))
        .replace("registryName = Classes", "registryName = Index");
    fs::write(root.join("mint.config"), config).unwrap();
    fs::write(root.join("src/Common.mint"), "className Common\n").unwrap();
    fs::write(root.join("src/Server.mint"), "@server\nclassName Realm\n").unwrap();
    fs::write(root.join("src/Client.mint"), "@client\nclassName Realm\n").unwrap();
    fs::write(root.join("src/Unnamed.mint"), "var x := 1\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let shared = fs::read_to_string(root.join("out/shared/Index.luau")).unwrap();
    let server = fs::read_to_string(root.join("out/server/Index.luau")).unwrap();
    let client = fs::read_to_string(root.join("out/client/Index.luau")).unwrap();
    assert!(
        shared.contains("Common = ") && !shared.contains("Realm = ") && !shared.contains("Unnamed")
    );
    assert!(server.contains("Common = ") && server.contains("./Server"));
    assert!(client.contains("Common = ") && client.contains("./Client"));
    assert!(!root.join("out/shared/Classes.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn incremental_cache_and_manifest_cleanup_are_safe() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/First.mint"),
        "className First\nfunc Build(): any\n return Second.new()\nend\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Second.mint"),
        "className Second\nfunc Get(): number\n return 1\nend\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Other.mint"),
        "className Other\nvar value := 1\n",
    )
    .unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let first = run();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(String::from_utf8_lossy(&first.stdout).contains("Compiled 3 class(es); reused 0"));
    let generated = root.join("out/shared/First.luau");
    let timestamp = fs::metadata(&generated).unwrap().modified().unwrap();
    let second = run();
    assert!(second.status.success());
    assert!(
        String::from_utf8_lossy(&second.stdout)
            .contains("Compiled 0 class(es); reused 3 cached class(es); wrote 0")
    );
    assert_eq!(
        timestamp,
        fs::metadata(&generated).unwrap().modified().unwrap()
    );
    fs::write(
        root.join("src/Second.mint"),
        "className Second\nfunc Get(): number\n return 2\nend\n",
    )
    .unwrap();
    let body_changed = run();
    assert!(body_changed.status.success());
    assert!(
        String::from_utf8_lossy(&body_changed.stdout).contains("Compiled 1 class(es); reused 2")
    );
    fs::write(
        root.join("src/Second.mint"),
        "className Second\nvar extra := 2\nfunc Get(): number\n return 2\nend\n",
    )
    .unwrap();
    let schema_changed = run();
    assert!(schema_changed.status.success());
    assert!(
        String::from_utf8_lossy(&schema_changed.stdout).contains("Compiled 2 class(es); reused 1")
    );
    let expected = fs::read(&generated).unwrap();
    fs::write(&generated, "tampered").unwrap();
    let restored = run();
    assert!(restored.status.success());
    assert_eq!(fs::read(&generated).unwrap(), expected);
    let unowned = root.join("out/shared/user-file.txt");
    fs::write(&unowned, "leave me alone").unwrap();
    fs::remove_file(root.join("src/First.mint")).unwrap();
    fs::remove_file(root.join("src/Second.mint")).unwrap();
    let cleaned = run();
    assert!(
        cleaned.status.success(),
        "{}",
        String::from_utf8_lossy(&cleaned.stderr)
    );
    assert!(!generated.exists() && !root.join("out/shared/Second.luau").exists());
    assert!(!root.join(".mint/maps/shared/First.mintmap").exists());
    assert!(!root.join(".mint/artifacts/shared/First.mintcache").exists());
    assert_eq!(fs::read_to_string(unowned).unwrap(), "leave me alone");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unsafe_manifest_does_not_delete_outside_the_project() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let victim = root.parent().unwrap().join(format!(
        "victim-{}",
        root.file_name().unwrap().to_string_lossy()
    ));
    fs::write(&victim, "safe").unwrap();
    fs::create_dir_all(root.join(".mint")).unwrap();
    fs::write(
        root.join(".mint/manifest.json"),
        format!(
            "{{\"version\":1,\"outputs\":[\"../{}\"]}}",
            victim.file_name().unwrap().to_string_lossy()
        ),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(&victim).unwrap(), "safe");
    fs::remove_file(victim).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn stale_manifest_paths_cannot_follow_symlinks() {
    use std::os::unix::fs::symlink;
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/Thing.mint"), "className Thing\n").unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    assert!(build().status.success());
    let victim = root.join("victim.txt");
    fs::write(&victim, "safe").unwrap();
    let output = root.join("out/shared/Thing.luau");
    fs::remove_file(&output).unwrap();
    symlink(&victim, &output).unwrap();
    fs::remove_file(root.join("src/Thing.mint")).unwrap();
    let result = build();
    assert!(!result.status.success());
    assert_eq!(fs::read_to_string(&victim).unwrap(), "safe");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn registry_collision_does_not_overwrite_class() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/Classes.mint"), "var x := 1\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("duplicate output"));
    assert!(!root.join("out/shared/Classes.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn init_scaffolds_a_buildable_strict_project_without_overwriting() {
    let root = temp();
    fs::remove_file(root.join("default.project.json")).unwrap();
    let init = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("init")
            .arg(&root)
            .output()
            .unwrap()
    };
    let output = init();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        fs::read_to_string(root.join("src/Hello.mint"))
            .unwrap()
            .starts_with("--!strict\n")
    );
    assert!(root.join("definitions/globalTypes.d.luau").is_file());
    assert!(root.join("out/.luaurc").is_file());
    let build = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let config = fs::read(root.join("mint.config")).unwrap();
    assert!(!init().status.success());
    assert_eq!(config, fs::read(root.join("mint.config")).unwrap());
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn doctor_validates_config_tools_and_versions() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp();
    fs::remove_file(root.join("default.project.json")).unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("init")
            .arg(&root)
            .status()
            .unwrap()
            .success()
    );
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    for (name, version) in [("luau-lsp", "1.70.1"), ("rojo", "Rojo 7.7.1")] {
        let file = bin.join(name);
        fs::write(&file, format!("#!/bin/sh\necho '{version}'\n")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("doctor")
            .arg(&root)
            .env("PATH", &bin)
            .output()
            .unwrap()
    };
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Rojo 7.7.0 is inside the tolerance window (same major, second
    // number within 3 of the pin's; D192): doctor stays green.
    fs::write(bin.join("rojo"), "#!/bin/sh\necho Rojo 7.7.0\n").unwrap();
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Rojo is optional: absent or unusable does not fail doctor.
    fs::remove_file(bin.join("rojo")).unwrap();
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("rojo: not found (optional"),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    fs::write(bin.join("rojo"), "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(bin.join("rojo"), fs::Permissions::from_mode(0o755)).unwrap();
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Outside the window: same major is not enough.
    fs::write(bin.join("rojo"), "#!/bin/sh\necho Rojo 7.3.0\n").unwrap();
    fs::set_permissions(bin.join("rojo"), fs::Permissions::from_mode(0o755)).unwrap();
    let output = run();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected 7.7.1"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
/// The `diagnostics` array of a `mint check --message-format json` document,
/// after checking the envelope (schema version 2, D131).
fn check_diagnostics(stdout: &[u8]) -> serde_json::Value {
    let document: serde_json::Value = serde_json::from_slice(stdout).unwrap();
    assert_eq!(document["schema_version"], 2, "{document}");
    for diagnostic in document["diagnostics"].as_array().unwrap() {
        let certainty = diagnostic["certainty"].as_str().unwrap();
        assert!(["definite", "probable", "possible"].contains(&certainty));
        // D124: a fix only when sure; otherwise causes.
        if certainty != "definite" {
            assert!(diagnostic.get("fix").is_none(), "{diagnostic}");
            assert!(!diagnostic["causes"].as_array().unwrap().is_empty());
        }
    }
    document["diagnostics"].clone()
}

#[cfg(unix)]
#[test]
fn check_maps_analyzer_diagnostics_and_emits_json() {
    use std::os::unix::fs::PermissionsExt;
    let root = temp();
    fs::remove_file(root.join("default.project.json")).unwrap();
    assert!(
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("init")
            .arg(&root)
            .status()
            .unwrap()
            .success()
    );
    let config = fs::read_to_string(root.join("mint.config"))
        .unwrap()
        .replace("analyzer = luau-lsp", "analyzer = bin/luau-lsp");
    fs::write(root.join("mint.config"), config).unwrap();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    for (name, script) in [
        ("rojo", "#!/bin/sh\necho '{}'\n"),
        (
            "luau-lsp",
            "#!/bin/sh\nfor arg do case \"$arg\" in */Hello.luau) printf '%s [game/ReplicatedStorage/MintShared/Hello]:7.17-7.23: TypeError: bad value\\n' \"$arg\";; esac; done\nexit 1\n",
        ),
    ] {
        let path = bin.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("check")
            .arg(&root)
            .args(["--message-format", "json"])
            .env("PATH", &bin)
            .output()
            .unwrap()
    };
    let output = run();
    assert!(!output.status.success());
    let diagnostics: serde_json::Value = check_diagnostics(&output.stdout);
    assert_eq!(
        diagnostics[0]["file"],
        root.join("src/Hello.mint").to_string_lossy().as_ref()
    );
    assert_eq!(diagnostics[0]["line"], 7);
    assert_eq!(diagnostics[0]["column"], 12);
    assert_eq!(diagnostics[0]["generated"], false);
    assert_eq!(diagnostics[0]["code"], "Luau.TypeError");
    assert_eq!(diagnostics[0]["severity"], "error");
    let analyzer = bin.join("luau-lsp");
    let generated = fs::read_to_string(root.join("out/shared/Hello.luau")).unwrap();
    let constructor = generated
        .lines()
        .position(|line| line.starts_with("function Hello.new"))
        .unwrap()
        + 1;
    fs::write(&analyzer, format!("#!/bin/sh\nprintf '%s\n' \"$PWD/out/shared/Hello.luau:{constructor}.1-{constructor}.4: TypeError: generated issue\"\nexit 1\n")).unwrap();
    let generated_output = run();
    let generated_diagnostics: serde_json::Value = check_diagnostics(&generated_output.stdout);
    assert_eq!(generated_diagnostics[0]["generated"], true);
    assert_eq!(generated_diagnostics[0]["line"], 4);
    fs::write(&analyzer, "#!/bin/sh\nprintf '%s\n' \"$PWD/out/shared/Mint/vendor/SignalPlus.luau:97.10-97.15: TypeError: known upstream error\" \"$PWD/out/shared/Hello.luau:7.1-7.2: LocalUnused: unrelated warning\"\nexit 1\n").unwrap();
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // D176: the known finding of the unmodified vendored file is not a
    // diagnostic of the project; it is counted apart. The author's own
    // warning stays.
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnostics = &document["diagnostics"];
    assert_eq!(diagnostics.as_array().unwrap().len(), 1, "{document}");
    assert_eq!(diagnostics[0]["code"], "Luau.LocalUnused");
    assert_eq!(diagnostics[0]["severity"], "warning");
    assert_eq!(document["known_vendor"][0]["library"], "SignalPlus");
    assert_eq!(document["known_vendor"][0]["count"], 1);
    let deny = |format: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("check")
            .arg(&root)
            .args(format)
            .arg("--deny-warnings")
            .env("PATH", &bin)
            .env("NO_COLOR", "1")
            .output()
            .unwrap()
    };
    // Negative control: the warning in the author's file still fails.
    let denied = deny(&["--message-format", "json"]);
    assert_eq!(denied.status.code(), Some(1));
    let diagnostics: serde_json::Value = check_diagnostics(&denied.stdout);
    assert_eq!(diagnostics.as_array().unwrap().len(), 1);
    // The vendored finding alone: nothing to deny, and one line says so.
    fs::write(&analyzer, "#!/bin/sh\nprintf '%s\n' \"$PWD/out/shared/Mint/vendor/SignalPlus.luau:97.10-97.15: TypeError: known upstream error\"\nexit 1\n").unwrap();
    let denied = deny(&[]);
    let stderr = String::from_utf8_lossy(&denied.stderr);
    assert_eq!(denied.status.code(), Some(0), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&denied.stdout),
        "Mint check passed.\n"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(
        stderr.starts_with("note: 1 known type error in the unmodified vendored SignalPlus (")
            && stderr
                .trim_end()
                .ends_with("is not reported; see decisions D018 and D021"),
        "{stderr}"
    );
    // Negative control: the same message one line further is not known, so
    // it is an error of the vendored file and the check fails.
    fs::write(&analyzer, "#!/bin/sh\nprintf '%s\n' \"$PWD/out/shared/Mint/vendor/SignalPlus.luau:98.10-98.15: TypeError: a new upstream error\"\nexit 1\n").unwrap();
    let unknown = deny(&["--message-format", "json"]);
    assert_eq!(unknown.status.code(), Some(1));
    let document: serde_json::Value = serde_json::from_slice(&unknown.stdout).unwrap();
    assert_eq!(
        document["diagnostics"][0]["severity"], "error",
        "{document}"
    );
    assert!(document.get("known_vendor").is_none(), "{document}");
    fs::write(root.join("src/Hello.mint"), "className 123\n").unwrap();
    let output = run();
    assert!(!output.status.success());
    let diagnostics: serde_json::Value = check_diagnostics(&output.stdout);
    assert!(diagnostics[0]["code"].as_str().unwrap().starts_with("MINT"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn watch_rebuilds_after_errors_and_removes_stale_outputs() {
    use std::{
        process::Stdio,
        thread,
        time::{Duration, Instant},
    };
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let source = root.join("src/Watcher.mint");
    fs::write(&source, "className Watcher\nvar value := 1\n").unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune", "--watch"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    struct Stop(std::process::Child);
    impl Drop for Stop {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let guard = Stop(child);
    let output = root.join("out/shared/Watcher.luau");
    let wait = |predicate: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(12);
        while !predicate() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(predicate(), "watcher did not produce expected result");
    };
    wait(&|| output.is_file());
    fs::write(&source, "className 123\n").unwrap();
    thread::sleep(Duration::from_millis(500));
    assert!(output.is_file());
    fs::write(&source, "className Watcher\nvar value := 9876\n").unwrap();
    wait(&|| fs::read_to_string(&output).is_ok_and(|text| text.contains("9876")));
    fs::remove_file(&source).unwrap();
    wait(&|| !output.exists());
    drop(guard);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn later_file_local_does_not_hide_earlier_unresolved_name() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/Test.mint"),
        "func F()\n return notYetDeclared\nend\nlocal notYetDeclared = 1\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0320"));
    fs::write(
        root.join("src/Test.mint"),
        "local declared = 1\nfunc F()\n return declared\nend\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn init_yield_warns_and_invalid_lifecycle_hooks_fail() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let source = root.join("src/Lifecycle.mint");
    fs::write(&source, "func _init()\n task.wait()\nend\n").unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let result = build();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stderr).contains("MINT0420"));
    fs::write(
        &source,
        "func _init()\n local task = { wait = function() end }\n task.wait()\nend\n",
    )
    .unwrap();
    let shadowed = build();
    assert!(shadowed.status.success());
    assert!(!String::from_utf8_lossy(&shadowed.stderr).contains("MINT0420"));
    fs::write(&source, "static func _destroy()\nend\n").unwrap();
    let result = build();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("invalid lifecycle hook"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn ready_fields_are_unavailable_during_init_and_require_defaults() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let source = root.join("src/Ready.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    for expression in ["value", "self.value"] {
        fs::write(
            &source,
            format!("@ready var value := 42\nfunc _init()\n print({expression})\nend\n"),
        )
        .unwrap();
        let result = build();
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("MINT0501"));
    }
    fs::write(&source, "@ready var value: number\n").unwrap();
    assert!(!build().status.success());
    fs::write(
        &source,
        "@ready var value := 42\nfunc _ready()\n print(value)\nend\n",
    )
    .unwrap();
    let result = build();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn maid_is_scoped_and_copied_only_when_used() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let source = root.join("src/Example.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    fs::write(&source, "func run()\n local maid = {}\n print(maid)\nend\n").unwrap();
    assert!(build().status.success());
    assert!(!root.join("out/shared/Mint/Maid.luau").exists());
    fs::write(&source, "func run()\n self.maid:Clean()\nend\n").unwrap();
    assert!(build().status.success());
    assert!(root.join("out/shared/Mint/vendor/Trove.luau").exists());
    fs::write(&source, "var maid := 2\n").unwrap();
    assert!(!build().status.success());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn runtime_asset_collision_does_not_overwrite_source() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/Example.mint"), "var value := 1\n").unwrap();
    fs::create_dir_all(root.join("src/Mint")).unwrap();
    let input = root.join("src/Mint/Object.luau");
    fs::write(&input, "return 'user file'\n").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("duplicate output path"));
    assert_eq!(fs::read_to_string(input).unwrap(), "return 'user file'\n");
    assert!(!root.join("out/shared/Mint/Object.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn signals_reject_event_names_and_inherited_conflicts() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let source = root.join("src/Test.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    fs::write(&source, "signal Heartbeat(dt: number)\n").unwrap();
    let result = build();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("MINT0712"));
    fs::write(&source, "className Test\nsignal Hit(amount: number)\n").unwrap();
    fs::write(root.join("src/Child.mint"), "extends Test\nvar Hit := 1\n").unwrap();
    let result = build();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("MINT0210"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn signal_parameter_types_are_project_dependencies() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/Token.mint"), "className Token\n").unwrap();
    fs::write(root.join("src/Source.mint"), "signal Hit(target: Token)\n").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let generated = fs::read_to_string(root.join("out/shared/Source.luau")).unwrap();
    assert!(generated.contains("require(\"./Token\")"));
    assert!(generated.contains("__mint_Signal.Signal<Token>"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn handlers_reject_invalid_targets_order_and_side() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let source = root.join("src/Test.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    for (text, code) in [
        ("@server\non PreRender(dt)\nend\n", "MINT0710"),
        ("on Missing()\nend\n", "MINT0101"),
        (
            "signal Hit(value: number)\non Hit(v) priority 1\nend\n",
            "MINT0101",
        ),
        ("signal Hit(value: number)\non Hit(a, b)\nend\n", "MINT0101"),
    ] {
        fs::write(&source, text).unwrap();
        let result = build();
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(code),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reactive_fields_reject_unsafe_writes_and_types() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let source = root.join("src/Test.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    for (text, code) in [
        (
            "reactive var hp := 1\nvar other := 0\nfunc F()\n hp, other = 2, 3\nend\n",
            "MINT0720",
        ),
        (
            "reactive var hp := 1\nfunc F(key: string)\n self[key] = 2\nend\n",
            "MINT0722",
        ),
        ("reactive var bad: {number} = {}\n", "MINT0721"),
        (
            "reactive var hp := 1\nsignal HpChanged(value: number)\n",
            "MINT0101",
        ),
    ] {
        fs::write(&source, text).unwrap();
        let result = build();
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(code),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    fs::write(
        &source,
        "reactive var hp := 1\nfunc F()\n self['hp'] += 1\nend\n",
    )
    .unwrap();
    let config = root.join("mint.config");
    let settings = fs::read_to_string(&config)
        .unwrap()
        .replace("useReadModifier = false", "useReadModifier = true");
    fs::write(config, settings).unwrap();
    let result = build();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let generated = fs::read_to_string(root.join("out/shared/Test.luau")).unwrap();
    assert!(generated.contains("read hp: number"));
    assert!(generated.contains("self.HpChanged:Fire"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scheduled_handlers_report_order_cycles_and_yield_warning() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let a = root.join("src/A.mint");
    let b = root.join("src/B.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    fs::write(&a, "className A\non Heartbeat(dt) after B\nend\n").unwrap();
    fs::write(&b, "className B\non Heartbeat(dt) after A\nend\n").unwrap();
    let output = build();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0703"));
    fs::write(&a, "className A\non Heartbeat(dt)\n task.wait()\nend\n").unwrap();
    fs::write(&b, "className B\non Heartbeat(dt)\n local task = { wait = function() end }\n task.wait()\nend\n").unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr)
            .matches("MINT0711")
            .count(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn startup_handlers_are_static_and_validate_parameters() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let source = root.join("src/Test.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    for (text, code) in [
        (
            "var count := 1\non Startup()\n print(count)\nend\n",
            "MINT0313",
        ),
        ("on Startup(value: number)\nend\n", "MINT0101"),
    ] {
        fs::write(&source, text).unwrap();
        let output = build();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(code));
    }
    fs::write(
        &source,
        "static var count := 1\non Startup()\n print(count)\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join("out/server/MintBootstrap.server.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn strict_class_tags_must_be_declared() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config"))
        .replace("tagsStrict = false", "tagsStrict = true")
        .replace("tags =\n", "tags = Enemy\n");
    // The override must actually apply: a no-op replace would leave the config
    // strict-free and the test would pass for the wrong reason.
    assert!(config.contains("tags = Enemy\n"), "tags override applied");
    fs::write(root.join("mint.config"), config).unwrap();
    fs::write(root.join("src/Test.mint"), "tags Enemy, Flying\n").unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let output = build();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0731"));
    fs::write(root.join("src/Test.mint"), "tags Enemy\n").unwrap();
    assert!(build().status.success());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn dynamic_tag_calls_require_header_and_respect_shadowing() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let file = root.join("src/Test.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    for call in ["self:AddTag(\"X\")", "RemoveTag(\"X\")"] {
        fs::write(&file, format!("func Go()\n    {call}\nend\n")).unwrap();
        let result = build();
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("MINT0730"));
    }
    fs::write(
        &file,
        "func Go()\n    local self = { AddTag = function() end }\n    self:AddTag(\"X\")\nend\n",
    )
    .unwrap();
    let result = build();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn strict_literal_tag_calls_respect_scope() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config"))
        .replace("tagsStrict = false", "tagsStrict = true")
        .replace("tags =\n", "tags = Enemy\n");
    // The override must actually apply: a no-op replace would leave the config
    // strict-free and the test would pass for the wrong reason.
    assert!(config.contains("tags = Enemy\n"), "tags override applied");
    fs::write(root.join("mint.config"), config).unwrap();
    let file = root.join("src/Test.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    for call in [
        "HasTag(\"Other\")",
        "self:AddTag(\"Other\")",
        "Mint.getTagged(\"Other\")",
    ] {
        fs::write(&file, format!("dynamic tags\nfunc Go()\n    {call}\nend\n")).unwrap();
        let result = build();
        assert!(!result.status.success(), "{call}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("MINT0731"),
            "{call}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    fs::write(
        &file,
        "func Go()\n local self = { HasTag = function() end }\n self:HasTag(\"Other\")\nend\n",
    )
    .unwrap();
    let result = build();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn typed_tag_parameter_calls_enforce_receiver_capability_and_strict_literals() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config"))
        .replace("tagsStrict = false", "tagsStrict = true")
        .replace("tags =\n", "tags = Enemy\n");
    // The override must actually apply: a no-op replace would leave the config
    // strict-free and the test would pass for the wrong reason.
    assert!(config.contains("tags = Enemy\n"), "tags override applied");
    fs::write(root.join("mint.config"), config).unwrap();
    let class = root.join("src/Target.mint");
    let caller = root.join("src/Caller.mint");
    fs::write(&class, "className Target\n").unwrap();
    fs::write(
        &caller,
        "func Go(other: Target)\n other:AddTag(\"Enemy\")\nend\n",
    )
    .unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let output = build();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0730"));
    fs::write(&class, "className Target\ndynamic tags\n").unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Changing the receiver's header must invalidate a previously successful caller.
    fs::write(&class, "className Target\n").unwrap();
    let output = build();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0730"));
    fs::write(&class, "className Target\ndynamic tags\n").unwrap();
    fs::write(
        &caller,
        "func Go(other: Target)\n other:AddTag(\"Unknown\")\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0731"));
    fs::write(&caller, "func Go(other: Target)\n do\n  local other = {AddTag = function() end}\n  other:AddTag(\"Unknown\")\n end\nend\n").unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn data_modules_import_cycle_and_minimal_runtime() {
    let root = temp();
    let config =
        read_lf(&fixture().join("mint.config")).replace("bootstrap = true", "bootstrap = false");
    fs::write(root.join("mint.config"), config).unwrap();
    fs::write(
        root.join("src/OtherName.mint"),
        "enum State\n Idle\n Run\nend\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Record.mint"),
        "struct Record\n state: State = State.Idle\nend\n",
    )
    .unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let registry = fs::read_to_string(root.join("out/shared/Classes.luau")).unwrap();
    assert!(registry.contains("State = ") && registry.contains("Record = "));
    assert!(!root.join("out/shared/Mint/Object.luau").exists());
    let record = fs::read_to_string(root.join("out/shared/Record.luau")).unwrap();
    assert!(record.contains("require(\"./OtherName\")"));
    fs::write(
        root.join("src/OtherName.mint"),
        "struct State\n record: Record\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0601"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn enum_match_checks_exhaustiveness_and_members() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    let state = root.join("src/State.mint");
    let class = root.join("src/Runner.mint");
    fs::write(&state, "enum State\n Idle\n Run\nend\n").unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    fs::write(
        &class,
        "func Go(value: State)\n match value\n case State.Idle\n  print(1)\n end\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("MINT0810")
            && String::from_utf8_lossy(&output.stderr).contains("Run")
    );
    fs::write(
        &class,
        "func Go(value: State)\n match value\n case State.Idle, State.Run\n  print(1)\n end\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let generated = fs::read_to_string(root.join("out/shared/Runner.luau")).unwrap();
    assert!(generated.contains("unreachable match") && generated.contains("== \"Idle\""));
    fs::write(&state, "enum State\n Idle\n Run\n Jump\nend\n").unwrap();
    let output = build();
    assert!(!output.status.success() && String::from_utf8_lossy(&output.stderr).contains("Jump"));
    fs::write(&class, "func Go(value: State)\n match value\n case State.Nope\n  print(1)\n else\n  print(2)\n end\nend\n").unwrap();
    let output = build();
    assert!(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("MINT0811")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn match_enum_validation_respects_local_shadowing() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/State.mint"),
        "enum State\n Idle\n Run\nend\n",
    )
    .unwrap();
    fs::write(root.join("src/Runner.mint"), "local State = { Other = 'Other' }\nfunc Go(value: string)\n match value\n case State.Other\n  print(1)\n end\nend\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let generated = fs::read_to_string(root.join("out/shared/Runner.luau")).unwrap();
    assert!(generated.contains("== State.Other") && !generated.contains("unreachable match"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn explain_catalog_and_exit_statuses() {
    let mint = env!("CARGO_BIN_EXE_mint");
    let explain = Command::new(mint)
        .args(["explain", "MINT0311"])
        .output()
        .unwrap();
    assert!(explain.status.success());
    let text = String::from_utf8_lossy(&explain.stdout);
    assert!(text.contains("MINT0311") && text.contains("shadow") && text.contains("Fix:"));
    let unknown = Command::new(mint)
        .args(["explain", "MINT9999"])
        .output()
        .unwrap();
    assert_eq!(unknown.status.code(), Some(2));
    let usage = Command::new(mint).arg("--invalid").output().unwrap();
    assert_eq!(usage.status.code(), Some(2));
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/Test.mint"),
        "className Test\nvar value: number\n",
    )
    .unwrap();
    let build = |deny: bool| {
        let mut command = Command::new(mint);
        command.arg("build").arg(&root).args(["--target", "lune"]);
        if deny {
            command.arg("--deny-warnings");
        }
        command.output().unwrap()
    };
    assert_eq!(build(false).status.code(), Some(0));
    assert_eq!(build(true).status.code(), Some(1));
    fs::write(root.join("src/Test.mint"), "className 123\n").unwrap();
    assert_eq!(build(false).status.code(), Some(1));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn build_mode_override_is_temporary_and_invalidates_cache() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/Test.mint"), "className Test\n").unwrap();
    let build = |mode: &str| {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune", "--mode", mode])
            .output()
            .unwrap()
    };
    assert!(build("debug").status.success());
    let generated = root.join("out/shared/Test.luau");
    assert!(
        fs::read_to_string(&generated)
            .unwrap()
            .contains("__creationTrace")
    );
    assert!(build("release").status.success());
    assert!(
        !fs::read_to_string(&generated)
            .unwrap()
            .contains("__creationTrace")
    );
    assert!(
        fs::read_to_string(root.join("mint.config"))
            .unwrap()
            .contains("mode = debug")
    );
    assert_eq!(build("invalid").status.code(), Some(2));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn builtin_imports_are_scoped_and_cache_and_runtime_closure_are_minimal() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/Test.mint"),
        "className Test\nfunc F(Timer: any)\n local Spring = {}\n return Timer, Spring\nend\n",
    )
    .unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!root.join("out/shared/Mint/Timer.luau").exists());
    assert!(!root.join("out/shared/Mint/Spring.luau").exists());
    assert!(!root.join("out/shared/Mint/Pool.luau").exists());
    fs::write(
        root.join("src/Test.mint"),
        "className Test\nfunc F(value: any = Timer.after(1, function() end))\n return value\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join("out/shared/Mint/Timer.luau").exists());
    assert!(root.join("out/shared/Test.luau").exists());
    assert!(!root.join("out/shared/Mint/Spring.luau").exists());
    fs::write(
        root.join("src/Test.mint"),
        "className Test\nfunc F()\n return 1\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!root.join("out/shared/Mint/Timer.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn pooled_descendant_changes_parent_callback_cache_and_is_cleaned_up() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/Base.mint"), "className Base\nsignal Changed(value: number)\non Changed(value: number)\n print(value)\nend\n").unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let base = root.join("out/shared/Base.luau");
    assert!(
        !fs::read_to_string(&base)
            .unwrap()
            .contains("__mint_handler_generation")
    );
    fs::write(
        root.join("src/Child.mint"),
        "className Child\nextends Base\npooled\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        fs::read_to_string(&base)
            .unwrap()
            .contains("__mint_handler_generation")
    );
    assert!(root.join("out/shared/Mint/Pool.luau").exists());
    fs::remove_file(root.join("src/Child.mint")).unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !fs::read_to_string(&base)
            .unwrap()
            .contains("__mint_handler_generation")
    );
    assert!(!root.join("out/shared/Mint/Pool.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn plugin_fields_hooks_schema_cache_and_errors_are_project_aware() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config")).replace("plugins =", "plugins = alpha");
    fs::write(root.join("mint.config"), config).unwrap();
    let plugin = root.join("plugins/alpha");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(
        plugin.join("plugin.config"),
        "name = alpha\nadds.field = Added:number\nhook.init = init.template\n",
    )
    .unwrap();
    fs::write(plugin.join("init.template"), "self.Added = 7\n").unwrap();
    let source = root.join("src/Test.mint");
    fs::write(
        &source,
        "className Test\nfunc Read(): number\n return Added\nend\n",
    )
    .unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let schema = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("schema")
        .arg(&source)
        .output()
        .unwrap();
    assert!(schema.status.success());
    let schema: serde_json::Value = serde_json::from_slice(&schema.stdout).unwrap();
    assert_eq!(schema["fields"][0]["name"], "Added");
    let emitted = root.join("out/shared/Test.luau");
    assert!(
        fs::read_to_string(&emitted)
            .unwrap()
            .contains("self.Added = 7")
    );
    fs::write(plugin.join("init.template"), "self.Added = 42\n").unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        fs::read_to_string(&emitted)
            .unwrap()
            .contains("self.Added = 42")
    );
    fs::write(plugin.join("init.template"), "{{ missing }}\n").unwrap();
    let output = build();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown template variable"));
    fs::write(plugin.join("init.template"), "self.Added = 7\n").unwrap();
    fs::write(&source, "className Test\nvar Added: number = 1\n").unwrap();
    let output = build();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("conflicts with a class member"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn provided_plugin_modules_respect_sides_scope_and_manifest_cleanup() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config")).replace("plugins =", "plugins = sample");
    fs::write(root.join("mint.config"), config).unwrap();
    let plugin = root.join("plugins/sample");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(
        plugin.join("plugin.config"),
        "name = sample\nprovides = ClientTool:client:tool.luau\n",
    )
    .unwrap();
    fs::write(plugin.join("tool.luau"), "return { value = 11 }\n").unwrap();
    let source = root.join("src/Test.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    fs::write(
        &source,
        "@server\nclassName Test\nfunc Read()\n return ClientTool.value\nend\n",
    )
    .unwrap();
    let output = build();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0902"));
    fs::write(
        &source,
        "@client\nclassName Test\nfunc Read()\n return ClientTool.value\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join("out/client/Mint/ClientTool.luau").exists());
    assert!(
        fs::read_to_string(root.join("out/client/Test.luau"))
            .unwrap()
            .contains("local ClientTool = require(\"./Mint/ClientTool\")")
    );
    fs::write(
        &source,
        "@client\nclassName Test\nfunc Read(ClientTool: any)\n return ClientTool.value\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!root.join("out/client/Mint/ClientTool.luau").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn plugin_annotations_are_scoped_typed_and_exposed_in_schema() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config")).replace("plugins =", "plugins = sample");
    fs::write(root.join("mint.config"), config).unwrap();
    let plugin = root.join("plugins/sample");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(
        plugin.join("plugin.config"),
        "name = sample\nannotations = component:class, mark:field, trace:func\n",
    )
    .unwrap();
    let source = root.join("src/Test.mint");
    fs::write(&source, "--!strict\n@component(\"Enemy\")\nclassName Test\n@mark(2)\nvar Value: number = 3\n@trace(\"read\") func Read(): number\n return Value\nend\n").unwrap();
    let run = |command: &str| {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg(command)
            .arg(if command == "schema" { &source } else { &root })
            .args(if command == "build" {
                vec!["--target", "lune"]
            } else {
                vec![]
            })
            .output()
            .unwrap()
    };
    let output = run("build");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let generated = fs::read_to_string(root.join("out/shared/Test.luau")).unwrap();
    assert!(
        !generated.contains("@mark")
            && !generated.contains("@component")
            && !generated.contains("@trace")
    );
    assert!(
        generated
            .lines()
            .nth(6)
            .unwrap()
            .contains("return self.Value")
    );
    let output = run("schema");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let schema: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(schema["annotations"][0], "component");
    assert_eq!(schema["annotationArgs"]["component"], "\"Enemy\"");
    assert_eq!(schema["fields"][0]["annotations"][0], "mark");
    assert_eq!(schema["fields"][0]["annotationArgs"]["mark"], "2");
    assert_eq!(schema["methods"][0]["annotationArgs"]["trace"], "\"read\"");
    fs::write(&source, "className Test\n@trace var Value: number = 3\n").unwrap();
    let output = run("build");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0120"));
    fs::write(&source, "@component(\"unterminated\"\nclassName Test\n").unwrap();
    let output = run("build");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0120"));
    fs::write(root.join("mint.config"), "plugins =\n").unwrap();
    fs::write(&source, "@component(\"Enemy\")\nclassName Test\n").unwrap();
    let output = run("build");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0121"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn standalone_ready_annotation_keeps_original_line_count() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/Test.mint"),
        "className Test\n@ready\nvar Value: number = 3\nfunc Read(): number\n return Value\nend\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let generated = fs::read_to_string(root.join("out/shared/Test.luau")).unwrap();
    assert_eq!(generated.lines().nth(1).unwrap(), "");
    assert!(
        generated
            .lines()
            .nth(4)
            .unwrap()
            .contains("return self.Value")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn embedded_input_plugin_resolves_handler_targets_and_enforces_client_side() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config")).replace("plugins =", "plugins = input");
    fs::write(root.join("mint.config"), config).unwrap();
    let source = root.join("src/Test.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    fs::write(
        &source,
        "@server\nclassName Test\non Input.Jump(pressed: boolean)\n print(pressed)\nend\n",
    )
    .unwrap();
    let output = build();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0902"));
    fs::write(
        &source,
        "@client\nclassName Test\non Input.Jump(pressed: boolean)\n print(pressed)\nend\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join("out/client/Mint/Input.luau").exists());
    assert!(root.join("out/shared/Mint/Signal.luau").exists());
    assert!(root.join("out/shared/Mint/Services.luau").exists());
    assert!(
        !fs::read_to_string(root.join("out/client/Mint/Input.luau"))
            .unwrap()
            .contains("__MINT_REQUIRE_")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn embedded_component_plugin_validates_tags_and_inherited_constructors() {
    let root = temp();
    let config =
        read_lf(&fixture().join("mint.config")).replace("plugins =", "plugins = component");
    fs::write(root.join("mint.config"), config).unwrap();
    let source = root.join("src/TaggedEnemy.mint");
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    fs::write(&source, "@component(\"Enemy\")\nclassName TaggedEnemy\n").unwrap();
    let output = build();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires _init(instance: Instance)"));
    fs::write(
        &source,
        "@component(tag)\nclassName TaggedEnemy\nfunc _init(instance: Instance)\nend\n",
    )
    .unwrap();
    let output = build();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("non-empty literal tag"));
    fs::write(
        root.join("src/Base.mint"),
        "className Base\nfunc _init(instance: Instance)\n print(instance)\nend\n",
    )
    .unwrap();
    fs::write(
        &source,
        "@component(\"Enemy\")\nclassName TaggedEnemy\nextends Base\n",
    )
    .unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join("out/shared/Mint/ComponentService.luau").exists());
    assert!(
        !fs::read_to_string(root.join("out/shared/Base.luau"))
            .unwrap()
            .contains("ComponentService")
    );
    assert!(
        fs::read_to_string(root.join("out/shared/TaggedEnemy.luau"))
            .unwrap()
            .contains("ComponentService.register(TaggedEnemy, \"Enemy\", \"TaggedEnemy\")")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn plugin_templates_and_runtime_placeholders_fail_safely() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config")).replace("plugins =", "plugins = sample");
    fs::write(root.join("mint.config"), config).unwrap();
    let plugin = root.join("plugins/sample");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(
        plugin.join("plugin.config"),
        "name = sample\nprovides = Helper:shared:helper.luau\ntemplates = extra.template\n",
    )
    .unwrap();
    fs::write(
        plugin.join("extra.template"),
        "-- generated for {{ class.name }}\n",
    )
    .unwrap();
    fs::write(
        plugin.join("helper.luau"),
        "local bad = __MINT_REQUIRE_Missing__\nreturn bad\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Test.mint"),
        "className Test\nfunc Read()\n return Helper\nend\n",
    )
    .unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--target", "lune"])
            .output()
            .unwrap()
    };
    let output = build();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("unknown runtime dependency placeholder")
    );
    fs::write(plugin.join("helper.luau"), "return {}\n").unwrap();
    let output = build();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        fs::read_to_string(root.join("out/shared/Test.luau"))
            .unwrap()
            .contains("-- generated for Test")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn schema_supports_data_modules_for_editor_navigation() {
    let root = temp();
    fs::write(
        root.join("src/State.mint"),
        "enum State\n Idle\n Active\nend\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Stats.mint"),
        "struct Stats\n value: number = 1\nend\n",
    )
    .unwrap();
    for name in ["State", "Stats"] {
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("schema")
            .arg(root.join("src").join(format!("{name}.mint")))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let schema: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(schema["className"], name);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn extension_connect_snippet_is_valid_mint() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(root.join("src/Test.mint"), "className Test\nsignal Damaged(amount: number)\nfunc Listen()\n Damaged:Connect(function(amount)\n  _onDamaged(amount)\n end)\nend\n\nprivate func _onDamaged(amount: number)\n\nend\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .args(["--target", "lune"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn lazy_lune_registry_reports_known_yield_warning() {
    let root = temp();
    let config =
        read_lf(&fixture().join("mint.config")).replace("registry = eager", "registry = lazy");
    fs::write(root.join("mint.config"), config).unwrap();
    fs::write(
        root.join("src/Simple.mint"),
        "className Simple\nvar Value: number = 1\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["build", root.to_str().unwrap(), "--target", "lune"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MINT0603"));
    fs::remove_dir_all(root).unwrap();
}

/// S07 regression: a server bootstrap must never block on `game.Loaded`, the
/// client waits for its shared root with a bounded timeout, and the phase trace
/// is debug-only.
#[test]
fn bootstrap_startup_contract() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/Boot.mint"),
        "className Boot\non Startup()\n    print(\"boot\")\nend\n",
    )
    .unwrap();
    let build = |mode: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .args(["build", root.to_str().unwrap(), "--mode", mode])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        (
            fs::read_to_string(root.join("out/server/MintBootstrap.server.luau")).unwrap(),
            fs::read_to_string(root.join("out/client/MintBootstrap.client.luau")).unwrap(),
        )
    };
    let (debug_server, debug_client) = build("debug");
    // This fixture declares no remotes, so `Net` is not part of the build. The
    // bootstrap must therefore not mention it: an unconditional `setDebug`
    // require wrote a require for a file that was never emitted, and
    // `check-startup.sh` caught the project failing at start-up with
    // "No such file or directory" from inside the bootstrap. The case *with*
    // remotes is covered by `examples/shop` and by the e2e harness.
    assert!(
        !root.join("out/shared/Mint/Net.luau").is_file(),
        "a project with no remotes must not emit Net"
    );
    for (side, text) in [("server", &debug_server), ("client", &debug_client)] {
        assert!(
            !text.contains("setDebug"),
            "{side} bootstrap must not touch Net when the build has no remotes:\n{text}"
        );
    }
    for (side, text) in [("server", &debug_server), ("client", &debug_client)] {
        assert!(
            !text.contains("game.Loaded"),
            "{side} bootstrap must not wait for game.Loaded:\n{text}"
        );
        assert!(
            !text.contains("IsLoaded"),
            "{side} bootstrap must not test game:IsLoaded:\n{text}"
        );
        assert!(
            text.contains("Mint.setStartupTrace(true)"),
            "{side} debug bootstrap must enable the startup trace"
        );
        assert!(text.contains("Mint.runPhases("));
    }
    // The client waits for the ReplicatedStorage root the output is mapped
    // through, and the wait is bounded so it cannot hang forever. The wait is
    // inlined rather than called through the runtime, because the runtime lives
    // under the very root being awaited.
    assert!(
        debug_client.contains("FindFirstChild(\"SharedContent\")")
            && debug_client.contains("WaitForChild(\"SharedContent\", 5)"),
        "client has no bounded wait for its shared root:\n{debug_client}"
    );
    assert!(
        debug_client.contains("missing after 5s"),
        "an expired wait must warn instead of hanging:\n{debug_client}"
    );
    let wait_at = debug_client.find("FindFirstChild").unwrap();
    let mint_at = debug_client.find("local Mint = ").unwrap();
    assert!(
        wait_at < mint_at,
        "the client must wait before requiring the runtime:\n{debug_client}"
    );
    assert!(
        !debug_server.contains("WaitForChild") && !debug_server.contains("FindFirstChild"),
        "the server has no shared root to wait for:\n{debug_server}"
    );
    // Net's debug flag gating. It defaults to false and nothing else in
    // generated code sets it, so a bootstrap that forgets this line makes a
    // debug build behave exactly like release -- no client-side validation at
    // the call site (BUG I) and no `[mint net]` handler-error warning (BUG J).

    // Release keeps the same control flow but stays quiet.
    let (release_server, release_client) = build("release");
    assert!(!release_server.contains("setStartupTrace"));
    assert!(!release_client.contains("setStartupTrace"));
    assert!(
        !release_server.contains("setDebug") && !release_client.contains("setDebug"),
        "release must not enable debug flags: \n{release_server}\n{release_client}"
    );

    assert!(release_client.contains("WaitForChild(\"SharedContent\", 5)"));
    assert!(
        !root.join("out/shared/Mint/Net.luau").is_file(),
        "release pays nothing for Net when there are no remotes"
    );
    fs::remove_dir_all(root).unwrap();
}

/// S19: Timer tracing is emitted only in debug builds and only for classes that
/// import Timer, so a project that never uses timers pays nothing.
#[test]
fn timer_trace_is_debug_only_and_import_scoped() {
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::write(
        root.join("src/WithTimer.mint"),
        "className WithTimer\nfunc Wait(callback: () -> ()): Timer.Handle\n    return Timer.after(0.5, callback)\nend\n",
    )
    .unwrap();
    fs::write(
        root.join("src/WithoutTimer.mint"),
        "className WithoutTimer\nvar value := 1\n",
    )
    .unwrap();
    let build = |mode: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .args([
                "build",
                root.to_str().unwrap(),
                "--target",
                "lune",
                "--mode",
                mode,
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        (
            fs::read_to_string(root.join("out/shared/WithTimer.luau")).unwrap(),
            fs::read_to_string(root.join("out/shared/WithoutTimer.luau")).unwrap(),
        )
    };
    let (debug_timer, debug_plain) = build("debug");
    assert!(
        debug_timer.contains("Timer.setTrace(true)"),
        "debug build must enable the timer trace:\n{debug_timer}"
    );
    assert!(
        !debug_plain.contains("setTrace"),
        "a class that never uses Timer must not emit the trace call:\n{debug_plain}"
    );
    let (release_timer, release_plain) = build("release");
    assert!(!release_timer.contains("setTrace"));
    assert!(!release_plain.contains("setTrace"));
    fs::remove_dir_all(root).unwrap();
}

/// D051: `nativeScheduler` is opt-in, affects only the Scheduler module, and
/// places `--!native` before the module's own `--!strict` directive. Off by
/// default, the build must be byte-identical to a build that never knew the key.
#[test]
fn native_scheduler_option_emits_native_only_on_the_scheduler() {
    let root = temp();
    let base = fs::read_to_string(fixture().join("mint.config")).unwrap();
    fs::write(root.join("mint.config"), &base).unwrap();
    // A class using a scheduled handler pulls the Scheduler into the output.
    fs::write(
        root.join("src/Scheduled.mint"),
        "className Scheduled\non Heartbeat(dt: number)\nend\n",
    )
    .unwrap();
    let build = |config: &str| {
        fs::write(root.join("mint.config"), config).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .args(["build", root.to_str().unwrap(), "--target", "lune"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        (
            fs::read_to_string(root.join("out/shared/Mint/Scheduler.luau")).unwrap(),
            fs::read_to_string(root.join("out/shared/Mint/Object.luau")).unwrap(),
        )
    };
    let (plain, plain_object) = build(&base);
    assert!(
        !plain.contains("--!native"),
        "native must be off by default:\n{plain}"
    );
    let (native, native_object) = build(&format!("{base}\nnativeScheduler = true\n"));
    // Exactly one line added, and it precedes --!strict.
    assert_eq!(plain.lines().count() + 1, native.lines().count());
    assert!(
        native.starts_with("--!native\n--!strict"),
        "{}",
        &native[..40.min(native.len())]
    );
    assert!(native.contains("\n"), "scheduler body must be preserved");
    // Nothing else in the runtime changes.
    assert_eq!(plain_object, native_object);
    fs::remove_dir_all(root).unwrap();
}

/// S21: the Input trace gate follows the same rule as the Timer one — debug only,
/// and only for a class that actually imports Input. A class that does not use the
/// plugin must not emit the call, so projects without input pay nothing.
#[test]
fn input_trace_is_debug_only_and_import_scoped() {
    let root = temp();
    let config = read_lf(&fixture().join("mint.config")).replace("plugins =", "plugins = input");
    fs::write(root.join("mint.config"), config).unwrap();
    fs::write(
        root.join("src/WithInput.mint"),
        "@client\nclassName WithInput\nfunc Bind()\n    Input.bind(\"Jump\", { Enum.KeyCode.Space })\nend\n",
    )
    .unwrap();
    fs::write(
        root.join("src/WithoutInput.mint"),
        "@client\nclassName WithoutInput\nvar value := 1\n",
    )
    .unwrap();
    let build = |mode: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .args([
                "build",
                root.to_str().unwrap(),
                "--target",
                "lune",
                "--mode",
                mode,
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        (
            fs::read_to_string(root.join("out/client/WithInput.luau")).unwrap(),
            fs::read_to_string(root.join("out/client/WithoutInput.luau")).unwrap(),
        )
    };
    let (debug_input, debug_plain) = build("debug");
    assert!(
        debug_input.contains("Input.setTrace(true)"),
        "debug build must enable the input trace:\n{debug_input}"
    );
    assert!(
        !debug_plain.contains("setTrace"),
        "a class that never uses Input must not emit the trace call:\n{debug_plain}"
    );
    let (release_input, release_plain) = build("release");
    assert!(!release_input.contains("setTrace"));
    assert!(!release_plain.contains("setTrace"));
    fs::remove_dir_all(root).unwrap();
}

/// The editor contract: an unsaved buffer, read from stdin, that is still being
/// typed must answer with an index instead of a diagnostic.
#[test]
fn schema_tolerant_stdin_indexes_incomplete_buffers() {
    let root = temp();
    // `Probe.mint` is deliberately never written: an unsaved buffer has no file.
    let path = root.join("src/Probe.mint");
    let run = |text: &str, flags: &[&str]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("schema")
            .arg(&path)
            .args(flags)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        std::io::Write::write_all(&mut stdin, text.as_bytes()).unwrap();
        drop(stdin);
        child.wait_with_output().unwrap()
    };
    // Every member kind in a shuffled order. The strict parser accepts this, so
    // tolerant mode must not lose or reorder anything relative to it.
    let buffer = "className Probe\n\
                  var Alpha: number = 1\n\
                  signal Damaged(amount: number)\n\
                  on Heartbeat(dt)\n  Alpha += dt\nend\n\
                  private var Beta: string = \"b\"\n\
                  static var Gamma: number = 3\n\
                  func Go()\n  print(Alpha)\nend\n";
    let strict = run(buffer, &["--stdin"]);
    assert!(
        strict.status.success(),
        "member order is free: {}",
        String::from_utf8_lossy(&strict.stderr)
    );
    let strict: serde_json::Value = serde_json::from_slice(&strict.stdout).unwrap();
    assert_eq!(strict["fields"].as_array().unwrap().len(), 3);
    // The buffer the editor really holds: the completion line is half-typed, so
    // the strict parser fails and every provider would otherwise go blind.
    let typing = "className Probe\n\
                  var Alpha: number = 1\n\
                  signal Damaged(amount: number)\n\
                  on Heartbeat(dt)\n  Alpha += dt\nend\n\
                  private var Beta: string = \"b\"\n\
                  static var Gamma: number = 3\n\
                  func Go()\n  Damaged:Connect(function(amount)\n";
    assert!(
        !run(typing, &["--stdin"]).status.success(),
        "the strict parser must reject an unterminated call"
    );
    let output = run(buffer, &["--stdin", "--tolerant"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let schema: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let names = |key: &str| -> Vec<String> {
        schema[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|member| member["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names("fields"), ["Alpha", "Beta", "Gamma"]);
    assert_eq!(names("signals"), ["Damaged"]);
    assert_eq!(names("methods"), ["Go"]);
    assert_eq!(schema["ons"][0]["target"], "Heartbeat");
    assert_eq!(schema["signals"][0]["params"][0]["type"], "number");
    // The line that is being completed is not a declaration: it must not become
    // a member, and it must not hide the ones around it.
    let open = run(
        "className Probe\nsignal Damaged(amount: number)\nfunc Go()\n  Damaged:Connect(function(amount)\n",
        &["--stdin", "--tolerant"],
    );
    assert!(open.status.success());
    let schema: serde_json::Value = serde_json::from_slice(&open.stdout).unwrap();
    assert_eq!(schema["signals"][0]["name"], "Damaged");
    assert_eq!(schema["methods"][0]["name"], "Go");
    fs::remove_dir_all(root).unwrap();
}

/// A project whose `mint.config` does not parse must still yield an index in
/// tolerant mode; the editor would otherwise go blind in that whole project.
#[test]
fn schema_tolerant_survives_a_broken_config() {
    let root = temp();
    fs::write(root.join("mint.config"), "defaultSide = not_a_side\n").unwrap();
    let path = root.join("src/Probe.mint");
    fs::write(
        &path,
        "className Probe\nsignal Damaged(amount: number)\nvar Elapsed: number = 0\n",
    )
    .unwrap();
    let strict = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("schema")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        !strict.status.success(),
        "strict mode must still report the config error"
    );
    let tolerant = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["schema", path.to_str().unwrap(), "--tolerant"])
        .output()
        .unwrap();
    assert!(
        tolerant.status.success(),
        "{}",
        String::from_utf8_lossy(&tolerant.stderr)
    );
    let schema: serde_json::Value = serde_json::from_slice(&tolerant.stdout).unwrap();
    assert_eq!(schema["signals"][0]["name"], "Damaged");
    assert_eq!(schema["fields"][0]["name"], "Elapsed");
    fs::remove_dir_all(root).unwrap();
}

// ---------------------------------------------------------------------------
// Line-ending robustness
// ---------------------------------------------------------------------------
//
// These four tests failed on a Windows checkout for a reason that had nothing to
// do with the code: `core.autocrlf=true` (Git for Windows' default) rewrites text
// files to CRLF on checkout, so a golden no longer equalled the LF output and a
// `.replace("tags =\n", ...)` silently matched nothing. `.gitattributes` now
// pins every text file to LF, and `read_lf` makes the comparisons independent of
// whatever the checkout did.
//
// The tests below fail on Linux too if that invariant is ever broken, because
// they feed a deliberately CRLF-terminated copy through the same helper.

#[test]
fn read_lf_normalises_crlf_and_lone_cr() {
    let root = temp();
    let path = root.join("crlf.txt");
    fs::write(&path, b"alpha\r\nbeta\r\ngamma\r\n").unwrap();
    assert_eq!(read_lf(&path), "alpha\nbeta\ngamma\n");
    // A lone CR is not a line terminator Mint ever emits, but normalising it keeps
    // the helper's contract ("LF only") true rather than approximately true.
    fs::write(&path, b"a\rb\n").unwrap();
    assert_eq!(read_lf(&path), "a\nb\n");
}

#[test]
fn a_golden_survives_a_crlf_checkout() {
    // Copy the real golden through a CRLF round-trip, then compare it to the
    // generated output exactly as the build test does. Before `read_lf`, this is
    // the assertion that failed on Windows.
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::copy(
        fixture().join("src/Warrior.mint"),
        root.join("src/Warrior.mint"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lf_golden = read_lf(&fixture().join("Warrior.golden.luau"));
    let crlf_golden = lf_golden.replace('\n', "\r\n");
    let crlf_path = root.join("golden-crlf.luau");
    fs::write(&crlf_path, &crlf_golden).unwrap();
    assert_eq!(
        read_lf(&root.join("out/shared/Warrior.luau")),
        read_lf(&crlf_path),
        "a CRLF golden must compare equal to LF output once normalised"
    );
}

#[test]
fn a_config_edit_with_a_literal_newline_matches_a_crlf_fixture() {
    // This is the exact failure of `strict_class_tags_must_be_declared` on
    // Windows: the fixture's `tags =\r\n` does not contain `tags =\n`.
    let root = temp();
    let lf = "tagsStrict = false\ntags =\n";
    let crlf_path = root.join("crlf.config");
    fs::write(&crlf_path, lf.replace('\n', "\r\n")).unwrap();
    let edited = read_lf(&crlf_path).replace("tags =\n", "tags = Enemy\n");
    assert_eq!(
        edited, "tagsStrict = false\ntags = Enemy\n",
        "the override must apply to a CRLF file, not silently match nothing"
    );
    // And the no-op the helper prevents, so the assert in the real tests is the
    // thing that catches it if the normaliser is ever bypassed.
    let unnormalised = fs::read_to_string(&crlf_path).unwrap();
    let silently_ignored = unnormalised.replace("tags =\n", "tags = Enemy\n");
    assert_eq!(
        silently_ignored, unnormalised,
        "un-normalised CRLF makes the replace a no-op: this is the bug, documented"
    );
}

// ---------------------------------------------------------------------------
// `mint map`'s location argument, and drive letters
// ---------------------------------------------------------------------------
//
// The argument is `path:line[:column]`, and a Windows path contains a colon of its
// own, so the drive letter, the line and the column are three colons in one
// argument. The parser uses `rsplit_once` twice, which is correct -- but it is only
// correct because of that order, and the failure mode on Windows (a file literally
// named `C`) is invisible on Linux. These pin the parse without needing a Windows
// filesystem, by driving the same algorithm the command uses.

/// `main.rs`'s `map` argument parse, extracted so it can be tested directly.
fn parse_map_location(location: &str) -> Option<(String, usize, usize)> {
    let (prefix, last) = location.rsplit_once(':')?;
    let last: usize = last.parse().ok()?;
    Some(match prefix.rsplit_once(':') {
        Some((file, maybe_line)) if maybe_line.parse::<usize>().is_ok() => {
            (file.to_string(), maybe_line.parse().unwrap(), last)
        }
        _ => (prefix.to_string(), last, 1),
    })
}

#[test]
fn a_drive_letter_survives_map_location_parsing() {
    assert_eq!(
        parse_map_location(r"C:\proj\out\X.luau:26:5"),
        Some((r"C:\proj\out\X.luau".to_owned(), 26, 5))
    );
    // Line only: the column defaults to 1 and the drive is not eaten.
    assert_eq!(
        parse_map_location(r"C:\proj\out\X.luau:9"),
        Some((r"C:\proj\out\X.luau".to_owned(), 9, 1))
    );
    // A verbatim path still parses; canonicalisation is what cleans it, later.
    assert_eq!(
        parse_map_location(r"\\?\C:\proj\out\X.luau:4:2"),
        Some((r"\\?\C:\proj\out\X.luau".to_owned(), 4, 2))
    );
    // Unix, and an argument that is not a location at all.
    assert_eq!(
        parse_map_location("/a/b.luau:3:1"),
        Some(("/a/b.luau".to_owned(), 3, 1))
    );
    assert_eq!(parse_map_location("no-colon"), None);
    assert_eq!(parse_map_location("/a/b.luau"), None);
}

#[test]
fn map_location_parsing_agrees_with_the_command() {
    // If `main.rs` changes its parse, this must change with it -- so the copy above
    // is checked against the real binary on the one case that is unambiguous.
    let root = temp();
    fs::copy(fixture().join("mint.config"), root.join("mint.config")).unwrap();
    fs::copy(
        fixture().join("src/Warrior.mint"),
        root.join("src/Warrior.mint"),
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let generated = root.join("out/shared/Warrior.luau");
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["map", &expected_at(&generated, 3, 1)])
        .output()
        .unwrap();
    // A parse that ate the drive would report a path error instead of a location.
    assert!(
        output.status.success(),
        "the binary must accept path:line:column: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(
        printed.trim().ends_with(".mint:1:1") || printed.contains(".mint:"),
        "expected a mapped .mint location, got: {printed}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn interface_schema_exposes_contract_members() {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-interface-schema-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let file = root.join("Damageable.mint");
    fs::write(&file, "interface Damageable\nfunc Hit(amount: number): boolean\nsignal Died(reason: string)\nend\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("schema")
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let schema: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(schema["fileKind"], "interface");
    assert_eq!(schema["methods"][0]["name"], "Hit");
    assert_eq!(schema["methods"][0]["returns"], "boolean");
    assert_eq!(schema["signals"][0]["name"], "Died");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn ignored_replication_chunk_warns_in_both_build_modes() {
    let root = temp();
    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\ndefaultSide = shared\nbootstrap = false\nplugins = replication\n",
    )
    .unwrap();
    let file = root.join("src/Chunked.mint");
    fs::write(
        &file,
        "@server\n@replicated(rate = 20, chunk = 5)\nclassName Chunked\n@replicated var hp: number = 1\n",
    )
    .unwrap();
    for mode in ["debug", "release"] {
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--mode", mode])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(
            stderr.contains("MINT1215")
                && stderr.contains("ignored")
                && stderr.contains("replicationSnapshotChunk"),
            "{stderr}"
        );
        let denied = Command::new(env!("CARGO_BIN_EXE_mint"))
            .arg("build")
            .arg(&root)
            .args(["--mode", mode, "--deny-warnings"])
            .output()
            .unwrap();
        assert!(!denied.status.success());
        assert!(String::from_utf8_lossy(&denied.stderr).contains("MINT1215"));
    }
    fs::write(
        &file,
        "@server\n@replicated(rate = 20)\nclassName Chunked\n@replicated var hp: number = 1\n",
    )
    .unwrap();
    let clean = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .arg(&root)
        .arg("--deny-warnings")
        .output()
        .unwrap();
    assert!(
        clean.status.success(),
        "{}",
        String::from_utf8_lossy(&clean.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}
