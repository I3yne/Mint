//! Lint levels end to end (Round 5 M5): one project that triggers seven of the
//! compile-time lints, built under different `mint.config` lint settings and
//! inline directives. Each case states the exact list of what is reported.
//! `MINT1216` has its own fixture and file (`early_read.rs`).
use mint_core::{
    build::{BuildTarget, build_report, build_report_with_mode},
    config::Mode,
    diagnostics::{Diagnostic, Severity},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

const BASE_CONFIG: &str = "src = src\nout = out\ncache = .mint\ndefaultSide = shared\nbootstrap = false\nplugins = replication\n";
const ROJO: &str = r#"{"name":"T","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;

const HERO: &str = "\
className Hero
var hp: number
func _init()
    task.wait()
end
";
const TICKER: &str = "\
extends System
className Ticker
on Heartbeat(dt: number)
    task.wait()
end
";

/// A fresh project. `extra_config` is appended to the base config; `files`
/// replace or add sources.
fn project(extra_config: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-lints-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("mint.config"),
        format!("{BASE_CONFIG}{extra_config}"),
    )
    .unwrap();
    fs::write(root.join("default.project.json"), ROJO).unwrap();
    let mut sources = vec![
        (
            "Enemy.mint",
            "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 1\n",
        ),
        ("Friend.mint", "className Friend\n"),
        (
            "Writer.mint",
            "@server\nclassName Writer\nfunc Hit(other: any)\n other.hp = 3\n if other is Friend then\n  other = nil\n end\nend\n",
        ),
        (
            "Chunked.mint",
            "@server\n@replicated(rate = 20, chunk = 5)\nclassName Chunked\n@replicated var value: number = 1\n",
        ),
        ("Hero.mint", HERO),
        ("Ticker.mint", TICKER),
    ];
    for (name, text) in files {
        match sources.iter_mut().find(|(existing, _)| existing == name) {
            Some(entry) => entry.1 = text,
            None => sources.push((name, text)),
        }
    }
    for (name, text) in sources {
        fs::write(root.join("src").join(name), text).unwrap();
    }
    root
}

type Row = (String, &'static str, usize, usize, Severity);

fn rows(root: &Path, diagnostics: &[Diagnostic]) -> Vec<Row> {
    let mut rows: Vec<Row> = diagnostics
        .iter()
        .map(|d| {
            let file = Path::new(&d.file)
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| d.file.clone());
            (file, d.code, d.span.line, d.span.column, d.severity)
        })
        .collect();
    rows.sort_by(|a, b| (&a.0, a.2, a.3, a.1).cmp(&(&b.0, b.2, b.3, b.1)));
    rows
}

/// Build; return (warnings, errors, whether anything was written to `out/`).
fn build(root: &Path) -> (Vec<Row>, Vec<Row>, bool) {
    let (warnings, errors) = match build_report(root, BuildTarget::Roblox) {
        Ok(report) => (rows(root, &report.warnings), Vec::new()),
        Err(errors) => (Vec::new(), rows(root, &errors.0)),
    };
    (warnings, errors, wrote_output(root))
}

/// Whether any file exists under `out/`. (An empty `out/` directory and the
/// editor's IR in the cache directory are created before code generation.)
fn wrote_output(root: &Path) -> bool {
    let mut stack = vec![root.join("out")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                stack.push(entry.path());
            } else {
                return true;
            }
        }
    }
    false
}

fn row(file: &str, code: &'static str, line: usize, column: usize, severity: Severity) -> Row {
    (file.to_owned(), code, line, column, severity)
}

use Severity::{Error, Warning};

/// Every lint the base project triggers, at its default level.
fn all_warnings() -> Vec<Row> {
    vec![
        row("src/Chunked.mint", "MINT1215", 2, 24, Warning),
        row("src/Hero.mint", "MINT0410", 2, 1, Warning),
        row("src/Hero.mint", "MINT0420", 4, 5, Warning),
        row("src/Ticker.mint", "MINT0711", 4, 5, Warning),
        row("src/Writer.mint", "MINT1214", 4, 2, Warning),
        row("src/Writer.mint", "MINT0331", 5, 5, Warning),
    ]
}

