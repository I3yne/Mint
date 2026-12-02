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
// Round 13 follow-up, item 2; folder set narrowed in D194. When
// `mint init` runs at a terminal it asks its questions first and writes
// nothing until every answer is valid; the non-interactive path (stdin not
// a terminal, as in every script and test) is byte-for-byte the old
// behaviour. The only external program the interactive setup may start is
// `wally init`, under a timeout; a missing or failing wally is never an
// error — a placeholder `wally.toml` (the same manifest Wally itself
// writes before the name substitution) is written instead and the user is
// told what to edit.
//
// D194: Mint maps and creates at most `Packages`. `ServerPackages` and
// `DevPackages` are never offered, never mapped and never created here —
// `wally install` deletes them on every run, so a pre-created folder would
// only be destroyed; the help for mapping them is read-only (see
// `mint packages` and MINT0602's remedy).

/// How long `wally init` may run before it is killed (never hang).
const WALLY_INIT_TIMEOUT: Duration = Duration::from_secs(15);
/// How many times each question is re-asked before the invocation gives up.
const PROMPT_ATTEMPTS: u32 = 3;

/// What the interactive questions decided. `manager` is the name reported by
/// the package-source registry (`supported_sources()`), or `None` for none.
/// `map_folders` lists the folders to map in the fresh Rojo project — under
/// D194 that is `Packages` alone (at most one entry today).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InteractiveAnswers {
    pub manager: Option<String>,
    pub map_folders: Vec<&'static str>,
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

/// Everything the interactive questions decide, before anything is created.
/// `Err` means the invocation is aborted and the directory is untouched.
fn ask_all(input: &mut impl BufRead, err: &mut impl Write) -> Result<InteractiveAnswers, String> {
    let manager = ask_manager(input, err)?
        .ok_or_else(|| "cancelled before any answer was given; nothing was created".to_owned())?;
    let mut map_folders = Vec::new();
    if manager.as_deref() == Some("wally") {
        // D194: only Packages is offered — ServerPackages and DevPackages
        // are never offered, never mapped and never created by Mint.
        writeln!(
            err,
            "Map the Packages folder in default.project.json now? (wally recreates it on install)"
        )
        .map_err(|error| error.to_string())?;
        match ask_yes_no(
            input,
            err,
            &format!(
                "  Map '{}' (ReplicatedStorage)?",
                mint_core::packages::folders::PACKAGES_DIR
            ),
            true,
        )? {
            None => {
                return Err("cancelled before any file was created; nothing was created".to_owned());
            }
            Some(true) => map_folders.push(mint_core::packages::folders::PACKAGES_DIR),
            Some(false) => {}
        }
    }
    Ok(InteractiveAnswers {
        manager,
        map_folders,
    })
}

/// The `default.project.json` text. With no mappings this is byte-for-byte
/// the non-interactive template; each chosen folder is added under its
/// default parent, in the same one-line instance style. Only `Packages`
/// (D194) and, with item B, `ManualPackages` are mappable here.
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

/// Create only new files, never clobber an existing project.
/// Non-interactive: byte-for-byte the old behaviour.
pub fn init(root: &Path) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    run(root, &[], None, &mut out)
}

/// Interactive entry for a terminal `mint init`: asks its questions first
/// (nothing is on disk yet), then creates the project, then — only when a
/// package manager was chosen — runs `wally init` under a timeout or writes
/// the placeholder manifest. `wally_program` is `wally` in production;
/// tests pass a fake. Prompts go to `err`; the outcome lines go to `out`.
pub(crate) fn init_interactive(
    root: &Path,
    input: &mut impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
    wally_program: &str,
) -> Result<(), String> {
    let answers = ask_all(input, err)?;
    run(
        root,
        &answers.map_folders,
        Some((answers.manager, wally_program)),
        out,
    )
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
    // Each chosen Wally folder is created with a .gitkeep so the mapped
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
            &mut answers("1\n"),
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
            &mut answers("\n"),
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
            &mut answers("2\ny\nn\nn\n"),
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
            &mut answers("2\ny\nn\n"),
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
        assert!(prompts.contains("Map 'Packages'"), "{prompts}");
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
            &mut answers("2\ny\ny\nn\n"),
            &mut out,
            &mut err,
            fake.to_str().unwrap(),
        )
        .expect("creates the project");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("wally init wrote wally.toml."), "{text}");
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
            &mut answers("2\nmaybe\ny\nn\nn\n"),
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
        init(&root).expect("creates the project");
        assert_eq!(
            std::fs::read_to_string(root.join("default.project.json")).unwrap(),
            project_template(&[])
        );
        assert!(!root.join("wally.toml").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
