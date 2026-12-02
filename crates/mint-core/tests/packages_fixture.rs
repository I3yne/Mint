//! Round 13, M1: characterization tests for the package fixtures under
//! `tests/fixtures/packages/`.
//!
//! Everything here pins behaviour as it is on this branch. The fixtures are
//! hand-made from the Wally documentation and source; see
//! `tests/fixtures/packages/README.md` for the labels and the sources.
//! Nothing in this file runs Wally, and no fixture file was produced by it.
//!
//! Round 13 changes some of this on purpose (the `package` keyword, the
//! block form for `service`). Those tests are marked and are updated in the
//! milestone that lands the change.

use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::{Mode, Side},
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/packages")
        .join(name)
}

/// A scratch copy of a fixture inside Cargo's target directory for this
/// test binary (`CARGO_TARGET_TMPDIR`), removed on drop. Tests never build
/// inside the repository tree, and never in the system temp directory: the
/// Windows runners intermittently fail a `fs::canonicalize` of a directory
/// created in `%TEMP%` moments earlier (the build reported
/// MINT0002 "os error 2" on the scratch root itself, with no change to any
/// code on that path), so the test lives next to the other build artifacts,
/// the location every other build in the job already uses successfully.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        static CANDIDATES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let scratch_area = env!("CARGO_TARGET_TMPDIR");
        let area = mint_core::paths::canonical(Path::new(scratch_area))
            .unwrap_or_else(|_| PathBuf::from(scratch_area));
        // The parent must exist before the per-test directory can be
        // created atomically.
        fs::create_dir_all(&area).expect("the scratch area must be creatable");
        let root = loop {
            let candidate = area.join(format!(
                "mint-packages-fixture-{}-{}-{}",
                std::process::id(),
                CANDIDATES.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            // Creation, not the clock, decides uniqueness: two tests in
            // one process may observe the same nanos tick on Windows.
            match fs::create_dir(&candidate) {
                Ok(()) => break candidate,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!(
                    "the scratch directory {} could not be created: {error}",
                    candidate.display()
                ),
            }
        };
        copy_tree(&fixture(name), &root, &["golden"]);
        Scratch(root)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_tree(src: &Path, dst: &Path, skip: &[&str]) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if skip.iter().any(|skipped| name == *skipped) {
            continue;
        }
        let target = dst.join(&name);
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target, skip);
        } else {
            copy_with_retry(&entry.path(), &target);
        }
    }
}

