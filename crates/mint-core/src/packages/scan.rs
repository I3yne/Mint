//! Top-level Wally folder data-loss scan and post-sync link-file check (D204).
//!
//! Verified against Wally (`UpliftGames/wally` `v0.3.2` / `main`
//! `src/installation.rs`, `src/manifest.rs`, `src/resolution.rs`) and owner
//! observations against real `wally install`:
//! - `wally install` cleans `Packages`, `ServerPackages`, and `DevPackages`
//!   before installing, so anything hand-placed in those folders is lost.
//! - Inside each folder, Wally creates `_Index/` (exact case) and top-level
//!   `<alias>.lua` link files (`[dependencies]` -> `Packages`,
//!   `[server-dependencies]` -> `ServerPackages`,
//!   `[dev-dependencies]` -> `DevPackages`). Mint also recognises `<alias>.luau`.
//! - Mint never opens files and never enters `_Index/` or any subfolder.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

use super::{
    folders::WALLY_MANAGED_DIRS,
    mapping::{Mapping, manual_wally_folder_entries},
    toml::{DependencyTable, WallyManifest},
};

/// Exact name of Wally's internal package store directory inside each realm
/// folder (`UpliftGames/wally` `src/installation.rs`: `join("_Index")`).
pub const WALLY_INDEX_DIR: &str = "_Index";

/// Per-realm dependency alias sets derived in memory from `wally.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WallyAliases {
    /// `[dependencies]` -> `Packages`
    pub shared: BTreeSet<String>,
    /// `[server-dependencies]` -> `ServerPackages`
    pub server: BTreeSet<String>,
    /// `[dev-dependencies]` -> `DevPackages`
    pub dev: BTreeSet<String>,
}

impl WallyAliases {
    /// Derive the three per-realm alias sets from a parsed `wally.toml`.
    /// Empty sets are valid when `wally.toml` declares no dependencies.
    pub fn from_parsed(parsed: &WallyManifest) -> Self {
        let mut aliases = Self::default();
        for dep in &parsed.dependencies {
            match dep.table {
                DependencyTable::Shared => {
                    aliases.shared.insert(dep.alias.clone());
                }
                DependencyTable::Server => {
                    aliases.server.insert(dep.alias.clone());
                }
                DependencyTable::Dev => {
                    aliases.dev.insert(dep.alias.clone());
                }
            }
        }
        aliases
    }

    /// Return the alias set corresponding to one of the three Wally folders.
    pub fn aliases_for_folder(&self, folder: &str) -> Option<&BTreeSet<String>> {
        match folder {
            "Packages" => Some(&self.shared),
            "ServerPackages" => Some(&self.server),
            "DevPackages" => Some(&self.dev),
            _ => None,
        }
    }
}

/// Filesystem kind of an unrecognised top-level entry in a Wally folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScanEntryKind {
    File,
    Folder,
    Symlink,
    Other,
}

impl ScanEntryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Folder => "folder",
            Self::Symlink => "symlink",
            Self::Other => "other",
        }
    }
}

/// One top-level entry inside `Packages`, `ServerPackages`, or `DevPackages`
/// that Mint does not recognise as Wally output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnrecognisedEntry {
    pub folder: &'static str,
    pub name: String,
    pub kind: ScanEntryKind,
    /// Present when an entry in `mint-packages.json` with `source == "manual"`
    /// points into this top-level item (reusing `manual_wally_folder_entries`).
    pub manual_alias: Option<String>,
}

/// Unrecognised entries grouped under a single Wally-managed folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderFindings {
    pub folder: &'static str,
    pub entries: Vec<UnrecognisedEntry>,
}

/// Result of the non-recursive top-level Wally-folder scan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WallyFolderScan {
    pub folders: Vec<FolderFindings>,
}

