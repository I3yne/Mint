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

#[test]
fn cross_platform_d204_scan_link_note_and_doctor() {
    // Runs on both Unix and Windows CI without needing a shell fake `wally`.
    // 1) --no-install writes mint-packages.json and emits the Step 7 link note.
    let p1 = Project::new("xp-no-install");
    p1.write(
        "wally.toml",
        "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nknit = \"sleitnick/knit@1.7.0\"\n",
    );
    let out1 = p1.run(&["packages", "sync", "--no-install"]);
    let stdout1 = text(&out1.stdout);
    assert_eq!(out1.status.code(), Some(0), "{}", text(&out1.stderr));
    assert!(
        stdout1.contains("note:")
            && stdout1.contains("knit")
            && stdout1.contains("knit.lua")
            && stdout1.contains("Packages"),
        "{stdout1}"
    );
    assert!(p1.exists("mint-packages.json"));

    // 2) Step 4 scan across all 3 folders + manual label + `mint packages` + `mint doctor`.
    let p2 = Project::new("xp-scan");
    p2.write(
        "wally.toml",
        "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n\n[dev-dependencies]\nTestEz = \"roblox/testez@0.4.1\"\n",
    );
    p2.write(
        "Packages/_Index/evaera_promise@2.0.1/init.lua",
        "return {}\n",
    );
    p2.write("Packages/Promise.luau", "return {}\n");
    p2.write("DevPackages/TestEz.lua", "return {}\n");
    p2.write("ServerPackages/HandMade.lua", "return {}\n");
    p2.write(
        "mint-packages.json",
        "{\n  \"HandMade\": {\n    \"$path\": \"ServerPackages/HandMade.lua\",\n    \"source\": \"manual\"\n  }\n}\n",
    );
    let out2 = p2.run(&["packages", "sync"]);
    let err2 = text(&out2.stderr);
    assert_eq!(out2.status.code(), Some(0), "{err2}");
    assert!(err2.contains("ServerPackages/"), "{err2}");
    assert!(
        err2.contains("HandMade.lua (file; not recognised as Wally output; declared as a manual package in mint-packages.json)"),
        "{err2}"
    );
    assert!(!err2.contains("Promise.luau"), "{err2}");
    assert!(!err2.contains("TestEz.lua"), "{err2}");

    let list2 = p2.run(&["packages"]);
    assert!(
        text(&list2.stderr).contains("HandMade.lua"),
        "{}",
        text(&list2.stderr)
    );

    let doc2 = p2.run(&["doctor"]);
    assert!(
        text(&doc2.stderr).contains("HandMade.lua"),
        "{}",
        text(&doc2.stderr)
    );
}

// ---------------------------------------------------------------------------
// D204 (superseding the D196 order and extending D197):
// `mint packages sync` scans Wally-managed folders (`Packages`,
// `ServerPackages`, `DevPackages`) and runs `wally install` BEFORE writing
// `mint-packages.json`. Fake `wally` lives in a private temp directory on PATH
// and never touches the network.
#[cfg(unix)]
mod wally_install {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mint_with_env(args: &[&str], cwd: &Path, envs: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mint"));
        command.args(args).current_dir(cwd).env("NO_COLOR", "1");
        for (key, value) in envs {
            command.env(key, value);
        }
        command.output().expect("run mint")
    }

    /// Fake `wally` that records at the exact moment `wally install` is invoked:
    /// - whether `mint-packages.json` exists (`mapping-existed: yes|no`),
    /// - if it exists, copies its exact bytes to `$WALLY_SEEN_MAPPING`,
    /// - optionally cleans `Packages`/`ServerPackages`/`DevPackages` (`WALLY_CLEAN=1`),
    /// - optionally creates space-separated relative files (`WALLY_CREATE_LINKS`),
    /// - echoes stdout/stderr lines and exits `${WALLY_EXIT:-0}`.
    fn fake_wally(root: &Path) -> PathBuf {
        let bin = root.join("fake-bin");
        fs::create_dir_all(&bin).expect("fake bin dir");
        let script = bin.join("wally");
        let body = r#"#!/bin/sh
export PATH="$PATH:/usr/bin:/bin"
if [ "$1" = "--version" ]; then
    echo 'wally 0.3.2'
    exit 0
fi
if [ "$1" = "install" ]; then
    echo "fake-wally install ran in $PWD" >> "$WALLY_MARKER"
    if [ -f mint-packages.json ]; then
        echo "mapping-existed: yes" >> "$WALLY_MARKER"
        if [ -n "$WALLY_SEEN_MAPPING" ]; then
            cp mint-packages.json "$WALLY_SEEN_MAPPING"
        fi
    else
        echo "mapping-existed: no" >> "$WALLY_MARKER"
    fi
    if [ "${WALLY_CLEAN:-0}" = "1" ]; then
        rm -rf Packages ServerPackages DevPackages
    fi
    if [ -n "$WALLY_CREATE_LINKS" ]; then
        for rel in $WALLY_CREATE_LINKS; do
            mkdir -p "$(dirname "$rel")"
            printf 'return require("fake-link")\n' > "$rel"
        done
    fi
    echo 'Installing 1 packages (fake)'
    echo 'fake-wally stderr line' >&2
    exit "${WALLY_EXIT:-0}"
fi
exit 2
"#;
        fs::write(&script, body).expect("fake wally");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("chmod fake wally");
        bin
    }

