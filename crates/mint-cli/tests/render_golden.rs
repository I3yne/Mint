//! Golden tests for the human renderer and the JSON output (Round 5 M6).
//!
//! Each case runs the real `mint` binary on a small project and compares the
//! complete output with a file in `tests/golden/`. The project directory is
//! replaced by `<root>` so the files do not depend on the machine.
//! To accept new output: `MINT_BLESS=1 cargo test -p mint-cli --test render_golden`,
//! then read the diff.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const CONFIG: &str = "src = src\nout = out\nproject = default.project.json\ncache = .mint\ndefaultSide = shared\nbootstrap = false\n";
const PROJECT: &str = r#"{"name":"G","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn project(extra_config: &str, files: &[(&str, &str)]) -> Project {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-golden-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), format!("{CONFIG}{extra_config}")).unwrap();
    fs::write(root.join("default.project.json"), PROJECT).unwrap();
    for (name, text) in files {
        fs::write(root.join("src").join(name), text).unwrap();
    }
    // The compiler reports canonical paths; use the same root for replacing.
    Project(fs::canonicalize(&root).unwrap())
}

fn mint(args: &[&str], dir: &Project, env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mint"));
    command.args(args).current_dir(&dir.0);
    for name in ["NO_COLOR", "CLICOLOR_FORCE", "TERM"] {
        command.env_remove(name);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    command.output().expect("run mint")
}

/// Output with the project directory replaced, in the form the goldens use.
fn normalise(bytes: &[u8], dir: &Project) -> String {
    let text = String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    normalise_text(&text, &mint_core::paths::display_path(&dir.0))
}

/// Replace `root` with `<root>` and write the rest of each such path with `/`.
///
/// On Windows the compiler prints native separators (`C:\p\src\A.mint`, and
/// `C:\\p\\src\\A.mint` inside JSON). The goldens are written once, with `/`.
fn normalise_text(text: &str, root: &str) -> String {
    let escaped = root.replace('\\', "\\\\");
    let text = text.replace(&escaped, "<root>").replace(root, "<root>");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find("<root>") {
        let (before, after) = rest.split_at(at + "<root>".len());
        out.push_str(before);
        // The path ends at white space, a quote, or the `:` before the line.
        let end = after
            .find(|ch: char| ch.is_whitespace() || ch == '"' || ch == ':')
            .unwrap_or(after.len());
        out.push_str(&after[..end].replace("\\\\", "/").replace('\\', "/"));
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

#[test]
fn windows_paths_normalise_to_the_form_the_goldens_use() {
    let human = " --> C:\\p\\src\\A.mint:4:5\n ::: C:\\p\\src\\B.mint:1\n";
    assert_eq!(
        normalise_text(human, "C:\\p"),
        " --> <root>/src/A.mint:4:5\n ::: <root>/src/B.mint:1\n"
    );
    let json = r#"{"file":"C:\\p\\src\\A.mint","message":"a \\ b"}"#;
    assert_eq!(
        normalise_text(json, "C:\\p"),
        r#"{"file":"<root>/src/A.mint","message":"a \\ b"}"#
    );
    // A Unix path is only shortened.
    assert_eq!(
        normalise_text(" --> /tmp/p/src/A.mint:4:5", "/tmp/p"),
        " --> <root>/src/A.mint:4:5"
    );
}

fn assert_golden(name: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("MINT_BLESS").is_some() {
        fs::write(&path, actual).unwrap();
    }
    let expected = fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        expected == actual,
        "{name} differs from the golden file.\n--- expected\n{expected}\n--- actual\n{actual}\n(MINT_BLESS=1 rewrites it)"
    );
}

const BASE: &str = "className Base\nfunc Up()\nend\n";
/// Definite: `super:` is a rule Mint checks exactly.
const CHILD: &str = "extends Base\nclassName Child\noverride func Up()\n    super:Up()\nend\n";
/// Probable: an unknown name has several possible causes.
const HERO: &str = "className Hero\nvar hp := 1\nfunc Damage()\n    print(hpp)\nend\n";
/// Possible: the field may be assigned somewhere Mint does not look.
const PET: &str = "className Pet\nvar owner: string\n";

#[test]
fn definite_probable_and_possible_errors_in_one_run() {
    let dir = project(
        "lint.uninitialized-field = deny\n",
        &[
            ("Base.mint", BASE),
            ("Child.mint", CHILD),
            ("Hero.mint", HERO),
            ("Pet.mint", PET),
        ],
    );
    let output = mint(&["build", "."], &dir, &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(normalise(&output.stdout, &dir), "");
    let human = normalise(&output.stderr, &dir);
    assert_golden("three-certainties.human.txt", &human);
    // The rule the golden must keep: a fix only for the definite one.
    assert_eq!(human.matches("= help:").count(), 1, "{human}");
    assert_eq!(human.matches("= possible causes").count(), 2, "{human}");

    // `mint check` draws the same diagnostics the same way.
    let check = mint(&["check", "."], &dir, &[]);
    assert_eq!(check.status.code(), Some(1));
    assert_eq!(normalise(&check.stderr, &dir), human);

    let json = mint(&["check", ".", "--message-format", "json"], &dir, &[]);
    assert_eq!(json.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_str(&normalise(&json.stdout, &dir)).unwrap();
    assert_golden(
        "three-certainties.json",
        &format!("{}\n", serde_json::to_string_pretty(&value).unwrap()),
    );
}

#[test]
fn a_warning_is_drawn_like_an_error_and_the_build_succeeds() {
    let dir = project("", &[("Pet.mint", PET)]);
    let output = mint(&["build", "."], &dir, &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_golden(
        "possible-warning.human.txt",
        &normalise(&output.stderr, &dir),
    );
}

#[test]
fn five_independent_errors_in_three_files_render_in_one_pass() {
    let dir = project(
        "plugins = replication\n",
        &[
            (
                "Broken.mint",
                "@server\nclassName Broken\nfunc One()\n    local a = = 1\nend\nfunc Two()\n    local b = ) 2\nend\n",
            ),
            ("Orphan.mint", "extends Nope\nclassName Orphan\n"),
            (
                "Server.mint",
                "@server\nclassName Server\nvar n: number = 1\n",
            ),
            (
                "View.mint",
                "@client\nclassName View\nfunc Show()\n    local s = Server.new()\nend\nfunc Hide()\n    local c = = 3\nend\n",
            ),
        ],
    );
    let output = mint(&["build", "."], &dir, &[]);
    assert_eq!(output.status.code(), Some(1));
    let human = normalise(&output.stderr, &dir);
    assert_golden("five-errors.human.txt", &human);
    assert_eq!(human.matches("\nerror[").count() + 1, 5, "{human}");
    assert!(human.ends_with("error: 5 errors reported\n"), "{human}");
    assert!(!dir.0.join("out/shared").exists());
}

#[test]
fn a_related_location_is_drawn_with_its_own_line() {
    let dir = project(
        "",
        &[
            ("Enemy.mint", "className Enemy\n"),
            ("Other.mint", "\n\n  className Enemy\n"),
        ],
    );
    let output = mint(&["build", "."], &dir, &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_golden("related.human.txt", &normalise(&output.stderr, &dir));
}

#[test]
fn tabs_crlf_and_non_ascii_text_keep_the_underline_under_the_right_characters() {
    let dir = project(
        "",
        &[
            ("Base.mint", BASE),
            // Tabs for indentation and CRLF line endings.
            (
                "Child.mint",
                "extends Base\r\nclassName Child\r\noverride func Up()\r\n\t\tsuper:Up()\r\nend\r\n",
            ),
            // Non-ASCII text before the marked name, on the same line.
            (
                "Hero.mint",
                "className Hero\nvar hp := 1\nfunc Damage()\n    print(\"héllo, 世界\", hpp)\nend\n",
            ),
        ],
    );
    let output = mint(&["build", "."], &dir, &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_golden(
        "tabs-crlf-unicode.human.txt",
        &normalise(&output.stderr, &dir),
    );
}

#[test]
fn colour_is_off_when_piped_or_no_color_is_set_and_changes_no_text() {
    let dir = project("", &[("Base.mint", BASE), ("Child.mint", CHILD)]);
    let plain = mint(&["build", "."], &dir, &[]);
    let plain = normalise(&plain.stderr, &dir);
    assert!(
        !plain.contains('\u{1b}'),
        "piped output must not be coloured"
    );
    let forced = mint(&["build", "."], &dir, &[("CLICOLOR_FORCE", "1")]);
    let forced = normalise(&forced.stderr, &dir);
    assert!(
        forced.contains("\u{1b}[1;31merror[MINT0314]\u{1b}[0m"),
        "{forced:?}"
    );
    // NO_COLOR wins, also over a forced colour.
    for env in [
        &[("NO_COLOR", "1")][..],
        &[("NO_COLOR", "1"), ("CLICOLOR_FORCE", "1")],
    ] {
        let quiet = mint(&["build", "."], &dir, env);
        assert_eq!(normalise(&quiet.stderr, &dir), plain, "{env:?}");
    }
    // Stripping the escape codes gives exactly the plain text.
    let mut stripped = String::new();
    let mut rest = forced.as_str();
    while let Some(start) = rest.find('\u{1b}') {
        stripped.push_str(&rest[..start]);
        let end = rest[start..].find('m').unwrap();
        rest = &rest[start + end + 1..];
    }
    stripped.push_str(rest);
    assert_eq!(stripped, plain);
    // JSON is never coloured.
    let json = mint(
        &["check", ".", "--message-format", "json"],
        &dir,
        &[("CLICOLOR_FORCE", "1")],
    );
    assert!(!String::from_utf8_lossy(&json.stdout).contains('\u{1b}'));
}

/// A luau-lsp finding in generated Luau is drawn on the `.mint` line it maps
/// to; a finding in code Mint generated has causes instead of a fix.
#[cfg(unix)]
#[test]
fn analyzer_findings_are_drawn_on_the_mint_line_through_the_source_map() {
    use std::os::unix::fs::PermissionsExt;
    let dir = project(
        "analyzer = bin/luau-lsp\n",
        &[(
            "Hello.mint",
            "className Hello\nvar count: number = 1\nfunc Greet(name: string)\n    self.count = name\nend\n",
        )],
    );
    // Build once to learn where the lines landed in the generated file.
    assert_eq!(mint(&["build", "."], &dir, &[]).status.code(), Some(0));
    let generated = fs::read_to_string(dir.0.join("out/shared/Hello.luau")).unwrap();
    let line_of = |needle: &str| {
        generated
            .lines()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("{needle} not in\n{generated}"))
            + 1
    };
    let assignment = line_of("self.count = name");
    let column = generated
        .lines()
        .nth(assignment - 1)
        .unwrap()
        .find("name")
        .unwrap()
        + 1;
    let constructor = line_of("function Hello.new");
    let bin = dir.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let analyzer = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$PWD/out/shared/Hello.luau:{assignment}.{column}-{assignment}.{}: TypeError: Expected this to be 'number', but got 'string'\" \"$PWD/out/shared/Hello.luau:{constructor}.1-{constructor}.8: TypeError: generated issue\"\nexit 1\n",
        column + 3
    );
    for (name, script) in [
        ("rojo", "#!/bin/sh\necho '{}'\n".to_owned()),
        ("luau-lsp", analyzer),
    ] {
        let path = bin.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = bin.to_string_lossy().into_owned();
    let output = mint(&["check", "."], &dir, &[("PATH", &path)]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        normalise(&output.stderr, &dir)
    );
    assert_golden("analyzer.human.txt", &normalise(&output.stderr, &dir));
    let json = mint(
        &["check", ".", "--message-format", "json"],
        &dir,
        &[("PATH", &path)],
    );
    let value: serde_json::Value = serde_json::from_str(&normalise(&json.stdout, &dir)).unwrap();
    assert_golden(
        "analyzer.json",
        &format!("{}\n", serde_json::to_string_pretty(&value).unwrap()),
    );
}
