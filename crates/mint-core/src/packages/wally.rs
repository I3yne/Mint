//! Wally realm folders ⇄ Rojo mapping gaps (Round 13 follow-up, item 1).
//!
//! `wally install` deletes and re-creates the realm folders under the project
//! root on every run (`Packages/`, `ServerPackages/`, `DevPackages/` — facts
//! read from the installer source, recorded in `docs/PACKAGES_SPIKE.md`), so
//! they are not committed and a fresh project has no mapping for them. One
//! place detects that gap so the three call sites cannot drift:
//!
//! - the build diagnostic (`rojo::RojoMap::instance_path`) — its `help` line
//!   names the exact JSON snippet for the configured Rojo project, and the
//!   command that offers to write it (`mint packages sync`);
//! - `mint doctor` — one `note:` line naming the unmapped folders;
//! - the read-only `mint packages` list — the same finding, with the snippet.
//!
//! No manager is contacted. The filesystem and the configured Rojo project
//! file (parsed as JSON) are all that is read.
//!
//! Which parent instance each realm folder belongs under is the developer's
//! choice; the defaults follow the realm convention (shared →
//! `ReplicatedStorage`, server → `ServerScriptService`), exactly what
//! `mint packages sync` offers after Round 13 item 3. The dev folder is
//! tooling, not a Roblox context, so its snippet uses `ReplicatedStorage` and
//! says so.

use std::path::{Path, PathBuf};

/// The realm folders, in the order the checks report them, and the parent
/// instance each maps under by default.
pub const WALLY_FOLDERS: &[(&str, &str)] = &[
    ("Packages", "ReplicatedStorage"),
    ("ServerPackages", "ServerScriptService"),
    ("DevPackages", "ReplicatedStorage"),
];

/// One unmapped realm folder, and everything a message about it needs.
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

/// The realm folder that contains `path`, found by its shallowest occurrence
/// anywhere in `path` — for callers that do not know the project root (the
/// Rojo map works in the project file's own namespace). Returns the folder
/// name and the absolute folder path.
pub fn folder_in_path(path: &Path) -> Option<(&'static str, PathBuf)> {
    let components: Vec<_> = path.components().collect();
    for (index, component) in components.iter().enumerate() {
        let Some(name) = component.as_os_str().to_str() else {
            continue;
        };
        if let Some((folder, _)) = WALLY_FOLDERS.iter().find(|(folder, _)| *folder == name) {
            let folder_path: PathBuf = components[..=index].iter().collect();
            return Some((*folder, folder_path));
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

/// The realm folders present under `root` that the configured Rojo project
/// does not map. `$path` prefixes count as mapped (a `$path` of `.` maps the
/// whole project); a `$path` inside the folder maps only the part it names.
///
/// `root` is the Mint project root; `project_file` is the configured Rojo
/// project (any absolute path). A project file that cannot be read or parsed
/// yields no gaps — reporting that is the caller's job, not this check's.
pub fn unmapped_folders(root: &Path, project_file: &Path) -> Vec<WallyGap> {
    let mut gaps = Vec::new();
    let text = match std::fs::read_to_string(project_file) {
        Ok(text) => text,
        Err(_) => return gaps,
    };
    let json: serde_json::Value = match serde_json::from_str(&text) {
        Ok(json) => json,
        Err(_) => return gaps,
    };
    let mappings = resolved_mappings(project_file, &json);
    let project_dir = project_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    for (folder, parent) in WALLY_FOLDERS {
        let folder_path = root.join(folder);
        if !folder_path.is_dir() {
            continue;
        }
        let normalized = crate::paths::normalize(&folder_path);
        let mapped = mappings
            .iter()
            .any(|mapping| normalized == *mapping || normalized.starts_with(mapping));
        if mapped {
            continue;
        }
        let rel = relative_path(&project_dir, &normalized);
        gaps.push(WallyGap {
            folder,
            parent,
            rel_path: rel,
            project: project_file.to_owned(),
            dev: *folder == "DevPackages",
        });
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
    fn folder_in_path_finds_the_shallowest_realm_folder() {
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
        let (folder, path) = folder_in_path(Path::new("/m/ServerPackages/FastSpawn.lua")).unwrap();
        assert_eq!(folder, "ServerPackages");
        assert_eq!(path, PathBuf::from("/m/ServerPackages"));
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
        };
        assert_eq!(gap.snippet(), "\"Packages\": { \"$path\": \"Packages\" }");
    }

    #[test]
    fn unmapped_folders_reports_only_existing_uncovered_folders() {
        let dir = std::env::temp_dir().join(format!(
            "mint-wally-gap-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("Packages")).unwrap();
        std::fs::write(
            dir.join("default.project.json"),
            "{\"name\":\"t\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"MintShared\":{\"$path\":\"out/shared\"}}}}",
        )
        .unwrap();
        let gaps = unmapped_folders(&dir, &dir.join("default.project.json"));
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].folder, "Packages");
        assert_eq!(gaps[0].rel_path, "Packages");
        assert_eq!(
            gaps[0].snippet(),
            "\"Packages\": { \"$path\": \"Packages\" }"
        );
        // Mapping it removes the gap.
        std::fs::write(
            dir.join("default.project.json"),
            "{\"name\":\"t\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"MintShared\":{\"$path\":\"out/shared\"},\"Packages\":{\"$path\":\"Packages\"}}}}",
        )
        .unwrap();
        assert!(unmapped_folders(&dir, &dir.join("default.project.json")).is_empty());
        // ServerPackages stays hand-checkable by existence.
        std::fs::create_dir_all(dir.join("ServerPackages")).unwrap();
        let gaps = unmapped_folders(&dir, &dir.join("default.project.json"));
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].folder, "ServerPackages");
        assert_eq!(gaps[0].parent, "ServerScriptService");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
