//! `mint packages` — list the packages in `mint-packages.json` (read-only),
//! and `mint packages sync` — write that file from the detected package
//! manager(s), then run `wally install` LAST so the packages on disk match
//! the manifest they were just written from. Round 13, M4 (plan §2.10;
//! decisions in docs/DECISIONS.md D185, D196). Before the install runs, the
//! data-loss guard asks (at a terminal) or refuses (anywhere else) when the
//! mapping holds a manual entry inside a folder `wally install` deletes and
//! recreates (the MINT1608 case; Round 14, `docs/DECISIONS.md` D197).
//!
//! Exit codes (inside the D180 table): `0` success or absent file; `1` the
//! project has findings (the mapping file or a manifest failed to read as
//! data, a conflict, `--check` behind); `2` wrong usage, or a problem that is
//! not a diagnostic of the project (an unreadable or unwritable file, a
//! directory that is not a Mint project).
//!
//! `mint packages` (the list) reads only the mapping file. Only the sync
//! talks to a package manager, and only through the manager-agnostic
//! `PackageSource` boundary (`mint_core::packages::supported_sources`).

use mint_core::{
    packages::{
        MAPPING_FILE_NAME, Mapping, SyncAction, desired_from_source, manual_wally_folder_entries,
        manual_wally_folder_warnings, plan_sync, supported_sources,
    },
    paths::{canonical, display_path},
    sides::is_service,
};
use std::path::{Path, PathBuf};

const NO_MANIFEST: &str = "no supported package manager found (looked for wally.toml)";

/// The project root, or a usage error. `mint-packages.json` is only
/// meaningful next to `mint.config`; without it the command would act on the
/// wrong directory silently, so it refuses instead.
fn project_root(root: &Path) -> Result<PathBuf, String> {
    let root = canonical(root).map_err(|error| format!("{}: {error}", root.display()))?;
    if !root.join("mint.config").is_file() {
        return Err(format!(
            "{}: not a Mint project (no mint.config); `mint packages` works at the project root",
            display_path(&root)
        ));
    }
    Ok(root)
}

/// The text of the mapping file, or `None` when there is none. Any other
/// read failure is not a diagnostic of the project (D180: exit 2).
fn read_mapping_text(root: &Path) -> Result<Option<String>, String> {
    let path = root.join(MAPPING_FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", display_path(&path))),
    }
}

/// Aliases that may not be written into the file: Roblox service names.
/// (Class names are checked by the build, `MINT1604`, where the class index
/// exists; `mint packages sync` does not rebuild the project to check.)
fn clash(alias: &str) -> Option<String> {
    if is_service(alias) {
        Some(format!("'{alias}' is also a Roblox service name"))
    } else {
        None
    }
}

/// MINT1608 (D195): manual-source entries whose `$path` lives inside a
/// folder `wally install` deletes and recreates. Warnings only — printed
/// to standard error, never affecting the exit code; the mapping file
/// still loads and the command proceeds.
fn warn_manual_entries_in_wally_folders(root: &Path, text: &str, mapping: &Mapping) {
    let path = root.join(MAPPING_FILE_NAME);
    let warnings = manual_wally_folder_warnings(root, &path, text, mapping);
    if !warnings.is_empty() {
        eprintln!(
            "{}",
            crate::format_diagnostics(&mint_core::diagnostics::Diagnostics(warnings))
        );
    }
}

/// The strict read of the mapping file used by both commands (the text is
/// read once by the caller). On a problem, the diagnostics are printed and an
/// empty-message `Err` is returned, which the caller maps to the findings
/// code (the diagnostics were the output).
fn mapping_from_text(root: &Path, text: Option<&str>) -> Result<Option<Mapping>, String> {
    let Some(text) = text else {
        return Ok(None);
    };
    let path = root.join(MAPPING_FILE_NAME);
    match Mapping::parse(root, &path, text) {
        Ok(mapping) => Ok(Some(mapping)),
        Err(diagnostics) => {
            eprintln!("{}", crate::format_diagnostics(&diagnostics));
            // A missing path is what "packages not installed yet" looks like;
            // everything else is the developer editing the file by hand.
            let only_paths = diagnostics
                .0
                .iter()
                .all(|diagnostic| diagnostic.code == "MINT1602");
            if only_paths {
                eprintln!(
                    "note: every problem above is a missing path; if you use Wally, run `wally install` first, then `mint packages sync` again."
                );
            }
            Err(String::new())
        }
    }
}