fn without(codes: &[&str]) -> Vec<Row> {
    all_warnings()
        .into_iter()
        .filter(|row| !codes.contains(&row.1))
        .collect()
}

fn only(codes: &[&str], severity: Severity) -> Vec<Row> {
    all_warnings()
        .into_iter()
        .filter(|row| codes.contains(&row.1))
        .map(|mut row| {
            row.4 = severity;
            row
        })
        .collect()
}

#[test]
fn defaults_report_every_lint_as_a_warning_and_the_build_succeeds() {
    let root = project("", &[]);
    let (warnings, errors, written) = build(&root);
    assert_eq!(warnings, all_warnings());
    assert_eq!(errors, vec![]);
    assert!(written);
    // Each warning names its lint and says where the level comes from.
    let report = build_report(&root, BuildTarget::Roblox).unwrap();
    let init = report
        .warnings
        .iter()
        .find(|d| d.code == "MINT0420")
        .unwrap();
    assert_eq!(
        init.notes,
        vec!["lint `lifecycle::yield-in-init` is `warn` (the default)".to_owned()]
    );
    // `lints = default` is the same as saying nothing.
    assert_eq!(build(&project("lints = default\n", &[])).0, all_warnings());
}

#[test]
fn allow_by_name_or_code_removes_exactly_that_lint() {
    for (key, code) in [
        ("yield-in-init", "MINT0420"),
        ("MINT0420", "MINT0420"),
        ("uninitialized-field", "MINT0410"),
        ("yield-in-frame-handler", "MINT0711"),
        ("possible-external-replicated-write", "MINT1214"),
        ("narrowing-skipped", "MINT0331"),
        ("MINT1215", "MINT1215"),
    ] {
        let root = project(&format!("lint.{key} = allow\n"), &[]);
        let (warnings, errors, written) = build(&root);
        assert_eq!(warnings, without(&[code]), "lint.{key} = allow");
        assert_eq!(errors, vec![]);
        assert!(written);
    }
}

#[test]
fn a_category_level_applies_to_every_lint_of_the_category_and_no_other() {
    let root = project("lint.network = allow\n", &[]);
    assert_eq!(build(&root).0, without(&["MINT1214", "MINT1215"]));

    // `deny` turns the category's lints into errors: the build fails, writes
    // nothing, and reports only the errors.
    let root = project("lint.network = deny\n", &[]);
    let (warnings, errors, written) = build(&root);
    assert_eq!(warnings, vec![]);
    assert_eq!(errors, only(&["MINT1214", "MINT1215"], Error));
    assert!(
        !written,
        "a denied lint must stop the build before it writes"
    );
    let failure = build_report(&root, BuildTarget::Roblox).unwrap_err();
    let chunk = failure.0.iter().find(|d| d.code == "MINT1215").unwrap();
    assert_eq!(
        chunk.notes,
        vec![
            "lint `network::class-snapshot-chunk-ignored` is `deny` (`lint.network` in mint.config)"
                .to_owned()
        ]
    );
}

#[test]
fn a_lint_setting_overrides_its_category_in_either_direction() {
    // Category denied, one lint lowered back to a warning.
    let root = project(
        "lint.network = deny\nlint.class-snapshot-chunk-ignored = warn\n",
        &[],
    );
    assert_eq!(build(&root).1, only(&["MINT1214"], Error));
    // The order of the two lines does not matter.
    let root = project(
        "lint.class-snapshot-chunk-ignored = warn\nlint.network = deny\n",
        &[],
    );
    assert_eq!(build(&root).1, only(&["MINT1214"], Error));
    // Category allowed, one lint raised to an error.
    let root = project("lint.network = allow\nlint.MINT1215 = deny\n", &[]);
    assert_eq!(build(&root).1, only(&["MINT1215"], Error));
    // Both lowered: the build passes with the other lints.
    let root = project(
        "lint.network = deny\nlint.MINT1215 = allow\nlint.MINT1214 = warn\n",
        &[],
    );
    let (warnings, errors, written) = build(&root);
    assert_eq!(warnings, without(&["MINT1215"]));
    assert_eq!(errors, vec![]);
    assert!(written);
}

