use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/slice")
}
fn temp() -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "mint-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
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
        fs::read_to_string(root.join("out/shared/Warrior.luau")).unwrap(),
        fs::read_to_string(fixture().join("Warrior.golden.luau")).unwrap()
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
        format!(
            "{}:{}:{}",
            root.join("src/Warrior.mint").display(),
            line_index + 1,
            expected_col
        )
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
            fs::read_to_string(root.join(format!("out/shared/{name}.luau"))).unwrap(),
            fs::read_to_string(fixture.join(format!("{name}.golden.luau"))).unwrap()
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
        stderr.contains("MINT0410")
            && stderr.contains("Warning")
            && stderr.contains("Warn.mint:1:1"),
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
    let config = fs::read_to_string(fixture().join("mint.config"))
        .unwrap()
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
