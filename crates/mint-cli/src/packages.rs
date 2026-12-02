//! `mint packages` — list the packages in `mint-packages.json` (read-only),
//! and `mint packages sync` — write that file from the detected package
//! manager(s). Round 13, M4 (plan §2.10; decisions in docs/DECISIONS.md
//! D185).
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
        MAPPING_FILE_NAME, Mapping, SyncAction, desired_from_source, plan_sync, supported_sources,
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

/// The Wally realm folders on disk that the configured Rojo project does not
/// map. Only the filesystem and the configured project file are read; no
/// manager is contacted, nothing is written (D185). The same gap `mint check`
/// reports as MINT0602; printed here with the exact snippet and the command
/// that offers to write it.
fn note_wally_rojo_gap(root: &Path) {
    let Ok((config, _)) = mint_core::config::Config::load(root) else {
        // A broken mint.config is reported by the build and by `mint doctor`;
        // the read-only list does not add its own error for it.
        return;
    };
    let project = root.join(&config.project);
    for gap in mint_core::packages::wally::unmapped_folders(root, &project) {
        let suffix = if gap.dev {
            " (dev packages are tooling; place it where you use them)"
        } else {
            ""
        };
        println!(
            "note: the configured Rojo project does not map the {folder} folder on disk; add {snippet} under \"{parent}\" in {project}{suffix}, or run `mint packages sync` to be offered the change",
            folder = gap.folder,
            snippet = gap.snippet(),
            parent = gap.parent,
            project = mint_core::paths::display_path(&gap.project),
        );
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

/// `mint packages sync [--check] [--remove-stale]`: the only command that
/// writes `mint-packages.json` (D183). It never writes anything else, and
/// writes atomically (temp file in the same directory, then a rename).
/// `mint packages sync` never runs Wally; it only reads `wally.toml`. When the
/// `wally` tool is absent, say so once and point at `mint setup` — the sync
/// itself is unaffected, and no other tool is probed here.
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

/// After a successful sync — at a terminal only — offer to map the Wally
/// realm folders in the configured Rojo project (D190). Never under
/// `--check` (nothing may be written), never fatal to the command: every
/// failure prints a note and the copy-paste snippet.
fn offer_rojo_mapping_if_interactive(root: &Path) {
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        return;
    }
    let mut input = std::io::stdin().lock();
    let mut out = std::io::stdout();
    let mut err = std::io::stderr();
    let _ = crate::rojo_edit::offer(root, &mut input, &mut out, &mut err);
}

pub fn run_sync(root: &Path, check_only: bool, remove_stale: bool) -> Result<(), String> {
    let root = project_root(root)?;
    let text = read_mapping_text(&root)?;
    let original_existed = text.is_some();
    let existing = mapping_from_text(&root, text.as_deref())?;

    // Only a detected manifest is evidence of what the manager wants. No
    // detection means no stale judgement at all: a renamed or deleted
    // wally.toml must not mass-delete the mapping file's manager entries,
    // so `--remove-stale` needs a manifest to check against (D185).
    let mut desired = Vec::new();
    let mut detected = Vec::new();
    for source in supported_sources() {
        if source.detect(&root) {
            detected.push(source.manifest_name().to_owned());
            match desired_from_source(source.as_ref(), &root) {
                Ok(mut dependencies) => desired.append(&mut dependencies),
                Err(diagnostics) => {
                    eprintln!("{}", crate::format_diagnostics(&diagnostics));
                    eprintln!("nothing was written.");
                    return Err(String::new());
                }
            }
        }
    }
    let any_detected = !detected.is_empty();
    // A `--remove-stale` with no manifest to check against is refused, and
    // says so; removal only ever follows positive information from a
    // detected manifest (D185).
    let remove_stale_requested = remove_stale;
    let remove_stale = remove_stale && any_detected;

    if !any_detected {
        note_wally_missing();
        if !original_existed {
            println!("{NO_MANIFEST} and no mint-packages.json; nothing to do.");
            offer_rojo_mapping_if_interactive(&root);
            return Ok(());
        }
        if remove_stale_requested {
            println!("note: --remove-stale had no manifest to check against; nothing was removed.");
        }
        println!("{NO_MANIFEST}; mint-packages.json was left unchanged.");
        offer_rojo_mapping_if_interactive(&root);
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
        println!("mint-packages.json is up to date.");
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
            println!("nothing to write; mint-packages.json was not created.");
            offer_rojo_mapping_if_interactive(&root);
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
    } else {
        println!("mint-packages.json is up to date.");
    }
    if conflicts > 0 {
        println!("note: {conflicts} conflict(s) above; nothing was overwritten.");
        return Err(String::new());
    }
    offer_rojo_mapping_if_interactive(&root);
    Ok(())
}