impl WallyFolderScan {
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }

    /// Format the grouped scan warning and explanatory notes (Steps 4–5).
    /// Callers decide whether to print a prompt or non-interactive skip line
    /// afterwards (`mint packages sync`), or print this warning alone
    /// (`mint packages sync --check`, `mint packages`, `mint doctor`).
    pub fn format_warning(&self) -> String {
        let mut lines = Vec::new();
        lines.push(
            "warning: found entries in Wally-managed folders that are not recognised as Wally output:"
                .to_owned(),
        );
        for group in &self.folders {
            lines.push(format!("  {}/", group.folder));
            for entry in &group.entries {
                if entry.manual_alias.is_some() {
                    lines.push(format!(
                        "    {} ({}; not recognised as Wally output; declared as a manual package in mint-packages.json)",
                        entry.name,
                        entry.kind.as_str()
                    ));
                } else {
                    lines.push(format!(
                        "    {} ({}; not recognised as Wally output)",
                        entry.name,
                        entry.kind.as_str()
                    ));
                }
            }
        }
        lines.push(
            "note: `wally install` deletes and recreates Packages/, ServerPackages/, and DevPackages/, so anything in those folders that Wally does not recreate will be lost."
                .to_owned(),
        );
        lines.push(
            "note: \"not recognised as Wally output\" describes only what Mint recognises from entry names and types (`_Index/` and `<alias>.lua` or `<alias>.luau` matching wally.toml without opening files); an unrecognised `.lua` or `.luau` file may also be a stale link file from a dependency that was removed from wally.toml."
                .to_owned(),
        );
        lines.push(
            "note: Mint cannot prevent a later manual `wally install` from deleting those folders; keep hand-placed packages in ManualPackages/ (or another folder outside Packages/, ServerPackages/, and DevPackages/)."
                .to_owned(),
        );
        lines.join("\n")
    }
}

/// Extract the `<alias>` stem from a top-level `.lua` or `.luau` filename.
fn lua_or_luau_stem(name: &str) -> Option<&str> {
    let stem = name
        .strip_suffix(".luau")
        .or_else(|| name.strip_suffix(".lua"))?;
    if stem.is_empty() { None } else { Some(stem) }
}

/// Build a lookup from `(folder, top_level_entry_name)` -> `alias` reusing
/// `manual_wally_folder_entries` (the existing `MINT1608` detector) with no
/// additional path normalisation.
fn manual_labels(mapping: Option<&Mapping>) -> BTreeMap<(String, String), String> {
    let mut map = BTreeMap::new();
    let Some(mapping) = mapping else {
        return map;
    };
    for (alias, path_value) in manual_wally_folder_entries(mapping) {
        let mut parts = path_value
            .split(['/', '\\'])
            .filter(|part| !part.is_empty() && *part != ".");
        let Some(folder) = parts.next() else {
            continue;
        };
        let Some(top_name) = parts.next() else {
            continue;
        };
        map.entry((folder.to_owned(), top_name.to_owned()))
            .or_insert(alias);
    }
    map
}

/// Non-recursively scan `Packages`, `ServerPackages`, and `DevPackages` at
/// `root` using only top-level entry names and types.
///
/// - Never opens any file.
/// - Never enters `_Index` or any subfolder.
/// - Never moves, copies, or deletes anything.
pub fn scan_wally_folders(
    root: &Path,
    aliases: &WallyAliases,
    mapping: Option<&Mapping>,
) -> Result<WallyFolderScan, String> {
    let labels = manual_labels(mapping);
    let mut folders = Vec::new();

    for &folder in WALLY_MANAGED_DIRS {
        let dir = root.join(folder);
        match fs::symlink_metadata(&dir) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(format!(
                    "could not inspect {}: {err}",
                    crate::paths::display_path(&dir)
                ));
            }
            Ok(meta) if !meta.file_type().is_dir() => continue,
            Ok(_) => {}
        }

        let Some(known_aliases) = aliases.aliases_for_folder(folder) else {
            continue;
        };

        let read_dir = fs::read_dir(&dir)
            .map_err(|err| format!("could not list {}: {err}", crate::paths::display_path(&dir)))?;

        let mut unrecognised = Vec::new();
        for item in read_dir {
            let entry = item.map_err(|err| {
                format!(
                    "could not read entry in {}: {err}",
                    crate::paths::display_path(&dir)
                )
            })?;
            let file_type = entry.file_type().map_err(|err| {
                format!(
                    "could not inspect entry type in {}: {err}",
                    crate::paths::display_path(&dir)
                )
            })?;
            let kind = if file_type.is_dir() {
                ScanEntryKind::Folder
            } else if file_type.is_file() {
                ScanEntryKind::File
            } else if file_type.is_symlink() {
                ScanEntryKind::Symlink
            } else {
                ScanEntryKind::Other
            };

            let os_name = entry.file_name();
            let exact_utf8 = os_name.to_str();
            let display_name = os_name.to_string_lossy().into_owned();

            // Ignore Wally's `_Index` folder (exact case) without ever reading inside it.
            if kind == ScanEntryKind::Folder && exact_utf8 == Some(WALLY_INDEX_DIR) {
                continue;
            }

            // Recognise `<alias>.lua` and `<alias>.luau` (exact case) for this folder's table.
            if kind == ScanEntryKind::File
                && let Some(utf8_name) = exact_utf8
                && let Some(stem) = lua_or_luau_stem(utf8_name)
                && known_aliases.contains(stem)
            {
                continue;
            }

            let manual_alias =
                exact_utf8.and_then(|n| labels.get(&(folder.to_owned(), n.to_owned())).cloned());
            unrecognised.push(UnrecognisedEntry {
                folder,
                name: display_name,
                kind,
                manual_alias,
            });
        }

        if !unrecognised.is_empty() {
            // Labelled entries first, then alphabetical by entry name.
            unrecognised.sort_by(|a, b| {
                b.manual_alias
                    .is_some()
                    .cmp(&a.manual_alias.is_some())
                    .then_with(|| a.name.cmp(&b.name))
            });
            folders.push(FolderFindings {
                folder,
                entries: unrecognised,
            });
        }
    }

    Ok(WallyFolderScan { folders })
}

