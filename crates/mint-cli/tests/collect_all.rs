//! One build reports every independent error (Round 5 M3).
//!
//! Each test runs the real `mint` binary on a small project and compares the
//! complete list of reported errors (file, line, column, code) with the list
//! the project was written to contain: nothing missing, nothing extra.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const CONFIG: &str =
    "src = src\nout = out\nproject = default.project.json\ncache = .mint\nplugins = replication\n";
const PROJECT: &str = r#"{
  "name": "CollectAll",
  "tree": {
    "$className": "DataModel",
    "ReplicatedStorage": { "Shared": { "$path": "out/shared" } },
    "ServerScriptService": { "Server": { "$path": "out/server" } },
    "StarterPlayer": { "StarterPlayerScripts": { "Client": { "$path": "out/client" } } }
  }
}
"#;

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn project_with(config: &str, files: &[(&str, &[u8])]) -> Project {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-collect-all-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), config).unwrap();
    fs::write(root.join("default.project.json"), PROJECT).unwrap();
    for (relative, bytes) in files {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    Project(root)
}

fn project(files: &[(&str, &[u8])]) -> Project {
    project_with(CONFIG, files)
}

fn mint(args: &[&str], cwd: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .output()
        .expect("run mint")
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| {
                    let path = entry.path();
                    if path.is_dir() { count_files(&path) } else { 1 }
                })
                .sum()
        })
        .unwrap_or(0)
}