/// Whether `wally install` should run after the sync (D196, owner's
/// Round 13 item C): only when a `wally.toml` exists, the shared
/// `tools::detect` finds a working `wally`, `--check` was not passed
/// (nothing may be written or started then), and `--no-install` was not
/// passed.
fn wally_install_decision(
    wally_toml: bool,
    wally_found: bool,
    check_only: bool,
    no_install: bool,
) -> bool {
    wally_toml && wally_found && !check_only && !no_install
}

/// The manual entries of the freshly written mapping that sit inside a
/// Wally-managed folder (the MINT1608 case). Reads the file again — the
/// sync just wrote it, so what the install would see is what is on disk.
/// `None` means the file could not be re-read; the install is then not
/// run (better not to run it than to run it not knowing).
fn dangerous_manual_entries(root: &Path) -> Option<Vec<(String, String)>> {
    match read_mapping_text(root).and_then(|text| mapping_from_text(root, text.as_deref())) {
        Ok(Some(mapping)) => Some(manual_wally_folder_entries(&mapping)),
        Ok(None) => Some(Vec::new()),
        Err(message) => {
            // mapping_from_text already printed the diagnostics when the
            // problem was in the file; a plain read error carries a message.
            if !message.is_empty() {
                eprintln!("{message}");
            }
            eprintln!(
                "note: mint-packages.json could not be re-read after the sync, so `wally install` was not run."
            );
            None
        }
    }
}

/// Testable core of the guard: the question itself, with the streams as
/// parameters and the terminals as booleans. Returns `true` to proceed.
fn wally_install_guard_with(
    dangerous: &[(String, String)],
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
    input: &mut impl std::io::BufRead,
    err: &mut impl std::io::Write,
) -> bool {
    if dangerous.is_empty() {
        return true;
    }
    writeln!(
        err,
        "warning: mint-packages.json has a manual package inside a folder `wally install` deletes and recreates:"
    )
    .unwrap_or(());
    for (alias, path_value) in dangerous {
        writeln!(err, "  - {alias}: {path_value}").unwrap_or(());
    }
    writeln!(
        err,
        "`wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/` on every run; running it now would remove those files immediately, and they cannot be recovered. Mint cannot prevent a later manual `wally install` from doing the same."
    )
    .unwrap_or(());
    if !(stdin_is_terminal && stdout_is_terminal) {
        writeln!(
            err,
            "`wally install` was not run (no terminal, so the question cannot be asked). Move the package to ManualPackages/ and update its $path in mint-packages.json, or run `wally install` yourself knowing it will delete and recreate those folders."
        )
        .unwrap_or(());
        return false;
    }
    for _ in 0..3 {
        write!(err, "Run `wally install` anyway? [y/N]: ").unwrap_or(());
        let _ = err.flush();
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => {
                writeln!(err, "`wally install` was not run.").unwrap_or(());
                return false;
            }
            Ok(_) => match line.trim().to_ascii_lowercase().as_str() {
                "y" | "yes" => return true,
                "" | "n" | "no" => {
                    writeln!(err, "`wally install` was not run.").unwrap_or(());
                    return false;
                }
                _ => writeln!(err, "please answer y or n").unwrap_or(()),
            },
        }
    }
    writeln!(err, "`wally install` was not run.").unwrap_or(());
    false
}

