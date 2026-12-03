use std::{
    fs,
    io::{BufRead, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const SAMPLE: &str = "--!strict\nclassName Hello\n\nvar message := \"Hello, Mint!\"\n\nfunc GetMessage(): string\n    return message\nend\n";

// ---------------------------------------------------------- interactive init
//
// Round 13 design change, item B (D195), narrowing D194. When `mint init`
// runs at a terminal (stdin AND stdout are terminals) it asks its questions
// first and writes nothing until every answer is valid; the non-interactive
// path (a pipe, as in every script and test) is byte-for-byte the old
// behaviour, and so is a terminal run with no flags — except that Wally,
// when chosen, maps `Packages` without a question (D194, owner ruling
// 2026-12-03) and the only package question left is the ManualPackages one.
// The only external program the interactive setup may start is
// `wally init`, under a timeout; a missing or failing wally is never an
// error — a placeholder `wally.toml` (the same manifest Wally itself
// writes before the name substitution) is written instead and the user is
// told what to edit.
//
// D194/D195: `ServerPackages` and `DevPackages` are never offered, never
// mapped and never created here — `wally install` deletes them on every
// run, so a pre-created folder would only be destroyed; the help for
// mapping them is read-only (see `mint packages` and MINT0602's remedy).
// `Packages` is mapped automatically when Wally is chosen (no question;
// the folder and a `.gitkeep` are created). Hand-made packages live in a
// top-level `ManualPackages/` folder, the only other mappable folder; the
// "Create a ManualPackages folder?" question (default No) is the only
// package question. The flags `--packages <none|wally>` and
// `--manual-packages` pre-answer the two questions for scripts, and
// `--no-prompt` asks nothing at all; unanswered questions take their
// defaults (manager: none, ManualPackages: No). No flags at a terminal is
// the untouched interactive flow; no flags anywhere else is byte-for-byte
// the old behaviour. `--manual-packages` requires `--packages`.

/// How long `wally init` may run before it is killed (never hang).
const WALLY_INIT_TIMEOUT: Duration = Duration::from_secs(15);
/// How many times each question is re-asked before the invocation gives up.
const PROMPT_ATTEMPTS: u32 = 3;

/// What the questions decided. `manager` is the name reported by
/// the package-source registry (`supported_sources()`), or `None` for none.
/// `map_folders` lists the folders to map in the fresh Rojo project —
/// `Packages` (only when Wally is chosen; no question, D194/D195) and
/// `ManualPackages` (only when asked and yes, or `--manual-packages`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InteractiveAnswers {
    pub manager: Option<String>,
    pub map_folders: Vec<&'static str>,
}

/// The package flags of `mint init` (`--packages`, `--manual-packages`,
/// `--no-prompt`), as parsed by the CLI. They pre-answer the questions
/// they name; everything unanswered takes its default (manager: none,
/// ManualPackages: No). The CLI rejects an invalid value before anything
/// is created; `--manual-packages` without `--packages` is a usage error
/// there too.
#[derive(Clone, Debug, Default)]
pub(crate) struct InitFlags {
    /// `--packages`: `none` or `wally`.
    pub packages: Option<String>,
    /// `--manual-packages`.
    pub manual_packages: bool,
    /// `--no-prompt`.
    pub no_prompt: bool,
}

/// One yes/no prompt with a default; bounded re-asking. `Ok(None)` is EOF
/// (the user went away); `Err` is a final invalid answer after the attempts
/// ran out.
fn ask_yes_no(
    input: &mut impl BufRead,
    err: &mut impl Write,
    question: &str,
    default_yes: bool,
) -> Result<Option<bool>, String> {
    let hint = if default_yes { "[Y/n]" } else { "[y/N]" };
    for _ in 0..PROMPT_ATTEMPTS {
        write!(err, "{question} {hint}: ").map_err(|error| error.to_string())?;
        err.flush().map_err(|error| error.to_string())?;
        let mut line = String::new();
        let read = input
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Ok(None); // EOF
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "" => return Ok(Some(default_yes)),
            "y" | "yes" => return Ok(Some(true)),
            "n" | "no" => return Ok(Some(false)),
            _ => {
                writeln!(err, "please answer y or n").map_err(|error| error.to_string())?;
            }
        }
    }
    Err(format!("no valid answer after {PROMPT_ATTEMPTS} attempts"))
}

