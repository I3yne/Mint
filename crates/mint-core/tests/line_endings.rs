//! Every text input must parse the same regardless of how the file was written.
//!
//! These exist because a Windows checkout broke thirty tests at once. The cause
//! was a fixture: `config.replace("\nplugins =\n", ..)` is a no-op on a CRLF file,
//! so the replication plugin was never enabled and every test in that binary
//! reported `MINT0121 unsupported annotation` -- which reads like a compiler bug.
//!
//! The fixture is fixed, but the lesson generalises: a BOM or a CRLF line ending
//! is something an editor or a checkout adds, and no parser in this tree should be
//! able to tell the difference. Each test below feeds the same content three ways
//! and requires the same answer, so the guarantee holds on Linux where a Windows
//! machine is not available.
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// A throwaway project directory. Named without spaces or parentheses: a temp path
/// containing `ThreadId(5)` is itself a path-shape test, and it belongs in its own
/// assertion rather than in the setup of every other test.
fn temp(name: &str) -> PathBuf {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-eol-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).expect("create src");
    root
}

/// Every file under `dir`, as (path relative to `base`, bytes).
fn collect_files(dir: &std::path::Path, base: &std::path::Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_files(&path, base, out);
        } else {
            let relative = path.strip_prefix(base).unwrap().to_path_buf();
            out.push((relative, fs::read(&path).unwrap()));
        }
    }
}

