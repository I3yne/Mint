//! Round 10, M3 (D177): `out/.luaurc` of a `typeStrict = true` project.
//!
//! `mint init` writes the file and `typeStrict = true`. A build writes the
//! file again when it is missing, never touches one that exists, and writes
//! none into a project that did not ask for strict mode. Everything here runs
//! the real `mint`; no other tool is needed.
mod support;

use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use support::TempProject;

const STRICT: &str = "{\"languageMode\":\"strict\"}\n";

fn mint(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .output()
        .expect("mint runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A directory in which the real `mint init` ran.
fn fresh(tag: &str) -> TempProject {
    let project = TempProject::empty(tag);
    let output = mint(&project.0, &["init"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    project
}

fn build(root: &Path, extra: &[&str]) -> (String, String) {
    let mut args = vec!["build", "."];
    args.extend(extra);
    let output = mint(root, &args);
    let (stdout, stderr) = (text(&output.stdout), text(&output.stderr));
    assert!(output.status.success(), "{stdout}\n{stderr}");
    (stdout, stderr)
}

fn note(root: &Path) -> String {
    format!(
        "note: wrote {} (strict mode for luau-lsp); it was missing and mint.config says typeStrict = true\n",
        mint_core::paths::display_path(&root.join("out/.luaurc"))
    )
}

#[test]
fn init_says_type_strict_and_a_build_brings_the_file_back() {
    let project = fresh("luaurc-back");
    let root = &project.0;
    let config = std::fs::read_to_string(root.join("mint.config")).unwrap();
    assert_eq!(
        config
            .lines()
            .filter(|line| line.starts_with("typeStrict"))
            .count(),
        1,
        "{config}"
    );
    assert!(
        config
            .lines()
            .any(|line| line.starts_with("typeStrict = true")),
        "{config}"
    );
    let luaurc = root.join("out/.luaurc");
    assert_eq!(std::fs::read_to_string(&luaurc).unwrap(), STRICT);

    // The first build finds the file `mint init` wrote: nothing to say.
    let (stdout, stderr) = build(root, &[]);
    assert_eq!(stderr, "", "{stdout}");
    let generated = stdout
        .lines()
        .find_map(|line| {
            line.strip_prefix("Built ")?
                .strip_suffix(" file(s).")?
                .parse::<usize>()
                .ok()
        })
        .expect("the count of generated files");

    // Only the file is gone: the build writes that one file and says so.
    std::fs::remove_file(&luaurc).unwrap();
    let (stdout, stderr) = build(root, &[]);
    assert_eq!(stderr, note(root), "{stdout}");
    assert!(stdout.contains("wrote 1 file(s)."), "{stdout}");
    assert_eq!(std::fs::read_to_string(&luaurc).unwrap(), STRICT);
    // It is the project's file, not a generated one: the count is the same.
    assert!(
        stdout.contains(&format!("Built {generated} file(s).")),
        "{stdout}"
    );
    assert!(!stdout.contains(".luaurc"), "{stdout}");

    // The whole output directory is gone, as after `rm -rf out`.
    std::fs::remove_dir_all(root.join("out")).unwrap();
    let (stdout, stderr) = build(root, &[]);
    assert_eq!(stderr, note(root), "{stdout}");
    assert_eq!(std::fs::read_to_string(&luaurc).unwrap(), STRICT);
    assert!(root.join("out/shared/Hello.luau").is_file());

    // And a build that finds it says nothing.
    let (_, stderr) = build(root, &[]);
    assert_eq!(stderr, "");

    // The other target does the same.
    std::fs::remove_file(&luaurc).unwrap();
    let (stdout, stderr) = build(root, &["--target", "lune"]);
    assert_eq!(stderr, note(root), "{stdout}");
    assert_eq!(std::fs::read_to_string(&luaurc).unwrap(), STRICT);
}

/// Negative control: a file the project wrote itself is never replaced.
#[test]
fn an_existing_luaurc_is_left_byte_for_byte() {
    let project = fresh("luaurc-own");
    let root = &project.0;
    let luaurc = root.join("out/.luaurc");
    for own in [
        "{\"languageMode\": \"nonstrict\", \"lint\": {\"LocalUnused\": false}}\n",
        "",
        "not JSON at all",
    ] {
        std::fs::write(&luaurc, own).unwrap();
        let (stdout, stderr) = build(root, &[]);
        assert_eq!(stderr, "", "{stdout}");
        assert_eq!(std::fs::read_to_string(&luaurc).unwrap(), own);
    }
}

/// Negative control for the other branch of the decision: a project that does
/// not say `typeStrict = true` gets no file, whoever created it (D161: strict
/// mode is something a project asks for).
#[test]
fn a_project_without_type_strict_gets_no_luaurc() {
    // A project of `mint init` whose author switched strict mode off.
    let project = fresh("luaurc-off");
    let root = &project.0;
    let config = std::fs::read_to_string(root.join("mint.config")).unwrap();
    std::fs::write(
        root.join("mint.config"),
        config.replace("typeStrict = true", "typeStrict = false"),
    )
    .unwrap();
    std::fs::remove_file(root.join("out/.luaurc")).unwrap();
    let (stdout, stderr) = build(root, &[]);
    assert_eq!(stderr, "", "{stdout}");
    assert!(!root.join("out/.luaurc").exists());

    // A project that never had the key (the examples of the repository).
    let plain = TempProject::new("luaurc-plain", "", &[("Hello.mint", "className Hello\n")]);
    let (stdout, stderr) = build(&plain.0, &[]);
    assert_eq!(stderr, "", "{stdout}");
    assert!(!plain.0.join("out/.luaurc").exists());

    // And the same project with the key gets it: the key is what decides.
    let asked = TempProject::new(
        "luaurc-asked",
        "typeStrict = true\n",
        &[("Hello.mint", "className Hello\n")],
    );
    let (stdout, stderr) = build(&asked.0, &[]);
    assert_eq!(stderr, note(&asked.0), "{stdout}");
    assert_eq!(
        std::fs::read_to_string(asked.0.join("out/.luaurc")).unwrap(),
        STRICT
    );
}

/// `mint build --watch` rebuilds through the same code: the file comes back
/// with the next rebuild.
#[test]
fn watch_brings_the_file_back_on_the_next_rebuild() {
    let project = fresh("luaurc-watch");
    let root = project.0.clone();
    let luaurc = root.join("out/.luaurc");
    let source = root.join("src/Hello.mint");
    let child = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["build", ".", "--watch"])
        .current_dir(&root)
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
    let _guard = Stop(child);
    let wait = |what: &str, predicate: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(12);
        while !predicate() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(predicate(), "the watcher did not {what}");
    };
    let output = root.join("out/shared/Hello.luau");
    wait("build", &|| output.is_file());
    std::fs::remove_file(&luaurc).unwrap();
    // Deleting a file under `out/` is not a change of the sources: nothing
    // rebuilds, so the file stays away until a source changes.
    std::thread::sleep(Duration::from_millis(600));
    assert!(!luaurc.exists());
    std::fs::write(
        &source,
        "--!strict\nclassName Hello\n\nvar message := \"watched 4711\"\n",
    )
    .unwrap();
    wait("rebuild", &|| {
        std::fs::read_to_string(&output).is_ok_and(|text| text.contains("4711"))
    });
    wait("write out/.luaurc", &|| luaurc.is_file());
    assert_eq!(std::fs::read_to_string(&luaurc).unwrap(), STRICT);
}
