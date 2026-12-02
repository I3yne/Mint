//! Round 11, M2: one test per numbered rule of section 3 of
//! `docs/MINT_ROUND11_PLAN.md`, run against the real binary in temporary
//! directories. Nothing here runs in the repository or in the home directory.
//! The compatibility contract is pinned in `cli_characterization.rs`; this
//! file pins the help surface.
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
            "mint-cli-help-{}-{}",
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
    fn entries(&self) -> Vec<String> {
        let mut entries: Vec<String> = fs::read_dir(&self.0)
            .expect("list temp dir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        entries.sort();
        entries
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

fn mint_env(args: &[&str], cwd: &Path, vars: &[(&str, &str)], unset: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mint"));
    command.args(args).current_dir(cwd).env("NO_COLOR", "1");
    for name in unset {
        command.env_remove(name);
    }
    for (name, value) in vars {
        command.env(name, value);
    }
    command.output().expect("run mint")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

const COMMANDS: &[&str] = &[
    "init",
    "doctor",
    "setup",
    "build",
    "check",
    "packages",
    "packages sync",
    "lints",
    "explain",
    "map",
    "schema",
    "lsp",
];

#[test]
fn rule_1_the_overview_is_grouped_no_wider_than_80_and_exits_0() {
    let dir = Temp::new("rule-1");
    for args in [&["--help"][..], &["-h"][..]] {
        let output = mint(args, &dir.0);
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        assert_eq!(text(&output.stderr), "", "{args:?}");
        let stdout = text(&output.stdout);
        for line in stdout.lines() {
            assert!(line.chars().count() <= 80, "over 80 columns: {line:?}");
        }
        assert!(stdout.contains(&format!("Mint {}", env!("CARGO_PKG_VERSION"))));
        assert!(stdout.contains("Usage: mint"), "{stdout}");
        // grouped by family, and a pointer line for per-command help
        assert!(stdout.contains("Project:"), "{stdout}");
        assert!(stdout.contains("Understand:"), "{stdout}");
        assert!(stdout.contains("Editors and scripts:"), "{stdout}");
        assert!(stdout.contains("mint help <command>"), "{stdout}");
        for command in COMMANDS {
            assert!(
                stdout.contains(command),
                "overview misses {command}\n{stdout}"
            );
        }
        assert_eq!(dir.entries(), Vec::<String>::new(), "writes no files");
    }
}

#[test]
fn rule_2_help_matches_the_flag_and_lists_arguments_options_examples_exit_codes() {
    let dir = Temp::new("rule-2");
    let overview = mint(&["--help"], &dir.0);
    let help = mint(&["help"], &dir.0);
    assert_eq!(help.status.code(), Some(0));
    assert_eq!(
        text(&help.stdout),
        text(&overview.stdout),
        "mint help == mint --help"
    );
    for command in COMMANDS {
        let via_help = mint(&["help", command], &dir.0);
        let via_flag = mint(&[command, "--help"], &dir.0);
        let via_short = mint(&[command, "-h"], &dir.0);
        assert_eq!(via_help.status.code(), Some(0), "{command}");
        assert_eq!(text(&via_help.stdout), text(&via_flag.stdout), "{command}");
        assert_eq!(text(&via_help.stdout), text(&via_short.stdout), "{command}");
        let stdout = text(&via_help.stdout);
        for line in stdout.lines() {
            assert!(
                line.chars().count() <= 80,
                "{command}: over 80 columns: {line:?}"
            );
        }
        assert!(
            stdout.contains(&format!("Usage: mint {command}")),
            "{stdout}"
        );
        assert!(stdout.contains("Options:"), "{stdout}");
        let examples = stdout
            .lines()
            .filter(|line| line.starts_with("  mint "))
            .count();
        assert!(
            examples >= 2,
            "{command}: fewer than two examples\n{stdout}"
        );
        assert!(stdout.contains("Exit codes:"), "{stdout}");
        assert_eq!(text(&via_help.stderr), "", "{command}");
        assert_eq!(dir.entries(), Vec::<String>::new(), "writes no files");
    }
}

#[test]
fn rule_3_help_wins_anywhere_before_a_literal_double_dash() {
    let dir = Temp::new("rule-3");
    // `mint init --help` must print help, never create a directory.
    let output = mint(&["init", "--help"], &dir.0);
    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stdout).contains("Usage: mint init"));
    assert_eq!(dir.entries(), Vec::<String>::new(), "writes no files");
    // and help takes precedence over doing the work: this build never starts.
    let output = mint(&["build", "--mode", "release", "--help"], &dir.0);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        text(&output.stdout).contains("Usage: mint build"),
        "{}",
        text(&output.stdout)
    );
    assert_eq!(dir.entries(), Vec::<String>::new(), "writes no files");
    let output = mint(&["lints", "--message-format", "json", "--help"], &dir.0);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        text(&output.stdout).contains("Usage: mint lints"),
        "{}",
        text(&output.stdout)
    );
    // `mint lsp --help` prints help instead of starting the server.
    let output = mint(&["lsp", "--help"], &dir.0);
    assert_eq!(output.status.code(), Some(0));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("Usage: mint lsp"), "{stdout}");
    assert!(!stdout.contains("Content-Length"), "{stdout}");
    // and after a literal `--`, `--help` is data, not a flag
    let output = mint(&["explain", "--", "--help"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        text(&output.stderr).contains("--help"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn rule_4_unknown_words_print_an_error_and_write_nothing() {
    let dir = Temp::new("rule-4");
    // unknown command
    for args in [&["frobnicate"][..], &["--definitely-not-a-command"][..]] {
        let output = mint(args, &dir.0);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(text(&output.stdout), "", "{args:?}");
        let stderr = text(&output.stderr);
        assert!(stderr.contains(args[0]), "{stderr}");
        assert!(stderr.contains("mint --help"), "{stderr}");
    }
    // unknown flag: the error names the flag and the command it was given to
    let output = mint(&["build", "--bogus-flag"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    let stderr = text(&output.stderr);
    assert!(stderr.contains("--bogus-flag"), "{stderr}");
    assert!(stderr.contains("mint build"), "{stderr}");
    // missing positional
    let output = mint(&["explain"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("mint explain"), "{stderr}");
    assert!(stderr.contains("<code>"), "{stderr}");
    // extra positional
    let output = mint(&["explain", "MINT0311", "extra"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("extra"), "{stderr}");
    assert!(stderr.contains("mint explain"), "{stderr}");
    // an unknown word after `help`
    let output = mint(&["help", "zzzqq"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("zzzqq"), "{stderr}");
    assert!(stderr.contains("mint --help"), "{stderr}");
    assert_eq!(dir.entries(), Vec::<String>::new(), "writes nothing");
}

#[test]
fn rule_5_a_suggestion_is_a_possibility_never_an_instruction() {
    let dir = Temp::new("rule-5");
    // a small edit distance offers at most the closest command, as a possibility
    let output = mint(&["chek"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("a similar command exists: check (this may not be what you meant)"),
        "{stderr}"
    );
    assert!(!stderr.contains("did you mean `check`"), "{stderr}");
    // a word with no near command offers nothing
    let output = mint(&["frobnicate"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        !text(&output.stderr).contains("similar"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn rule_6_init_treats_a_dash_word_as_a_flag_and_validates_first() {
    let dir = Temp::new("rule-6");
    // a directory whose name starts with `-` needs the `--` guard
    let output = mint(&["init", "--", "-name"], &dir.0);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(dir.0.join("-name").is_dir());
    // a `-`-prefixed word without `--` is an unknown option, never a path
    let output = mint(&["init", "--nope"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("unknown option `--nope`"));
    assert_eq!(dir.entries().len(), 1, "only the -name directory exists");
    // a failing invocation leaves the directory byte-for-byte unchanged:
    // an existing file at `src` is not replaced by the project layout
    fs::write(dir.0.join("src"), b"keep me\n").expect("write sentinel");
    let output = mint(&["init"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        fs::read(dir.0.join("src")).expect("read sentinel"),
        b"keep me\n"
    );
    assert_eq!(dir.entries(), vec!["-name".to_owned(), "src".to_owned()]);
    // and nothing else appeared next to the sentinel
    let other = Temp::new("rule-6-config");
    fs::write(other.0.join("mint.config"), b"mine\n").expect("write sentinel");
    let output = mint(&["init"], &other.0);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        fs::read(other.0.join("mint.config")).expect("read"),
        b"mine\n"
    );
    assert_eq!(other.entries(), vec!["mint.config".to_owned()]);
}

#[test]
fn rule_7_bare_mint_prints_the_overview_to_stderr_and_exits_2() {
    let dir = Temp::new("rule-7");
    let bare = mint(&[], &dir.0);
    assert_eq!(bare.status.code(), Some(2));
    assert_eq!(text(&bare.stdout), "");
    let help = mint(&["--help"], &dir.0);
    assert_eq!(
        text(&bare.stderr),
        text(&help.stdout),
        "bare `mint` prints the same overview, on standard error"
    );
    assert_eq!(dir.entries(), Vec::<String>::new());
}

#[test]
fn rule_8_no_color_non_empty_means_no_ansi_anywhere_help_included() {
    let dir = Temp::new("rule-8");
    // NO_COLOR, set and non-empty: no escape sequences in help or in errors
    let output = mint(&["--help"], &dir.0);
    assert!(!text(&output.stdout).contains('\x1b'), "help carries ANSI");
    let output = mint(&["build", "--bogus-flag"], &dir.0);
    assert!(!text(&output.stderr).contains('\x1b'), "error carries ANSI");
    // NO_COLOR set to the empty string is *not* a request to keep colour off,
    // but help never emits colour at all (D180), so it is still clean here;
    // what must hold is that piped diagnostics never emit escapes either.
    let output = mint_env(&["explain", "MINT9999"], &dir.0, &[], &["NO_COLOR"]);
    assert!(
        !text(&output.stderr).contains('\x1b'),
        "piped diagnostics carry ANSI"
    );
    // CLICOLOR_FORCE cannot make help coloured
    let output = mint_env(
        &["--help"],
        &dir.0,
        &[("CLICOLOR_FORCE", "1")],
        &["NO_COLOR"],
    );
    assert!(
        !text(&output.stdout).contains('\x1b'),
        "help carries ANSI under CLICOLOR_FORCE"
    );
}

#[test]
fn rule_9_one_name_per_argument_across_the_help() {
    let dir = Temp::new("rule-9");
    for command in ["build", "check", "doctor", "lints"] {
        let output = mint(&[command, "--help"], &dir.0);
        let stdout = text(&output.stdout);
        assert!(
            stdout.contains("[project-directory]"),
            "{command}\n{stdout}"
        );
        assert!(
            !stdout.contains("<project-directory>"),
            "{command}\n{stdout}"
        );
        assert!(!stdout.contains("[path]"), "{command}\n{stdout}");
    }
    let output = mint(&["init", "--help"], &dir.0);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("[directory]"), "{stdout}");
    assert!(!stdout.contains("[project-directory]"), "{stdout}");
    // the accepted flag spellings are the documented ones
    for flag in ["--message-format", "--deny-warnings"] {
        let output = mint(&["check", "--help"], &dir.0);
        assert!(text(&output.stdout).contains(flag), "{flag}");
    }
}

#[test]
fn rule_10_version_is_unchanged_and_adds_no_new_alias() {
    let dir = Temp::new("rule-10");
    for args in [&["--version"][..], &["-V"][..]] {
        let output = mint(args, &dir.0);
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        assert_eq!(
            text(&output.stdout),
            format!("Mint {}\n", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(text(&output.stderr), "", "{args:?}");
    }
    // no new alias was added in this round
    let output = mint(&["-v"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
}
