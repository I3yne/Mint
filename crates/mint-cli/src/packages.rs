//! `mint packages` — list the packages in `mint-packages.json` (read-only),
//! and `mint packages sync` — scan Wally-managed folders for unrecognised
//! entries, run `wally install` so link files exist on disk, check expected
//! link files, and write `mint-packages.json` atomically (Round 13–14;
//! decisions in `docs/DECISIONS.md` D180, D185, D196, D197, D204).
//!
//! Exit codes (inside the D180 table): `0` success or absent file; `1` the
//! project has findings (the mapping file or a manifest failed to read as
//! data, a conflict, `--check` behind); `2` wrong usage, or a problem that is
//! not a diagnostic of the project (an unreadable or unwritable file, a
//! directory that is not a Mint project).

use mint_core::{
    packages::{
        MAPPING_FILE_NAME, Mapping, SyncAction, WallyAliases, WallyFolderScan, check_wally_links,
        desired_from_source, format_missing_links_note, manual_wally_folder_warnings, plan_sync,
        scan_wally_folders, supported_sources,
    },
    paths::{canonical, display_path},
    sides::is_service,
};
use std::path::{Path, PathBuf};

const NO_MANIFEST: &str =
    "no supported package manager found (no wally.toml, so nothing was installed)";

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

/// Step 3 read of `mint-packages.json` for `mint packages sync`: on an OS
/// read failure (other than `NotFound`), state that sync cannot merge into it
/// and nothing was run or written.
fn read_mapping_text_for_sync(root: &Path) -> Result<Option<String>, String> {
    read_mapping_text(root).map_err(|err| {
        format!(
            "{err}\nnote: sync cannot merge into {MAPPING_FILE_NAME} because it could not be read; nothing was run or written."
        )
    })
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

/// Strict read of `mint-packages.json` for `mint packages` (the read-only
/// list), including `MINT1602` path existence checks.
fn mapping_from_text(root: &Path, text: Option<&str>) -> Result<Option<Mapping>, String> {
    let Some(text) = text else {
        return Ok(None);
    };
    let path = root.join(MAPPING_FILE_NAME);
    match Mapping::parse(root, &path, text) {
        Ok(mapping) => Ok(Some(mapping)),
        Err(diagnostics) => {
            eprintln!("{}", crate::format_diagnostics(&diagnostics));
            let only_paths = diagnostics
                .0
                .iter()
                .all(|diagnostic| diagnostic.code == "MINT1602");
            if only_paths {
                eprintln!(
                    "note: every problem above is a missing path; if you use Wally, run `mint packages sync` (or `wally install`) to install missing link files."
                );
            }
            Err(String::new())
        }
    }
}

/// Step 3 parse of `mint-packages.json` for `mint packages sync` (D204):
/// validates JSON syntax, schema, duplicate keys, identifiers (`MINT1601`),
/// and service clashes (`MINT1603`), while skipping `MINT1602` missing-path
/// checks because `wally install` has not run yet (checked in Step 7).
fn mapping_for_sync(root: &Path, text: Option<&str>) -> Result<Option<Mapping>, String> {
    let Some(text) = text else {
        return Ok(None);
    };
    let path = root.join(MAPPING_FILE_NAME);
    match Mapping::parse_for_sync(root, &path, text) {
        Ok(mapping) => Ok(Some(mapping)),
        Err(diagnostics) => {
            eprintln!("{}", crate::format_diagnostics(&diagnostics));
            eprintln!(
                "note: sync cannot merge into {MAPPING_FILE_NAME} because it is invalid; nothing was run or written."
            );
            Err(String::new())
        }
    }
}

/// Whether `wally install` should run during `mint packages sync` (D204):
/// every time `wally.toml` exists, EXCEPT under `--check`, `--no-install`, or
/// when the Step 4–5 data-loss scan says no.
fn wally_install_decision(
    wally_toml: bool,
    guard_allows_install: bool,
    check_only: bool,
    no_install: bool,
) -> bool {
    wally_toml && guard_allows_install && !check_only && !no_install
}

/// Non-prompting Step 4 Wally-folder scan warning for read-only commands
/// (`mint packages` and `mint doctor`). Only runs when `wally.toml` exists
/// and parses cleanly; never prompts and never affects exit codes.
pub(crate) fn warn_unrecognised_wally_folder_entries(root: &Path, mapping_text: Option<&str>) {
    let Ok(Some(parsed_wally)) = mint_core::packages::toml::read_wally_toml(root) else {
        return;
    };
    let path = root.join(MAPPING_FILE_NAME);
    let mapping = mapping_text.and_then(|text| Mapping::parse_for_sync(root, &path, text).ok());
    let aliases = WallyAliases::from_parsed(&parsed_wally);
    if let Ok(scan) = scan_wally_folders(root, &aliases, mapping.as_ref())
        && !scan.is_empty()
    {
        eprintln!("{}", scan.format_warning());
    }
}

/// Step 5 interactive/non-interactive data-loss gate around `WallyFolderScan`.
/// Returns `true` when `wally install` may proceed, `false` to skip install.
fn wally_install_guard(scan: &WallyFolderScan) -> bool {
    use std::io::IsTerminal;
    let stdin_is_terminal = std::io::stdin().is_terminal();
    let stdout_is_terminal = std::io::stdout().is_terminal();
    let input = std::io::stdin();
    let mut locked = input.lock();
    let mut err = std::io::stderr();
    wally_install_guard_with(
        scan,
        stdin_is_terminal,
        stdout_is_terminal,
        &mut locked,
        &mut err,
    )
}

/// Testable core of Step 5: prints grouped findings (labelled entries first),
/// states that `wally install` deletes and recreates the three folders and
/// that Mint cannot prevent a later manual `wally install`, recommends
/// `ManualPackages`, and either asks `"run wally install anyway? [y/N]"` (on
/// an interactive terminal, default No) or skips `wally install` (non-TTY).
fn wally_install_guard_with(
    scan: &WallyFolderScan,
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
    input: &mut impl std::io::BufRead,
    err: &mut impl std::io::Write,
) -> bool {
    if scan.is_empty() {
        return true;
    }
    writeln!(err, "{}", scan.format_warning()).unwrap_or(());
    if !(stdin_is_terminal && stdout_is_terminal) {
        writeln!(
            err,
            "note: non-interactive session; `wally install` was not run."
        )
        .unwrap_or(());
        return false;
    }
    for _ in 0..3 {
        write!(err, "run wally install anyway? [y/N]: ").unwrap_or(());
        let _ = err.flush();
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => {
                writeln!(err, "note: `wally install` was not run.").unwrap_or(());
                return false;
            }
            Ok(_) => match line.trim().to_ascii_lowercase().as_str() {
                "y" | "yes" => return true,
                "" | "n" | "no" => {
                    writeln!(err, "note: `wally install` was not run.").unwrap_or(());
                    return false;
                }
                _ => writeln!(err, "please answer y or n").unwrap_or(()),
            },
        }
    }
    writeln!(err, "note: `wally install` was not run.").unwrap_or(());
    false
}