    fn marker(project: &Project) -> PathBuf {
        project.dir.path().join("wally-marker.txt")
    }

    #[test]
    fn test_a_owner_repro_new_dependency_runs_install_before_writing_mapping() {
        // Owner's reproduction: fresh project, new ordinary dependency (knit) in
        // wally.toml, NO Packages folder on disk, fake wally creates
        // Packages/knit.lua. Install must run FIRST (when mint-packages.json
        // does not exist yet), then mint-packages.json is written, with no
        // MINT1602 error and exit 0.
        let project = Project::new("owner-repro-knit");
        project.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nknit = \"sleitnick/knit@1.7.0\"\n",
        );
        assert!(!project.exists("Packages"));
        assert!(!project.exists("mint-packages.json"));

        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let output = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8 fake bin")),
                ("WALLY_MARKER", marker.to_str().expect("utf8 marker")),
                ("WALLY_CREATE_LINKS", "Packages/knit.lua"),
            ],
        );
        let stdout = text(&output.stdout);
        let stderr = text(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(0),
            "stdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(!stderr.contains("MINT1602"), "stderr:\n{stderr}");
        assert!(!stdout.contains("MINT1602"), "stdout:\n{stdout}");
        assert!(
            !stderr.contains("could not be re-read"),
            "stderr:\n{stderr}"
        );

        let log = text(&fs::read(&marker).unwrap_or_default());
        assert!(
            log.contains("fake-wally install ran in"),
            "wally install must run; log:\n{log}\nstderr:\n{stderr}"
        );
        assert!(
            log.contains("mapping-existed: no"),
            "wally install must run BEFORE mint-packages.json is written: {log}"
        );
        assert!(project.exists("Packages/knit.lua"));
        let mapping = project.read("mint-packages.json");
        assert!(mapping.contains("\"knit\""), "{mapping}");
        assert!(
            mapping.contains("\"$path\": \"Packages/knit.lua\""),
            "{mapping}"
        );
        assert!(stdout.contains("Installing 1 packages (fake)"), "{stdout}");
        assert!(stderr.contains("fake-wally stderr line"), "{stderr}");
    }

    #[test]
    fn test_b_link_file_already_present_still_runs_install_before_writing_mapping() {
        let project = Project::new("install-every-time").wally(PROMISE_DEP, "", "");
        // Pre-populate mint-packages.json with Promise only, then add knit to
        // wally.toml AND pre-create Packages/knit.lua so all link files exist
        // before sync runs.
        project.write(
            "mint-packages.json",
            "{\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"from\": \"Promise\",\n    \"realm\": \"shared\",\n    \"source\": \"wally\"\n  }\n}\n",
        );
        let before_bytes = project.read("mint-packages.json");
        project.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\nknit = \"sleitnick/knit@1.7.0\"\n",
        );
        project.write("Packages/knit.lua", "return require(\"link\")\n");

        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        let seen_mapping = project.dir.path().join("seen-mapping.json");
        let output = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8")),
                ("WALLY_MARKER", marker.to_str().expect("utf8")),
                ("WALLY_SEEN_MAPPING", seen_mapping.to_str().expect("utf8")),
            ],
        );
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let log = text(&fs::read(&marker).unwrap_or_default());
        assert!(log.contains("mapping-existed: yes"), "{log}");
        assert_eq!(
            fs::read_to_string(&seen_mapping).expect("seen mapping"),
            before_bytes,
            "at the moment wally install ran, mint-packages.json still held its pre-sync bytes"
        );
        let after_bytes = project.read("mint-packages.json");
        assert!(after_bytes.contains("\"knit\""), "{after_bytes}");
        assert_ne!(after_bytes, before_bytes);

        // Second run with nothing behind and link files present: install STILL runs.
        let _ = fs::remove_file(&marker);
        let output2 = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8")),
                ("WALLY_MARKER", marker.to_str().expect("utf8")),
            ],
        );
        assert_eq!(output2.status.code(), Some(0), "{}", text(&output2.stderr));
        assert!(marker.exists(), "wally install must still run every time");
    }

    #[test]
    fn test_c_missing_or_misnamed_link_after_install_notes_without_failing_and_build_reports_mint1602()
     {
        let project = Project::new("missing-after-install");
        project.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nknit = \"sleitnick/knit@1.7.0\"\n",
        );
        project.write(
            "src/UseKnit.mint",
            "--!strict\nclassName UseKnit\npackage knit\n",
        );
        let fake = fake_wally(project.dir.path());
        let marker = marker(&project);
        // Fake wally creates a differently-named file so Packages/knit.lua is missing.
        let output = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8")),
                ("WALLY_MARKER", marker.to_str().expect("utf8")),
                ("WALLY_CREATE_LINKS", "Packages/other_name.lua"),
            ],
        );
        let stdout = text(&output.stdout);
        let stderr = text(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(0),
            "stdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(
            stdout.contains("note:")
                && stdout.contains("knit")
                && stdout.contains("knit.lua")
                && stdout.contains("Packages"),
            "expected link-file note in stdout:\n{stdout}"
        );
        assert!(project.exists("mint-packages.json"));

        // `mint packages` and `mint build` (and `mint check`) still report MINT1602.
        let list_out = project.run(&["packages"]);
        assert_eq!(list_out.status.code(), Some(1));
        assert!(
            text(&list_out.stderr).contains("MINT1602"),
            "{}",
            text(&list_out.stderr)
        );

        let build_out = project.run(&["build"]);
        assert_eq!(build_out.status.code(), Some(1));
        assert!(
            text(&build_out.stderr).contains("MINT1602"),
            "{}",
            text(&build_out.stderr)
        );

        // Recognised `.luau` link file also satisfies Step 7 without a missing-link note.
        let _ = fs::remove_file(project.dir.path().join("Packages/other_name.lua"));
        project.write("Packages/knit.luau", "return {}\n");
        let output_luau = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8")),
                ("WALLY_MARKER", marker.to_str().expect("utf8")),
            ],
        );
        assert_eq!(
            output_luau.status.code(),
            Some(0),
            "{}",
            text(&output_luau.stderr)
        );
        assert!(
            !text(&output_luau.stdout).contains("not found on disk"),
            "Packages/knit.luau must satisfy the link-file check:\n{}",
            text(&output_luau.stdout)
        );
    }

    #[test]
    fn test_d_no_install_check_missing_wally_and_failing_wally() {
        // 1) --no-install on fresh project: nothing runs, mapping written, note printed;
        //    later plain sync runs install and succeeds without MINT1602.
        let p_no_install = Project::new("d-no-install");
        p_no_install.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n",
        );
        let fake = fake_wally(p_no_install.dir.path());
        let m1 = marker(&p_no_install);
        let out1 = mint_with_env(
            &["packages", "sync", "--no-install"],
            p_no_install.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8")),
                ("WALLY_MARKER", m1.to_str().expect("utf8")),
                ("WALLY_CREATE_LINKS", "Packages/Promise.lua"),
            ],
        );
        assert_eq!(out1.status.code(), Some(0), "{}", text(&out1.stderr));
        assert!(!m1.exists(), "--no-install must not run wally");
        assert!(p_no_install.exists("mint-packages.json"));
        let stdout1 = text(&out1.stdout);
        assert!(
            stdout1.contains("note:")
                && stdout1.contains("Promise")
                && stdout1.contains("Promise.lua")
                && stdout1.contains("Packages")
                && stdout1.contains("wally install"),
            "stdout1:\n{stdout1}"
        );
        // Follow-up plain sync installs cleanly without failing on MINT1602.
        let out_followup = mint_with_env(
            &["packages", "sync"],
            p_no_install.dir.path(),
            &[
                ("PATH", fake.to_str().expect("utf8")),
                ("WALLY_MARKER", m1.to_str().expect("utf8")),
                ("WALLY_CREATE_LINKS", "Packages/Promise.lua"),
            ],
        );
        assert_eq!(
            out_followup.status.code(),
            Some(0),
            "{}",
            text(&out_followup.stderr)
        );
        assert!(
            m1.exists(),
            "plain sync after --no-install must run wally install"
        );
        assert!(!text(&out_followup.stderr).contains("MINT1602"));

        // 2) --check (and --check --no-install): nothing written, nothing run, no prompt.
        let p_check = Project::new("d-check");
        p_check.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n",
        );
        p_check.write("Packages/HandMade.lua", "return 1\n");
        let fake_c = fake_wally(p_check.dir.path());
        let mc = marker(&p_check);
        for args in [
            &["packages", "sync", "--check"][..],
            &["packages", "sync", "--check", "--no-install"][..],
        ] {
            let out_c = mint_with_env(
                args,
                p_check.dir.path(),
                &[
                    ("PATH", fake_c.to_str().expect("utf8")),
                    ("WALLY_MARKER", mc.to_str().expect("utf8")),
                ],
            );
            assert_eq!(
                out_c.status.code(),
                Some(1),
                "{args:?}: {}",
                text(&out_c.stdout)
            );
            assert!(!mc.exists(), "--check must not run wally install");
            assert!(
                !p_check.exists("mint-packages.json"),
                "--check must write nothing"
            );
            assert!(
                !text(&out_c.stderr).contains("[y/N]"),
                "--check must never prompt"
            );
        }

        // 3) wally not on PATH: warning with D196 details, mapping written, link note, exit 0.
        let p_missing = Project::new("d-missing-wally");
        p_missing.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n",
        );
        let empty_bin = p_missing.dir.path().join("empty-bin");
        fs::create_dir_all(&empty_bin).expect("empty bin");
        let out_m = mint_with_env(
            &["packages", "sync"],
            p_missing.dir.path(),
            &[("PATH", empty_bin.to_str().expect("utf8"))],
        );
        let stdout_m = text(&out_m.stdout);
        let stderr_m = text(&out_m.stderr);
        assert_eq!(out_m.status.code(), Some(0), "stderr:\n{stderr_m}");
        assert!(stderr_m.contains("warning:"), "stderr:\n{stderr_m}");
        assert!(stderr_m.contains("wally install"), "stderr:\n{stderr_m}");
        assert!(
            stderr_m.contains(empty_bin.to_str().expect("utf8")),
            "warning must name the PATH searched:\n{stderr_m}"
        );
        assert!(
            stderr_m.contains("does not prove"),
            "warning must state this does not prove Wally is missing:\n{stderr_m}"
        );
        assert!(
            stderr_m.contains("yourself"),
            "warning must say to run wally install yourself:\n{stderr_m}"
        );
        assert!(p_missing.exists("mint-packages.json"));
        assert!(
            stdout_m.contains("note:") && stdout_m.contains("Promise.lua"),
            "stdout:\n{stdout_m}"
        );

        // 4) wally install exits non-zero: warning with Wally's output, mapping written, exit 0.
        let p_fail = Project::new("d-failing-wally");
        p_fail.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n",
        );
        let fake_f = fake_wally(p_fail.dir.path());
        let mf = marker(&p_fail);
        let out_f = mint_with_env(
            &["packages", "sync"],
            p_fail.dir.path(),
            &[
                ("PATH", fake_f.to_str().expect("utf8")),
                ("WALLY_MARKER", mf.to_str().expect("utf8")),
                ("WALLY_EXIT", "3"),
            ],
        );
        let stderr_f = text(&out_f.stderr);
        assert_eq!(out_f.status.code(), Some(0), "stderr:\n{stderr_f}");
        assert!(stderr_f.contains("warning:"), "{stderr_f}");
        assert!(stderr_f.contains("exit code 3"), "{stderr_f}");
        assert!(
            stderr_f.contains("Installing 1 packages (fake)"),
            "{stderr_f}"
        );
        assert!(stderr_f.contains("fake-wally stderr line"), "{stderr_f}");
        assert!(stderr_f.contains("yourself"), "{stderr_f}");
        assert!(p_fail.exists("mint-packages.json"));
    }

    #[test]
    fn test_e_scan_cases_across_all_three_folders() {
        let manifest = "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nSharedA = \"a/a@1.0.0\"\nSharedB = \"b/b@1.0.0\"\n\n[server-dependencies]\nServerA = \"a/sa@1.0.0\"\nServerB = \"b/sb@1.0.0\"\n\n[dev-dependencies]\nDevA = \"a/da@1.0.0\"\nDevB = \"b/db@1.0.0\"\n";

        // (1) No folders on disk -> no finding, no prompt, install runs.
        {
            let project = Project::new("e1-no-folders");
            project.write("wally.toml", manifest);
            let fake = fake_wally(project.dir.path());
            let m = marker(&project);
            let out = mint_with_env(
                &["packages", "sync"],
                project.dir.path(),
                &[
                    ("PATH", fake.to_str().unwrap()),
                    ("WALLY_MARKER", m.to_str().unwrap()),
                ],
            );
            assert_eq!(out.status.code(), Some(0));
            assert!(m.exists(), "install must run when no folders exist");
            assert!(!text(&out.stderr).contains("not recognised"));
        }

        // (2) Only `_Index` and recognised `.lua` and `.luau` link files in all 3 folders -> no finding.
        {
            let project = Project::new("e2-recognised-only");
            project.write("wally.toml", manifest);
            for (folder, a, b) in [
                ("Packages", "SharedA", "SharedB"),
                ("ServerPackages", "ServerA", "ServerB"),
                ("DevPackages", "DevA", "DevB"),
            ] {
                project.write(
                    &format!("{folder}/_Index/pkg@1.0.0/init.lua"),
                    "return {}\n",
                );
                project.write(&format!("{folder}/{a}.lua"), "return {}\n");
                project.write(&format!("{folder}/{b}.luau"), "return {}\n");
            }
            let fake = fake_wally(project.dir.path());
            let m = marker(&project);
            let out = mint_with_env(
                &["packages", "sync"],
                project.dir.path(),
                &[
                    ("PATH", fake.to_str().unwrap()),
                    ("WALLY_MARKER", m.to_str().unwrap()),
                ],
            );
            let stderr = text(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{stderr}");
            assert!(
                m.exists(),
                "install must run when only _Index and recognised links exist: {stderr}"
            );
            assert!(!stderr.contains("not recognised"), "{stderr}");
        }

        // (3) Hand-made .lua, hand-made .luau, other extension, and folder — each separately in each of the 3 folders.
        for folder in ["Packages", "ServerPackages", "DevPackages"] {
            for (entry_name, is_dir, expected_kind) in [
                ("HandMade.lua", false, "file"),
                ("HandMade.luau", false, "file"),
                ("notes.txt", false, "file"),
                ("MySubPkg", true, "folder"),
            ] {
                let project = Project::new(&format!("e3-{folder}-{entry_name}"));
                project.write("wally.toml", manifest);
                if is_dir {
                    project.write(&format!("{folder}/{entry_name}/inside.luau"), "return {}\n");
                } else {
                    project.write(&format!("{folder}/{entry_name}"), "return {}\n");
                }
                let fake = fake_wally(project.dir.path());
                let m = marker(&project);
                let out = mint_with_env(
                    &["packages", "sync"],
                    project.dir.path(),
                    &[
                        ("PATH", fake.to_str().unwrap()),
                        ("WALLY_MARKER", m.to_str().unwrap()),
                    ],
                );
                let stderr = text(&out.stderr);
                assert_eq!(
                    out.status.code(),
                    Some(0),
                    "{folder}/{entry_name}: {stderr}"
                );
                assert!(
                    !m.exists(),
                    "{folder}/{entry_name}: install must be skipped"
                );
                assert!(stderr.contains(folder), "{stderr}");
                assert!(stderr.contains(entry_name), "{stderr}");
                assert!(stderr.contains(expected_kind), "{stderr}");
            }
        }

        // (4) .lua file whose alias is not in wally.toml: listed with removed-dependency wording.
        // (5) Same name with different letter case (`shareda.lua` vs `SharedA`, `_index` vs `_Index`): listed.
        for folder in ["Packages", "ServerPackages", "DevPackages"] {
            let wrong_case = match folder {
                "Packages" => "shareda.lua",
                "ServerPackages" => "servera.lua",
                _ => "deva.lua",
            };
            let project = Project::new(&format!("e4-e5-{folder}"));
            project.write("wally.toml", manifest);
            project.write(&format!("{folder}/OldRemoved.lua"), "return {}\n");
            project.write(&format!("{folder}/{wrong_case}"), "return {}\n");
            project.write(&format!("{folder}/_index/foo.lua"), "return {}\n");
            let fake = fake_wally(project.dir.path());
            let m = marker(&project);
            let out = mint_with_env(
                &["packages", "sync"],
                project.dir.path(),
                &[
                    ("PATH", fake.to_str().unwrap()),
                    ("WALLY_MARKER", m.to_str().unwrap()),
                ],
            );
            let stderr = text(&out.stderr);
            assert!(!m.exists());
            assert!(stderr.contains("OldRemoved.lua"), "{stderr}");
            assert!(stderr.contains(wrong_case), "{stderr}");
            assert!(stderr.contains("_index"), "{stderr}");
            assert!(
                stderr.contains("removed from wally.toml"),
                "must mention removed-dependency possibility:\n{stderr}"
            );
        }

        // (6) Contents of `_Index` never read: chmod 000 on Unix neither fails nor reports `_Index`.
        for folder in ["Packages", "ServerPackages", "DevPackages"] {
            let project = Project::new(&format!("e6-unreadable-index-{folder}"));
            project.write("wally.toml", manifest);
            let idx = project.dir.path().join(folder).join("_Index");
            fs::create_dir_all(idx.join("secret")).unwrap();
            fs::write(idx.join("secret/hidden.lua"), "return {}\n").unwrap();
            fs::set_permissions(&idx, fs::Permissions::from_mode(0o000)).unwrap();

            let fake = fake_wally(project.dir.path());
            let m = marker(&project);
            let out = mint_with_env(
                &["packages", "sync"],
                project.dir.path(),
                &[
                    ("PATH", fake.to_str().unwrap()),
                    ("WALLY_MARKER", m.to_str().unwrap()),
                ],
            );
            // Restore permissions so Temp::drop can clean up.
            fs::set_permissions(&idx, fs::Permissions::from_mode(0o755)).unwrap();

            let stderr = text(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{stderr}");
            assert!(
                m.exists(),
                "unreadable _Index must not block install: {stderr}"
            );
            assert!(!stderr.contains("_Index"), "{stderr}");
        }

        // (7) Subfolders are listed by name and never entered (even if chmod 000).
        {
            let project = Project::new("e7-subfolder-never-entered");
            project.write("wally.toml", manifest);
            let sub = project.dir.path().join("Packages/OpaqueFolder");
            fs::create_dir_all(&sub).unwrap();
            fs::write(sub.join("DoNotListMe.lua"), "return {}\n").unwrap();
            fs::set_permissions(&sub, fs::Permissions::from_mode(0o000)).unwrap();

            let fake = fake_wally(project.dir.path());
            let m = marker(&project);
            let out = mint_with_env(
                &["packages", "sync"],
                project.dir.path(),
                &[
                    ("PATH", fake.to_str().unwrap()),
                    ("WALLY_MARKER", m.to_str().unwrap()),
                ],
            );
            fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();

            let stderr = text(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{stderr}");
            assert!(!m.exists());
            assert!(
                stderr.contains("OpaqueFolder") && stderr.contains("folder"),
                "{stderr}"
            );
            assert!(
                !stderr.contains("DoNotListMe"),
                "must never enter subfolder:\n{stderr}"
            );
        }

        // (8) Manual entry in mint-packages.json gets "declared as a manual package in mint-packages.json"
        //     and sorts before unlabelled entries; same file without an entry is still listed.
        {
            let project = Project::new("e8-manual-label");
            project.write("wally.toml", manifest);
            project.write("Packages/AlphaUnlabelled.lua", "return 1\n");
            project.write("Packages/ZetaManual.lua", "return 2\n");
            project.write(
                "mint-packages.json",
                "{\n  \"Zeta\": {\n    \"$path\": \"Packages/ZetaManual.lua\",\n    \"source\": \"manual\"\n  }\n}\n",
            );
            let fake = fake_wally(project.dir.path());
            let m = marker(&project);
            let out = mint_with_env(
                &["packages", "sync"],
                project.dir.path(),
                &[
                    ("PATH", fake.to_str().unwrap()),
                    ("WALLY_MARKER", m.to_str().unwrap()),
                ],
            );
            let stderr = text(&out.stderr);
            assert!(!m.exists());
            assert!(
                stderr.contains("declared as a manual package in mint-packages.json"),
                "{stderr}"
            );
            assert!(stderr.contains("AlphaUnlabelled.lua"), "{stderr}");
            let pos_labelled = stderr.find("ZetaManual.lua").expect("labelled present");
            let pos_unlabelled = stderr
                .find("AlphaUnlabelled.lua")
                .expect("unlabelled present");
            assert!(
                pos_labelled < pos_unlabelled,
                "labelled entries must appear before unlabelled ones:\n{stderr}"
            );
        }
    }

    #[test]
    fn test_f_non_terminal_and_interactive_pty_prompt_preserve_or_install_as_answered() {
        let project = Project::new("f-file-survives");
        project.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n",
        );
        let precious = b"-- hand-made precious module bytes 0123456789\nreturn { ok = true }\n";
        fs::create_dir_all(project.dir.path().join("Packages")).unwrap();
        fs::write(project.dir.path().join("Packages/Precious.luau"), precious).unwrap();

        let fake = fake_wally(project.dir.path());
        let m = marker(&project);
        // WALLY_CLEAN=1 makes fake wally `rm -rf Packages` if invoked!
        let out = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().unwrap()),
                ("WALLY_MARKER", m.to_str().unwrap()),
                ("WALLY_CLEAN", "1"),
                ("WALLY_CREATE_LINKS", "Packages/Promise.lua"),
            ],
        );
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        assert!(!m.exists(), "destructive wally install must not run");
        assert_eq!(
            fs::read(project.dir.path().join("Packages/Precious.luau")).expect("file survived"),
            precious,
            "hand-placed file bytes must survive untouched"
        );
        assert!(
            stderr.contains("cannot prevent a later manual `wally install`"),
            "{stderr}"
        );
        assert!(stderr.contains("ManualPackages"), "{stderr}");

        // End-to-end interactive PTY verification via python3 when available:
        // Enter (default No) and `n` keep Precious.luau intact; `y` runs install.
        let python = Path::new("/usr/bin/python3");
        if python.is_file() {
            let run_in_pty = |reply: &str| -> String {
                let py_script = r#"
import os, pty, select, subprocess, sys
cwd, mint_bin, fake_path, marker_path, reply = sys.argv[1:6]
master, slave = pty.openpty()
env = os.environ.copy()
env["PATH"] = fake_path
env["WALLY_MARKER"] = marker_path
env["WALLY_CLEAN"] = "1"
env["WALLY_CREATE_LINKS"] = "Packages/Promise.lua"
env["NO_COLOR"] = "1"
proc = subprocess.Popen([mint_bin, "packages", "sync"], cwd=cwd, stdin=slave, stdout=slave, stderr=slave, env=env, close_fds=True)
os.close(slave)
buf = b""
sent = False
while True:
    r, _, _ = select.select([master], [], [], 0.2)
    if r:
        try:
            chunk = os.read(master, 4096)
        except OSError:
            break
        if not chunk:
            break
        buf += chunk
        if (not sent) and b"run wally install anyway? [y/N]:" in buf:
            os.write(master, (reply + "\n").encode())
            sent = True
    elif proc.poll() is not None:
        break
proc.wait(timeout=5)
os.close(master)
sys.stdout.write(f"EXIT={proc.returncode}\n" + buf.decode("utf-8", "replace"))
"#;
                let out = Command::new(python)
                    .arg("-c")
                    .arg(py_script)
                    .arg(project.dir.path())
                    .arg(env!("CARGO_BIN_EXE_mint"))
                    .arg(&fake)
                    .arg(&m)
                    .arg(reply)
                    .output()
                    .expect("run python pty");
                text(&out.stdout)
            };

            // 1) Enter (default No): file bytes survive, install skipped.
            let pty_enter = run_in_pty("");
            assert!(pty_enter.contains("EXIT=0"), "{pty_enter}");
            assert!(
                pty_enter.contains("run wally install anyway? [y/N]:"),
                "{pty_enter}"
            );
            assert!(!m.exists(), "Enter must default to No: {pty_enter}");
            assert_eq!(
                fs::read(project.dir.path().join("Packages/Precious.luau")).unwrap(),
                precious
            );

            // 2) Explicit `n`: file bytes survive, install skipped.
            let pty_n = run_in_pty("n");
            assert!(pty_n.contains("EXIT=0"), "{pty_n}");
            assert!(!m.exists(), "`n` must skip install: {pty_n}");
            assert_eq!(
                fs::read(project.dir.path().join("Packages/Precious.luau")).unwrap(),
                precious
            );

            // 3) Explicit `y`: user confirms -> wally install runs!
            let pty_y = run_in_pty("y");
            assert!(pty_y.contains("EXIT=0"), "{pty_y}");
            assert!(m.exists(), "`y` must run wally install: {pty_y}");
            assert!(project.exists("Packages/Promise.lua"));
        }
    }

    #[test]
    fn test_g_no_wally_toml_and_empty_wally_toml() {
        // 1) No wally.toml: no scan, no install, no prompt; says no wally.toml so nothing was installed.
        let p_none = Project::new("g-no-wally-toml");
        p_none.write("Packages/Untouched.lua", "return 1\n");
        p_none.write("lib/Greeter.luau", "return {}\n");
        p_none.write(
            "mint-packages.json",
            "{\n  \"Greeter\": {\n    \"$path\": \"lib/Greeter.luau\",\n    \"source\": \"manual\"\n  }\n}\n",
        );
        let fake = fake_wally(p_none.dir.path());
        let m_none = marker(&p_none);
        let out_none = mint_with_env(
            &["packages", "sync"],
            p_none.dir.path(),
            &[
                ("PATH", fake.to_str().unwrap()),
                ("WALLY_MARKER", m_none.to_str().unwrap()),
                ("WALLY_CLEAN", "1"),
            ],
        );
        let stdout_none = text(&out_none.stdout);
        let stderr_none = text(&out_none.stderr);
        assert_eq!(out_none.status.code(), Some(0), "{stderr_none}");
        assert!(!m_none.exists(), "no wally.toml -> no install");
        assert!(
            !stderr_none.contains("not recognised"),
            "no wally.toml -> no scan: {stderr_none}"
        );
        assert!(
            stdout_none.contains("no wally.toml") && stdout_none.contains("nothing was installed"),
            "must state no wally.toml so nothing was installed:\n{stdout_none}"
        );
        assert!(p_none.exists("Packages/Untouched.lua"));

        // 2) wally.toml with NO dependencies + hand-made file in Packages/ ->
        //    Wally's `clean()` deletes all three folders even with 0 dependencies,
        //    so scan MUST report findings and skip install!
        let p_empty_deps = Project::new("g-empty-wally-toml");
        p_empty_deps.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n",
        );
        let bytes = b"return 'keep'\n";
        fs::create_dir_all(p_empty_deps.dir.path().join("Packages")).unwrap();
        fs::write(p_empty_deps.dir.path().join("Packages/HandMade.lua"), bytes).unwrap();
        let fake2 = fake_wally(p_empty_deps.dir.path());
        let m2 = marker(&p_empty_deps);
        let out_empty = mint_with_env(
            &["packages", "sync"],
            p_empty_deps.dir.path(),
            &[
                ("PATH", fake2.to_str().unwrap()),
                ("WALLY_MARKER", m2.to_str().unwrap()),
                ("WALLY_CLEAN", "1"),
            ],
        );
        let stderr_empty = text(&out_empty.stderr);
        assert_eq!(out_empty.status.code(), Some(0), "{stderr_empty}");
        assert!(
            !m2.exists(),
            "must skip install because clean() would delete HandMade.lua"
        );
        assert!(stderr_empty.contains("HandMade.lua"), "{stderr_empty}");
        assert_eq!(
            fs::read(p_empty_deps.dir.path().join("Packages/HandMade.lua")).unwrap(),
            bytes
        );
    }

    #[test]
    fn test_h_mint1601_stops_before_scan_and_install() {
        let project = Project::new("h-mint1601-before-scan");
        project.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n",
        );
        project.write("Packages/ShouldNotBeScanned.lua", "return 1\n");
        project.write("mint-packages.json", "{ broken json\n");

        let fake = fake_wally(project.dir.path());
        let m = marker(&project);
        let out = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().unwrap()),
                ("WALLY_MARKER", m.to_str().unwrap()),
            ],
        );
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains("MINT1601"), "{stderr}");
        assert!(
            stderr.contains("cannot merge") && stderr.contains("nothing was run or written"),
            "must explain why it stopped:\n{stderr}"
        );
        assert!(
            !stderr.contains("ShouldNotBeScanned.lua"),
            "must stop before Step 4 scan:\n{stderr}"
        );
        assert!(!m.exists(), "must stop before Step 6 install");
        assert_eq!(project.read("mint-packages.json"), "{ broken json\n");

        // Unreadable mint-packages.json (chmod 000 on Unix) also stops at Step 3
        // before Step 4 scan or Step 6 install, with exit code 2 (D180 OS error).
        let mapping_file = project.dir.path().join("mint-packages.json");
        fs::write(&mapping_file, "{}\n").unwrap();
        fs::set_permissions(&mapping_file, fs::Permissions::from_mode(0o000)).unwrap();
        let out_unreadable = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().unwrap()),
                ("WALLY_MARKER", m.to_str().unwrap()),
            ],
        );
        fs::set_permissions(&mapping_file, fs::Permissions::from_mode(0o644)).unwrap();
        let err_unreadable = text(&out_unreadable.stderr);
        assert_eq!(out_unreadable.status.code(), Some(2), "{err_unreadable}");
        assert!(
            err_unreadable.contains("cannot merge")
                && err_unreadable.contains("nothing was run or written"),
            "{err_unreadable}"
        );
        assert!(
            !err_unreadable.contains("ShouldNotBeScanned.lua"),
            "{err_unreadable}"
        );
        assert!(!m.exists());
    }

    #[test]
    fn test_i_server_and_dev_dependencies_link_check_and_scan() {
        let project = Project::new("i-server-and-dev");
        project.write(
            "wally.toml",
            "[package]\nname = \"example/test\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\n[server-dependencies]\nFastSpawn = \"example/fastspawn@1.2.0\"\n\n[dev-dependencies]\nTestEz = \"roblox/testez@0.4.1\"\n",
        );
        // Recognised dev link in DevPackages -> no scan finding; missing FastSpawn -> Step 7 note.
        project.write("DevPackages/TestEz.lua", "return {}\n");
        let fake = fake_wally(project.dir.path());
        let m = marker(&project);
        let out = mint_with_env(
            &["packages", "sync", "--no-install"],
            project.dir.path(),
            &[
                ("PATH", fake.to_str().unwrap()),
                ("WALLY_MARKER", m.to_str().unwrap()),
            ],
        );
        let stdout = text(&out.stdout);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        assert!(
            !stderr.contains("not recognised"),
            "TestEz.lua is recognised in DevPackages: {stderr}"
        );
        assert!(
            stdout
                .contains("1 dev-dependencies were not mapped (Mint does not support DevPackages)"),
            "{stdout}"
        );
        assert!(
            stdout.contains("FastSpawn")
                && stdout.contains("FastSpawn.lua")
                && stdout.contains("ServerPackages"),
            "ServerPackages missing link must be noted:\n{stdout}"
        );
        let mapping = project.read("mint-packages.json");
        assert!(mapping.contains("\"FastSpawn\""));
        assert!(!mapping.contains("TestEz"));
    }

    #[test]
    fn test_j_packages_list_and_doctor_report_findings_without_prompting_and_stay_quiet_when_clean()
    {
        let project = Project::new("j-list-and-doctor").wally(PROMISE_DEP, "", "");
        project.write("default.project.json", MAPPED_PROJECT);
        project.write("definitions/globalTypes.d.luau", "declare game: any\n");
        project.write(
            "mint.config",
            "project = default.project.json\ndefinitions = definitions/globalTypes.d.luau\nanalyzer = luau-lsp\n",
        );
        project.write("src/Hello.mint", "--!strict\nclassName Hello\n");
        project.write(
            "Packages/_Index/evaera_promise@2.0.1/promise/init.lua",
            "return {}\n",
        );

        let bin = fake_wally(project.dir.path());
        for (name, ver) in [("luau-lsp", "1.70.1"), ("rojo", "Rojo 7.7.1")] {
            let p = bin.join(name);
            fs::write(&p, format!("#!/bin/sh\necho '{ver}'\n")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let sync_out = mint_with_env(
            &["packages", "sync"],
            project.dir.path(),
            &[
                ("PATH", bin.to_str().unwrap()),
                ("WALLY_MARKER", marker(&project).to_str().unwrap()),
            ],
        );
        assert_eq!(sync_out.status.code(), Some(0));

        // Clean project -> neither `mint packages` nor `mint doctor` prints scan warnings.
        let clean_list = mint_with_env(
            &["packages"],
            project.dir.path(),
            &[("PATH", bin.to_str().unwrap())],
        );
        assert_eq!(clean_list.status.code(), Some(0));
        assert_eq!(
            text(&clean_list.stderr),
            "",
            "clean list stderr must be empty"
        );

        let clean_doc = mint_with_env(
            &["doctor"],
            project.dir.path(),
            &[("PATH", bin.to_str().unwrap())],
        );
        assert_eq!(
            clean_doc.status.code(),
            Some(0),
            "{}",
            text(&clean_doc.stderr)
        );
        assert_eq!(
            text(&clean_doc.stderr),
            "",
            "clean doctor stderr must be empty"
        );

        // Add an unrecognised file in Packages/ -> both `mint packages` and `mint doctor` warn without prompting.
        project.write("Packages/StrayHandMade.luau", "return {}\n");

        let dirty_list = mint_with_env(
            &["packages"],
            project.dir.path(),
            &[("PATH", bin.to_str().unwrap())],
        );
        let list_err = text(&dirty_list.stderr);
        assert_eq!(dirty_list.status.code(), Some(0), "{list_err}");
        assert!(
            list_err.contains("StrayHandMade.luau") && list_err.contains("file"),
            "{list_err}"
        );
        assert!(!list_err.contains("[y/N]"), "{list_err}");

        let dirty_doc = mint_with_env(
            &["doctor"],
            project.dir.path(),
            &[("PATH", bin.to_str().unwrap())],
        );
        let doc_err = text(&dirty_doc.stderr);
        assert_eq!(dirty_doc.status.code(), Some(0), "{doc_err}");
        assert!(
            doc_err.contains("StrayHandMade.luau") && doc_err.contains("file"),
            "{doc_err}"
        );
        assert!(!doc_err.contains("[y/N]"), "{doc_err}");
    }
}