/// A Wally dependency whose user-facing link file (`<alias>.lua` or
/// `<alias>.luau`) is missing on disk at Step 7.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingWallyLink {
    pub alias: String,
    pub folder: &'static str,
}

/// Check whether `<alias>.lua` or `<alias>.luau` exists in the expected realm
/// folder (`Packages` for `[dependencies]`, `ServerPackages` for
/// `[server-dependencies]`) for every `wally`-source entry that `sync` maps.
///
/// `[dev-dependencies]` are not mapped into `mint-packages.json` (D184), so
/// they are not checked here.
pub fn check_wally_links(root: &Path, parsed: &WallyManifest) -> Vec<MissingWallyLink> {
    let mut expected: BTreeMap<String, &'static str> = BTreeMap::new();
    for dep in &parsed.dependencies {
        let folder = match dep.table {
            DependencyTable::Shared => "Packages",
            DependencyTable::Server => "ServerPackages",
            DependencyTable::Dev => continue,
        };
        expected.entry(dep.alias.clone()).or_insert(folder);
    }

    let mut missing = Vec::new();
    for (alias, folder) in expected {
        let lua = root.join(folder).join(format!("{alias}.lua"));
        let luau = root.join(folder).join(format!("{alias}.luau"));
        if !lua.is_file() && !luau.is_file() {
            missing.push(MissingWallyLink { alias, folder });
        }
    }
    missing
}