/// Windows transiently locks a file that was just created or is being scanned
/// (antivirus, the indexer): `fs::copy` then fails with
/// `ERROR_SHARING_VIOLATION` ("being used by another process") and succeeds on
/// a later attempt. Retry briefly; a copy that still fails panics with both
/// paths, as before. A transient lock is an environment fact, not a bug this
/// test can see.
fn copy_with_retry(src: &Path, dst: &Path) {
    let mut last = String::new();
    for _ in 0..20 {
        match fs::copy(src, dst) {
            Ok(_) => return,
            Err(error) => {
                last = error.to_string();
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
    panic!("copy {} -> {}: {last}", src.display(), dst.display());
}

fn collect_rel(root: &Path, current: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(current).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            collect_rel(root, &path, found);
        } else {
            found.push(path.strip_prefix(root).unwrap().to_path_buf());
        }
    }
}

/// Every file under `golden/` must exist byte-identically under `out/`, and
/// `out/` must hold no extra files.
fn assert_out_matches_golden(scratch: &Path, fixture_dir: &Path) {
    let golden = fixture_dir.join("golden");
    let out = scratch.join("out");
    assert!(out.is_dir(), "the build must write {}", out.display());
    let mut expected = Vec::new();
    collect_rel(&golden, &golden, &mut expected);
    expected.sort();
    let mut actual = Vec::new();
    collect_rel(&out, &out, &mut actual);
    actual.sort();
    assert_eq!(
        expected
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        actual
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        "the set of generated files changed"
    );
    for rel in expected {
        let expected_bytes = fs::read(golden.join(&rel)).unwrap();
        let actual_bytes = fs::read(out.join(&rel)).unwrap();
        assert_eq!(
            expected_bytes,
            actual_bytes,
            "{} differs from the golden",
            rel.display()
        );
    }
}

#[test]
fn wally_project_fixture_builds_and_matches_the_golden() {
    let scratch = Scratch::new("wally-project");
    build_report_with_mode(&scratch.0, BuildTarget::Roblox, Some(Mode::Debug))
        .expect("the wally-style fixture must build");
    assert_out_matches_golden(&scratch.0, &fixture("wally-project"));
}

#[test]
fn manual_project_fixture_builds_and_matches_the_golden() {
    let scratch = Scratch::new("manual-project");
    build_report_with_mode(&scratch.0, BuildTarget::Roblox, Some(Mode::Debug))
        .expect("the manual-mapping fixture must build");
    assert_out_matches_golden(&scratch.0, &fixture("manual-project"));
}

#[test]
fn the_mapping_file_paths_exist_in_both_fixtures() {
    for name in ["wally-project", "manual-project"] {
        let root = fixture(name);
        let text = fs::read_to_string(root.join("mint-packages.json")).unwrap();
        let mapping: serde_json::Value = serde_json::from_str(&text).unwrap();
        let entries = mapping
            .as_object()
            .unwrap_or_else(|| panic!("{name}: mint-packages.json must be a JSON object"));
        assert!(!entries.is_empty());
        for (alias, entry) in entries {
            let path = entry["$path"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: {alias} has no $path"));
            assert!(
                root.join(path).is_file(),
                "{name}: {alias} points at {path}, which does not exist"
            );
            let source = entry["source"].as_str().unwrap_or_default();
            match source {
                "wally" => assert!(
                    entry["from"].as_str().is_some(),
                    "{name}: {alias} comes from Wally and must record the `from` key"
                ),
                "manual" => assert!(
                    entry.get("from").is_none(),
                    "{name}: {alias} is manual and must not record a `from` key"
                ),
                other => panic!("{name}: {alias} has an unknown source {other:?}"),
            }
        }
    }
}

#[test]
fn the_wally_fixture_shims_resolve_inside_the_fixture() {
    // Every root link file names an `_Index/<scope>_<name>@<version>` directory
    // and a package name inside it; both must exist. This pins the layout the
    // sync algorithm and the diagnostics are written against.
    let root = fixture("wally-project");
    for (link, package) in [
        ("Packages/Promise.lua", "promise"),
        ("ServerPackages/FastSpawn.lua", "fastspawn"),
        ("DevPackages/TestHelper.lua", "testhelper"),
    ] {
        let text = fs::read_to_string(root.join(link)).unwrap();
        // Only the `require(` line names the index; the file also carries a
        // comment with the same shape for the reader.
        let require_line = text
            .lines()
            .find(|line| line.trim_start().starts_with("return require("))
            .unwrap_or_else(|| panic!("{link}: the shim must require its package"));
        let open = require_line
            .find("_Index[\"")
            .expect("the shim must reference _Index")
            + "_Index[\"".len();
        let close = require_line[open..]
            .find('"')
            .expect("the shim must close the _Index key")
            + open;
        let index_dir = &require_line[open..close];
        let index = root.join(
            Path::new(link)
                .parent()
                .unwrap()
                .join("_Index")
                .join(index_dir),
        );
        assert!(
            index.join(package).join("init.luau").is_file(),
            "{link}: {} must exist",
            index.join(package).join("init.luau").display()
        );
    }
}

#[test]
fn the_wally_fixture_lists_the_same_aliases_in_the_manifest_and_the_mapping() {
    let root = fixture("wally-project");
    let manifest = fs::read_to_string(root.join("wally.toml")).unwrap();
    let mapping: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("mint-packages.json")).unwrap())
            .unwrap();
    for (alias, entry) in mapping.as_object().unwrap() {
        if entry["source"].as_str() != Some("wally") {
            continue;
        }
        let from = entry["from"].as_str().unwrap();
        assert_eq!(
            alias, from,
            "the fixture maps aliases 1:1 with manifest keys"
        );
        assert!(
            manifest.contains(&format!("{from} = \"")),
            "the manifest must list the dependency key {from}"
        );
    }
}

#[test]
fn the_service_prologue_stays_on_the_header_line_in_declaration_order() {
    // Round 13 must keep the one-name form byte-identical; the block form
    // added later uses the same lowering.
    let source = "className ServiceUser\nservice Players, RunService\nfunc IsRunning(): boolean\n    return RunService:IsRunning()\nend\n";
    let (out, _) =
        mint_core::codegen::compile(Path::new("ServiceUser.mint"), source, Some(Side::Shared))
            .expect("a class with two services must compile");
    assert!(
        out.contains("local Players = game:GetService(\"Players\"); local RunService = game:GetService(\"RunService\");"),
        "{out}"
    );
    // The declarations share one line with the header line that declares them.
    let line = out
        .lines()
        .find(|line| line.contains("local Players = game:GetService"))
        .expect("the service prologue must be on one line");
    assert!(
        line.contains("local RunService = game:GetService"),
        "{line}"
    );
    assert!(full_moon::parse(&out).is_ok());
}

