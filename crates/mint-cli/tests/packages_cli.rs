//! Round 13, M4: `mint packages` and `mint packages sync`, run against the
//! real binary in temporary directories. Nothing here runs in the repository
//! or in the home directory. The fixtures are hand-made; the Wally manifest
//! format is the one recorded in `tests/fixtures/packages/wally.toml` (from
//! the Wally documentation, see `docs/PACKAGES_SPIKE.md`).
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
            "mint-packages-cli-{}-{}",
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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// A project directory with a `mint.config`; optionally a Wally manifest and
/// the link files Wally would produce for its dependencies.
struct Project {
    dir: Temp,
}
impl Project {
    fn new(name: &str) -> Self {
        let dir = Temp::new(name);
        fs::write(dir.path().join("mint.config"), "mode = debug\n").expect("mint.config");
        Project { dir }
    }
    fn wally(self, deps: &str, dev_deps: &str, server_deps: &str) -> Self {
        let mut manifest =
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n"
                .to_owned();
        if !deps.is_empty() {
            manifest.push_str("\n[dependencies]\n");
            manifest.push_str(deps);
        }
        if !server_deps.is_empty() {
            manifest.push_str("\n[server-dependencies]\n");
            manifest.push_str(server_deps);
        }
        if !dev_deps.is_empty() {
            manifest.push_str("\n[dev-dependencies]\n");
            manifest.push_str(dev_deps);
        }
        fs::write(self.dir.path().join("wally.toml"), manifest).expect("wally.toml");
        // The link files Wally install would produce; the mapping reader
        // checks that every `$path` exists.
        let link = |realm: &str, alias: &str| {
            fs::create_dir_all(self.dir.path().join(realm)).expect("realm folder");
            fs::write(
                self.dir.path().join(realm).join(format!("{alias}.lua")),
                "return require(\"link\")\n",
            )
            .expect("link file");
        };
        for line in deps
            .lines()
            .chain(server_deps.lines())
            .chain(dev_deps.lines())
        {
            let alias = line.split('=').next().unwrap_or("").trim().to_owned();
            if alias.is_empty() {
                continue;
            }
            if dev_deps.lines().any(|l| l.trim_start().starts_with(&alias)) {
                link("DevPackages", &alias);
            } else if server_deps
                .lines()
                .any(|l| l.trim_start().starts_with(&alias))
            {
                link("ServerPackages", &alias);
            } else {
                link("Packages", &alias);
            }
        }
        self
    }
    fn write(&self, rel: &str, text: &str) {
        let path = self.dir.path().join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("create parent");
        fs::write(path, text).expect("write file");
    }
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.dir.path().join(rel)).expect("read file")
    }
    fn exists(&self, rel: &str) -> bool {
        self.dir.path().join(rel).exists()
    }
    fn run(&self, args: &[&str]) -> Output {
        mint(args, self.dir.path())
    }
}

const PROMISE_DEP: &str = "Promise = \"evaera/promise@2.0.1\"\n";
const FASTSPAWN_DEP: &str = "FastSpawn = \"example/fastspawn@1.2.0\"\n";

#[test]
fn two_word_sync_help_is_the_sync_help_every_way_in() {
    let dir = Temp::new("help-forms");
    let via_help = mint(&["help", "packages", "sync"], dir.path());
    let via_two_arg_flag = mint(&["packages", "sync", "--help"], dir.path());
    let via_one_arg_flag = mint(&["packages sync", "--help"], dir.path());
    for output in [&via_help, &via_two_arg_flag, &via_one_arg_flag] {
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let stdout = text(&output.stdout);
        assert!(stdout.contains("Usage: mint packages sync"), "{stdout}");
        assert!(stdout.contains("--check"), "{stdout}");
        assert!(stdout.contains("--remove-stale"), "{stdout}");
        assert!(stdout.contains("--no-install"), "{stdout}");
    }
    assert_eq!(
        text(&via_help.stdout),
        text(&via_two_arg_flag.stdout),
        "the two invocations print the same help"
    );
}