/// Format the non-fatal Step 7 note listing missing Wally link files.
pub fn format_missing_links_note(missing: &[MissingWallyLink], install_succeeded: bool) -> String {
    let mut lines = Vec::new();
    if install_succeeded {
        lines.push(
            "note: some Wally link files were still not found on disk after `wally install` (check the aliases in wally.toml or run `wally install` to verify):"
                .to_owned(),
        );
    } else {
        lines.push(
            "note: some Wally link files were not found on disk (run `wally install` to create them):"
                .to_owned(),
        );
    }
    for item in missing {
        lines.push(format!(
            "  {} -> {}.lua (or {}.luau) in {}/",
            item.alias, item.alias, item.alias, item.folder
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::toml::parse_wally_toml;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "mint-scan-unit-{}-{}-{name}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("temp dir");
            Self(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn parse_aliases(toml_text: &str) -> (WallyManifest, WallyAliases) {
        let parsed = parse_wally_toml(Path::new("."), Path::new("wally.toml"), toml_text)
            .expect("valid wally.toml");
        let aliases = WallyAliases::from_parsed(&parsed);
        (parsed, aliases)
    }

    #[test]
    fn recognises_index_and_exact_case_lua_and_luau_per_realm() {
        let temp = Temp::new("recognised");
        let (_, aliases) = parse_aliases(
            "[package]\nname = \"a/b\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\
             [dependencies]\nKnit = \"sleitnick/knit@1.7.0\"\nPromise = \"evaera/promise@4.0.0\"\n\
             [server-dependencies]\nProfileStore = \"lm-loleris/profilestore@1.0.0\"\n\
             [dev-dependencies]\nTestEz = \"roblox/testez@0.4.1\"\n",
        );

        fs::create_dir_all(temp.path().join("Packages/_Index/sleitnick_knit@1.7.0")).unwrap();
        fs::write(temp.path().join("Packages/Knit.lua"), "return {}\n").unwrap();
        fs::write(temp.path().join("Packages/Promise.luau"), "return {}\n").unwrap();
        fs::create_dir_all(temp.path().join("ServerPackages/_Index")).unwrap();
        fs::write(
            temp.path().join("ServerPackages/ProfileStore.lua"),
            "return {}\n",
        )
        .unwrap();
        fs::create_dir_all(temp.path().join("DevPackages/_Index")).unwrap();
        fs::write(temp.path().join("DevPackages/TestEz.luau"), "return {}\n").unwrap();

        let scan = scan_wally_folders(temp.path(), &aliases, None).unwrap();
        assert!(scan.is_empty(), "{scan:?}");
    }

    #[test]
    fn flags_wrong_realm_wrong_case_stale_and_subfolders_and_sorts_manual_first() {
        let temp = Temp::new("unrecognised");
        let (_, aliases) = parse_aliases(
            "[package]\nname = \"a/b\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\
             [dependencies]\nPromise = \"evaera/promise@4.0.0\"\n",
        );

        fs::create_dir_all(temp.path().join("Packages/SubFolder")).unwrap();
        fs::write(
            temp.path().join("Packages/SubFolder/Hidden.lua"),
            "return {}\n",
        )
        .unwrap();
        fs::write(temp.path().join("Packages/promise.lua"), "return {}\n").unwrap();
        fs::write(temp.path().join("Packages/ZManual.lua"), "return {}\n").unwrap();
        // Promise in ServerPackages is NOT in [server-dependencies], so it is unrecognised there.
        fs::create_dir_all(temp.path().join("ServerPackages")).unwrap();
        fs::write(
            temp.path().join("ServerPackages/Promise.lua"),
            "return {}\n",
        )
        .unwrap();

        let mapping_path = temp.path().join("mint-packages.json");
        let mapping_text = "{\n  \"ZManual\": {\n    \"$path\": \"Packages/ZManual.lua\",\n    \"source\": \"manual\"\n  }\n}\n";
        let mapping =
            Mapping::parse_for_sync(temp.path(), &mapping_path, mapping_text).expect("parse");

        let scan = scan_wally_folders(temp.path(), &aliases, Some(&mapping)).unwrap();
        assert_eq!(scan.folders.len(), 2);
        assert_eq!(scan.folders[0].folder, "Packages");
        let names: Vec<(&str, ScanEntryKind, bool)> = scan.folders[0]
            .entries
            .iter()
            .map(|e| (e.name.as_str(), e.kind, e.manual_alias.is_some()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("ZManual.lua", ScanEntryKind::File, true),
                ("SubFolder", ScanEntryKind::Folder, false),
                ("promise.lua", ScanEntryKind::File, false),
            ]
        );
        assert_eq!(scan.folders[1].folder, "ServerPackages");
        assert_eq!(scan.folders[1].entries[0].name, "Promise.lua");
    }

    #[test]
    fn check_links_accepts_lua_or_luau_and_skips_dev_dependencies() {
        let temp = Temp::new("links");
        let (parsed, _) = parse_aliases(
            "[package]\nname = \"a/b\"\nversion = \"0.1.0\"\nrealm = \"shared\"\n\
             [dependencies]\nKnit = \"sleitnick/knit@1.7.0\"\nPromise = \"evaera/promise@4.0.0\"\n\
             [server-dependencies]\nFastSpawn = \"example/fastspawn@1.0.0\"\n\
             [dev-dependencies]\nTestEz = \"roblox/testez@0.4.1\"\n",
        );

        fs::create_dir_all(temp.path().join("Packages")).unwrap();
        fs::write(temp.path().join("Packages/Promise.luau"), "return {}\n").unwrap();

        let missing = check_wally_links(temp.path(), &parsed);
        assert_eq!(
            missing,
            vec![
                MissingWallyLink {
                    alias: "FastSpawn".to_owned(),
                    folder: "ServerPackages",
                },
                MissingWallyLink {
                    alias: "Knit".to_owned(),
                    folder: "Packages",
                },
            ]
        );
    }
}
