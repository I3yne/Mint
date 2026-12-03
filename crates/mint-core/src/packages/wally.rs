//! Package folders ⇄ Rojo mapping gaps (Round 13 follow-up, items A and B).
//!
//! `wally install` deletes and re-creates the realm folders under the project
//! root on every run (`Packages/`, `ServerPackages/`, `DevPackages/` — see
//! `folders.rs` for the facts and their sources), so they are not committed and
//! a fresh project has no mapping for them. One place detects that gap so the
//! call sites cannot drift:
//!
//! - the build diagnostic (`rojo::RojoMap::instance_path`) — its `help` line
//!   names the exact JSON snippet for the configured Rojo project; the snippet
//!   for `Packages` and `ManualPackages` also names the command that offers to
//!   write the mapping (`mint packages sync`); for `ServerPackages` and
//!   `DevPackages` the snippet is read-only help text — Mint does not offer to
//!   write it and does not create these folders;
//! - `mint doctor` — one `note:` line naming the unmapped folders, with the
//!   same per-folder remedy;
//! - the read-only `mint packages` list — the same finding, with the snippet.
//!
//! Which folders the Rojo mapping offer may ask about is the owner's call
//! (Round 13, D194): `Packages` and `ManualPackages` only. `Packages` is
//! offered when a `wally.toml` exists (Wally will populate the folder) or the
//! folder exists; `ManualPackages` is offered when the mapping file carries a
//! `manual` entry or the folder exists. Every offered folder asks its own
//! placement — shared or server, the same rules as D190; there is no client
//! choice, exactly as D190 decided (the package mapping is shared/server and
//! no verified client-only container classification exists). `ServerPackages`
//! and `DevPackages` are never offered, never mapped-for-you and never
//! created by Mint.
//!
//! No manager is contacted. The filesystem, the configured Rojo project
//! file (parsed as JSON) and the mapping file are all that is read.

use std::path::{Path, PathBuf};

use super::folders;

/// Which folder this is, what it maps as by default and whether the Rojo
/// mapping offer may ask about it. One table, in the order the checks report
/// the folders.
pub(crate) struct FolderFacts {
    pub(crate) folder: &'static str,
    /// The parent instance the snippet maps it under (the developer's choice;
    /// this is the default).
    pub(crate) parent: &'static str,
    /// `true` for `DevPackages`: it is tooling, not a Roblox context.
    pub(crate) dev: bool,
    /// `true` for the folders the offer may ask about (Round 13, D194).
    pub(crate) offered: bool,
}

const FOLDER_FACTS: &[FolderFacts] = &[
    FolderFacts {
        folder: folders::PACKAGES_DIR,
        parent: "ReplicatedStorage",
        dev: false,
        offered: true,
    },
    FolderFacts {
        folder: folders::MANUAL_PACKAGES_DIR,
        parent: "ReplicatedStorage",
        dev: false,
        offered: true,
    },
    FolderFacts {
        folder: folders::SERVER_PACKAGES_DIR,
        parent: "ServerScriptService",
        dev: false,
        offered: false,
    },
    FolderFacts {
        folder: folders::DEV_PACKAGES_DIR,
        parent: "ReplicatedStorage",
        dev: true,
        offered: false,
    },
];

pub(crate) fn folder_facts(name: &str) -> Option<&'static FolderFacts> {
    FOLDER_FACTS.iter().find(|facts| facts.folder == name)
}

/// One unmapped package folder, and everything a message about it needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallyGap {
    /// The folder name, e.g. `Packages`.
    pub folder: &'static str,
    /// The parent instance the snippet maps it under (the developer's choice;
    /// this is the default).
    pub parent: &'static str,
    /// The `$path` for the snippet, relative to the Rojo project file's
    /// directory, with `/` separators (`Packages`, `../Packages`, …).
    pub rel_path: String,
    /// The configured Rojo project file the snippet belongs in.
    pub project: PathBuf,
    /// `true` for `DevPackages`: it is tooling, not a Roblox context.
    pub dev: bool,
    /// `true` for the folders the Rojo mapping offer may ask about
    /// (`Packages`, `ManualPackages`); `false` for the folders Mint does not
    /// offer to write or create (`ServerPackages`, `DevPackages`).
    pub offered: bool,
}

