use std::path::{Path, PathBuf};

pub fn analyzer_path(root: &Path, configured: &Path) -> PathBuf {
    if configured.is_absolute() || configured.components().count() == 1 {
        configured.to_owned()
    } else {
        root.join(configured)
    }
}

/// Detection is shared with `mint setup` and `mint packages`
/// (crate::tools). `mint doctor` keeps its own pins and its exit-code
/// contract (D180: 2 when a required tool is missing or pinned
/// differently); `mint setup` reports without failing on versions.
pub fn run(root: &Path) -> Result<(), String> {
    let root = mint_core::paths::canonical(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let (config, warnings) = mint_core::config::Config::load(&root).map_err(|e| e.to_string())?;
    for warning in warnings.0 {
        eprintln!("{warning}");
    }
    let mut errors = Vec::new();
    if !root.join(&config.src).is_dir() {
        errors.push(format!(
            "source directory does not exist: {}",
            mint_core::paths::display_path(&root.join(&config.src))
        ));
    }
    if let Err(e) = mint_core::rojo::RojoMap::load(&root.join(&config.project)) {
        errors.push(e.to_string());
    }
    // The same gap the build reports as MINT0602: one line, never an error
    // (doctor's exit-code contract is unchanged) and never a silent rewrite
    // of the user's Rojo project. The folders the Rojo mapping offer covers
    // (`Packages`, `ManualPackages`) point at the offer; the Wally-managed
    // folders Mint does not create are reported as needing a hand-written
    // mapping.
    let wally_gaps =
        mint_core::packages::wally::unmapped_folders(&root, &root.join(&config.project));
    if !wally_gaps.is_empty() {
        let offered: Vec<&str> = wally_gaps
            .iter()
            .filter(|gap| gap.offered)
            .map(|gap| gap.folder)
            .collect();
        let hand_written: Vec<&str> = wally_gaps
            .iter()
            .filter(|gap| !gap.offered)
            .map(|gap| gap.folder)
            .collect();
        if !offered.is_empty() {
            println!(
                "note: the configured Rojo project does not map the package folders on disk ({}); run `mint packages sync` to be offered the fix",
                offered.join(", ")
            );
        }
        if !hand_written.is_empty() {
            println!(
                "note: the configured Rojo project does not map ({}); Mint does not offer to write those and does not create them — add the snippet from `mint packages` by hand",
                hand_written.join(", ")
            );
        }
    }
    // MINT1608 (D195) and top-level Wally-folder scan (D204): manual-source
    // entries and any unrecognised files/folders inside the folders
    // `wally install` deletes and recreates. Warning/note only — doctor's
    // exit-code contract is unchanged and doctor never prompts.
    let mapping_text =
        std::fs::read_to_string(root.join(mint_core::packages::MAPPING_FILE_NAME)).ok();
    crate::packages::warn_unrecognised_wally_folder_entries(&root, mapping_text.as_deref());
    if let Some(text) = &mapping_text {
        let path = root.join(mint_core::packages::MAPPING_FILE_NAME);
        if let Ok(mapping) = mint_core::packages::Mapping::parse_for_sync(&root, &path, text) {
            let warnings =
                mint_core::packages::manual_wally_folder_warnings(&root, &path, text, &mapping);
            if !warnings.is_empty() {
                println!(
                    "note: mint-packages.json has {} manual package(s) inside a folder `wally install` deletes and recreates; run `mint packages` for the details — move them to ManualPackages/",
                    warnings.len()
                );
            }
        }
    }
    if !root.join(&config.definitions).is_file() {
        errors.push(format!(
            "definitions file does not exist: {}",
            mint_core::paths::display_path(&root.join(&config.definitions))
        ));
    }
    let luau_lsp = crate::tools::TOOLS
        .iter()
        .find(|tool| tool.name == "luau-lsp")
        .map(|tool| crate::tools::detect_at(tool, analyzer_path(&root, &config.analyzer)));
    let rojo = crate::tools::TOOLS
        .iter()
        .find(|tool| tool.name == "rojo")
        .map(crate::tools::detect);
    for detection in luau_lsp.into_iter().chain(rojo) {
        let optional = detection.spec.name == "rojo";
        let pin = detection.spec.pinned.unwrap_or("");
        let display_path = detection
            .path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or(detection.spec.name.to_owned());
        match &detection.status {
            crate::tools::Status::Found => {
                let version = detection.version.as_deref().unwrap_or_default().to_owned();
                println!("{}: {version}", detection.spec.name);
                if !crate::tools::version_matches_tool_pin(detection.spec.name, &version, pin) {
                    errors.push(format!(
                        "{} expected {}, found {version}",
                        detection.spec.name,
                        crate::tools::pin_expectation(detection.spec.name, pin),
                    ));
                }
            }
            crate::tools::Status::Unusable(reason) if optional => {
                println!(
                    "{}: --version failed: {reason} (optional; Rojo is needed for `rojo build` and Studio sync)",
                    detection.spec.name
                );
            }
            crate::tools::Status::Unusable(reason) => {
                errors.push(format!(
                    "{} --version failed: {reason}",
                    detection.spec.name
                ));
            }
            crate::tools::Status::Missing if optional => {
                println!(
                    "{}: not found (optional; Mint builds the Rojo sourcemap itself; Rojo is needed for `rojo build` and Studio sync)",
                    detection.spec.name
                );
            }
            crate::tools::Status::Missing => {
                errors.push(format!(
                    "cannot run {} ({display_path}): not found",
                    detection.spec.name
                ));
            }
        }
    }
    println!("note: `mint setup` checks every tool Mint can use and how to get the missing ones.");
    if errors.is_empty() {
        println!("Project configuration and tools are ready.");
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}