/// The package-manager question, driven by the package-source registry: one
/// entry per manager, in `supported_sources()` order. With no manager
/// registered the question is skipped entirely (`None`).
fn ask_manager(
    input: &mut impl BufRead,
    err: &mut impl Write,
) -> Result<Option<Option<String>>, String> {
    let managers = mint_core::packages::supported_sources();
    if managers.is_empty() {
        return Ok(Some(None)); // nothing registered: no question, no manager
    }
    for _ in 0..PROMPT_ATTEMPTS {
        writeln!(err, "Which package manager should this project use?")
            .map_err(|error| error.to_string())?;
        writeln!(err, "  1) none").map_err(|error| error.to_string())?;
        for (index, source) in managers.iter().enumerate() {
            writeln!(
                err,
                "  {}) {} ({})",
                index + 2,
                source.name(),
                source.manifest_name()
            )
            .map_err(|error| error.to_string())?;
        }
        write!(err, "Enter a number [1]: ").map_err(|error| error.to_string())?;
        err.flush().map_err(|error| error.to_string())?;
        let mut line = String::new();
        let read = input
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Ok(None); // EOF: the user went away
        }
        let text = line.trim();
        let choice = if text.is_empty() {
            Some(1)
        } else {
            text.parse::<usize>().ok()
        };
        match choice {
            Some(1) => return Ok(Some(None)),
            Some(number) if (2..=managers.len() + 1).contains(&number) => {
                return Ok(Some(Some(managers[number - 2].name().to_owned())));
            }
            _ => {
                writeln!(
                    err,
                    "please enter a number between 1 and {}",
                    managers.len() + 1
                )
                .map_err(|error| error.to_string())?;
            }
        }
    }
    Err(format!("no valid answer after {PROMPT_ATTEMPTS} attempts"))
}

/// Everything the questions decide, before anything is created.
/// `Err` means the invocation is aborted and the directory is untouched.
///
/// `interactive` is whether the questions may ask at all: both streams are
/// terminals and `--no-prompt` was not given. The package flags
/// pre-answer the questions they name; everything unanswered is asked at a
/// terminal, elsewhere it takes its default (manager: none,
/// ManualPackages: No). With Wally chosen the `Packages` folder is mapped
/// without a question (D194/D195, owner's ruling 2026-12-03: no question;
/// the folder is created with a `.gitkeep`); the ManualPackages question
/// is the only package question.
fn ask_all(
    input: &mut impl BufRead,
    err: &mut impl Write,
    flags: &InitFlags,
    interactive: bool,
) -> Result<InteractiveAnswers, String> {
    let ask = interactive && !flags.no_prompt;
    let manager: Option<String> = match &flags.packages {
        // `--packages wally` = the Wally answer; anything else = none.
        Some(value) => (value == "wally").then(|| value.clone()),
        None if ask => ask_manager(input, err)?.ok_or_else(|| {
            "cancelled before any answer was given; nothing was created".to_owned()
        })?,
        None => None, // the default answer to the manager question
    };
    let mut map_folders = Vec::new();
    if manager.as_deref() == Some("wally") {
        // D194/D195: no question — choosing Wally maps Packages.
        map_folders.push(mint_core::packages::folders::PACKAGES_DIR);
    }
    let manual = if flags.manual_packages {
        true
    } else if ask {
        match ask_yes_no(input, err, "Create a ManualPackages folder?", false)? {
            None => {
                return Err("cancelled before any file was created; nothing was created".to_owned());
            }
            Some(yes) => yes,
        }
    } else {
        false
    };
    if manual {
        map_folders.push(mint_core::packages::folders::MANUAL_PACKAGES_DIR);
    }
    Ok(InteractiveAnswers {
        manager,
        map_folders,
    })
}