fn format_path_searched() -> String {
    match std::env::var_os("PATH") {
        None => "<PATH is unset>".to_owned(),
        Some(val) if val.is_empty() => "<PATH is empty>".to_owned(),
        Some(val) => val.to_string_lossy().into_owned(),
    }
}

enum WallyProcessFailure {
    Spawn(String),
    NonZero { detail: String, lines: Vec<String> },
}

/// Step 6: run `wally install` in `root` (the directory containing
/// `wally.toml`), with live output and `stdin` set to null. Returns `true`
/// if and only if `wally install` ran and exited `0`. On missing `wally`,
/// spawn failure, or non-zero exit, prints a warning with full D196 context
/// and returns `false` without failing `sync`.
fn run_wally_install(root: &Path) -> bool {
    let path_searched = format_path_searched();
    let workdir = display_path(root);
    let Some(program) = crate::tools::find_on_path("wally") else {
        eprintln!(
            "warning: could not run `wally install`: `wally` was not found on PATH\n  command: wally install\n  working directory: {workdir}\n  lookup: searched PATH for `wally`\n  PATH searched: {path_searched}\n  note: this failure does not prove Wally is missing from your machine (it may be installed outside this process's PATH); run `wally install` yourself in {workdir} (see `mint setup` for install options)."
        );
        return false;
    };
    let exe_display = display_path(&program);
    match run_wally_install_process(root, &program) {
        Ok(()) => true,
        Err(WallyProcessFailure::Spawn(reason)) => {
            eprintln!(
                "warning: could not start `wally install` ({reason})\n  command: wally install\n  working directory: {workdir}\n  executable: {exe_display} (found via PATH lookup for `wally`)\n  PATH searched: {path_searched}\n  note: this failure does not prove Wally is missing from your machine; run `wally install` yourself in {workdir}."
            );
            false
        }
        Err(WallyProcessFailure::NonZero { detail, lines }) => {
            eprintln!(
                "warning: `wally install` failed ({detail}); sync will still update {MAPPING_FILE_NAME}\n  command: wally install\n  working directory: {workdir}\n  executable: {exe_display} (found via PATH lookup for `wally`)\n  PATH searched: {path_searched}\n  wally output:"
            );
            if lines.is_empty() {
                eprintln!("    (wally printed nothing)");
            } else {
                for line in &lines {
                    eprintln!("    {line}");
                }
            }
            eprintln!(
                "  note: a failed install does not prove Wally is missing; check the output above and run `wally install` yourself in {workdir}."
            );
            false
        }
    }
}