/// `wally install`, run LAST — after everything else the sync does, so the
/// packages on disk match the manifest mint-packages.json was just written
/// from. Live output (the install's lines are echoed as they arrive);
/// stdin is NOT inherited (the install cannot read from the user);
/// Ctrl-C reaches the child through the shared process group. On failure
/// this is warning-only: a note names the exit status and replays the
/// install's full output; the sync's exit code is unchanged. When the
/// mapping file has a manual entry inside a folder `wally install`
/// deletes and recreates, the install is not run silently: at a terminal
/// the developer is told what would be lost and asked first (default No);
/// anywhere else the install is not run (the MINT1608 data-loss guard).
fn run_wally_install(root: &Path, check_only: bool, no_install: bool) {
    if check_only || no_install {
        return;
    }
    let wally_toml = root.join("wally.toml").is_file();
    let Some(detection) = wally_detection() else {
        // Unreachable: `wally` is in TOOLS. Skip rather than panic.
        return;
    };
    if !wally_install_decision(
        wally_toml,
        matches!(detection.status, crate::tools::Status::Found),
        check_only,
        no_install,
    ) {
        // wally.toml exists but no working wally is on PATH: say so once.
        if wally_toml {
            println!(
                "note: `wally install` was not run (the `wally` tool was not found on PATH or did not answer `--version`; see `mint setup`). Run it by hand once it is available."
            );
        }
        return;
    }
    // The data-loss guard: a manual entry inside a folder Wally deletes and
    // recreates. Never run the install without asking.
    use std::io::IsTerminal;
    let stdin_is_terminal = std::io::stdin().is_terminal();
    let stdout_is_terminal = std::io::stdout().is_terminal();
    match dangerous_manual_entries(root) {
        None => return,
        Some(dangerous) => {
            let input = std::io::stdin();
            let mut locked = input.lock();
            let mut err = std::io::stderr();
            if !wally_install_guard_with(
                &dangerous,
                stdin_is_terminal,
                stdout_is_terminal,
                &mut locked,
                &mut err,
            ) {
                return;
            }
        }
    }
    let program = detection
        .path
        .clone()
        .unwrap_or_else(|| PathBuf::from("wally"));
    match run_wally_install_process(root, &program) {
        Ok(()) => {}
        Err((detail, lines)) => {
            eprintln!(
                "warning: `wally install` failed ({detail}); mint-packages.json is unaffected (the sync only reads wally.toml), but the packages on disk may be missing or stale. Run `wally install` by hand to try again. Its full output:"
            );
            for line in &lines {
                eprintln!("{line}");
            }
            if lines.is_empty() {
                eprintln!("(wally printed nothing)");
            }
        }
    }
}

fn wally_detection() -> Option<crate::tools::Detection> {
    let spec = crate::tools::TOOLS
        .iter()
        .find(|tool| tool.name == "wally")?;
    Some(crate::tools::detect(spec))
}

/// Spawns `wally install` with piped standard output and error, echoed
/// line-wise to this process's streams as they arrive and captured for the
/// failure replay. stdin is `null`. Returns the exit status and the
/// captured lines on failure.
fn run_wally_install_process(root: &Path, program: &Path) -> Result<(), (String, Vec<String>)> {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};

    let mut child = Command::new(program)
        .arg("install")
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            (
                format!("could not start `wally install`: {error}"),
                Vec::new(),
            )
        })?;

    let captured: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut threads = Vec::new();
    for (stream, echo_to_stderr) in [
        (
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            false,
        ),
        (
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            true,
        ),
    ] {
        let Some(stream) = stream else { continue };
        let captured = Arc::clone(&captured);
        threads.push(std::thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        let line = line.trim_end_matches(['\n', '\r']).to_owned();
                        if echo_to_stderr {
                            eprintln!("{line}");
                        } else {
                            println!("{line}");
                        }
                        captured
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .push(line);
                    }
                    Err(_) => break,
                }
            }
        }));
    }
    let status = child.wait().map_err(|error| {
        (
            format!("could not wait for `wally install`: {error}"),
            Vec::new(),
        )
    })?;
    for thread in threads {
        let _ = thread.join();
    }

    if status.success() {
        return Ok(());
    }
    let detail = match status.code() {
        Some(code) => format!("exit code {code}"),
        None => "terminated by a signal".to_owned(),
    };
    let lines = captured
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    Err((detail, lines))
}