/// The `default.project.json` text. With no mappings this is byte-for-byte
/// the non-interactive template; each chosen folder is added under its
/// default parent, in the same one-line instance style. Only `Packages`
/// (D194, mapped automatically when Wally is chosen) and `ManualPackages`
/// (D195) are mappable here; `ServerPackages` and `DevPackages` never are.
fn project_template(map_folders: &[&str]) -> String {
    let has = |folder: &str| map_folders.contains(&folder);
    let packages_dir = mint_core::packages::folders::PACKAGES_DIR;
    let manual_dir = mint_core::packages::folders::MANUAL_PACKAGES_DIR;
    let mut replicated = vec!["\"MintShared\": { \"$path\": \"out/shared\" }".to_owned()];
    if has(packages_dir) {
        replicated.push(format!(
            "\"{packages_dir}\": {{ \"$path\": \"{packages_dir}\" }}"
        ));
    }
    if has(manual_dir) {
        replicated.push(format!(
            "\"{manual_dir}\": {{ \"$path\": \"{manual_dir}\" }}"
        ));
    }
    let server = ["\"MintServer\": { \"$path\": \"out/server\" }".to_owned()];
    format!(
        "{{\n  \"name\": \"MintProject\",\n  \"tree\": {{\n    \"$className\": \"DataModel\",\n    \"ReplicatedStorage\": {{ {} }},\n    \"ServerScriptService\": {{ {} }},\n    \"StarterPlayer\": {{ \"StarterPlayerScripts\": {{ \"MintClient\": {{ \"$path\": \"out/client\" }} }} }}\n  }}\n}}\n",
        replicated.join(", "),
        server.join(", ")
    )
}

/// The placeholder `wally.toml`: Wally's own pre-substitution default
/// (`UpliftGames/wally` `src/commands/init.rs`, DEFAULT_MANIFEST, ref `main`,
/// fetched 2026-12-02). Realm `shared`; the name and registry are the two
/// things every user must edit.
const PLACEHOLDER_WALLY_TOML: &str = "[package]\nname = \"placeholder/placeholder\"\nversion = \"0.1.0\"\nregistry = \"https://github.com/UpliftGames/wally-index\"\nrealm = \"shared\"\n\n[dependencies]\n";

/// The result of the `wally init` attempt.
enum WallyInitOutcome {
    Written,
    ManifestKept,
    PlaceholderWritten { reason: String },
}

/// Run `wally init <root>` under a timeout. The only external program the
/// interactive init may start. A failure never aborts the project: the
/// manifest is kept if one appeared, otherwise the placeholder is written.
fn attempt_wally_init(
    root: &Path,
    program: &str,
    timeout: Duration,
) -> Result<WallyInitOutcome, String> {
    let manifest = root.join("wally.toml");
    let spawn = Command::new(program)
        .arg("init")
        .arg(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawn {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return write_placeholder(&manifest, format!("`{program}` was not found on PATH"));
        }
        Err(error) => {
            return write_placeholder(
                &manifest,
                format!("`{program}` could not be started: {error}"),
            );
        }
    };
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|error| error.to_string())?;
                if status.success() {
                    return Ok(WallyInitOutcome::Written);
                }
                if manifest.is_file() {
                    return Ok(WallyInitOutcome::ManifestKept);
                }
                let stderr = String::from_utf8_lossy(&output.stderr);
                let detail = stderr
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or("wally exited non-zero")
                    .trim()
                    .to_owned();
                return write_placeholder(&manifest, detail);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    if manifest.is_file() {
                        return Ok(WallyInitOutcome::ManifestKept);
                    }
                    return write_placeholder(
                        &manifest,
                        format!("timed out after {}s", timeout.as_secs()),
                    );
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                if manifest.is_file() {
                    return Ok(WallyInitOutcome::ManifestKept);
                }
                return write_placeholder(&manifest, format!("waiting for wally: {error}"));
            }
        }
    }
}

fn write_placeholder(manifest: &Path, reason: String) -> Result<WallyInitOutcome, String> {
    // Never overwrite a manifest that appeared on the way.
    if manifest.is_file() {
        return Ok(WallyInitOutcome::ManifestKept);
    }
    std::fs::write(manifest, PLACEHOLDER_WALLY_TOML)
        .map_err(|error| format!("{}: {error}", manifest.display()))?;
    Ok(WallyInitOutcome::PlaceholderWritten { reason })
}