/// The three spellings a text file can arrive in on a normal machine.
fn spellings(lf: &str) -> [(&'static str, String); 3] {
    [
        ("lf", lf.to_owned()),
        ("crlf", lf.replace('\n', "\r\n")),
        ("bom+crlf", format!("\u{feff}{}", lf.replace('\n', "\r\n"))),
    ]
}

const CONFIG: &str =
    "src = src\nout = out\nproject = default.project.json\ncache = .mint\nplugins = replication\n";
const ENEMY: &str = "@server\nclassName Enemy\n\n@replicated var hp: number = 100\n";
const PROJECT: &str = r#"{"name":"Eol","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;

#[test]
fn a_config_parses_the_same_with_crlf_and_a_bom() {
    for (label, text) in spellings(CONFIG) {
        let root = temp(&format!("config-{}", label.replace('+', "-")));
        fs::write(root.join("mint.config"), &text).unwrap();
        let (config, warnings) = mint_core::config::Config::load(&root)
            .unwrap_or_else(|e| panic!("{label}: config must load: {e:?}"));
        assert!(
            warnings.0.is_empty(),
            "{label}: a BOM or CRLF must not produce a warning: {:?}",
            warnings.0
        );
        assert_eq!(config.src, PathBuf::from("src"), "{label}: src");
        assert_eq!(
            config.plugins,
            vec!["replication".to_owned()],
            "{label}: plugins"
        );
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn a_source_file_parses_the_same_with_crlf_and_a_bom() {
    for (label, text) in spellings(ENEMY) {
        let root = temp(&format!("source-{}", label.replace('+', "-")));
        fs::write(root.join("mint.config"), CONFIG).unwrap();
        fs::write(root.join("default.project.json"), PROJECT).unwrap();
        fs::write(root.join("src/Enemy.mint"), &text).unwrap();
        mint_core::build::build(&root)
            .unwrap_or_else(|e| panic!("{label}: a @replicated class must build: {e:?}"));
        assert!(
            root.join("out/shared/EnemyReplica.luau").exists(),
            "{label}: the replica facade must be emitted"
        );
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn the_generated_output_is_byte_identical_across_line_endings() {
    // Not just "all three build" -- the same bytes come out. A CR that survived
    // into the output would make every generated file differ per platform, and the
    // goldens would only match on one of them.
    let mut outputs = Vec::new();
    for (label, config) in spellings(CONFIG) {
        let root = temp(&format!("bytes-{}", label.replace('+', "-")));
        fs::write(root.join("mint.config"), &config).unwrap();
        fs::write(root.join("default.project.json"), PROJECT).unwrap();
        // A second, plain class so the comparison covers more than one file.
        for (name, text) in [
            ("Enemy.mint", ENEMY),
            (
                "Shared.mint",
                "className Shared\n\nfunc Id(): number\n    return 1\nend\n",
            ),
        ] {
            for (spelling, body) in spellings(text) {
                if spelling == "lf" || (spelling == label && spelling != "lf") {
                    fs::write(root.join("src").join(name), body).unwrap();
                }
            }
        }
        mint_core::build::build(&root).unwrap_or_else(|e| panic!("{label}: build: {e:?}"));
        let mut generated = Vec::new();
        collect_files(&root.join("out"), &root.join("out"), &mut generated);
        generated.sort_by(|a, b| a.0.cmp(&b.0));
        outputs.push((label, generated));
        let _ = fs::remove_dir_all(&root);
    }
    let (first_label, first) = &outputs[0];
    assert!(!first.is_empty(), "the build must produce files");
    for (label, generated) in &outputs[1..] {
        assert_eq!(
            first.len(),
            generated.len(),
            "{label} produced a different number of files than {first_label}"
        );
        for ((a_name, a), (b_name, b)) in first.iter().zip(generated.iter()) {
            assert_eq!(
                a_name, b_name,
                "{label}: file names must match {first_label}"
            );
            assert_eq!(
                a,
                b,
                "{label}: `{}` must be byte-identical to {first_label}",
                a_name.to_string_lossy()
            );
        }
    }
    // And nothing generated contains a CR at all.
    for (label, generated) in &outputs {
        for (name, bytes) in generated {
            assert!(
                !bytes.contains(&b'\r'),
                "{label}: `{}` must contain no CR",
                name.to_string_lossy()
            );
        }
    }
}

#[test]
fn a_rojo_project_parses_the_same_with_crlf_and_a_bom() {
    let base = temp("rojo");
    for (label, text) in spellings(PROJECT) {
        let path = base.join(format!("{}.project.json", label.replace('+', "-")));
        fs::write(&path, &text).unwrap();
        let map = mint_core::rojo::RojoMap::load(&path)
            .unwrap_or_else(|e| panic!("{label}: Rojo project must load: {e:?}"));
        // The mapping the test project declares: `out/shared` under
        // ReplicatedStorage.Shared. A BOM or CRLF in the project file must not
        // change which instance the output lands in.
        // Mappings are stored absolute (resolved against the project's folder), so
        // the query has to be absolute too.
        let child = map.replicated_storage_child_for(&base.join("out/shared/EnemyReplica.luau"));
        assert_eq!(child.as_deref(), Some("Shared"), "{label}: the shared side");
    }
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_temp_directory_with_parentheses_in_its_name_is_handled() {
    // The reproduction path in the failure report contained `ThreadId(5)`. Nothing
    // in Mint should treat a path as a pattern, but a `(` in a path breaks anything
    // that builds a regex or a glob out of it -- so this builds a real project in
    // such a directory.
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-eol-parens-({})-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).expect("create src");
    fs::write(root.join("mint.config"), CONFIG).unwrap();
    fs::write(root.join("default.project.json"), PROJECT).unwrap();
    fs::write(root.join("src/Enemy.mint"), ENEMY).unwrap();
    mint_core::build::build(&root)
        .unwrap_or_else(|e| panic!("a `(` in the project path must be fine: {e:?}"));
    assert!(root.join("out/shared/EnemyReplica.luau").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_crlf_file_with_a_bom_parses_the_same_as_lf() {
    // The combination, through the public reader, so the helper itself is covered
    // and not only its effect on the parsers.
    let root = temp("reader");
    let lf = root.join("lf.mint");
    let crlf = root.join("crlf.mint");
    fs::write(&lf, ENEMY).unwrap();
    fs::write(&crlf, format!("\u{feff}{}", ENEMY.replace('\n', "\r\n"))).unwrap();
    assert_eq!(
        mint_core::paths::read_text(&lf).unwrap(),
        mint_core::paths::read_text(&crlf).unwrap()
    );
    let _ = fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------------------
// The repository must not depend on how it was checked out
// ---------------------------------------------------------------------------
//
// `.gitattributes` pins every text file to LF. That is the real fix for the bug
// that broke thirty tests: with it, a fresh Windows clone sees the same bytes as a
// Linux one, and no fixture needs a CRLF normaliser to be correct. These tests
// check the *assets* the tests read, because those are what a checkout rewrites.

/// The repository root, from this crate's manifest directory.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_files_the_tests_read_have_no_carriage_returns() {
    // These are read and compared directly somewhere in the suite, so a CR in any
    // of them fails a test for a reason unrelated to the code -- which is exactly
    // what happened.
    let tracked = [
        "data/default.config",
        "data/errors.json",
        "data/events.json",
        "data/keywords.json",
        "runtime/Replication.luau",
        "runtime/Services.luau",
        "tests/fixtures/slice/mint.config",
        "tests/fixtures/slice/Warrior.golden.luau",
        "tests/fixtures/slice/src/Warrior.mint",
    ];
    let root = repo_root();
    let mut bad = Vec::new();
    for relative in tracked {
        let path = root.join(relative);
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        if bytes.contains(&b'\r') {
            bad.push(relative);
        }
        // A BOM is equally invisible and equally fatal to a fixture comparison.
        if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            bad.push(relative);
        }
    }
    assert!(
        bad.is_empty(),
        "these assets must be LF with no BOM in the working tree, or a Windows \
         checkout fails tests for reasons unrelated to the code: {bad:?}\n\
         Run `git add --renormalize .` if `.gitattributes` was added after cloning."
    );
}

#[test]
fn the_goldens_are_lf_and_the_attributes_pin_them() {
    let root = repo_root();
    for directory in ["tests/fixtures"] {
        let mut goldens = Vec::new();
        collect_files(&root.join(directory), &root, &mut goldens);
        assert!(!goldens.is_empty(), "{directory} must contain fixtures");
        for (relative, bytes) in goldens {
            let name = relative.to_string_lossy();
            if name.ends_with(".luau") || name.ends_with(".mint") || name.ends_with(".config") {
                assert!(
                    !bytes.contains(&b'\r'),
                    "`{name}` must be LF: it is compared byte-for-byte to generated output"
                );
            }
        }
    }
    // `.gitattributes` is what keeps it that way on a Windows clone.
    let attributes = fs::read_to_string(root.join(".gitattributes")).expect(".gitattributes");
    assert!(
        attributes.contains("text=auto eol=lf"),
        "the catch-all rule is what makes a Windows clone behave like a Linux one"
    );
}

#[test]
fn case_only_output_collisions_are_rejected_before_persisting() {
    let root = temp("case-collision");
    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\nbootstrap = false\n",
    )
    .unwrap();
    fs::write(root.join("default.project.json"), PROJECT).unwrap();
    fs::write(root.join("src/Foo.mint"), "className Foo\n").unwrap();
    fs::write(root.join("src/foo.mint"), "className foo\n").unwrap();
    // A case-insensitive filesystem cannot represent both fixtures: that is
    // precisely why this assertion is performed on a case-sensitive one.
    if fs::read_to_string(root.join("src/Foo.mint"))
        .unwrap()
        .contains("className Foo")
    {
        let error = mint_core::build::build(&root).expect_err("case collision must fail");
        assert_eq!(error.0[0].code, "MINT0002");
        assert!(error.0[0].message.contains("conflicts by case"));
        assert!(!root.join("out/shared/Foo.luau").exists());
    }
    fs::remove_dir_all(root).unwrap();
}