/// Spawns `wally install` with piped standard output and error, echoed
/// line-wise to this process's streams as they arrive and captured for the
/// failure replay. `stdin` is `null`; Ctrl-C reaches the child through the
/// shared process group.
fn run_wally_install_process(root: &Path, program: &Path) -> Result<(), WallyProcessFailure> {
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
        .map_err(|error| WallyProcessFailure::Spawn(error.to_string()))?;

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
        WallyProcessFailure::Spawn(format!("could not wait for child: {error}"))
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
    Err(WallyProcessFailure::NonZero { detail, lines })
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
/// manager is contacted, nothing is written (D185).
fn note_wally_rojo_gap(root: &Path) {
    let Ok((config, _)) = mint_core::config::Config::load(root) else {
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
/// Also reports any unrecognised entries in Wally-managed folders (Step 4
/// warning) without prompting, while keeping `MINT1602` and `MINT1608`.
pub fn run_list(root: &Path) -> Result<(), String> {
    let root = project_root(root)?;
    let text = read_mapping_text(&root)?;
    warn_unrecognised_wally_folder_entries(&root, text.as_deref());

    let Some(mapping) = mapping_from_text(&root, text.as_deref())? else {
        println!("no mint-packages.json in this project yet.");
        println!(
            "Packages you add by hand need an entry in it; `mint packages sync` writes the entries of a detected package manager (Wally: it installs with `wally install` when available and reads wally.toml)."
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
/// and point at `mint setup`.
fn note_wally_missing() {
    let spec = crate::tools::TOOLS.iter().find(|tool| tool.name == "wally");
    if let Some(spec) = spec
        && matches!(
            crate::tools::detect(spec).status,
            crate::tools::Status::Missing
        )
    {
        println!(
            "note: the `wally` tool was not found on PATH (see `mint setup`); no wally.toml was found either."
        );
    }
}

/// Whether there is anything to map for the Rojo-offer to act on: at
/// least one entry in `mint-packages.json`, or at least one dependency in
/// a detected manifest (D191).
fn has_something_to_map(entry_count: usize, dependency_count: usize) -> bool {
    entry_count > 0 || dependency_count > 0
}

/// After a successful sync — at a terminal only, and only when there is
/// something to map — offer to write the Rojo mapping for the folders the
/// offer covers (`Packages`, `ManualPackages`) (D190, D191, D194).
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

/// `mint packages sync [--check] [--remove-stale] [--no-install]` (D204):
///
/// 1. Find project root and verify `mint.config`.
/// 2. Read `wally.toml`; if absent, skip Steps 4–7 and handle manual entries.
/// 3. Read existing `mint-packages.json` (`parse_for_sync`, skipping `MINT1602`);
///    stop before any scan or install if unreadable or invalid (`MINT1601`/`MINT1603`).
/// 4. Non-recursively scan `Packages`, `ServerPackages`, `DevPackages` on disk.
/// 5. Warn on unrecognised entries; ask `[y/N]` on TTY or skip install non-TTY.
/// 6. Run `wally install` (skipped under `--check`, `--no-install`, or Step 5 No).
/// 7. Check `<alias>.lua` / `.luau` link files; note missing ones without failing.
/// 8. Write `mint-packages.json` atomically with merge rules.
/// 9. Offer Rojo project mapping when interactive and applicable.
/// 10. Print summary and exit with D180 code.
pub fn run_sync(
    root: &Path,
    check_only: bool,
    remove_stale: bool,
    no_install: bool,
) -> Result<(), String> {
    // Step 1: find project root and check `mint.config`.
    let root = project_root(root)?;

    // Step 2: read `wally.toml`.
    let parsed_wally = match mint_core::packages::toml::read_wally_toml(&root) {
        Ok(parsed) => parsed,
        Err(diagnostics) => {
            eprintln!("{}", crate::format_diagnostics(&diagnostics));
            eprintln!("nothing was run or written.");
            return Err(String::new());
        }
    };

    // Step 3: read existing `mint-packages.json` if present (before any scan
    // or install). Excludes missing link-file paths (`MINT1602`), which are
    // checked in Step 7 after `wally install`.
    let text = read_mapping_text_for_sync(&root)?;
    let original_existed = text.is_some();
    let existing = mapping_for_sync(&root, text.as_deref())?;
    if let (Some(mapping), Some(text)) = (&existing, text.as_deref()) {
        warn_manual_entries_in_wally_folders(&root, text, mapping);
    }
    let entry_count = existing.as_ref().map_or(0, |mapping| mapping.entries.len());
    let manual_entries = existing.as_ref().is_some_and(|mapping| {
        mapping
            .entries
            .values()
            .any(|entry| entry.source == mint_core::packages::EntrySource::Manual)
    });

    // Step 2 (continued): if there is no `wally.toml`, skip Steps 4–7 (no
    // scan, no install, no link-file check), keep manual-entry handling, and
    // state that there is no `wally.toml` so nothing was installed.
    let Some(parsed_wally) = parsed_wally else {
        note_wally_missing();
        if entry_count == 0 {
            if original_existed {
                println!("{NO_MANIFEST} and mint-packages.json has no entries; nothing to sync.");
            } else {
                println!("{NO_MANIFEST} and no mint-packages.json; nothing to sync.");
            }
            return Ok(());
        }
        if remove_stale {
            println!("note: --remove-stale had no manifest to check against; nothing was removed.");
        }
        println!("{NO_MANIFEST}; mint-packages.json was left unchanged.");
        if !check_only {
            offer_rojo_mapping_if_interactive(&root, true, manual_entries);
        }
        return Ok(());
    };

    let aliases = WallyAliases::from_parsed(&parsed_wally);

    // Derive desired mapping entries via the `PackageSource` boundary.
    let mut desired = Vec::new();
    let mut detected = Vec::new();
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
                    eprintln!("nothing was run or written.");
                    return Err(String::new());
                }
            }
        }
    }

    // Step 4: non-recursive top-level data-loss scan of `Packages`,
    // `ServerPackages`, and `DevPackages` on disk.
    let scan = scan_wally_folders(&root, &aliases, existing.as_ref())?;

    // Step 5: warn on findings; prompt on interactive TTY (unless `--check`
    // or `--no-install`) or skip install non-interactively.
    let guard_allows_install = if check_only || no_install {
        if !scan.is_empty() {
            eprintln!("{}", scan.format_warning());
        }
        false
    } else {
        wally_install_guard(&scan)
    };

    // Step 6: run `wally install` unless skipped by `--check`, `--no-install`,
    // or Step 5.
    let install_succeeded =
        if wally_install_decision(true, guard_allows_install, check_only, no_install) {
            run_wally_install(&root)
        } else {
            false
        };

    // Step 7: link-file check for each `wally`-source entry from `wally.toml`
    // (`<alias>.lua` or `<alias>.luau` in the expected folder). Missing link
    // files never fail `sync`.
    if dev_count > 0 {
        println!(
            "{dev_count} dev-dependencies were not mapped (Mint does not support DevPackages)"
        );
    }
    let missing_links = check_wally_links(&root, &parsed_wally);
    if !missing_links.is_empty() {
        println!(
            "{}",
            format_missing_links_note(&missing_links, install_succeeded)
        );
    }

    let something_to_map = has_something_to_map(entry_count, desired.len());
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

    // Step 10 (`--check` branch): read-only summary and exit code.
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

    // Step 8: write `mint-packages.json` atomically with current merge rules.
    if report.changed {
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

    // Step 10 (conflicts) & Step 9 (Rojo mapping offer).
    if conflicts > 0 {
        println!("note: {conflicts} conflict(s) above; nothing was overwritten.");
        return Err(String::new());
    }
    offer_rojo_mapping_if_interactive(&root, something_to_map, manual_entries);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mint_core::packages::{
        FolderFindings, ScanEntryKind, UnrecognisedEntry, manual_wally_folder_entries,
    };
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
        scan: &WallyFolderScan,
        stdin_is_terminal: bool,
        stdout_is_terminal: bool,
        script: &str,
    ) -> (bool, String) {
        let mut input = BufReader::new(script.as_bytes());
        let mut err = Vec::new();
        let proceed = wally_install_guard_with(
            scan,
            stdin_is_terminal,
            stdout_is_terminal,
            &mut input,
            &mut err,
        );
        (proceed, String::from_utf8(err).expect("utf8"))
    }

    fn scan_fixture() -> WallyFolderScan {
        WallyFolderScan {
            folders: vec![
                FolderFindings {
                    folder: "Packages",
                    entries: vec![
                        UnrecognisedEntry {
                            folder: "Packages",
                            name: "Greeter.lua".to_owned(),
                            kind: ScanEntryKind::File,
                            manual_alias: Some("Greeter".to_owned()),
                        },
                        UnrecognisedEntry {
                            folder: "Packages",
                            name: "Stray.luau".to_owned(),
                            kind: ScanEntryKind::File,
                            manual_alias: None,
                        },
                    ],
                },
                FolderFindings {
                    folder: "ServerPackages",
                    entries: vec![UnrecognisedEntry {
                        folder: "ServerPackages",
                        name: "ServerDir".to_owned(),
                        kind: ScanEntryKind::Folder,
                        manual_alias: None,
                    }],
                },
            ],
        }
    }

    #[test]
    fn guard_empty_scan_proceeds_silently() {
        let empty = WallyFolderScan::default();
        let (proceed, err) = drive_guard(&empty, false, false, "");
        assert!(proceed);
        assert!(err.is_empty(), "{err}");
    }

    #[test]
    fn guard_non_terminal_skips_and_warns_grouped_with_labels() {
        let (proceed, err) = drive_guard(&scan_fixture(), false, false, "y\n");
        assert!(!proceed);
        assert!(err.contains("Packages/"), "{err}");
        assert!(
            err.contains("Greeter.lua (file; not recognised as Wally output; declared as a manual package in mint-packages.json)"),
            "{err}"
        );
        assert!(
            err.contains("Stray.luau (file; not recognised as Wally output)"),
            "{err}"
        );
        assert!(err.contains("ServerPackages/"), "{err}");
        assert!(
            err.contains("ServerDir (folder; not recognised as Wally output)"),
            "{err}"
        );
        assert!(err.contains("deletes and recreates"), "{err}");
        assert!(err.contains("removed from wally.toml"), "{err}");
        assert!(
            err.contains("cannot prevent a later manual `wally install`"),
            "{err}"
        );
        assert!(err.contains("was not run"), "{err}");
        assert!(err.contains("ManualPackages"), "{err}");
    }

    #[test]
    fn guard_stdin_only_terminal_skips() {
        let (proceed, err) = drive_guard(&scan_fixture(), true, false, "y\n");
        assert!(!proceed);
        assert!(err.contains("was not run"), "{err}");
    }

    #[test]
    fn guard_stdout_only_terminal_skips() {
        let (proceed, err) = drive_guard(&scan_fixture(), false, true, "y\n");
        assert!(!proceed);
        assert!(err.contains("was not run"), "{err}");
    }

    #[test]
    fn guard_interactive_yes_proceeds() {
        for script in ["y\n", "yes\n", "Y\n", "YES\n"] {
            let (proceed, err) = drive_guard(&scan_fixture(), true, true, script);
            assert!(proceed, "{script}: {err}");
            assert!(err.contains("run wally install anyway? [y/N]: "), "{err}");
        }
    }

    #[test]
    fn guard_interactive_no_and_default_skip() {
        for script in ["n\n", "no\n", "\n", "N\n"] {
            let (proceed, err) = drive_guard(&scan_fixture(), true, true, script);
            assert!(!proceed, "{script}: {err}");
            assert!(err.contains("run wally install anyway? [y/N]: "), "{err}");
            assert!(err.contains("was not run"), "{err}");
        }
    }

    #[test]
    fn guard_interactive_garbage_then_no_skips() {
        let (proceed, err) = drive_guard(&scan_fixture(), true, true, "maybe\nn\n");
        assert!(!proceed);
        assert!(err.contains("please answer y or n"), "{err}");
    }

    #[test]
    fn guard_interactive_eof_skips() {
        let (proceed, _err) = drive_guard(&scan_fixture(), true, true, "");
        assert!(!proceed);
    }

    #[test]
    fn manual_entries_helper_finds_all_three_folders() {
        let root = std::env::temp_dir().join(format!(
            "mint-guard-entries-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let text = "{\n  \"A\": {\"$path\": \"Packages/a.lua\", \"source\": \"manual\"},\n  \"B\": {\"$path\": \"ServerPackages/b.lua\", \"source\": \"manual\"},\n  \"C\": {\"$path\": \"DevPackages/c.lua\", \"source\": \"manual\"},\n  \"D\": {\"$path\": \"ManualPackages/d.lua\", \"source\": \"manual\"},\n  \"E\": {\"$path\": \"Packages/e.lua\", \"source\": \"wally\", \"from\": \"e\"}\n}\n";
        let mapping = Mapping::parse_for_sync(&root, Path::new("mint-packages.json"), text)
            .expect("mapping parses");
        let found = manual_wally_folder_entries(&mapping);
        let aliases: Vec<&str> = found.iter().map(|(alias, _)| alias.as_str()).collect();
        assert_eq!(aliases, vec!["A", "B", "C"]);
    }

    #[test]
    fn wally_install_decision_matrix() {
        for wally_toml in [true, false] {
            for guard_allows in [true, false] {
                for check_only in [true, false] {
                    for no_install in [true, false] {
                        assert_eq!(
                            wally_install_decision(
                                wally_toml,
                                guard_allows,
                                check_only,
                                no_install
                            ),
                            wally_toml && guard_allows && !check_only && !no_install,
                            "{wally_toml} {guard_allows} {check_only} {no_install}"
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