#[test]
fn presets_follow_certainty_and_are_the_least_specific_setting() {
    // strict: the two lints Mint is sure about fail the build. The four that
    // may be false alarms or have several causes are NOT made errors.
    let root = project("lints = strict\n", &[]);
    let (_, errors, written) = build(&root);
    assert_eq!(errors, only(&["MINT1215", "MINT0331"], Error));
    assert!(!written);
    let failure = build_report(&root, BuildTarget::Roblox).unwrap_err();
    assert_eq!(
        failure.0[0].notes,
        vec![
            "lint `network::class-snapshot-chunk-ignored` is `deny` (`lints = strict` in mint.config)"
                .to_owned()
        ]
    );
    // A category or lint setting wins over the preset.
    let root = project(
        "lints = strict\nlint.network = warn\nlint.narrowing-skipped = allow\n",
        &[],
    );
    let (warnings, errors, _) = build(&root);
    assert_eq!((warnings, errors), (without(&["MINT0331"]), vec![]));

    // relaxed: the two lints of certainty `possible` are off, nothing else.
    let root = project("lints = relaxed\n", &[]);
    let (warnings, errors, _) = build(&root);
    assert_eq!(
        (warnings, errors),
        (without(&["MINT0410", "MINT1214"]), vec![])
    );
}