fn source_note(entry: &mint_core::packages::PackageEntry) -> String {
    let source = match &entry.source {
        mint_core::packages::EntrySource::Manual => "manual".to_owned(),
        mint_core::packages::EntrySource::Manager(name) => match &entry.from {
            Some(from) => format!("{name} (from {from})"),
            None => name.clone(),
        },
    };
    if entry.dev {
        format!("{source}; dev-dependency")
    } else {
        source
    }
}

/// The package folders on disk that the configured Rojo project does not
/// map. Only the filesystem and the configured project file are read; no
/// manager is contacted, nothing is written (D185). The same gap `mint
/// check` reports as MINT0602; printed here with the exact snippet. The
/// snippet for the folders the Rojo mapping offer covers (`Packages`,
/// `ManualPackages`) also names the command that offers to write it; for
/// `ServerPackages` and `DevPackages` the snippet is read-only help —
/// Mint does not offer to write it and does not create these folders.
fn note_wally_rojo_gap(root: &Path) {
    let Ok((config, _)) = mint_core::config::Config::load(root) else {
        // A broken mint.config is reported by the build and by `mint doctor`;
        // the read-only list does not add its own error for it.
        return;
    };
    let project = root.join(&config.project);
    for gap in mint_core::packages::wally::unmapped_folders(root, &project) {
        let offered = gap.offered;
        let suffix = if gap.dev {
            " (dev packages are tooling; place it where you use them)"
        } else {
            ""
        };
        if offered {
            println!(
                "note: the configured Rojo project does not map the {folder} folder on disk; add {snippet} under \"{parent}\" in {project}{suffix}, or run `mint packages sync` to be offered the change",
                folder = gap.folder,
                snippet = gap.snippet(),
                parent = gap.parent,
                project = mint_core::paths::display_path(&gap.project),
            );
        } else {
            println!(
                "note: the configured Rojo project does not map the {folder} folder on disk; add {snippet} under \"{parent}\" in {project}{suffix} — Mint does not offer to write it and does not create {folder}; add it by hand",
                folder = gap.folder,
                snippet = gap.snippet(),
                parent = gap.parent,
                project = mint_core::paths::display_path(&gap.project),
            );
        }
    }
}

/// `mint packages`: the entries of the mapping file, and every problem it has.
pub fn run_list(root: &Path) -> Result<(), String> {
    let root = project_root(root)?;
    let text = read_mapping_text(&root)?;
    let Some(mapping) = mapping_from_text(&root, text.as_deref())? else {
        println!("no mint-packages.json in this project yet.");
        println!(
            "Packages you add by hand need an entry in it; `mint packages sync` writes the entries of a detected package manager (Wally: it reads wally.toml)."
        );
        note_wally_rojo_gap(&root);
        return Ok(());
    };
    if let Some(text) = text.as_deref() {
        warn_manual_entries_in_wally_folders(&root, text, &mapping);
    }
    let alias_width = mapping
        .entries
        .keys()
        .map(|alias| alias.chars().count())
        .max()
        .unwrap_or(0)
        .max(4);
    let path_width = mapping
        .entries
        .values()
        .map(|entry| entry.path.chars().count())
        .max()
        .unwrap_or(0)
        .max(4);
    println!("mint-packages.json — {} package(s)", mapping.entries.len());
    for (alias, entry) in &mapping.entries {
        println!(
            "  {alias:<alias_width$}  {path:<path_width$}  {realm:<6}  {source}",
            path = entry.path,
            path_width = path_width,
            alias_width = alias_width,
            realm = entry.realm.as_str(),
            source = source_note(entry),
        );
    }
    note_wally_rojo_gap(&root);
    Ok(())
}

/// When the `wally` tool is absent and no manifest was detected, say so once
/// and point at `mint setup`. (With a `wally.toml` present, the note about
/// the skipped `wally install` is printed by `run_wally_install` instead.)
fn note_wally_missing() {
    let spec = crate::tools::TOOLS.iter().find(|tool| tool.name == "wally");
    if let Some(spec) = spec
        && matches!(
            crate::tools::detect(spec).status,
            crate::tools::Status::Missing
        )
    {
        println!(
            "note: the `wally` tool was not found on PATH (see `mint setup`); sync only reads wally.toml either way."
        );
    }
}

