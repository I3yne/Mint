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