#[test]
fn forbid_is_deny_that_no_lint_setting_and_no_inline_comment_can_lower() {
    // Plain forbid behaves like deny.
    let root = project("lint.lifecycle = forbid\n", &[]);
    assert_eq!(build(&root).1, only(&["MINT0420"], Error));

    // A lint setting under a forbidden category is a config error, on the
    // line of the override, whichever line comes first.
    for (config, line) in [
        ("lint.lifecycle = forbid\nlint.yield-in-init = allow\n", 8),
        ("lint.yield-in-init = warn\nlint.lifecycle = forbid\n", 7),
    ] {
        let root = project(config, &[]);
        let (_, errors, written) = build(&root);
        assert_eq!(
            errors,
            vec![row("mint.config", "MINT0007", line, 1, Error)],
            "{config}"
        );
        assert!(!written);
    }
    // Negative control: repeating forbid on the lint is not a conflict.
    let root = project(
        "lint.lifecycle = forbid\nlint.yield-in-init = forbid\n",
        &[],
    );
    assert_eq!(build(&root).1, only(&["MINT0420"], Error));

    // An inline allow for a forbidden lint is itself an error and is not
    // honoured: both are reported.
    let hero = "\
className Hero
var hp: number
-- mint:allow(yield-in-init, \"the asset must load first\")
func _init()
    task.wait()
end
";
    for config in ["lint.lifecycle = forbid\n", "lint.yield-in-init = forbid\n"] {
        let root = project(config, &[("Hero.mint", hero)]);
        let (_, errors, written) = build(&root);
        assert_eq!(
            errors,
            vec![
                row("src/Hero.mint", "MINT0007", 3, 1, Error),
                row("src/Hero.mint", "MINT0420", 5, 5, Error),
            ],
            "{config}"
        );
        assert!(!written);
    }
    // Negative control: under deny the same comment is honoured.
    let root = project("lint.lifecycle = deny\n", &[("Hero.mint", hero)]);
    let (warnings, errors, written) = build(&root);
    assert_eq!((warnings, errors), (without(&["MINT0420"]), vec![]));
    assert!(written);
}

#[test]
fn an_inline_allow_covers_a_line_the_next_line_or_a_function_and_nothing_else() {
    // End of the line: that line only.
    let hero = "\
className Hero
var hp: number -- mint:allow(uninitialized-field, \"assigned by the pool\")
func _init()
    task.wait()
end
";
    assert_eq!(
        build(&project("", &[("Hero.mint", hero)])).0,
        without(&["MINT0410"])
    );

    // On its own line: the next line of code (here the field, now on line 3).
    let hero = "\
className Hero
-- mint:allow(MINT0410, \"assigned by the pool\")
var hp: number
func _init()
    task.wait()
end
";
    let mut expected = without(&["MINT0410"]);
    expected
        .iter_mut()
        .find(|row| row.1 == "MINT0420")
        .unwrap()
        .2 = 5;
    assert_eq!(build(&project("", &[("Hero.mint", hero)])).0, expected);

    // Before a function: the whole function. By category works too.
    for target in ["yield-in-init", "lifecycle"] {
        let hero = format!(
            "className Hero\nvar hp: number\n-- mint:allow({target}, \"the asset must load first\")\nfunc _init()\n    local a = 1\n    task.wait()\nend\n"
        );
        assert_eq!(
            build(&project("", &[("Hero.mint", &hero)])).0,
            without(&["MINT0420"]),
            "{target}"
        );
    }

    // Negative controls. A directive for another lint, or one that covers
    // another place, suppresses nothing.
    for hero in [
        // Another lint on the right line.
        "className Hero\nvar hp: number -- mint:allow(yield-in-init, \"x\")\nfunc _init()\n    task.wait()\nend\n",
        // The right lint on the wrong line (covers the func header only when
        // on its own line before it; here it is at the end of line 1).
        "className Hero -- mint:allow(uninitialized-field, \"x\")\nvar hp: number\nfunc _init()\n    task.wait()\nend\n",
        // The right lint after the line it would have to cover.
        "className Hero\nvar hp: number\nfunc _init()\n    task.wait()\nend\n-- mint:allow(lifecycle, \"x\")\n-- mint:allow(type, \"x\")\n",
    ] {
        assert_eq!(
            build(&project("", &[("Hero.mint", hero)])).0,
            all_warnings(),
            "{hero}"
        );
    }
    // A function-level directive does not leak into the next function.
    let hero = "\
className Hero
var hp: number
-- mint:allow(lifecycle, \"x\")
func Other()
    return 1
end
func _init()
    task.wait()
end
";
    let mut expected = all_warnings();
    expected
        .iter_mut()
        .find(|row| row.1 == "MINT0420")
        .unwrap()
        .2 = 8;
    assert_eq!(build(&project("", &[("Hero.mint", hero)])).0, expected);

    // A directive in one file does not reach another file.
    let friend = "className Friend\n-- mint:allow(performance, \"x\")\nvar a: number = 1\n";
    assert_eq!(
        build(&project("", &[("Friend.mint", friend)])).0,
        all_warnings()
    );
}

#[test]
fn an_inline_allow_lowers_a_denied_lint_but_never_a_hard_error() {
    let hero = "\
className Hero
var hp: number
-- mint:allow(yield-in-init, \"the asset must load first\")
func _init()
    task.wait()
end
";
    let root = project("lint.yield-in-init = deny\n", &[("Hero.mint", hero)]);
    let (warnings, errors, _) = build(&root);
    assert_eq!((warnings, errors), (without(&["MINT0420"]), vec![]));

    // MINT0301 (a body that does not parse) is not a lint. Naming it in a
    // directive is an error, and the syntax error is still reported.
    let hero = "\
className Hero
var hp: number = 1
-- mint:allow(MINT0301, \"please\")
func Go()
    local x = = 1
end
";
    let root = project("", &[("Hero.mint", hero)]);
    let (_, errors, written) = build(&root);
    assert_eq!(
        errors,
        vec![
            row("src/Hero.mint", "MINT0005", 3, 4, Error),
            row("src/Hero.mint", "MINT0301", 5, 13, Error),
        ]
    );
    assert!(!written);
}

#[test]
fn a_directive_needs_a_known_lint_and_a_quoted_reason() {
    for (directive, code, fix) in [
        (
            "mint:allow(yield-in-init)",
            "MINT0006",
            "write `-- mint:allow(yield-in-init, \"why this is safe here\")`",
        ),
        (
            "mint:allow(yield-in-init, \"\")",
            "MINT0006",
            "write `-- mint:allow(yield-in-init, \"why this is safe here\")`",
        ),
        (
            "mint:allow(yield-in-init, no quotes)",
            "MINT0006",
            "write `-- mint:allow(yield-in-init, \"why this is safe here\")`",
        ),
        (
            "mint:allow yield-in-init",
            "MINT0006",
            "add the parentheses, the lint name and a quoted reason",
        ),
        (
            "mint:allow(yeild-in-init, \"ok\")",
            "MINT0005",
            "did you mean 'yield-in-init'?",
        ),
        (
            "mint:allow(lifecycel, \"ok\")",
            "MINT0005",
            "did you mean 'lifecycle'?",
        ),
    ] {
        let hero = format!(
            "className Hero\nvar hp: number = 1\n-- {directive}\nfunc _init()\n    task.wait()\nend\n"
        );
        let root = project("", &[("Hero.mint", &hero)]);
        let failure = build_report(&root, BuildTarget::Roblox).unwrap_err();
        assert_eq!(
            rows(&root, &failure.0),
            vec![row("src/Hero.mint", code, 3, 4, Error)],
            "{directive}"
        );
        assert_eq!(failure.0[0].fix, fix, "{directive}");
        assert!(!wrote_output(&root));
    }
}

#[test]
fn unknown_lint_settings_in_the_config_are_errors_with_a_suggestion() {
    for (line, message, fix) in [
        (
            "lint.netwrok = deny",
            "unknown lint or lint category 'netwrok'",
            "did you mean 'network'?",
        ),
        (
            "lint.yield-in-innit = deny",
            "unknown lint or lint category 'yield-in-innit'",
            "did you mean 'yield-in-init'?",
        ),
        (
            "lint.MINT0421 = deny",
            "unknown lint or lint category 'MINT0421'",
            "did you mean 'MINT0420'?",
        ),
        (
            "lint.network = error",
            "unknown lint level 'error'",
            "use one of: allow, warn, deny, forbid",
        ),
        (
            "lint.network = wran",
            "unknown lint level 'wran'",
            "did you mean 'warn'?",
        ),
        (
            "lints = strcit",
            "unknown lint preset 'strcit'",
            "did you mean 'strict'?",
        ),
        // A hard error is not a lint and has no level.
        (
            "lint.MINT0301 = allow",
            "unknown lint or lint category 'MINT0301'",
            "did you mean 'MINT0331'?",
        ),
    ] {
        let root = project(&format!("{line}\n"), &[]);
        let failure = build_report(&root, BuildTarget::Roblox).unwrap_err();
        assert_eq!(
            rows(&root, &failure.0),
            vec![row("mint.config", "MINT0005", 7, 1, Error)],
            "{line}"
        );
        assert_eq!(failure.0[0].message, message, "{line}");
        assert_eq!(failure.0[0].fix, fix, "{line}");
    }
    // `lint` alone and a misspelled `lints` key are ordinary unknown keys.
    let root = project("lintz = strict\n", &[]);
    let failure = build_report(&root, BuildTarget::Roblox).unwrap_err();
    assert_eq!(failure.0[0].code, "MINT0001");
    assert_eq!(failure.0[0].fix, "did you mean 'lints'?");
}

#[test]
fn a_denied_lint_is_reported_together_with_independent_errors() {
    let friend = "className Friend\nfunc Go()\n    local x = = 1\nend\n";
    let root = project("lint.performance = deny\n", &[("Friend.mint", friend)]);
    let (_, errors, written) = build(&root);
    assert_eq!(
        errors,
        vec![
            row("src/Friend.mint", "MINT0301", 3, 13, Error),
            row("src/Ticker.mint", "MINT0711", 4, 5, Error),
        ]
    );
    assert!(!written);
}

#[test]
fn compile_lint_levels_do_not_change_generated_code_or_the_cache() {
    let read = |root: &Path| {
        let mut files = Vec::new();
        let mut stack = vec![root.join("out")];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    files.push((
                        path.strip_prefix(root).unwrap().to_path_buf(),
                        fs::read(&path).unwrap(),
                    ));
                }
            }
        }
        files.sort();
        files
    };
    // The names of the files that differ, so that a failure prints a short
    // list and not two build outputs.
    let differing = |left: &Path, right: &Path| -> Vec<String> {
        let (left, right) = (read(left), read(right));
        let names = |files: &[(PathBuf, Vec<u8>)]| -> Vec<PathBuf> {
            files.iter().map(|(path, _)| path.clone()).collect()
        };
        assert_eq!(names(&left), names(&right));
        left.iter()
            .zip(&right)
            .filter(|(a, b)| a.1 != b.1)
            .map(|(a, _)| a.0.to_string_lossy().replace('\\', "/"))
            .collect()
    };
    let plain = project("", &[]);
    build_report(&plain, BuildTarget::Roblox).unwrap();
    // Compile-time lints only: a preset (presets leave runtime lints alone),
    // a category that has no runtime lint, and one compile-time lint by code.
    let quiet = project(
        "lints = relaxed\nlint.type = allow\nlint.MINT0420 = allow\n",
        &[],
    );
    build_report(&quiet, BuildTarget::Roblox).unwrap();
    assert_eq!(differing(&plain, &quiet), Vec::<String>::new());
    // A category that has runtime lints (R9 M4): in a debug build their
    // levels are written into the engine module, and nowhere else here (no
    // class of this project has one of the two generated reports).
    let network = project("lint.network = allow\n", &[]);
    build_report(&network, BuildTarget::Roblox).unwrap();
    assert_eq!(
        differing(&plain, &network),
        vec!["out/shared/Mint/Explain.luau".to_string()]
    );
    // A release build does not read the levels at all.
    let release = |config: &str| {
        let root = project(config, &[]);
        build_report_with_mode(&root, BuildTarget::Roblox, Some(Mode::Release)).unwrap();
        root
    };
    assert_eq!(
        differing(
            &release(""),
            &release("lint.network = allow\nlint.reentrant-changed = deny\nlint.memory = allow\n")
        ),
        Vec::<String>::new()
    );
    // Changing the level of a compile-time lint afterwards recompiles
    // nothing, and the warnings follow the new level although every class
    // comes from the cache.
    fs::write(
        plain.join("mint.config"),
        format!("{BASE_CONFIG}lint.yield-in-init = allow\n"),
    )
    .unwrap();
    let again = build_report(&plain, BuildTarget::Roblox).unwrap();
    assert_eq!((again.compiled, again.written), (0, 0));
    assert_eq!(rows(&plain, &again.warnings), without(&["MINT0420"]));
    // Changing the level of a runtime lint recompiles the classes of a debug
    // build: the level is part of their generated text.
    fs::write(
        plain.join("mint.config"),
        format!("{BASE_CONFIG}lint.reentrant-changed = deny\n"),
    )
    .unwrap();
    let runtime = build_report(&plain, BuildTarget::Roblox).unwrap();
    assert!(runtime.compiled > 0, "{}", runtime.compiled);
}

#[test]
fn a_project_level_lint_follows_the_levels_too() {
    // MINT0603 is reported on mint.config, for the Lune target only.
    let lune = |config: &str| {
        let root = project(config, &[]);
        match build_report(&root, BuildTarget::Lune) {
            Ok(report) => (rows(&root, &report.warnings), Vec::new()),
            Err(errors) => (Vec::new(), rows(&root, &errors.0)),
        }
    };
    let (warnings, errors) = lune("registry = lazy\n");
    assert!(errors.is_empty(), "{errors:?}");
    assert!(
        warnings.contains(&row("mint.config", "MINT0603", 1, 1, Warning)),
        "{warnings:?}"
    );
    let (warnings, errors) = lune("registry = lazy\nlint.lazy-registry-on-lune = allow\n");
    assert!(errors.is_empty());
    assert!(!warnings.iter().any(|row| row.1 == "MINT0603"));
    let (_, errors) = lune("registry = lazy\nlint.compat = deny\n");
    assert_eq!(errors, vec![row("mint.config", "MINT0603", 1, 1, Error)]);
    // Negative control: the Roblox target never reports it.
    let root = project("registry = lazy\nlint.compat = deny\n", &[]);
    assert_eq!(build(&root).1, vec![]);
}