/// Whether there is anything to map for the Rojo-offer to act on: at
/// least one entry in `mint-packages.json`, or at least one dependency in
/// a detected manifest (D191). With neither, `mint packages sync` says
/// there is nothing to sync and does not offer — this covers a
/// hand-made package (an entry with no manifest) and keeps an empty
/// project unprompted.
fn has_something_to_map(entry_count: usize, dependency_count: usize) -> bool {
    entry_count > 0 || dependency_count > 0
}

/// After a successful sync — at a terminal only, and only when there is
/// something to map — offer to write the Rojo mapping for the folders the
/// offer covers (`Packages`, `ManualPackages`) (D190, D191, D194). Never
/// under `--check` (nothing may be written), never fatal to the command:
/// every failure prints a note and the copy-paste snippet.
fn offer_rojo_mapping_if_interactive(root: &Path, something_to_map: bool, manual_entries: bool) {
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        return;
    }
    offer_rojo_mapping(
        root,
        something_to_map,
        manual_entries,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
}

/// The offer itself, with the streams as parameters so tests can drive
/// it with scripted input. Silent — no question, no output — when there
/// is nothing to map.
fn offer_rojo_mapping(
    root: &Path,
    something_to_map: bool,
    manual_entries: bool,
    input: &mut impl std::io::BufRead,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) {
    if !something_to_map {
        return;
    }
    let _ = crate::rojo_edit::offer(root, manual_entries, input, out, err);
}

/// `mint packages sync [--check] [--remove-stale] [--no-install]`: the only
/// command that writes `mint-packages.json` (D183). It never writes anything
/// else, and writes atomically (temp file in the same directory, then a
/// rename). The sync itself only reads `wally.toml`; when everything else it
/// does is done and the sync succeeded, `wally install` is run LAST so the
/// packages on disk match the manifest the mapping was just written from
/// (D196) — never after a failed sync, never under
/// `--check` (nothing may be written or started then), never with
/// `--no-install`, never without a `wally.toml`, and never without a working
/// `wally` (the shared `tools::detect`). A failure of the install is a
/// warning with the install's full output, never a different exit code.
pub fn run_sync(
    root: &Path,
    check_only: bool,
    remove_stale: bool,
    no_install: bool,
) -> Result<(), String> {
    // A wrong directory (or no Mint project there) is a usage error before
    // anything is started.
    let root = project_root(root)?;
    let result = run_sync_inner(&root, check_only, remove_stale);
    // LAST, and only when the sync itself succeeded (the same rule the Rojo
    // mapping offer follows): on a failed sync nothing is started behind the
    // user's back. The conditions inside `run_wally_install` narrow further.
    if result.is_ok() {
        run_wally_install(&root, check_only, no_install);
    }
    result
}