#[test]
fn the_overview_lists_both_packages_commands() {
    let dir = Temp::new("overview");
    let output = mint(&["--help"], dir.path());
    let stdout = text(&output.stdout);
    assert!(stdout.contains("packages [project-directory]"), "{stdout}");
    assert!(
        stdout.contains("packages sync [project-directory]"),
        "{stdout}"
    );
    for line in stdout.lines() {
        assert!(line.chars().count() <= 80, "over 80 columns: {line:?}");
    }
}

#[test]
fn a_project_directory_named_sync_is_reachable_after_packages() {
    // `sync` after `packages` is the subcommand, never a directory name;
    // a literal directory is reachable as `mint packages ./sync`.
    let dir = Temp::new("named-sync");
    fs::create_dir_all(dir.path().join("sync")).expect("mkdir sync");
    fs::write(
        dir.path().join("sync").join("mint.config"),
        "mode = debug\n",
    )
    .expect("mint.config");
    let output = mint(&["packages", "./sync"], dir.path());
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}

#[test]
fn list_with_no_mapping_file_says_so_and_exits_0() {
    let project = Project::new("list-absent");
    let output = project.run(&["packages"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("no mint-packages.json"), "{stdout}");
    assert!(stdout.contains("mint packages sync"), "{stdout}");
}

#[test]
fn list_prints_the_entries_with_realm_and_source() {
    let project = Project::new("list-valid").wally(PROMISE_DEP, "", FASTSPAWN_DEP);
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let output = project.run(&["packages"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("mint-packages.json — 2 package(s)"),
        "{stdout}"
    );
    assert!(stdout.contains("Promise"), "{stdout}");
    assert!(stdout.contains("Packages/Promise.lua"), "{stdout}");
    assert!(stdout.contains("shared"), "{stdout}");
    assert!(stdout.contains("wally (from Promise)"), "{stdout}");
    assert!(stdout.contains("server"), "{stdout}");
    assert!(stdout.contains("FastSpawn"), "{stdout}");
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn sync_does_not_map_dev_dependencies_and_says_so() {
    // [dev-dependencies] are never synced (D194): they are counted for the
    // one-line report and dropped before the engine sees them, so a manifest
    // with only dev dependencies writes no mapping file.
    let project =
        Project::new("sync-dev-only").wally("", "TestHelper = \"example/testhelper@0.3.0\"\n", "");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("1 dev-dependencies were not mapped (Mint does not support DevPackages)"),
        "{stdout}"
    );
    assert!(!stdout.contains("TestHelper"), "{stdout}");
    assert!(!project.exists("mint-packages.json"));
    // --check reports the same and still never runs anything.
    let output = project.run(&["packages", "sync", "--check"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(
        text(&output.stdout)
            .contains("1 dev-dependencies were not mapped (Mint does not support DevPackages)"),
        "{}",
        text(&output.stdout)
    );
}

const UNMAPPED_PROJECT: &str = "{\"name\":\"t\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"MintShared\":{\"$path\":\"out/shared\"}}}}\n";
const MAPPED_PROJECT: &str = "{\"name\":\"t\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"MintShared\":{\"$path\":\"out/shared\"},\"Packages\":{\"$path\":\"Packages\"},\"DevPackages\":{\"$path\":\"DevPackages\"}},\"ServerScriptService\":{\"MintServer\":{\"$path\":\"out/server\"},\"ServerPackages\":{\"$path\":\"ServerPackages\"}}}}\n";

#[test]
fn list_reports_the_unmapped_wally_folders_with_the_exact_snippet() {
    let project = Project::new("list-wally-gap").wally(
        PROMISE_DEP,
        "TestHelper = \"example/testhelper@0.3.0\"\n",
        FASTSPAWN_DEP,
    );
    project.write("default.project.json", UNMAPPED_PROJECT);
    let output = project.run(&["packages"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    for folder in ["Packages", "ServerPackages", "DevPackages"] {
        assert!(
            stdout.contains(&format!("does not map the {folder} folder on disk")),
            "{stdout}"
        );
        assert!(
            stdout.contains(&format!("\"{folder}\": {{ \"$path\": \"{folder}\" }}")),
            "{stdout}"
        );
    }
    assert!(stdout.contains("ReplicatedStorage"), "{stdout}");
    assert!(stdout.contains("ServerScriptService"), "{stdout}");
    // Packages is offered (a wally.toml exists); the Wally-managed folders
    // Mint does not create are read-only help with the hand-written wording.
    assert!(stdout.contains("mint packages sync"), "{stdout}");
    assert!(
        stdout.contains("does not map the Packages folder on disk; add"),
        "{stdout}"
    );
    for folder in ["ServerPackages", "DevPackages"] {
        let line = stdout
            .lines()
            .find(|line| line.contains(&format!("does not map the {folder} folder")))
            .unwrap_or_default();
        assert!(
            line.contains("Mint does not offer to write it") && line.contains("by hand"),
            "{folder}: {stdout}"
        );
        assert!(
            !line.contains("mint packages sync"),
            "the read-only folder must not point at the offer: {folder}: {stdout}"
        );
    }
    // The read-only list never writes the Rojo project.
    assert_eq!(project.read("default.project.json"), UNMAPPED_PROJECT);
}

#[test]
fn list_is_quiet_about_wally_folders_once_they_are_mapped() {
    let project = Project::new("list-wally-gap-mapped").wally(PROMISE_DEP, "", FASTSPAWN_DEP);
    project.write("default.project.json", MAPPED_PROJECT);
    let output = project.run(&["packages"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(!stdout.contains("does not map"), "{stdout}");
}

#[test]
fn list_without_a_default_project_file_reports_no_wally_gap() {
    let project = Project::new("list-wally-gap-noproject").wally(PROMISE_DEP, "", "");
    let output = project.run(&["packages"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(!stdout.contains("does not map"), "{stdout}");
}

#[test]
fn list_with_invalid_json_exits_1_with_the_diagnostic() {
    let project = Project::new("list-invalid-json");
    project.write("mint-packages.json", "{ oops\n");
    let output = project.run(&["packages"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output.stderr).contains("MINT1601"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn list_with_a_missing_path_exits_1_and_names_the_install() {
    let project = Project::new("list-missing-path");
    project.write(
        "mint-packages.json",
        "{\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"source\": \"wally\",\n    \"from\": \"Promise\"\n  }\n}\n",
    );
    let output = project.run(&["packages"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("MINT1602"), "{stderr}");
    assert!(stderr.contains("note:"), "{stderr}");
}

#[test]
fn list_with_a_service_name_alias_exits_1() {
    let project = Project::new("list-service-alias");
    project.write("lib/Players.luau", "return {}\n");
    project.write(
        "mint-packages.json",
        "{\n  \"Players\": {\n    \"$path\": \"lib/Players.luau\",\n    \"source\": \"manual\"\n  }\n}\n",
    );
    let output = project.run(&["packages"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output.stderr).contains("MINT1603"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn packages_in_a_directory_without_mint_config_exits_2() {
    let dir = Temp::new("list-no-project");
    for args in [&["packages"][..], &["packages", "sync"][..]] {
        let output = mint(args, dir.path());
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            text(&output.stderr).contains("not a Mint project"),
            "{}",
            text(&output.stderr)
        );
    }
}

#[test]
fn sync_creates_the_mapping_and_second_run_is_up_to_date() {
    let project = Project::new("sync-create").wally(
        PROMISE_DEP,
        "TestHelper = \"example/testhelper@0.3.0\"\n",
        FASTSPAWN_DEP,
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("added Promise"), "{stdout}");
    assert!(stdout.contains("added FastSpawn"), "{stdout}");
    assert!(
        stdout.contains("1 dev-dependencies were not mapped (Mint does not support DevPackages)"),
        "{stdout}"
    );
    assert!(!stdout.contains("added TestHelper"), "{stdout}");
    assert!(stdout.contains("written"), "{stdout}");
    let mapping = project.read("mint-packages.json");
    assert!(
        mapping.contains("\"$path\": \"Packages/Promise.lua\""),
        "{mapping}"
    );
    assert!(mapping.contains("\"realm\": \"server\""), "{mapping}");
    assert!(!mapping.contains("\"dev\": true"), "{mapping}");
    assert!(!mapping.contains("TestHelper"), "{mapping}");
    assert!(mapping.contains("\"from\": \"Promise\""), "{mapping}");
    assert!(mapping.contains("\"source\": \"wally\""), "{mapping}");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(
        text(&output.stdout).contains("mint-packages.json is up to date."),
        "{}",
        text(&output.stdout)
    );
}

#[test]
fn check_reports_behind_writes_nothing_and_exits_1() {
    let project = Project::new("check-behind").wally(PROMISE_DEP, "", "");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0));
    project.write(
        "wally.toml",
        "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\nNewDep = \"example/newdep@1.0.0\"\n",
    );
    project.write("Packages/NewDep.lua", "return require(\"link\")\n");
    let before = project.read("mint-packages.json");
    let output = project.run(&["packages", "sync", "--check"]);
    assert_eq!(output.status.code(), Some(1));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("no changes will be written; what sync would do:"),
        "{stdout}"
    );
    assert!(stdout.contains("added NewDep"), "{stdout}");
    assert!(stdout.contains("is behind wally.toml"), "{stdout}");
    assert_eq!(
        project.read("mint-packages.json"),
        before,
        "--check must not write"
    );
}

#[test]
fn check_up_to_date_exits_0() {
    let project = Project::new("check-uptodate").wally(PROMISE_DEP, "", "");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0));
    let output = project.run(&["packages", "sync", "--check"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(
        text(&output.stdout).contains("mint-packages.json is up to date."),
        "{}",
        text(&output.stdout)
    );
}

#[test]
fn stale_entries_are_kept_then_removed_with_the_flag() {
    let project = Project::new("stale-cycle").wally(PROMISE_DEP, "", "");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0));
    // The manifest drops the dependency; the mapping entry stays, stale.
    project.write(
        "wally.toml",
        "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n",
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("stale: Promise"), "{stdout}");
    assert!(
        project.read("mint-packages.json").contains("Promise"),
        "a stale entry is kept without the flag"
    );
    // --check with --remove-stale reports behind and writes nothing.
    let before = project.read("mint-packages.json");
    let output = project.run(&["packages", "sync", "--check", "--remove-stale"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        project.read("mint-packages.json"),
        before,
        "--check must not write"
    );
    // the explicit flag removes it.
    let output = project.run(&["packages", "sync", "--remove-stale"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("removed stale: Promise"));
    assert!(!project.read("mint-packages.json").contains("Promise"));
}

#[test]
fn manual_entries_are_never_removed() {
    let project = Project::new("manual-kept").wally("", "", "");
    project.write("lib/Greeter.luau", "return {}\n");
    project.write(
        "mint-packages.json",
        "{\n  \"Greeter\": {\n    \"$path\": \"lib/Greeter.luau\",\n    \"source\": \"manual\"\n  }\n}\n",
    );
    let output = project.run(&["packages", "sync", "--remove-stale"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(project.read("mint-packages.json").contains("Greeter"));
}

#[test]
fn a_developer_rename_is_kept_and_never_re_added() {
    let project = Project::new("rename-kept").wally(PROMISE_DEP, "", "");
    project.write(
        "mint-packages.json",
        "{\n  \"MyPromise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"from\": \"Promise\",\n    \"realm\": \"shared\",\n    \"source\": \"wally\"\n  }\n}\n",
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("kept MyPromise (renamed by you)"),
        "{stdout}"
    );
    let mapping = project.read("mint-packages.json");
    assert!(mapping.contains("MyPromise"), "{mapping}");
    assert!(!mapping.contains("\"Promise\":"), "{mapping}");
}

#[test]
fn a_developer_path_edit_is_kept() {
    let project = Project::new("edit-kept").wally(PROMISE_DEP, "", "");
    project.write("lib/Custom.lua", "return {}\n");
    project.write(
        "mint-packages.json",
        "{\n  \"Promise\": {\n    \"$path\": \"lib/Custom.lua\",\n    \"from\": \"Promise\",\n    \"realm\": \"shared\",\n    \"source\": \"wally\"\n  }\n}\n",
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(
        text(&output.stdout).contains("kept Promise (path overridden by you)"),
        "{}",
        text(&output.stdout)
    );
    assert!(
        project
            .read("mint-packages.json")
            .contains("lib/Custom.lua")
    );
}

#[test]
fn a_manual_entry_at_the_desired_alias_is_never_clobbered() {
    let project = Project::new("conflict-manual").wally(PROMISE_DEP, "", FASTSPAWN_DEP);
    project.write("lib/MyPromise.luau", "return {}\n");
    project.write(
        "mint-packages.json",
        "{\n  \"Promise\": {\n    \"$path\": \"lib/MyPromise.luau\",\n    \"source\": \"manual\"\n  }\n}\n",
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("conflict: Promise"), "{stdout}");
    assert!(stdout.contains("added FastSpawn"), "{stdout}");
    let mapping = project.read("mint-packages.json");
    assert!(mapping.contains("lib/MyPromise.luau"), "{mapping}");
    assert!(mapping.contains("FastSpawn"), "{mapping}");
    assert!(
        text(&output.stdout).contains("nothing was overwritten"),
        "{}",
        text(&output.stdout)
    );
}

#[test]
fn an_unparseable_mapping_file_stops_sync_and_writes_nothing() {
    let project = Project::new("sync-invalid-mapping").wally(PROMISE_DEP, "", "");
    project.write("mint-packages.json", "{ oops\n");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output.stderr).contains("MINT1601"),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(
        project.read("mint-packages.json"),
        "{ oops\n",
        "nothing was written"
    );
    assert!(project.dir.path().read_dir().expect("list").all(|entry| {
        !entry
            .expect("entry")
            .file_name()
            .to_string_lossy()
            .starts_with(".mint-packages.json.tmp-")
    }));
}

#[test]
fn an_unreadable_manifest_stops_sync_and_writes_nothing() {
    let project = Project::new("sync-invalid-toml");
    project.write("wally.toml", "[package\nname = 3\n");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output.stdout), "", "stdout carries no sync output");
    assert!(!project.exists("mint-packages.json"), "nothing was written");
}

#[test]
fn removing_stale_without_a_detected_manifest_removes_nothing() {
    let project = Project::new("no-manifest-remove").wally(PROMISE_DEP, "", "");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0));
    fs::remove_file(project.dir.path().join("wally.toml")).expect("remove manifest");
    let output = project.run(&["packages", "sync", "--remove-stale"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("note: --remove-stale had no manifest to check against"),
        "{stdout}"
    );
    assert!(
        project.read("mint-packages.json").contains("Promise"),
        "nothing was removed without a manifest"
    );
}

#[test]
fn sync_in_a_directory_without_mint_config_exits_2() {
    let dir = Temp::new("sync-no-project");
    let output = mint(&["packages", "sync"], dir.path());
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("not a Mint project"));
}

#[test]
fn sync_unknown_flag_exits_2() {
    let project = Project::new("sync-bad-flag");
    let output = project.run(&["packages", "sync", "--bogus"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("--bogus"));
}

#[test]
fn sync_writes_nothing_when_there_is_nothing_to_write() {
    // A Wally manifest with no dependencies and no mapping file: the command
    // must not create an empty mapping file.
    let project = Project::new("sync-nothing");
    project.write(
        "wally.toml",
        "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n",
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(
        !project.exists("mint-packages.json"),
        "no empty file was created"
    );
}

// D191: the Rojo mapping offer only fires when there is something to
// map — at least one entry in mint-packages.json or at least one
// dependency in a detected manifest. These run non-interactively (stdin
// is not a terminal), so the offer never prompts; the gate itself is
// covered by in-crate tests in packages.rs (scripted input).
#[test]
fn sync_manifest_only_proceeds() {
    // A manifest with a dependency, no mapping file: sync writes the
    // file and says what it did.
    let project = Project::new("offer-manifest-only").wally(PROMISE_DEP, "", "");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("added Promise"), "{stdout}");
    assert!(!stdout.contains("nothing to sync"), "{stdout}");
}

#[test]
fn sync_entries_only_no_manifest_still_has_something_to_map() {
    // A hand-made mapping entry and no manifest: sync says so, exits 0,
    // and does not print the nothing-to-sync line.
    let project = Project::new("offer-entries-only");
    project.write("lib/Greeter.luau", "return {}\n");
    project.write(
        "mint-packages.json",
        "{\n  \"Greeter\": {\n    \"$path\": \"lib/Greeter.luau\",\n    \"source\": \"manual\"\n  }\n}\n",
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("no supported package manager found"),
        "{stdout}"
    );
    assert!(
        stdout.contains("mint-packages.json was left unchanged."),
        "{stdout}"
    );
    assert!(!stdout.contains("nothing to sync"), "{stdout}");
    assert!(
        project.read("mint-packages.json").contains("Greeter"),
        "the hand-made entry is kept"
    );
}

#[test]
fn sync_both_manifest_and_entries_proceeds() {
    let project = Project::new("offer-both").wally(PROMISE_DEP, "", "");
    project.write("lib/Greeter.luau", "return {}\n");
    project.write(
        "mint-packages.json",
        "{\n  \"Greeter\": {\n    \"$path\": \"lib/Greeter.luau\",\n    \"source\": \"manual\"\n  }\n}\n",
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("added Promise"), "{stdout}");
    assert!(!stdout.contains("nothing to sync"), "{stdout}");
    assert!(project.read("mint-packages.json").contains("Greeter"));
}

#[test]
fn sync_neither_says_nothing_to_sync() {
    // No manifest and no mapping file: there is nothing to sync, and
    // the command must not pretend otherwise.
    let project = Project::new("offer-neither-file");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("nothing to sync"), "{stdout}");
    assert!(!project.exists("mint-packages.json"));
}

#[test]
fn sync_neither_empty_manifest_says_nothing_to_sync() {
    // A Wally manifest with no dependencies and no mapping file: an
    // empty project stays unprompted and no empty file is created.
    let project = Project::new("offer-neither-empty-manifest");
    project.write(
        "wally.toml",
        "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n",
    );
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("nothing to sync"), "{stdout}");
    assert!(!project.exists("mint-packages.json"));
}

#[test]
fn sync_is_non_interactive_and_never_prompts() {
    // stdin is not a terminal for this invocation: the offer cannot
    // fire, whatever the project holds. No question text may appear.
    let project = Project::new("offer-noninteractive").wally(PROMISE_DEP, "", "");
    project.write("Packages/FastSpawn.lua", "return require(\"link\")\n");
    let output = project.run(&["packages", "sync"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);
    for stream in [&stdout, &stderr] {
        assert!(!stream.contains("Write these changes?"), "{stream}");
        assert!(!stream.contains("Map '"), "{stream}");
    }
}

// ---------------------------------------------------------------------------
// Round 13 item C: `mint packages sync` runs `wally install` LAST (D196).
// The fixtures here create a fake `wally` in a private directory and put
// exactly that directory on PATH — the tests never see a real wally and
// never touch the network. Unix-only (the fake is a shell script).
#[cfg(unix)]
mod wally_install {
    use super::*;

    fn mint_with_env(args: &[&str], cwd: &Path, envs: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mint"));
        command.args(args).current_dir(cwd).env("NO_COLOR", "1");
        for (key, value) in envs {
            command.env(key, value);
        }
        command.output().expect("run mint")
    }

    fn fake_wally(root: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let bin = root.join("fake-bin");
        fs::create_dir_all(&bin).expect("fake bin dir");
        let script = bin.join("wally");
        fs::write(
            &script,
            "#!/bin/sh\n             if [ \"$1\" = \"--version\" ]; then echo 'wally 0.3.2'; exit 0; fi\n             if [ \"$1\" = \"install\" ]; then\n             \techo \"fake-wally install ran in $PWD\" >> \"$WALLY_MARKER\"\n             \tif [ -f mint-packages.json ]; then echo 'mapping-existed: yes' >> \"$WALLY_MARKER\"; else echo 'mapping-existed: no' >> \"$WALLY_MARKER\"; fi\n             \techo 'Installing 1 packages (fake)'\n             \techo 'fake-wally stderr line' >&2\n             \texit \"${WALLY_EXIT:-0}\"\n             fi\n             exit 2\n",
        )
        .expect("fake wally");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("chmod fake wally");
        bin
    }

    fn marker(project: &Project) -> PathBuf {
        project.dir.path().join("wally-marker.txt")
    }

    #[test]
    fn sync_runs_wally_install_last_and_the_mapping_already_exists() {
        let project = Project::new("install-last").wally(PROMISE_DEP, "", "");
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
            ],
        );
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let log = text(&fs::read(&marker).unwrap_or_default());
        assert!(
            log.contains("fake-wally install ran in"),
            "the install must run: {log}"
        );
        assert!(
            log.contains("mapping-existed: yes"),
            "mint-packages.json must exist before `wally install` runs (LAST): {log}"
        );
        assert!(
            log.contains(project.dir.path().to_str().expect("utf8 project")),
            "the install must run in the project: {log}"
        );
        let stdout = text(&output.stdout);
        assert!(stdout.contains("mint-packages.json written"), "{stdout}");
        assert!(stdout.contains("Installing 1 packages (fake)"), "{stdout}");
        // stdin is not inherited; the live stderr line streams through.
        assert!(text(&output.stderr).contains("fake-wally stderr line"));
    }

    #[test]
    fn a_failing_install_is_a_warning_with_the_full_output_and_exit_0() {
        let project = Project::new("install-fails").wally(PROMISE_DEP, "", "");
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
                ("WALLY_EXIT", "3"),
            ],
        );
        assert_eq!(
            output.status.code(),
            Some(0),
            "a failing install must not change the exit code: {}",
            text(&output.stderr)
        );
        let stderr = text(&output.stderr);
        assert!(stderr.contains("warning"), "{stderr}");
        assert!(stderr.contains("exit code 3"), "{stderr}");
        // The full detail list: every line the install printed is replayed.
        assert!(stderr.contains("Installing 1 packages (fake)"), "{stderr}");
        assert!(stderr.contains("fake-wally stderr line"), "{stderr}");
        // The sync itself still wrote the mapping.
        assert!(project.exists("mint-packages.json"));
        let stdout = text(&output.stdout);
        assert!(stdout.contains("mint-packages.json written"), "{stdout}");
    }

    #[test]
    fn check_never_runs_the_install() {
        let project = Project::new("install-check").wally(PROMISE_DEP, "", "");
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync", "--check"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
            ],
        );
        // Behind (no mapping file yet): findings exit, and no install ran.
        assert_eq!(output.status.code(), Some(1), "{}", text(&output.stdout));
        assert!(!marker.exists(), "--check must not run `wally install`");
    }

    #[test]
    fn no_install_flag_skips_the_install() {
        let project = Project::new("install-off").wally(PROMISE_DEP, "", "");
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync", "--no-install"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
            ],
        );
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert!(!marker.exists(), "--no-install must skip `wally install`");
        assert!(project.exists("mint-packages.json"));
    }

    fn dangerous_manual_mapping(alias: &str, path: &str) -> String {
        format!(
            "{{\n  \"{alias}\": {{\n    \"$path\": \"{path}\",\n    \"source\": \"manual\"\n  }}\n}}\n"
        )
    }

    fn project_with_manual_in(folder: &str) -> Project {
        // A Wally manifest with no dependencies (so the sync itself is a
        // no-op, not that it matters here) and a hand-made package inside a
        // folder `wally install` deletes and recreates — the owner's case
        // from the Round 13 verification (MINT1608).
        let project = Project::new("guard").wally("", "", "");
        project.write(&format!("{folder}/Hand-made.lua"), "return nil\n");
        project.write(
            "mint-packages.json",
            &dangerous_manual_mapping("HandMade", &format!("{folder}/Hand-made.lua")),
        );
        project
    }

    #[test]
    fn guard_skips_the_install_for_all_three_folders() {
        for folder in ["Packages", "ServerPackages", "DevPackages"] {
            let project = project_with_manual_in(folder);
            let fake = fake_wally(project.dir.path());
            let marker = marker(&project);
            let output = mint_with_env(
                &["packages", "sync"],
                project.dir.path(),
                &[
                    ("PATH", fake.to_str().expect("utf8 fake bin")),
                    ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
                ],
            );
            let stderr = text(&output.stderr);
            assert_eq!(output.status.code(), Some(0), "{folder}: {stderr}");
            assert!(
                !marker.exists(),
                "{folder}: `wally install` must not run non-interactively: {stderr}"
            );
            assert!(
                stderr.contains("manual package inside a folder"),
                "{folder}: {stderr}"
            );
            assert!(stderr.contains(folder), "{folder}: {stderr}");
            assert!(
                stderr.contains("deletes and recreates"),
                "{folder}: {stderr}"
            );
            assert!(stderr.contains("was not run"), "{folder}: {stderr}");
            assert!(stderr.contains("ManualPackages"), "{folder}: {stderr}");
            assert!(
                stderr.contains("cannot prevent a later manual `wally install`"),
                "{folder}: {stderr}"
            );
            // The sync itself still ran and the mapping file is untouched.
            assert!(project.exists("mint-packages.json"));
        }
    }

    #[test]
    fn guard_does_not_fire_for_wally_source_entries() {
        // A wally-source entry inside Packages/ is exactly what sync itself
        // writes; the guard must not touch it.
        let project = Project::new("guard-wally-source").wally(PROMISE_DEP, "", "");
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
            ],
        );
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        assert!(marker.exists(), "the install must still run: {stderr}");
        assert!(!stderr.contains("was not run"), "{stderr}");
    }

    #[test]
    fn guard_does_not_fire_for_a_manual_entry_in_manual_packages() {
        let project = Project::new("guard-manual-packages").wally("", "", "");
        project.write("ManualPackages/Hand-made.lua", "return nil\n");
        project.write(
            "mint-packages.json",
            &dangerous_manual_mapping("HandMade", "ManualPackages/Hand-made.lua"),
        );
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
            ],
        );
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        assert!(marker.exists(), "the install must still run: {stderr}");
    }

    #[test]
    fn no_install_flag_wins_over_the_guard() {
        // `--no-install` behaviour is unchanged: the flag is honoured before
        // the guard is ever consulted, and the mapping is still written.
        let project = project_with_manual_in("Packages");
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync", "--no-install"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
            ],
        );
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert!(!marker.exists());
        assert!(project.exists("mint-packages.json"));
    }

    #[test]
    fn check_flag_with_a_dangerous_entry_stays_check_only() {
        // `--check` prints what would change and exits with the findings
        // code; the guard is not reached and no install runs.
        let project = project_with_manual_in("Packages");
        // A real dependency the file lacks, so --check is behind (exit 1).
        project.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@4.0.0\"\n",
        );
        project.write("Packages/Promise.lua", "return require(\"link\")\n");
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync", "--check"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
            ],
        );
        assert_eq!(output.status.code(), Some(1), "{}", text(&output.stdout));
        assert!(!marker.exists(), "--check must not run `wally install`");
    }

    #[test]
    fn a_missing_wally_is_a_note_and_never_breaks_the_sync() {
        let project = Project::new("install-missing").wally(PROMISE_DEP, "", "");
        let empty = project.dir.path().join("empty-bin");
        fs::create_dir_all(&empty).expect("empty bin dir");
        let output = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[("PATH", empty.to_str().expect("utf8 empty bin"))],
        );
        assert_eq!(
            output.status.code(),
            Some(0),
            "a missing wally must not change the exit code: {}",
            text(&output.stderr)
        );
        assert!(
            text(&output.stdout).contains("`wally install` was not run"),
            "{}",
            text(&output.stdout)
        );
        assert!(project.exists("mint-packages.json"));
    }
}