impl WallyGap {
    /// The exact JSON fragment, to be placed inside the `parent` instance in
    /// the project file. JSON-quoted where quoting is needed.
    pub fn snippet(&self) -> String {
        format!(
            "\"{}\": {{ \"$path\": {} }}",
            self.folder,
            serde_json::to_string(&self.rel_path).unwrap_or_else(|_| format!(
                "\"{}\"",
                self.rel_path.replace('\\', "\\\\").replace('"', "\\\"")
            ))
        )
    }
}

/// The package folder that contains `path`, found by its shallowest occurrence
/// anywhere in `path` — for callers that do not know the project root (the
/// Rojo map works in the project file's own namespace). Returns the folder
/// name and the absolute folder path.
pub fn folder_in_path(path: &Path) -> Option<(&'static str, PathBuf)> {
    let components: Vec<_> = path.components().collect();
    for (index, component) in components.iter().enumerate() {
        let Some(name) = component.as_os_str().to_str() else {
            continue;
        };
        if let Some(facts) = folder_facts(name) {
            let folder_path: PathBuf = components[..=index].iter().collect();
            return Some((facts.folder, folder_path));
        }
    }
    None
}

/// A `$path` value of the configured Rojo project, resolved to an absolute
/// path the way Rojo resolves it (relative to the project file's directory).
fn resolved_mappings(project_file: &Path, json: &serde_json::Value) -> Vec<PathBuf> {
    let base = project_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    fn visit(node: &serde_json::Value, base: &Path, out: &mut Vec<PathBuf>) {
        match node {
            serde_json::Value::Object(map) => {
                if let Some(path) = map.get("$path").and_then(|v| v.as_str()) {
                    out.push(crate::paths::normalize(&base.join(path)));
                }
                for (name, value) in map {
                    if !name.starts_with('$') {
                        visit(value, base, out);
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    visit(item, base, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(tree) = json.get("tree") {
        visit(tree, &base, &mut out);
    }
    out
}

fn read_mappings(project_file: &Path) -> Option<Vec<PathBuf>> {
    let text = std::fs::read_to_string(project_file).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(resolved_mappings(project_file, &json))
}

fn is_mapped(folder_path: &Path, mappings: &[PathBuf]) -> bool {
    let normalized = crate::paths::normalize(folder_path);
    mappings
        .iter()
        .any(|mapping| normalized == *mapping || normalized.starts_with(mapping))
}

fn relative_to(project_file: &Path, folder_path: &Path) -> String {
    let project_dir = project_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    relative_path(
        &normalize(&project_dir),
        &crate::paths::normalize(folder_path),
    )
}

fn normalize(path: &Path) -> PathBuf {
    crate::paths::normalize(path)
}

fn gap_for(facts: &FolderFacts, root: &Path, project_file: &Path) -> WallyGap {
    WallyGap {
        folder: facts.folder,
        parent: facts.parent,
        rel_path: relative_to(project_file, &root.join(facts.folder)),
        project: project_file.to_owned(),
        dev: facts.dev,
        offered: facts.offered,
    }
}

/// The package folders present under `root` that the configured Rojo project
/// does not map. `$path` prefixes count as mapped (a `$path` of `.` maps the
/// whole project); a `$path` inside the folder maps only the part it names.
///
/// `root` is the Mint project root; `project_file` is the configured Rojo
/// project (any absolute path). A project file that cannot be read or parsed
/// yields no gaps — reporting that is the caller's job, not this check's.
/// Used by `mint doctor` and the read-only `mint packages` list; the Rojo
/// mapping offer uses [`offered_gaps`] instead.
pub fn unmapped_folders(root: &Path, project_file: &Path) -> Vec<WallyGap> {
    let mut gaps = Vec::new();
    let Some(mappings) = read_mappings(project_file) else {
        return gaps;
    };
    for facts in FOLDER_FACTS {
        let folder_path = root.join(facts.folder);
        if !folder_path.is_dir() {
            continue;
        }
        if is_mapped(&folder_path, &mappings) {
            continue;
        }
        gaps.push(gap_for(facts, root, project_file));
    }
    gaps
}

/// The folders the Rojo mapping offer may ask about (`Packages` and
/// `ManualPackages`), in the order the checks report them, that the
/// configured Rojo project does not map.
///
/// - `Packages` is offered when a `wally.toml` exists (Wally will populate
///   the folder on install) or the folder exists;
/// - `ManualPackages` is offered when the mapping file carries a `manual`
///   entry or the folder exists.
///
/// Neither folder needs to exist when its condition holds (D194): the
/// offer may map a folder that `wally install` is about to create. The
/// offer never creates the folder; a fresh `mint init` is the only path
/// that may create a mapped folder.
pub fn offered_gaps(root: &Path, project_file: &Path, manual_entries: bool) -> Vec<WallyGap> {
    let mut gaps = Vec::new();
    let Some(mappings) = read_mappings(project_file) else {
        return gaps;
    };
    for facts in FOLDER_FACTS.iter().filter(|facts| facts.offered) {
        let folder_path = root.join(facts.folder);
        let present = folder_path.is_dir();
        let offered = match facts.folder {
            folders::PACKAGES_DIR => root.join("wally.toml").is_file() || present,
            folders::MANUAL_PACKAGES_DIR => manual_entries || present,
            _ => false,
        };
        if !offered {
            continue;
        }
        if is_mapped(&folder_path, &mappings) {
            continue;
        }
        gaps.push(gap_for(facts, root, project_file));
    }
    gaps
}

/// A path relative to `base`, in posix form, with `..` for what is above base.
/// Both paths must be normalized already.
pub fn relative_path(base: &Path, target: &Path) -> String {
    let base_components: Vec<_> = base.components().collect();
    let target_components: Vec<_> = target.components().collect();
    let common = base_components
        .iter()
        .zip(&target_components)
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = String::new();
    for _ in common..base_components.len() {
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str("..");
    }
    for component in &target_components[common..] {
        if !out.is_empty() {
            out.push('/');
        }
        match component {
            std::path::Component::Normal(part) => out.push_str(&part.to_string_lossy()),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => out.push_str(".."),
            std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                // Different roots: no relative spelling exists; say so.
                return target.to_string_lossy().replace('\\', "/");
            }
        }
    }
    if out.is_empty() {
        out.push('.');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_in_path_finds_the_shallowest_known_folder() {
        let (folder, path) = folder_in_path(Path::new("/m/Packages/Promise.lua")).unwrap();
        assert_eq!(folder, "Packages");
        assert_eq!(path, PathBuf::from("/m/Packages"));
        let (folder, path) = folder_in_path(Path::new(
            "/m/Packages/_Index/evaera_promise@2.0.1/promise/init.luau",
        ))
        .unwrap();
        assert_eq!(folder, "Packages");
        assert_eq!(path, PathBuf::from("/m/Packages"));
        assert_eq!(folder_in_path(Path::new("/m/out/shared/Thing.luau")), None);
        let (folder, _) = folder_in_path(Path::new("/m/ServerPackages/FastSpawn.lua")).unwrap();
        assert_eq!(folder, "ServerPackages");
        let (folder, _) = folder_in_path(Path::new("/m/DevPackages/TestHelper.lua")).unwrap();
        assert_eq!(folder, "DevPackages");
        let (folder, _) = folder_in_path(Path::new("/m/ManualPackages/Widget.lua")).unwrap();
        assert_eq!(folder, "ManualPackages");
    }

    #[test]
    fn relative_path_walks_up_and_down() {
        assert_eq!(
            relative_path(Path::new("/m"), Path::new("/m/Packages")),
            "Packages"
        );
        assert_eq!(
            relative_path(Path::new("/m/rojo"), Path::new("/m/Packages")),
            "../Packages"
        );
        assert_eq!(relative_path(Path::new("/m"), Path::new("/m")), ".");
    }

    #[test]
    fn snippet_is_exact_json_fragment() {
        let gap = WallyGap {
            folder: "Packages",
            parent: "ReplicatedStorage",
            rel_path: "Packages".to_owned(),
            project: PathBuf::from("/m/default.project.json"),
            dev: false,
            offered: true,
        };
        assert_eq!(gap.snippet(), "\"Packages\": { \"$path\": \"Packages\" }");
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mint-wally-gap-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const PROJECT: &str = "{\"name\":\"t\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"MintShared\":{\"$path\":\"out/shared\"}}}}";
    const PROJECT_MAPPED: &str = "{\"name\":\"t\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"MintShared\":{\"$path\":\"out/shared\"},\"Packages\":{\"$path\":\"Packages\"},\"ManualPackages\":{\"$path\":\"ManualPackages\"}}}}";
    const PROJECT_PACKAGES_ONLY: &str = "{\"name\":\"t\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"MintShared\":{\"$path\":\"out/shared\"},\"Packages\":{\"$path\":\"Packages\"}}}}";

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::write(dir.join(name), text).unwrap();
    }

    #[test]
    fn unmapped_folders_reports_only_existing_uncovered_folders() {
        let dir = scratch("existing");
        std::fs::create_dir_all(dir.join("Packages")).unwrap();
        write(&dir, "default.project.json", PROJECT);
        let gaps = unmapped_folders(&dir, &dir.join("default.project.json"));
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].folder, "Packages");
        assert!(gaps[0].offered);
        assert_eq!(gaps[0].rel_path, "Packages");
        assert_eq!(
            gaps[0].snippet(),
            "\"Packages\": { \"$path\": \"Packages\" }"
        );
        // Mapping it removes the gap.
        write(&dir, "default.project.json", PROJECT_PACKAGES_ONLY);
        assert!(unmapped_folders(&dir, &dir.join("default.project.json")).is_empty());
        // ServerPackages stays findable by existence (read-only snippet).
        std::fs::create_dir_all(dir.join("ServerPackages")).unwrap();
        let gaps = unmapped_folders(&dir, &dir.join("default.project.json"));
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].folder, "ServerPackages");
        assert_eq!(gaps[0].parent, "ServerScriptService");
        assert!(!gaps[0].offered);
        // DevPackages is found too, flagged as dev tooling, never offered.
        std::fs::create_dir_all(dir.join("DevPackages")).unwrap();
        let gaps = unmapped_folders(&dir, &dir.join("default.project.json"));
        assert_eq!(gaps.len(), 2);
        assert!(
            gaps.iter()
                .any(|gap| gap.folder == "DevPackages" && gap.dev && !gap.offered)
        );
        // ManualPackages is found as well (PROJECT_PACKAGES_ONLY does not map it).
        std::fs::create_dir_all(dir.join("ManualPackages")).unwrap();
        let gaps = unmapped_folders(&dir, &dir.join("default.project.json"));
        assert_eq!(gaps.len(), 3);
        let manual = gaps
            .iter()
            .find(|gap| gap.folder == "ManualPackages")
            .unwrap();
        assert_eq!(manual.parent, "ReplicatedStorage");
        assert!(manual.offered);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn offered_gaps_needs_the_wally_toml_or_the_folder_for_packages() {
        let dir = scratch("offered");
        write(&dir, "default.project.json", PROJECT);
        // Nothing on disk, no manifest: not offered.
        assert!(offered_gaps(&dir, &dir.join("default.project.json"), false).is_empty());
        // A manual entry in the mapping file offers ManualPackages only.
        let gaps = offered_gaps(&dir, &dir.join("default.project.json"), true);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].folder, "ManualPackages");
        // A wally.toml offers Packages (the folder need not exist yet).
        write(
            &dir,
            "wally.toml",
            "[package]\nname = \"x/y\"\nversion = \"0.1.0\"\nregistry = \"https://github.com/UpliftGames/wally-index\"\nrealm = \"shared\"\n",
        );
        let gaps = offered_gaps(&dir, &dir.join("default.project.json"), false);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].folder, "Packages");
        // The folder existing offers Packages without a manifest.
        std::fs::remove_file(dir.join("wally.toml")).unwrap();
        assert!(offered_gaps(&dir, &dir.join("default.project.json"), false).is_empty());
        std::fs::create_dir_all(dir.join("Packages")).unwrap();
        let gaps = offered_gaps(&dir, &dir.join("default.project.json"), false);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].folder, "Packages");
        // Mapping both removes both gaps.
        write(&dir, "default.project.json", PROJECT_MAPPED);
        assert!(offered_gaps(&dir, &dir.join("default.project.json"), true).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