fn run_sync_inner(root: &Path, check_only: bool, remove_stale: bool) -> Result<(), String> {
    let root = root.to_path_buf();
    let text = read_mapping_text(&root)?;
    let original_existed = text.is_some();
    let existing = mapping_from_text(&root, text.as_deref())?;
    if let (Some(mapping), Some(text)) = (&existing, text.as_deref()) {
        warn_manual_entries_in_wally_folders(&root, text, mapping);
    }
    // The offer is only made when there is something to map (D191):
    // at least one mapping entry, or at least one dependency in a
    // detected manifest.
    let entry_count = existing.as_ref().map_or(0, |mapping| mapping.entries.len());
    let manual_entries = existing.as_ref().is_some_and(|mapping| {
        mapping
            .entries
            .values()
            .any(|entry| entry.source == mint_core::packages::EntrySource::Manual)
    });

    // Only a detected manifest is evidence of what the manager wants. No
    // detection means no stale judgement at all: a renamed or deleted
    // wally.toml must not mass-delete the mapping file's manager entries,
    // so `--remove-stale` needs a manifest to check against (D185).
    let mut desired = Vec::new();
    let mut detected = Vec::new();
    // `[dev-dependencies]` are never synced (Round 13, D194): Mint does not
    // support DevPackages. They are counted for the one line below and
    // dropped here, before the sync engine and before the offer gate see
    // them — a manifest with only dev dependencies syncs nothing.
    let mut dev_count = 0usize;
    for source in supported_sources() {
        if source.detect(&root) {
            detected.push(source.manifest_name().to_owned());
            match desired_from_source(source.as_ref(), &root) {
                Ok(mut dependencies) => {
                    dev_count += dependencies
                        .iter()
                        .filter(|dependency| dependency.dev)
                        .count();
                    dependencies.retain(|dependency| !dependency.dev);
                    desired.append(&mut dependencies);
                }
                Err(diagnostics) => {
                    eprintln!("{}", crate::format_diagnostics(&diagnostics));
                    eprintln!("nothing was written.");
                    return Err(String::new());
                }
            }
        }
    }
    if dev_count > 0 {
        println!(
            "{dev_count} dev-dependencies were not mapped (Mint does not support DevPackages)"
        );
    }
    let any_detected = !detected.is_empty();
    let something_to_map = has_something_to_map(entry_count, desired.len());
    // A `--remove-stale` with no manifest to check against is refused, and
    // says so; removal only ever follows positive information from a
    // detected manifest (D185).
    let remove_stale_requested = remove_stale;
    let remove_stale = remove_stale && any_detected;

    if !any_detected {
        note_wally_missing();
        if entry_count == 0 {
            if original_existed {
                println!("{NO_MANIFEST} and mint-packages.json has no entries; nothing to sync.");
            } else {
                println!("{NO_MANIFEST} and no mint-packages.json; nothing to sync.");
            }
            return Ok(());
        }
        if remove_stale_requested {
            println!("note: --remove-stale had no manifest to check against; nothing was removed.");
        }
        println!("{NO_MANIFEST}; mint-packages.json was left unchanged.");
        offer_rojo_mapping_if_interactive(&root, something_to_map, manual_entries);
        return Ok(());
    }

    let report = plan_sync(existing, &desired, remove_stale, &clash);
    if check_only {
        println!("mint packages sync --check: no changes will be written; what sync would do:");
    }
    for action in &report.actions {
        println!("{}", action.describe());
    }
    let conflicts = report
        .actions
        .iter()
        .filter(|action| matches!(action, SyncAction::Conflict { .. }))
        .count();
    let behind = !report.added.is_empty() || !report.removed.is_empty();

    if check_only {
        if behind {
            println!(
                "mint-packages.json is behind {}; run `mint packages sync` to update it.",
                detected.join(", ")
            );
            return Err(String::new());
        }
        if report.actions.is_empty() && !something_to_map {
            println!(
                "nothing to sync: the detected manifest(s) list no dependencies and there is no mint-packages.json entry."
            );
        } else {
            println!("mint-packages.json is up to date.");
        }
        if conflicts > 0 {
            println!("note: {conflicts} conflict(s) above; nothing was overwritten.");
            return Err(String::new());
        }
        return Ok(());
    }

    if report.changed {
        // Never create an empty mapping file just because sync was run: the
        // file is only useful once it carries an entry.
        if !original_existed && report.entries.is_empty() {
            if something_to_map {
                println!("nothing to write; mint-packages.json was not created.");
                offer_rojo_mapping_if_interactive(&root, something_to_map, manual_entries);
            } else {
                println!(
                    "nothing to sync: the detected manifest(s) list no dependencies and there is no mint-packages.json entry."
                );
            }
            return Ok(());
        }
        let mapping = Mapping {
            entries: report.entries,
        };
        match mapping.write(&root) {
            Ok(_) => {
                if original_existed {
                    println!(
                        "mint-packages.json updated (added {}, removed {}).",
                        report.added.len(),
                        report.removed.len()
                    );
                } else {
                    println!(
                        "mint-packages.json written (added {}, removed {}).",
                        report.added.len(),
                        report.removed.len()
                    );
                }
            }
            // An unwritable file is not a diagnostic of the project (D180).
            Err(diagnostics) => return Err(crate::format_diagnostics(&diagnostics)),
        }
    } else if report.actions.is_empty() && !something_to_map {
        println!(
            "nothing to sync: the detected manifest(s) list no dependencies and there is no mint-packages.json entry."
        );
    } else {
        println!("mint-packages.json is up to date.");
    }
    if conflicts > 0 {
        println!("note: {conflicts} conflict(s) above; nothing was overwritten.");
        return Err(String::new());
    }
    offer_rojo_mapping_if_interactive(&root, something_to_map, manual_entries);
    Ok(())
}