/// `(file name, line, column, code)` for every error `mint check` reports, in
/// the order it reports them.
fn check_errors(dir: &Project) -> Vec<(String, u64, u64, String)> {
    let output = mint(&["check", ".", "--message-format", "json"], &dir.0);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_ne!(
        output.status.code(),
        Some(3),
        "internal compiler error:\n{stderr}"
    );
    let value: serde_json::Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|error| panic!("check output is not JSON ({error}):\n{stdout}\n{stderr}"));
    assert_eq!(value["schema_version"], 2, "{stdout}");
    value["diagnostics"]
        .as_array()
        .expect("a JSON array of diagnostics")
        .iter()
        .filter(|item| item["severity"] == "error")
        .map(|item| {
            let file = item["file"].as_str().unwrap();
            (
                // The last component, whichever separator the platform prints.
                file.rsplit(['/', '\\']).next().unwrap().to_owned(),
                item["line"].as_u64().unwrap(),
                item["column"].as_u64().unwrap(),
                item["code"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn expected(list: &[(&str, u64, u64, &str)]) -> Vec<(String, u64, u64, String)> {
    list.iter()
        .map(|(file, line, column, code)| ((*file).to_owned(), *line, *column, (*code).to_owned()))
        .collect()
}

/// `mint build` must fail, name every expected error, and write nothing.
fn assert_build_fails_cleanly(dir: &Project, errors: &[(&str, u64, u64, &str)]) {
    let output = mint(&["build", "."], &dir.0);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    for (file, line, column, code) in errors {
        let location = format!("{file}:{line}:{column}");
        assert!(
            stderr.contains(&format!("[{code}]")) && stderr.contains(&location),
            "build output lacks {code} at {location}:\n{stderr}"
        );
    }
    assert_eq!(
        stderr
            .lines()
            .filter(|line| line.starts_with("error["))
            .count(),
        errors.len(),
        "build reported a different number of errors than check:\n{stderr}"
    );
    // The closing line states the same count.
    let summary = if errors.len() == 1 {
        "error: 1 error reported".to_owned()
    } else {
        format!("error: {} errors reported", errors.len())
    };
    assert_eq!(stderr.lines().last(), Some(summary.as_str()), "{stderr}");
    assert_eq!(
        count_files(&dir.0.join("out")),
        0,
        "a failed build wrote output files"
    );
}

fn assert_builds(dir: &Project) {
    let output = mint(&["build", "."], &dir.0);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(count_files(&dir.0.join("out")) > 0);
}

// Two syntax errors in two functions.
const BROKEN_BODIES: &[u8] =
    b"@server\nclassName Broken\nfunc Go()\n    local x = = 1\nend\nfunc Stop()\n    local y = (\nend\n";
// A parent that does not exist.
const ORPHAN: &[u8] = b"@server\nextends Nope\nclassName Orphan\n";
// A client class that names a server class, and a syntax error in another function.
const VIEW: &[u8] = b"@client\nclassName View\nfunc Use()\n    local a = Broken.new()\nend\nfunc Draw()\n    local z = = 2\nend\n";
const FINE: &[u8] = b"@server\nclassName Fine\nfunc Run()\n    return 1\nend\n";

#[test]
fn five_independent_errors_in_three_files_report_in_one_run() {
    let dir = project(&[
        ("src/Broken.mint", BROKEN_BODIES),
        ("src/Orphan.mint", ORPHAN),
        ("src/View.mint", VIEW),
        ("src/Fine.mint", FINE),
    ]);
    let errors = [
        ("Broken.mint", 4, 13, "MINT0301"),
        ("Broken.mint", 7, 15, "MINT0301"),
        ("Orphan.mint", 1, 1, "MINT0202"),
        ("View.mint", 4, 15, "MINT0901"),
        ("View.mint", 7, 13, "MINT0301"),
    ];
    assert_eq!(check_errors(&dir), expected(&errors));
    assert_build_fails_cleanly(&dir, &errors);
}

#[test]
fn every_error_is_real_fixing_them_one_file_at_a_time_removes_exactly_those() {
    let dir = project(&[
        ("src/Broken.mint", BROKEN_BODIES),
        ("src/Orphan.mint", ORPHAN),
        ("src/View.mint", VIEW),
    ]);
    fs::write(
        dir.0.join("src/Broken.mint"),
        "@server\nclassName Broken\nfunc Go()\n    local x = 1\nend\nfunc Stop()\n    local y = 2\nend\n",
    )
    .unwrap();
    assert_eq!(
        check_errors(&dir),
        expected(&[
            ("Orphan.mint", 1, 1, "MINT0202"),
            ("View.mint", 4, 15, "MINT0901"),
            ("View.mint", 7, 13, "MINT0301"),
        ])
    );
    fs::write(dir.0.join("src/Orphan.mint"), "@server\nclassName Orphan\n").unwrap();
    assert_eq!(
        check_errors(&dir),
        expected(&[
            ("View.mint", 4, 15, "MINT0901"),
            ("View.mint", 7, 13, "MINT0301"),
        ])
    );
    fs::write(
        dir.0.join("src/View.mint"),
        "@client\nclassName View\nfunc Draw()\n    local z = 2\nend\n",
    )
    .unwrap();
    assert_builds(&dir);
}

#[test]
fn a_class_that_fails_to_load_is_reported_once_not_by_everything_that_uses_it() {
    // `Base` has a bad header. `Child` extends it and `Spawner` constructs it.
    // Only the header error is the user's mistake.
    let dir = project(&[
        ("src/Base.mint", b"@server\npooled 0\nclassName Base\n"),
        (
            "src/Child.mint",
            b"@server\nextends Base\nclassName Child\n",
        ),
        (
            "src/Spawner.mint",
            b"@server\nclassName Spawner\nfunc Go()\n    local b = Base.new()\nend\n",
        ),
    ]);
    let errors = [("Base.mint", 2, 1, "MINT0101")];
    assert_eq!(check_errors(&dir), expected(&errors));
    assert_build_fails_cleanly(&dir, &errors);
    // What was suppressed were consequences, not hidden problems: with the
    // header fixed the project builds.
    fs::write(dir.0.join("src/Base.mint"), "@server\nclassName Base\n").unwrap();
    assert_builds(&dir);
}

#[test]
fn a_class_that_depends_on_a_failed_class_is_checked_after_the_failure_is_fixed() {
    // The limit of collecting: `GrandChild` has its own error (inheritance is
    // one level deep), but it extends `Child`, which extends the broken
    // `Base`. Nothing that depends on a failed class is checked further, so
    // this error is reported on the next run, not together with the first.
    let dir = project(&[
        ("src/Base.mint", b"@server\npooled 0\nclassName Base\n"),
        (
            "src/Child.mint",
            b"@server\nextends Base\nclassName Child\n",
        ),
        (
            "src/GrandChild.mint",
            b"@server\nextends Child\nclassName GrandChild\n",
        ),
    ]);
    assert_eq!(
        check_errors(&dir),
        expected(&[("Base.mint", 2, 1, "MINT0101")])
    );
    fs::write(dir.0.join("src/Base.mint"), "@server\nclassName Base\n").unwrap();
    assert_eq!(
        check_errors(&dir),
        expected(&[("GrandChild.mint", 1, 1, "MINT0201")])
    );
}

#[test]
fn an_unreadable_file_is_reported_once_and_the_rest_is_still_checked() {
    let dir = project(&[
        ("src/Bad.mint", b"@server\nclassName Bad\n\xff\xfe"),
        (
            "src/UsesBad.mint",
            b"@server\nextends Bad\nclassName UsesBad\n",
        ),
        ("src/Orphan.mint", ORPHAN),
    ]);
    assert_eq!(
        check_errors(&dir),
        expected(&[
            ("Bad.mint", 3, 1, "MINT0003"),
            ("Orphan.mint", 1, 1, "MINT0202"),
        ])
    );
}

#[test]
fn a_missing_parent_is_reported_for_the_class_that_names_it_not_for_its_children() {
    // `Orphan` names a parent that does not exist. `Heir` extends `Orphan`;
    // nothing is wrong with `Heir` itself.
    let dir = project(&[
        ("src/Orphan.mint", ORPHAN),
        (
            "src/Heir.mint",
            b"@server\nextends Orphan\nclassName Heir\noverride func Go()\nend\n",
        ),
    ]);
    assert_eq!(
        check_errors(&dir),
        expected(&[("Orphan.mint", 1, 1, "MINT0202")])
    );
}

#[test]
fn one_syntax_mistake_is_one_error_not_the_parsers_recovery_trail() {
    // full-moon reports three errors for this one mistake; two of them
    // ("expected `end`", "unexpected token") are its own recovery.
    let dir = project(&[(
        "src/Only.mint",
        b"@server\nclassName Only\nfunc Go()\n    local x = = 1\nend\n",
    )]);
    assert_eq!(
        check_errors(&dir),
        expected(&[("Only.mint", 4, 13, "MINT0301")])
    );
}

#[test]
fn classes_that_fail_in_code_generation_are_all_reported() {
    let body: &[u8] = b"func Go()\n    super:Go()\nend\n";
    let class = |name: &str| [format!("@server\nclassName {name}\n").as_bytes(), body].concat();
    let (first, second, third) = (class("First"), class("Second"), class("Third"));
    let dir = project(&[
        ("src/First.mint", &first),
        ("src/Second.mint", &second),
        ("src/Third.mint", &third),
        ("src/Fine.mint", FINE),
    ]);
    let errors = [
        ("First.mint", 4, 5, "MINT0314"),
        ("Second.mint", 4, 5, "MINT0314"),
        ("Third.mint", 4, 5, "MINT0314"),
    ];
    assert_eq!(check_errors(&dir), expected(&errors));
    assert_build_fails_cleanly(&dir, &errors);
}

#[test]
fn remote_replication_and_validation_errors_are_reported_together() {
    let dir = project_with(
        &format!("{CONFIG}tagsStrict = true\ntags = Other\n"),
        &[
            (
                "src/Shop.mint",
                b"@server\nclassName Shop\n@remote\nfunc Buy(player: Player, item: number)\nend\n",
            ),
            (
                "src/Enemy.mint",
                b"@server\n@replicated\nclassName Enemy\ntags Boss\n@replicated var hp: number = 100\n",
            ),
            (
                "src/Hitter.mint",
                b"@server\nclassName Hitter\nfunc Hit(target: Enemy)\n    target.hp = 0\nend\nfunc Again(target: Enemy)\n    target.hp = 1\nend\nfunc Bad()\n    local x = = 1\nend\n",
            ),
        ],
    );
    let errors = [
        ("Enemy.mint", 4, 6, "MINT0731"),
        ("Hitter.mint", 4, 5, "MINT1206"),
        ("Hitter.mint", 7, 5, "MINT1206"),
        ("Hitter.mint", 10, 13, "MINT0301"),
        ("Shop.mint", 3, 1, "MINT1001"),
    ];
    assert_eq!(check_errors(&dir), expected(&errors));
    assert_build_fails_cleanly(&dir, &errors);
}

#[test]
fn the_report_is_ordered_by_file_line_column_and_is_the_same_every_run() {
    let dir = project(&[
        ("src/Zed.mint", ORPHAN),
        ("src/Broken.mint", BROKEN_BODIES),
        ("src/nested/View.mint", VIEW),
        ("src/Alpha.mint", b"@server\npooled 0\nclassName Alpha\n"),
    ]);
    let first = mint(&["check", ".", "--message-format", "json"], &dir.0);
    let second = mint(&["check", ".", "--message-format", "json"], &dir.0);
    assert_eq!(first.stdout, second.stdout);
    let value: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&first.stdout).trim()).unwrap();
    let keys: Vec<(String, u64, u64, String)> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["file"].as_str().unwrap().to_owned(),
                item["line"].as_u64().unwrap(),
                item["column"].as_u64().unwrap(),
                item["code"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    assert_eq!(keys.len(), 6, "{keys:?}");
}