/// Every path of `mint init` that may ask questions, with the flags as
/// parsed by the CLI. `interactive` is the terminal check on stdin AND
/// stdout; with `false` no question is asked even though the streams are
/// attached (see `InitFlags` for what takes the defaults). With no flags
/// and `interactive = false` the output is byte-for-byte the plain
/// non-interactive behaviour.
pub(crate) fn init_with_flags(
    root: &Path,
    flags: &InitFlags,
    interactive: bool,
    input: &mut impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
    wally_program: &str,
) -> Result<(), String> {
    let answers = ask_all(input, err, flags, interactive)?;
    // With no flags and no terminal, behave exactly like the plain
    // non-interactive path: a package manager was never chosen, so no
    // manifest is attempted and no outcome lines are printed.
    let wally =
        (interactive || flags.packages.is_some()).then_some((answers.manager, wally_program));
    run(root, &answers.map_folders, wally, out)
}

fn run(
    root: &Path,
    map_folders: &[&str],
    wally: Option<(Option<String>, &str)>,
    out: &mut impl Write,
) -> Result<(), String> {
    let config = mint_core::config::DEFAULT_CONFIG
        .replace("analyzer = tools/luau-lsp", "analyzer = luau-lsp")
        .replace(
            "definitions = spikes/analyze/globalTypes.d.luau",
            "definitions = definitions/globalTypes.d.luau",
        )
        // A new project is strict, and says so where a build can read it:
        // `out/` may be deleted, `mint.config` is the project (D177).
        // (`init_says_type_strict_and_a_build_brings_the_file_back` fails if
        // the default config's line changes and this no longer matches.)
        .replace("typeStrict = false", "typeStrict = true ");
    let project = project_template(map_folders);
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("mint.config".to_owned(), config.into_bytes()),
        ("default.project.json".to_owned(), project.into_bytes()),
        ("src/Hello.mint".to_owned(), SAMPLE.as_bytes().to_vec()),
        (
            "out/.luaurc".to_owned(),
            mint_core::storage::STRICT_OUT_LUAURC.as_bytes().to_vec(),
        ),
        (
            ".gitignore".to_owned(),
            b"/.mint/\n/out/*\n!/out/.luaurc\n*.rbxl\n*.rbxlx\n".to_vec(),
        ),
        (
            "definitions/globalTypes.d.luau".to_owned(),
            include_bytes!("../../../spikes/analyze/globalTypes.d.luau").to_vec(),
        ),
    ];
    let mut dirs: Vec<String> = [
        "src",
        "out",
        "out/shared",
        "out/server",
        "out/client",
        "definitions",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    // Each mapped package folder is created with a .gitkeep so the mapped
    // `$path` exists before the first `wally install` (and on fresh clones),
    // and rides the same no-overwrite validation as every other file.
    for folder in map_folders {
        dirs.push((*folder).to_owned());
        files.push((format!("{folder}/.gitkeep"), Vec::new()));
    }
    // Validation first: a failing invocation must not leave anything behind,
    // so nothing is created until every check below has passed. (All the
    // checks tolerate a root that does not exist yet.)
    for dir in &dirs {
        let path = root.join(dir);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(format!("{} is not a regular directory", path.display()));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    for (name, _) in &files {
        let path = root.join(name);
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                return Err(format!(
                    "{} already exists; refusing to overwrite",
                    path.display()
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
    for dir in &dirs {
        fs::create_dir_all(root.join(dir))
            .map_err(|e| format!("{}: {e}", root.join(dir).display()))?;
    }
    for (name, contents) in &files {
        let path = root.join(name);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(contents)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    writeln!(
        out,
        "Initialized Mint project in {}",
        mint_core::paths::display_path(root)
    )
    .map_err(|e| e.to_string())?;
    if let Some((manager, wally_program)) = wally {
        match manager.as_deref() {
            Some("wally") => match attempt_wally_init(root, wally_program, WALLY_INIT_TIMEOUT)? {
                WallyInitOutcome::Written => writeln!(out, "wally init wrote wally.toml.")
                    .map_err(|e| e.to_string())?,
                WallyInitOutcome::ManifestKept => writeln!(
                    out,
                    "wally init left a wally.toml in place; keeping it."
                )
                .map_err(|e| e.to_string())?,
                WallyInitOutcome::PlaceholderWritten { reason } => writeln!(
                    out,
                    "{reason}; wrote a placeholder wally.toml — set name and registry, then run `wally install`."
                )
                .map_err(|e| e.to_string())?,
            },
            Some(name) => writeln!(
                out,
                "note: no automatic setup for the `{name}` package manager; create its manifest yourself."
            )
            .map_err(|e| e.to_string())?,
            None => {}
        }
        if !map_folders.is_empty() {
            writeln!(
                out,
                "default.project.json maps: {}.",
                map_folders.join(", ")
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::path::PathBuf;

    /// The pre-item-B interactive entry: no flags pre-set, questions asked.
    /// `init_with_flags` with a default `InitFlags` at a terminal.
    fn init_interactive(
        root: &Path,
        input: &mut impl BufRead,
        out: &mut impl Write,
        err: &mut impl Write,
        wally_program: &str,
    ) -> Result<(), String> {
        init_with_flags(
            root,
            &InitFlags::default(),
            true,
            input,
            out,
            err,
            wally_program,
        )
    }

    fn scratch(name: &str) -> PathBuf {
        let unique = format!(
            "mint-scaffold-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        std::env::temp_dir().join(unique)
    }

    fn answers(text: &str) -> Cursor<&[u8]> {
        Cursor::new(text.as_bytes())
    }

    #[test]
    fn project_template_without_mappings_is_the_old_bytes() {
        // Byte-for-byte the pre-item-2 non-interactive template (D189).
        let expected = "{\n  \"name\": \"MintProject\",\n  \"tree\": {\n    \"$className\": \"DataModel\",\n    \"ReplicatedStorage\": { \"MintShared\": { \"$path\": \"out/shared\" } },\n    \"ServerScriptService\": { \"MintServer\": { \"$path\": \"out/server\" } },\n    \"StarterPlayer\": { \"StarterPlayerScripts\": { \"MintClient\": { \"$path\": \"out/client\" } } }\n  }\n}\n";
        assert_eq!(project_template(&[]), expected);
    }

    #[test]
    fn project_template_maps_the_chosen_folders_under_their_parents() {
        let text = project_template(&["Packages", "ManualPackages"]);
        assert!(text.contains(
            "\"ReplicatedStorage\": { \"MintShared\": { \"$path\": \"out/shared\" }, \"Packages\": { \"$path\": \"Packages\" }, \"ManualPackages\": { \"$path\": \"ManualPackages\" } }"
        ));
        assert!(!text.contains("ServerPackages"), "{text}");
        assert!(!text.contains("DevPackages"), "{text}");
        // …and the result is valid JSON (Rojo reads it strictly).
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            json["tree"]["ReplicatedStorage"]["Packages"]["$path"],
            "Packages"
        );
        assert_eq!(
            json["tree"]["ReplicatedStorage"]["ManualPackages"]["$path"],
            "ManualPackages"
        );
    }

    #[test]
    fn interactive_with_no_manager_creates_the_classic_layout() {
        let root = scratch("classic");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_interactive(
            &root,
            &mut answers("1\nn\n"),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally",
        )
        .expect("creates the project");
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("Initialized Mint project in "), "{text}");
        assert!(!root.join("wally.toml").exists());
        assert!(!root.join("Packages").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("default.project.json")).unwrap(),
            project_template(&[])
        );
        // The menu names the registry-driven managers and reminds the user.
        let prompts = String::from_utf8(err).unwrap();
        assert!(
            prompts.contains("Which package manager should this project use?"),
            "{prompts}"
        );
        assert!(prompts.contains("wally (wally.toml)"), "{prompts}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn interactive_empty_answer_takes_the_default_of_none() {
        let root = scratch("default-none");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_interactive(
            &root,
            &mut answers("\n\n"),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally",
        )
        .expect("creates the project");
        assert!(!root.join("wally.toml").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn interactive_wally_without_wally_on_path_writes_the_placeholder() {
        let root = scratch("placeholder");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_interactive(
            &root,
            &mut answers("2\nn\n"),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("placeholder wally.toml"), "{text}");
        let manifest = std::fs::read_to_string(root.join("wally.toml")).unwrap();
        // Wally's own pre-substitution default (source, see PLACEHOLDER_WALLY_TOML).
        assert!(
            manifest.contains("name = \"placeholder/placeholder\""),
            "{manifest}"
        );
        assert!(
            manifest.contains("registry = \"https://github.com/UpliftGames/wally-index\""),
            "{manifest}"
        );
        assert!(manifest.contains("realm = \"shared\""), "{manifest}");
        // The chosen folder is mapped and exists with a .gitkeep; the rest is untouched.
        let project = std::fs::read_to_string(root.join("default.project.json")).unwrap();
        assert!(
            project.contains("\"Packages\": { \"$path\": \"Packages\" }"),
            "{project}"
        );
        assert!(!project.contains("ServerPackages"), "{project}");
        assert!(!project.contains("DevPackages"), "{project}");
        assert!(root.join("Packages/.gitkeep").is_file());
        assert!(!root.join("ServerPackages").exists());
        assert!(
            text.contains("default.project.json maps: Packages."),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn interactive_wally_never_offers_or_creates_the_other_folders() {
        // D194: the init questions no longer ask about ServerPackages or
        // DevPackages — Mint never offers, maps, creates or pre-creates them.
        let root = scratch("wally-packages-only");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_interactive(
            &root,
            &mut answers("2\nn\n"),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project");
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("default.project.json maps: Packages."),
            "{text}"
        );
        let prompts = String::from_utf8(err).unwrap();
        // Wally maps Packages without a question (D194/D195); the only
        // package question is the ManualPackages one.
        assert!(
            prompts.contains("Create a ManualPackages folder?"),
            "{prompts}"
        );
        assert!(!prompts.contains("Map 'Packages'"), "{prompts}");
        assert!(!prompts.contains("ServerPackages"), "{prompts}");
        assert!(!prompts.contains("DevPackages"), "{prompts}");
        assert!(root.join("Packages").join(".gitkeep").is_file());
        assert!(!root.join("ServerPackages").exists());
        assert!(!root.join("DevPackages").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn interactive_wally_attempt_uses_the_wally_program() {
        let root = scratch("fake-wally");
        let fake = scratch("fake-wally-bin");
        std::fs::write(
            &fake,
            "#!/bin/sh\nfor arg in \"$@\"; do root=\"$arg\"; done\nprintf '[package]\\nname = \"fake/fake\"\\n' > \"$root/wally.toml\"\n",
        )
        .unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&fake).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&fake, perms).unwrap();
        }
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_interactive(
            &root,
            &mut answers("2\ny\n"),
            &mut out,
            &mut err,
            fake.to_str().unwrap(),
        )
        .expect("creates the project");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("wally init wrote wally.toml."), "{text}");
        // The ManualPackages question was answered yes: both folders are mapped.
        let project = std::fs::read_to_string(root.join("default.project.json")).unwrap();
        assert!(
            project.contains("\"ManualPackages\": { \"$path\": \"ManualPackages\" }"),
            "{project}"
        );
        assert!(root.join("ManualPackages/.gitkeep").is_file());
        let manifest = std::fs::read_to_string(root.join("wally.toml")).unwrap();
        assert!(manifest.contains("name = \"fake/fake\""), "{manifest}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&fake);
    }

    #[cfg(unix)]
    #[test]
    fn wally_init_timeout_falls_back_to_the_placeholder() {
        let root = scratch("wally-timeout");
        std::fs::create_dir_all(&root).unwrap();
        let fake = scratch("wally-sleep-bin");
        std::fs::write(&fake, "#!/bin/sh\nsleep 30\n").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&fake).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&fake, perms).unwrap();
        }
        let outcome =
            attempt_wally_init(&root, fake.to_str().unwrap(), Duration::from_millis(300)).unwrap();
        match outcome {
            WallyInitOutcome::PlaceholderWritten { reason } => {
                assert!(reason.contains("timed out"), "{reason}")
            }
            _ => panic!("expected the placeholder fallback on timeout"),
        }
        assert!(root.join("wally.toml").is_file());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&fake);
    }

    #[test]
    fn interactive_eof_before_any_answer_creates_nothing() {
        let root = scratch("eof");
        let mut out = Vec::new();
        let mut err = Vec::new();
        let error = init_interactive(&root, &mut answers(""), &mut out, &mut err, "wally")
            .expect_err("aborts");
        assert!(error.contains("nothing was created"), "{error}");
        assert!(
            !root.exists(),
            "the directory must not be created on cancel"
        );
    }

    #[test]
    fn interactive_invalid_manager_answers_are_bounded() {
        let root = scratch("invalid-manager");
        let mut out = Vec::new();
        let mut err = Vec::new();
        let error = init_interactive(
            &root,
            &mut answers("9\n9\n9\n"),
            &mut out,
            &mut err,
            "wally",
        )
        .expect_err("aborts after the bounded attempts");
        assert!(error.contains("no valid answer"), "{error}");
        assert!(!root.exists(), "the directory must not be created on abort");
        let prompts = String::from_utf8(err).unwrap();
        assert!(prompts.contains("please enter a number"), "{prompts}");
    }

    #[test]
    fn interactive_invalid_yes_no_reasks_then_accepts() {
        let root = scratch("reask");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_interactive(
            &root,
            &mut answers("2\nmaybe\ny\n"),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("accepts after one invalid answer");
        let prompts = String::from_utf8(err).unwrap();
        assert!(prompts.contains("please answer y or n"), "{prompts}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn interactive_invalid_yes_no_answers_are_bounded() {
        let root = scratch("bounded-yesno");
        let mut out = Vec::new();
        let mut err = Vec::new();
        let error = init_interactive(
            &root,
            &mut answers("2\nmaybe\nstill-not\nnope\n"),
            &mut out,
            &mut err,
            "wally",
        )
        .expect_err("aborts after the bounded attempts");
        assert!(error.contains("no valid answer"), "{error}");
        assert!(!root.exists(), "the directory must not be created on abort");
    }

    #[test]
    fn non_interactive_init_still_creates_the_classic_layout() {
        let root = scratch("non-interactive");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &InitFlags::default(),
            false,
            &mut answers(""),
            &mut out,
            &mut err,
            "wally",
        )
        .expect("creates the project");
        assert_eq!(
            std::fs::read_to_string(root.join("default.project.json")).unwrap(),
            project_template(&[])
        );
        assert!(!root.join("wally.toml").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    // ------------------------------------------------------ the init flags
    //
    // `--packages <none|wally>` pre-answers the manager question,
    // `--manual-packages` maps the ManualPackages folder, `--no-prompt` asks
    // nothing at all; with no flags and no terminal the output is
    // byte-for-byte the old behaviour (D195).

    fn flags(packages: Option<&str>, manual: bool, no_prompt: bool) -> InitFlags {
        InitFlags {
            packages: packages.map(str::to_owned),
            manual_packages: manual,
            no_prompt,
        }
    }

    #[test]
    fn flags_non_terminal_wally_is_the_unprompted_wally_answer() {
        // D195 (owner's answer): not a terminal, but the flag selects exactly
        // what answering `wally` interactively does, minus the prompts.
        let root = scratch("flags-wally");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &flags(Some("wally"), false, false),
            false,
            &mut answers(""), // must not be read
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project without asking");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("placeholder wally.toml"), "{text}");
        let project = std::fs::read_to_string(root.join("default.project.json")).unwrap();
        assert!(
            project.contains("\"Packages\": { \"$path\": \"Packages\" }"),
            "{project}"
        );
        assert!(!project.contains("ManualPackages"), "{project}");
        assert!(root.join("Packages/.gitkeep").is_file());
        assert!(!root.join("ManualPackages").exists());
        assert!(String::from_utf8(err).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flags_non_terminal_manual_packages_requires_and_maps() {
        // `--packages none --manual-packages`: no manager; the folder is
        // created, mapped and kept empty by a .gitkeep.
        let root = scratch("flags-manual");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &flags(Some("none"), true, false),
            false,
            &mut answers(""),
            &mut out,
            &mut err,
            "wally",
        )
        .expect("creates the project");
        let project = std::fs::read_to_string(root.join("default.project.json")).unwrap();
        assert!(
            project.contains("\"ManualPackages\": { \"$path\": \"ManualPackages\" }"),
            "{project}"
        );
        assert!(!project.contains("\"Packages\""), "{project}"); // "ManualPackages" contains "Packages"
        assert!(root.join("ManualPackages/.gitkeep").is_file());
        assert!(!root.join("Packages").exists());
        assert!(!root.join("wally.toml").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flags_non_terminal_wally_and_manual_maps_both() {
        let root = scratch("flags-both");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &flags(Some("wally"), true, false),
            false,
            &mut answers(""),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project");
        let project = std::fs::read_to_string(root.join("default.project.json")).unwrap();
        for folder in ["Packages", "ManualPackages"] {
            assert!(
                project.contains(&format!("\"{folder}\": {{ \"$path\": \"{folder}\" }}")),
                "{project}"
            );
            assert!(root.join(folder).join(".gitkeep").is_file());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn no_prompt_at_a_terminal_asks_nothing() {
        // D195: `--no-prompt` suppresses every question; unanswered ones
        // take their defaults (manager: none, ManualPackages: No).
        let root = scratch("no-prompt");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &flags(None, false, true),
            true,
            &mut answers("2\ny\n"),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project without asking");
        assert!(!root.join("wally.toml").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("default.project.json")).unwrap(),
            project_template(&[])
        );
        assert!(!String::from_utf8(err).unwrap().contains('?'));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flags_pre_answer_only_what_they_name_at_a_terminal() {
        // D195: `--packages wally` skips the manager question; the
        // ManualPackages question still asks (default No).
        let root = scratch("flags-preanswer");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &flags(Some("wally"), false, false),
            true,
            &mut answers("y\n"),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project");
        let prompts = String::from_utf8(err).unwrap();
        assert!(!prompts.contains("Which package manager"), "{prompts}");
        assert!(
            prompts.contains("Create a ManualPackages folder?"),
            "{prompts}"
        );
        assert!(root.join("ManualPackages/.gitkeep").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flags_manual_packages_pre_answers_its_own_question_too() {
        // D195: with both flags nothing asks; both folders are mapped.
        let root = scratch("flags-preanswer-manual");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &flags(Some("wally"), true, false),
            true,
            &mut answers(""),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project");
        let prompts = String::from_utf8(err).unwrap();
        assert!(!prompts.contains('?'), "{prompts}");
        assert!(root.join("ManualPackages/.gitkeep").is_file());
        assert!(root.join("Packages/.gitkeep").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flags_no_flags_off_terminal_is_byte_for_byte_the_old_behaviour() {
        // D195 (owner's clarification): not a terminal, no flags: no
        // questions, no manager, no manifest — today's exact behaviour.
        let root = scratch("flags-unchanged");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &InitFlags::default(),
            false,
            &mut answers("2\ny\n"),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project");
        assert!(!root.join("wally.toml").exists());
        assert!(!root.join("Packages").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("default.project.json")).unwrap(),
            project_template(&[])
        );
        assert!(
            String::from_utf8(out)
                .unwrap()
                .starts_with("Initialized Mint project in ")
        );
        assert_eq!(String::from_utf8(err).unwrap(), "");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flags_wally_choice_without_a_terminal_still_prints_outcome_lines() {
        // D195 (owner's answer): with `--packages wally` the output names
        // the placeholder (or a real wally) and lists the mapped folders.
        let root = scratch("flags-outcome");
        let mut out = Vec::new();
        let mut err = Vec::new();
        init_with_flags(
            &root,
            &flags(Some("wally"), true, false),
            false,
            &mut answers(""),
            &mut out,
            &mut err,
            "definitely-not-a-real-wally-binary",
        )
        .expect("creates the project");
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("default.project.json maps: Packages, ManualPackages."),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