// The offer's gate (D191): unit tests drive `offer_rojo_mapping` with
// scripted input; the prompt itself is covered by the rojo_edit tests.
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    fn scratch_with_unmapped_wally_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mint-sync-offer-gate-{}-{name}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("Packages")).unwrap();
        std::fs::write(dir.join("mint.config"), "project = default.project.json\n").unwrap();
        std::fs::write(
            dir.join("default.project.json"),
            "{\n  \"name\": \"t\",\n  \"tree\": {\n    \"$className\": \"DataModel\",\n    \"ReplicatedStorage\": {\n    }\n  }\n}\n",
        )
        .unwrap();
        dir
    }

    fn drive(
        root: &Path,
        something_to_map: bool,
        manual_entries: bool,
        script: &str,
    ) -> (Vec<u8>, Vec<u8>) {
        let mut input = BufReader::new(script.as_bytes());
        let mut out = Vec::new();
        let mut err = Vec::new();
        offer_rojo_mapping(
            root,
            something_to_map,
            manual_entries,
            &mut input,
            &mut out,
            &mut err,
        );
        (out, err)
    }

    fn drive_guard(
        dangerous: &[(String, String)],
        stdin_is_terminal: bool,
        stdout_is_terminal: bool,
        script: &str,
    ) -> (bool, String) {
        let mut input = BufReader::new(script.as_bytes());
        let mut err = Vec::new();
        let proceed = wally_install_guard_with(
            dangerous,
            stdin_is_terminal,
            stdout_is_terminal,
            &mut input,
            &mut err,
        );
        (proceed, String::from_utf8(err).expect("utf8"))
    }

    fn dangerous_fixture() -> Vec<(String, String)> {
        vec![
            ("Greeter".to_owned(), "Packages/Greeter.lua".to_owned()),
            ("Server".to_owned(), "ServerPackages/Server.luau".to_owned()),
        ]
    }

    #[test]
    fn guard_empty_list_proceeds_silently() {
        let (proceed, err) = drive_guard(&[], false, false, "");
        assert!(proceed);
        assert!(err.is_empty(), "{err}");
    }

    #[test]
    fn guard_non_terminal_skips_and_warns() {
        let (proceed, err) = drive_guard(&dangerous_fixture(), false, false, "y\n");
        assert!(!proceed);
        assert!(err.contains("Packages/Greeter.lua"), "{err}");
        assert!(err.contains("ServerPackages/Server.luau"), "{err}");
        assert!(err.contains("deletes and recreates"), "{err}");
        assert!(
            err.contains("cannot prevent a later manual `wally install`"),
            "{err}"
        );
        assert!(err.contains("was not run"), "{err}");
        assert!(err.contains("ManualPackages"), "{err}");
    }

    #[test]
    fn guard_stdin_only_terminal_skips() {
        let (proceed, err) = drive_guard(&dangerous_fixture(), true, false, "y\n");
        assert!(!proceed);
        assert!(err.contains("was not run"), "{err}");
    }

    #[test]
    fn guard_stdout_only_terminal_skips() {
        let (proceed, err) = drive_guard(&dangerous_fixture(), false, true, "y\n");
        assert!(!proceed);
        assert!(err.contains("was not run"), "{err}");
    }

    #[test]
    fn guard_interactive_yes_proceeds() {
        for script in ["y\n", "yes\n", "Y\n", "YES\n"] {
            let (proceed, err) = drive_guard(&dangerous_fixture(), true, true, script);
            assert!(proceed, "{script}: {err}");
        }
    }

    #[test]
    fn guard_interactive_no_and_default_skip() {
        for script in ["n\n", "no\n", "\n", "N\n"] {
            let (proceed, err) = drive_guard(&dangerous_fixture(), true, true, script);
            assert!(!proceed, "{script}: {err}");
            assert!(err.contains("was not run"), "{err}");
        }
    }

    #[test]
    fn guard_interactive_garbage_then_no_skips() {
        let (proceed, err) = drive_guard(&dangerous_fixture(), true, true, "maybe\nn\n");
        assert!(!proceed);
        assert!(err.contains("please answer y or n"), "{err}");
    }

    #[test]
    fn guard_interactive_eof_skips() {
        let (proceed, _err) = drive_guard(&dangerous_fixture(), true, true, "");
        assert!(!proceed);
    }

    #[test]
    fn dangerous_entries_finds_all_three_folders() {
        // Constructed through the core helper: every Wally-managed folder is
        // caught, a ManualPackages path is not, a wally-source entry is not.
        let root = std::env::temp_dir().join(format!(
            "mint-guard-entries-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for dir in [
            "Packages",
            "ServerPackages",
            "DevPackages",
            "ManualPackages",
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "Packages/a.lua",
            "ServerPackages/b.lua",
            "DevPackages/c.lua",
            "ManualPackages/d.lua",
            "Packages/e.lua",
        ] {
            std::fs::write(root.join(file), "return nil\n").unwrap();
        }
        let text = "{\n  \"A\": {\"$path\": \"Packages/a.lua\", \"source\": \"manual\"},\n  \"B\": {\"$path\": \"ServerPackages/b.lua\", \"source\": \"manual\"},\n  \"C\": {\"$path\": \"DevPackages/c.lua\", \"source\": \"manual\"},\n  \"D\": {\"$path\": \"ManualPackages/d.lua\", \"source\": \"manual\"},\n  \"E\": {\"$path\": \"Packages/e.lua\", \"source\": \"wally\", \"from\": \"e\"}\n}\n";
        let mapping =
            Mapping::parse(&root, Path::new("mint-packages.json"), text).expect("mapping parses");
        let found = manual_wally_folder_entries(&mapping);
        let aliases: Vec<&str> = found.iter().map(|(alias, _)| alias.as_str()).collect();
        assert_eq!(aliases, vec!["A", "B", "C"]);
        assert!(
            found
                .iter()
                .all(|(_, path)| !path.starts_with("ManualPackages"))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn wally_install_decision_matrix() {
        // Every combination: manifest × tool × the two flags.
        for wally_toml in [true, false] {
            for found in [true, false] {
                for check_only in [true, false] {
                    for no_install in [true, false] {
                        assert_eq!(
                            wally_install_decision(wally_toml, found, check_only, no_install),
                            wally_toml && found && !check_only && !no_install,
                            "{wally_toml} {found} {check_only} {no_install}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn has_something_to_map_cases() {
        assert!(!has_something_to_map(0, 0));
        assert!(has_something_to_map(1, 0));
        assert!(has_something_to_map(0, 1));
        assert!(has_something_to_map(2, 3));
    }

    #[test]
    fn nothing_to_map_means_no_prompt_and_no_output() {
        let root = scratch_with_unmapped_wally_folder("neither");
        // The folders are unmapped on disk, so an ungated offer would ask;
        // the gate must stay silent and must not consume the script.
        let (out, err) = drive(&root, false, false, "shared\n\ny\n");
        assert!(out.is_empty(), "stdout: {}", String::from_utf8_lossy(&out));
        assert!(err.is_empty(), "stderr: {}", String::from_utf8_lossy(&err));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn something_to_map_asks_as_before() {
        let root = scratch_with_unmapped_wally_folder("both");
        let (_out, err) = drive(&root, true, false, "shared\ny\n");
        let err_text = String::from_utf8_lossy(&err);
        assert!(
            err_text.contains("The configured Rojo project"),
            "{err_text}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