#[test]
fn an_inferred_service_gets_a_prologue_line_before_the_runtime_require() {
    // Inference is a whole-project pass, so this goes through a real build:
    // a class that *uses* RunService without declaring it.
    let scratch = Scratch::new("manual-project");
    fs::write(
        scratch.0.join("src/InferService.mint"),
        "--!strict\nclassName InferService\nfunc IsRunning(): boolean\n    return RunService:IsRunning()\nend\n",
    )
    .unwrap();
    // The golden comparison is not used here; the file is new.
    build_report_with_mode(&scratch.0, BuildTarget::Roblox, Some(Mode::Debug))
        .expect("a class with an inferred service must compile");
    let out = fs::read_to_string(scratch.0.join("out/shared/InferService.luau")).unwrap();
    let service = out
        .find("local RunService = game:GetService(\"RunService\");")
        .expect("the inferred service must be obtained");
    let runtime = out
        .find("require(script.Parent.Parent.Mint.Object)")
        .or_else(|| out.find("require(script.Parent.Mint.Object)"))
        .expect("the runtime require must be present");
    assert!(service < runtime, "{out}");
    assert!(full_moon::parse(&out).is_ok());
}

#[test]
fn header_list_edges() {
    // Round 13 M3: the one-name form accepts a trailing comma.
    let (out, _) = mint_core::codegen::compile(
        Path::new("Edge.mint"),
        "className A\nservice Players,\nfunc F(): number\n return 1\nend\n",
        Some(Side::Shared),
    )
    .expect("a trailing comma is accepted in the one-name form");
    assert!(
        out.contains("local Players = game:GetService(\"Players\");"),
        "{out}"
    );
    // A bare `service` with no names is an error.
    assert_eq!(
        mint_core::codegen::compile(
            Path::new("Edge.mint"),
            "className A\nservice\n",
            Some(Side::Shared)
        )
        .unwrap_err()
        .0[0]
            .code,
        "MINT0101"
    );
    // An unterminated block is a located error at the block's opening line.
    assert_eq!(
        mint_core::codegen::compile(
            Path::new("Edge.mint"),
            "className A\nservice {\n",
            Some(Side::Shared)
        )
        .unwrap_err()
        .0[0]
            .code,
        "MINT0101"
    );
}

#[test]
fn one_line_blocks_and_empty_blocks() {
    // The documented style is one name per line, but a block on one line is
    // the same declaration and must compile the same way.
    let (out, _) = mint_core::codegen::compile(
        Path::new("Edge.mint"),
        "className A\nservice { Players, RunService }\npackage { Greeter }\nfunc F(): number\n return 1\nend\n",
        Some(Side::Shared),
    )
    .expect("one-line blocks must compile");
    assert!(
        out.contains("local Players = game:GetService(\"Players\");"),
        "{out}"
    );
    assert!(
        out.contains("local RunService = game:GetService(\"RunService\");"),
        "{out}"
    );
    // An empty block in either declaration declares nothing and compiles.
    let (out, _) = mint_core::codegen::compile(
        Path::new("Edge.mint"),
        "className A\nservice {}\npackage {}\nfunc F(): number\n return 1\nend\n",
        Some(Side::Shared),
    )
    .expect("empty blocks declare nothing and compile");
    assert!(
        !out.contains("game:GetService"),
        "an empty block must not emit service locals: {out}"
    );
    // An empty block on its own lines is the same.
    let (out, _) = mint_core::codegen::compile(
        Path::new("Edge.mint"),
        "className A\nservice {\n}\npackage {\n}\nfunc F(): number\n return 1\nend\n",
        Some(Side::Shared),
    )
    .expect("empty multi-line blocks declare nothing and compile");
    assert!(!out.contains("game:GetService"), "{out}");
    // Tokens after a closing `}` on the opening line are errors.
    assert_eq!(
        mint_core::codegen::compile(
            Path::new("Edge.mint"),
            "className A\nservice { Players } Players\nfunc F(): number\n return 1\nend\n",
            Some(Side::Shared),
        )
        .unwrap_err()
        .0[0]
            .code,
        "MINT0101"
    );
}
