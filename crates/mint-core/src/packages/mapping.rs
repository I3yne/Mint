//! The mapping file (`mint-packages.json`): model, strict reader, writer.
//!
//! Mint never resolves packages itself; it reads this file (D183). The file
//! is JSON, one object at the root, one entry per alias:
//!
//! ```json
//! {
//!   "Promise": {
//!     "$path": "Packages/Promise.lua",
//!     "from": "Promise",
//!     "realm": "shared",
//!     "source": "wally"
//!   }
//! }
//! ```
//!
//! `source` is `"manual"` or the name of a package manager Mint supports
//! (today: `"wally"`). `from` is the dependency key the entry came from, and
//! is what makes a developer-renamed alias recognisable to `mint packages
//! sync` on a later run. `realm` is `"shared"` (the default) or `"server"`.
//! `dev: true` marks an entry from a manager's development dependencies.
//!
//! The reader is strict (plan §2.5): unknown `$` keys, a duplicate alias, a
//! wrong value type and an alias that is not a valid identifier are located
//! errors; so is a mapped `$path` that does not exist (MINT1602, the catalog
//! lists the possible causes — the file cannot say *why*). Nothing is guessed
//! and no entry is ever silently repaired.
//!
//! The writer renders the canonical form (sorted keys, two-space indent, a
//! trailing newline) and writes atomically (temp file + rename in the same
//! directory). It re-renders the whole file from the model, so key order and
//! formatting are canonical; the values a developer edited are preserved,
//! because they belong to entries.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use crate::{
    config::valid_identifier,
    diagnostics::{Diagnostic, Diagnostics, Span},
};

/// The file name, in the project root (the directory that holds `mint.config`).
pub const MAPPING_FILE_NAME: &str = "mint-packages.json";

/// The `source` value of entries the developer wrote by hand.
pub const MANUAL_SOURCE: &str = "manual";

/// Where the package runs. The same two words plugins use; a manager's dev
/// realm is the `dev` flag, not a realm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Realm {
    Shared,
    Server,
}

impl Realm {
    pub fn as_str(self) -> &'static str {
        match self {
            Realm::Shared => "shared",
            Realm::Server => "server",
        }
    }
}

/// Where an entry came from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntrySource {
    Manual,
    /// A package manager Mint supports; the string is the manager's name
    /// (Wally's is `"wally"`).
    Manager(String),
}

impl EntrySource {
    pub fn as_str(&self) -> &str {
        match self {
            EntrySource::Manual => MANUAL_SOURCE,
            EntrySource::Manager(name) => name,
        }
    }
}

/// One entry of the mapping file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageEntry {
    /// The key used in `.mint` code.
    pub alias: String,
    /// The module the generated `require` targets, relative to the project
    /// root.
    pub path: String,
    pub source: EntrySource,
    /// The dependency key in the manager's manifest (Wally: the dependency
    /// table key). `None` for manual entries.
    pub from: Option<String>,
    pub realm: Realm,
    pub dev: bool,
}

impl PackageEntry {
    /// The canonical JSON object for this entry, in the canonical key order.
    fn to_json_object(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut object = serde_json::Map::new();
        object.insert("$path".into(), serde_json::Value::String(self.path.clone()));
        if self.dev {
            object.insert("dev".into(), serde_json::Value::Bool(true));
        }
        if let Some(from) = &self.from {
            object.insert("from".into(), serde_json::Value::String(from.clone()));
        }
        object.insert(
            "realm".into(),
            serde_json::Value::String(self.realm.as_str().into()),
        );
        object.insert(
            "source".into(),
            serde_json::Value::String(self.source.as_str().into()),
        );
        object
    }
}

/// The parsed mapping file. Iteration order is the alias order (sorted).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mapping {
    pub entries: BTreeMap<String, PackageEntry>,
}

impl Mapping {
    /// Read and validate `<root>/mint-packages.json`.
    ///
    /// `Ok(None)` when the file does not exist (a missing file is not an
    /// error; commands that need it say so in one line naming
    /// `mint packages sync`). Every problem found is reported; the file is
    /// never silently tolerated.
    pub fn load(root: &Path) -> Result<Option<Mapping>, Diagnostics> {
        let path = root.join(MAPPING_FILE_NAME);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(Diagnostics(vec![Diagnostic::error(
                    "MINT1601",
                    &path,
                    "",
                    Span::new("", 0, 0),
                    format!("mint-packages.json could not be read: {error}"),
                    "",
                )]));
            }
        };
        Mapping::parse(root, &path, &text).map(Some)
    }

    /// Parse and validate the file text, including on-disk `$path` existence
    /// (`MINT1602`). Used by `build`, `check`, `lsp`, and `mint packages`.
    pub fn parse(root: &Path, path: &Path, text: &str) -> Result<Mapping, Diagnostics> {
        Self::parse_inner(root, path, text, true)
    }

    /// Parse and validate the file text for `mint packages sync` (Step 3,
    /// D204): validates JSON syntax, entry schema, duplicate keys, identifier
    /// validity (`MINT1601`), and Roblox service-name clashes (`MINT1603`),
    /// while skipping the on-disk `$path` existence check (`MINT1602`) because
    /// `wally install` has not run yet and missing link files are checked in
    /// Step 7 instead.
    pub fn parse_for_sync(root: &Path, path: &Path, text: &str) -> Result<Mapping, Diagnostics> {
        Self::parse_inner(root, path, text, false)
    }

    fn parse_inner(
        root: &Path,
        path: &Path,
        text: &str,
        check_existence: bool,
    ) -> Result<Mapping, Diagnostics> {
        let mut errors = Diagnostics::default();

        // A located error for invalid JSON: serde_json knows the line.
        let value: serde_json::Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(error) => {
                let offset = line_col_offset(text, error.line(), error.column());
                return Err(Diagnostics(vec![Diagnostic::error(
                    "MINT1601",
                    path,
                    text,
                    Span::new(text, offset, (offset + 1).min(text.len())),
                    format!("mint-packages.json is not valid JSON: {error}"),
                    "",
                )]));
            }
        };

        let Some(object) = value.as_object() else {
            return Err(Diagnostics(vec![Diagnostic::error(
                "MINT1601",
                path,
                text,
                Span::new(text, 0, text.len().min(1)),
                "mint-packages.json must be one JSON object mapping aliases to entries",
                "",
            )]));
        };

        // Duplicate aliases are unrepresentable in serde_json's map (the last
        // one wins), so the raw text is scanned for the root-level keys that
        // occur more than once; both places are named.
        for (alias, offsets) in duplicate_root_keys(text) {
            let places = offsets
                .iter()
                .map(|offset| {
                    let (line, column) = line_col(text, *offset);
                    format!("line {line}, column {column}")
                })
                .collect::<Vec<_>>()
                .join(" and ");
            errors.push(Diagnostic::error(
                "MINT1601",
                path,
                text,
                Span::new(
                    text,
                    offsets[0],
                    (offsets[0] + alias.len() + 2).min(text.len()),
                ),
                format!("alias '{alias}' is mapped twice in mint-packages.json ({places})"),
                "",
            ));
        }

        let mut entries = BTreeMap::new();
        for (alias, value) in object {
            match parse_entry(root, path, text, alias, value) {
                Ok(entry) => {
                    entries.insert(alias.clone(), entry);
                }
                Err(found) => errors.extend(found),
            }
        }

        for (alias, entry) in &entries {
            let offset = find_key_offset(text, alias).unwrap_or(0);
            if !valid_identifier(alias) {
                errors.push(coded_error(
                    "MINT1601",
                    path,
                    text,
                    offset,
                    format!(
                        "'{alias}' is not a valid identifier; it becomes a variable in the generated Luau"
                    ),
                ));
            }
            if crate::sides::is_service(alias) {
                errors.push(coded_error(
                    "MINT1603",
                    path,
                    text,
                    offset,
                    format!("package alias '{alias}' is also a Roblox service name"),
                ));
            }
            if check_existence && !root.join(&entry.path).exists() {
                errors.push(coded_error(
                    "MINT1602",
                    path,
                    text,
                    offset,
                    format!(
                        "the path '{}' of package '{alias}' does not exist",
                        entry.path
                    ),
                ));
            }
        }

        errors.finish().map(|()| Mapping { entries })
    }

    /// Render the canonical form of this mapping.
    pub fn render(&self) -> String {
        let mut root = serde_json::Map::new();
        for (alias, entry) in &self.entries {
            root.insert(
                alias.clone(),
                serde_json::Value::Object(entry.to_json_object()),
            );
        }
        let mut text = serde_json::to_string_pretty(&serde_json::Value::Object(root))
            .unwrap_or_else(|_| String::from("{}"));
        text.push('\n');
        text
    }

    /// Write the mapping atomically (temp file in the same directory, then
    /// rename). The caller decides whether to write at all.
    pub fn write(&self, root: &Path) -> Result<PathBuf, Diagnostics> {
        let path = root.join(MAPPING_FILE_NAME);
        let temp = root.join(format!(".mint-packages.json.tmp-{}", std::process::id()));
        let text = self.render();
        if let Err(error) = std::fs::write(&temp, text) {
            let _ = std::fs::remove_file(&temp);
            return Err(Diagnostics(vec![io_error(
                &path,
                format!("mint-packages.json could not be written: {error}"),
            )]));
        }
        if let Err(error) = std::fs::rename(&temp, &path) {
            let _ = std::fs::remove_file(&temp);
            return Err(Diagnostics(vec![io_error(
                &path,
                format!("mint-packages.json could not be replaced: {error}"),
            )]));
        }
        Ok(path)
    }
}

/// One declaration site of a class, for the alias clash check (plan §2.3).
#[derive(Clone, Debug)]
pub struct ClassNameSite {
    pub name: String,
    pub file: String,
    pub line: usize,
    pub column: usize,
}

/// Every mapping alias that equals a class name is an error naming both
/// places: the mapping file, and the class declaration. `text` is the
/// mapping file's own text (spans point into it).
pub fn validate_class_clash(
    mapping: &Mapping,
    path: &Path,
    text: &str,
    classes: &[ClassNameSite],
) -> Diagnostics {
    let mut errors = Diagnostics::default();
    for alias in mapping.entries.keys() {
        for class in classes {
            if class.name == *alias {
                let offset = find_key_offset(text, alias).unwrap_or(0);
                let mut diagnostic = coded_error(
                    "MINT1604",
                    path,
                    text,
                    offset,
                    format!("package alias '{alias}' is also the class name of '{alias}'"),
                );
                diagnostic.related.push(format!(
                    "{}:{}:{} and {}",
                    class.file,
                    class.line,
                    class.column,
                    path.display()
                ));
                errors.push(diagnostic);
            }
        }
    }
    errors
}

/// The manual entries of the mapping whose `$path` lives inside a folder
/// `wally install` deletes and recreates on every run (`Packages/`,
/// `ServerPackages/`, `DevPackages/`) — the MINT1608 case, as `(alias,
/// $path)` pairs in mapping order. Wally-source entries are exempt —
/// `mint packages sync` writes `Packages/<alias>.lua` itself. `mint
/// packages sync` consults this before it runs `wally install` (the
/// data-loss guard): if these is non-empty, the install is not run without
/// an explicit yes at a terminal.
pub fn manual_wally_folder_entries(mapping: &Mapping) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for (alias, entry) in &mapping.entries {
        if entry.source != EntrySource::Manual {
            continue;
        }
        let Some(folder) = entry
            .path
            .split(['/', '\\'])
            .find(|part| !part.is_empty() && *part != ".")
        else {
            continue;
        };
        if !crate::packages::folders::WALLY_MANAGED_DIRS.contains(&folder) {
            continue;
        }
        entries.push((alias.clone(), entry.path.clone()));
    }
    entries
}

/// The MINT1608 warnings (D195): `manual` entries of the mapping whose
/// `$path` lives inside a folder `wally install` deletes and recreates on
/// every run (`Packages/`, `ServerPackages/`, `DevPackages/`). A warning,
/// never an error: the file still loads, the build proceeds and the sync
/// still runs. Wally-source entries are exempt — `mint packages sync`
/// writes `Packages/<alias>.lua` itself. When the project has no
/// `wally.toml` the warning says the risk applies only if Wally is ever
/// run there.
pub fn manual_wally_folder_warnings(
    root: &Path,
    path: &Path,
    text: &str,
    mapping: &Mapping,
) -> Vec<Diagnostic> {
    let wally_manifest = root.join("wally.toml").is_file();
    let mut warnings = Vec::new();
    for (alias, path_value) in manual_wally_folder_entries(mapping) {
        let folder = path_value
            .split(['/', '\\'])
            .find(|part| !part.is_empty() && *part != ".")
            .unwrap_or("")
            .to_owned();
        let offset = find_key_offset(text, &alias).unwrap_or(0);
        let message = if wally_manifest {
            format!(
                "package '{alias}' is a manual entry whose $path '{path_value}' is inside '{folder}/'; Wally deletes that folder's contents when `wally install` runs, so the package may be lost"
            )
        } else {
            format!(
                "package '{alias}' is a manual entry whose $path '{path_value}' is inside '{folder}/'; this project has no wally.toml, so the risk applies only if Wally is ever run here"
            )
        };
        let mut diagnostic = Diagnostic::error(
            "MINT1608",
            path,
            text,
            Span::new(text, offset, (offset + 1).min(text.len())),
            message,
            "",
        )
        .warning();
        diagnostic
            .notes
            .push("move the package to ManualPackages/ and update its $path".to_owned());
        warnings.push(diagnostic);
    }
    warnings
}

/// The known keys of one entry, for the error message.
const ENTRY_KEYS: [&str; 5] = ["$path", "dev", "from", "realm", "source"];

fn io_error(path: &Path, message: String) -> Diagnostic {
    Diagnostic::error("MINT1601", path, "", Span::new("", 0, 0), message, "")
}

fn coded_error(
    code: &'static str,
    path: &Path,
    text: &str,
    offset: usize,
    message: String,
) -> Diagnostic {
    Diagnostic::error(
        code,
        path,
        text,
        Span::new(text, offset, (offset + 1).min(text.len())),
        message,
        "",
    )
}

fn invalid_error(path: &Path, text: &str, offset: usize, message: String) -> Diagnostic {
    coded_error("MINT1601", path, text, offset, message)
}

fn parse_entry(
    root: &Path,
    path: &Path,
    text: &str,
    alias: &str,
    value: &serde_json::Value,
) -> Result<PackageEntry, Diagnostics> {
    let mut errors = Diagnostics::default();
    let offset = find_key_offset(text, alias).unwrap_or(0);

    let Some(object) = value.as_object() else {
        return Err(Diagnostics(vec![invalid_error(
            path,
            text,
            offset,
            format!("the entry for '{alias}' must be a JSON object"),
        )]));
    };

    for key in object.keys() {
        if !ENTRY_KEYS.contains(&key.as_str()) {
            let key_offset = find_key_offset(text, key).unwrap_or(offset);
            errors.push(invalid_error(
                path,
                text,
                key_offset,
                format!(
                    "unknown key '{key}' in the entry for '{alias}' (known keys: {})",
                    ENTRY_KEYS.join(", ")
                ),
            ));
        }
    }

    let dollar_path = match object.get("$path") {
        None => {
            errors.push(invalid_error(
                path,
                text,
                offset,
                format!("the entry for '{alias}' has no $path"),
            ));
            String::new()
        }
        Some(value) => match value.as_str() {
            Some(path_text) => {
                if let Err(message) = check_path(root, path_text) {
                    errors.push(invalid_error(path, text, offset, message));
                }
                path_text.to_owned()
            }
            None => {
                errors.push(invalid_error(
                    path,
                    text,
                    offset,
                    format!("the $path of '{alias}' must be a string"),
                ));
                String::new()
            }
        },
    };

    let source = match object.get("source") {
        None => {
            errors.push(invalid_error(
                path,
                text,
                offset,
                format!("the entry for '{alias}' has no source (\"manual\" or a package manager)"),
            ));
            EntrySource::Manual
        }
        Some(value) => match value.as_str() {
            Some(MANUAL_SOURCE) => EntrySource::Manual,
            Some(name) => EntrySource::Manager(name.to_owned()),
            None => {
                errors.push(invalid_error(
                    path,
                    text,
                    offset,
                    format!("the source of '{alias}' must be a string"),
                ));
                EntrySource::Manual
            }
        },
    };

    let from = match object.get("from") {
        None => match &source {
            EntrySource::Manager(_) => {
                errors.push(invalid_error(
                    path,
                    text,
                    offset,
                    format!(
                        "the entry for '{alias}' has no from; a manager entry records the dependency key it came from"
                    ),
                ));
                None
            }
            EntrySource::Manual => None,
        },
        Some(value) => match value.as_str() {
            Some(from) => {
                if source == EntrySource::Manual {
                    errors.push(invalid_error(
                        path,
                        text,
                        offset,
                        format!(
                            "the entry for '{alias}' is manual and must not have a from (from records the dependency key in the manager's manifest)"
                        ),
                    ));
                }
                Some(from.to_owned())
            }
            None => {
                errors.push(invalid_error(
                    path,
                    text,
                    offset,
                    format!("the from of '{alias}' must be a string"),
                ));
                None
            }
        },
    };

    let realm = match object.get("realm") {
        None => Realm::Shared,
        Some(value) => match value.as_str() {
            Some("shared") => Realm::Shared,
            Some("server") => Realm::Server,
            Some(other) => {
                errors.push(invalid_error(
                    path,
                    text,
                    offset,
                    format!(
                        "the realm of '{alias}' must be \"shared\" or \"server\", not {other:?}"
                    ),
                ));
                Realm::Shared
            }
            None => {
                errors.push(invalid_error(
                    path,
                    text,
                    offset,
                    format!("the realm of '{alias}' must be a string"),
                ));
                Realm::Shared
            }
        },
    };

    let dev = match object.get("dev") {
        None => false,
        Some(value) => match value.as_bool() {
            Some(dev) => {
                if dev && source == EntrySource::Manual {
                    errors.push(invalid_error(
                        path,
                        text,
                        offset,
                        format!(
                            "the entry for '{alias}' is manual and must not have dev: true (dev marks a manager's development dependencies)"
                        ),
                    ));
                }
                dev
            }
            None => {
                errors.push(invalid_error(
                    path,
                    text,
                    offset,
                    format!("the dev of '{alias}' must be true or false"),
                ));
                false
            }
        },
    };

    errors.finish().map(|()| PackageEntry {
        alias: alias.to_owned(),
        path: dollar_path,
        source,
        from,
        realm,
        dev,
    })
}

/// A `$path` must be relative, must not escape the project root, and must be
/// non-empty. Existence is a separate check (MINT1602).
fn check_path(root: &Path, path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("the $path must not be empty".to_owned());
    }
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return Err(format!(
            "the $path '{path}' is absolute; it must be relative to the project root"
        ));
    }
    let mut normalised = PathBuf::new();
    for component in candidate.components() {
        match component {
            std::path::Component::Normal(part) => normalised.push(part),
            std::path::Component::CurDir => {}
            _ => {
                return Err(format!(
                    "the $path '{path}' leaves the project root; it must stay inside it"
                ));
            }
        }
    }
    let _ = root;
    Ok(())
}

/// The (line, column) serde_json reports for a parse error, one-based.
fn line_col_offset(text: &str, line: usize, column: usize) -> usize {
    let target_line = line.max(1);
    let mut offset = 0usize;
    for (index, line_text) in text.split_inclusive('\n').enumerate() {
        if index + 1 == target_line {
            let column = column.saturating_sub(1);
            return offset
                + line_text
                    .char_indices()
                    .nth(column)
                    .map(|(index, _)| index)
                    .unwrap_or(line_text.len());
        }
        offset += line_text.len();
    }
    text.len()
}

/// One-based (line, column) of a byte offset.
fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(text.len());
    let prefix = &text[..offset];
    let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
    let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

/// Find the byte offset of a JSON key's opening quote, depth-agnostic, first
/// match wins. Values are never followed by `:`, so only keys match.
fn find_key_offset(text: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while let Some(at) = text[index..].find(&needle) {
        let at = index + at;
        let mut cursor = at + needle.len();
        while cursor < bytes.len() && matches!(bytes[cursor], b' ' | b'\t' | b'\n' | b'\r') {
            cursor += 1;
        }
        if bytes.get(cursor) == Some(&b':') {
            return Some(at);
        }
        index = at + needle.len();
    }
    None
}

/// The aliases that occur as root-level keys more than once, with the byte
/// offset of every occurrence. JSON objects cannot hold duplicate keys, so
/// serde_json would report only the last one; the raw text is scanned so both
/// places can be named.
fn duplicate_root_keys(text: &str) -> Vec<(String, Vec<usize>)> {
    let mut keys: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let bytes = text.as_bytes();
    let mut index = 0usize;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut string_start = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
                let mut cursor = index + 1;
                while cursor < bytes.len() && matches!(bytes[cursor], b' ' | b'\t' | b'\n' | b'\r')
                {
                    cursor += 1;
                }
                if bytes.get(cursor) == Some(&b':') && depth == 1 {
                    let raw = &text[string_start..=index];
                    let key: String = serde_json::from_str(raw).unwrap_or_else(|_| raw.to_owned());
                    keys.entry(key).or_default().push(string_start);
                }
            }
            index += 1;
            continue;
        }
        match byte {
            b'"' => {
                in_string = true;
                string_start = index;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = (depth - 1).max(0),
            _ => {}
        }
        index += 1;
    }
    keys.into_iter()
        .filter(|(_, offsets)| offsets.len() > 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_root(name: &str) -> PathBuf {
        let root = crate::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!("mint-mapping-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn wally_tree(root: &Path) {
        fs::create_dir_all(root.join("Packages")).unwrap();
        fs::write(root.join("Packages/Promise.lua"), "return require(nil)\n").unwrap();
    }

    const VALID: &str = "{\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"from\": \"Promise\",\n    \"realm\": \"shared\",\n    \"source\": \"wally\"\n  }\n}\n";

    #[test]
    fn a_valid_file_loads() {
        let root = temp_root("valid");
        wally_tree(&root);
        fs::write(root.join(MAPPING_FILE_NAME), VALID).unwrap();
        let mapping = Mapping::load(&root).unwrap().unwrap();
        let entry = &mapping.entries["Promise"];
        assert_eq!(entry.path, "Packages/Promise.lua");
        assert_eq!(entry.from.as_deref(), Some("Promise"));
        assert_eq!(entry.realm, Realm::Shared);
        assert!(!entry.dev);
        assert_eq!(entry.source, EntrySource::Manager("wally".into()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_missing_file_is_none_not_an_error() {
        let root = temp_root("missing");
        assert!(Mapping::load(&root).unwrap().is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn invalid_json_is_a_located_error() {
        let root = temp_root("invalid");
        wally_tree(&root);
        let errors = Mapping::parse(
            &root,
            Path::new("mint-packages.json"),
            "{\n  \"Promise\": }\n",
        )
        .unwrap_err();
        let diagnostic = &errors.0[0];
        assert_eq!(diagnostic.code, "MINT1601");
        assert_eq!(diagnostic.span.line, 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_duplicate_alias_names_both_lines() {
        let root = temp_root("duplicate");
        wally_tree(&root);
        let text = "{\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"source\": \"wally\",\n    \"from\": \"Promise\"\n  },\n  \"FastSpawn\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"source\": \"wally\",\n    \"from\": \"FastSpawn\"\n  },\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"source\": \"wally\",\n    \"from\": \"Promise\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        let diagnostic = errors
            .0
            .iter()
            .find(|d| d.message.contains("mapped twice"))
            .unwrap_or_else(|| panic!("{errors:?}"));
        assert_eq!(diagnostic.code, "MINT1601");
        assert!(
            diagnostic.message.contains("line 2"),
            "{}",
            diagnostic.message
        );
        assert!(
            diagnostic.message.contains("line 12"),
            "{}",
            diagnostic.message
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_unknown_key_is_named() {
        let root = temp_root("unknown-key");
        wally_tree(&root);
        let text = "{\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"source\": \"wally\",\n    \"from\": \"Promise\",\n    \"realm2\": \"shared\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        assert!(
            errors.0.iter().any(|d| d.message.contains("'realm2'")),
            "{errors:?}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_missing_path_on_disk_is_probable_not_definite() {
        let root = temp_root("missing-path");
        fs::create_dir_all(root.join("Packages")).unwrap();
        let text = "{\n  \"Promise\": {\n    \"$path\": \"Packages/Absent.lua\",\n    \"source\": \"wally\",\n    \"from\": \"Promise\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        let diagnostic = errors
            .0
            .iter()
            .find(|d| d.code == "MINT1602")
            .unwrap_or_else(|| panic!("{errors:?}"));
        assert_eq!(diagnostic.certainty, crate::catalog::Certainty::Probable);
        assert!(diagnostic.fix.is_empty());
        assert!(diagnostic.causes.len() >= 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_manual_entry_inside_each_wally_folder_warns_and_the_file_still_loads() {
        for folder in [
            crate::packages::folders::PACKAGES_DIR,
            crate::packages::folders::SERVER_PACKAGES_DIR,
            crate::packages::folders::DEV_PACKAGES_DIR,
        ] {
            let root = temp_root(&format!("manual-in-{folder}"));
            fs::create_dir_all(root.join(folder)).unwrap();
            fs::write(root.join(folder).join("Greeter.lua"), "return nil\n").unwrap();
            // No wally.toml on purpose: the message says the risk applies
            // only if Wally is ever run here.
            let text = format!(
                "{{\n  \"Greeter\": {{\n    \"$path\": \"{folder}/Greeter.lua\",\n    \"source\": \"manual\"\n  }}\n}}\n"
            );
            let mapping = Mapping::parse(&root, Path::new("mint-packages.json"), &text)
                .unwrap_or_else(|errors| panic!("{folder}: {errors:?}"));
            let warnings = manual_wally_folder_warnings(
                &root,
                Path::new("mint-packages.json"),
                &text,
                &mapping,
            );
            assert_eq!(warnings.len(), 1, "{folder}: {warnings:?}");
            let warning = &warnings[0];
            assert_eq!(warning.code, "MINT1608");
            assert_eq!(warning.severity, crate::diagnostics::Severity::Warning);
            assert!(warning.obeys_honesty_rule(), "{warning:?}");
            assert!(warning.message.contains(folder), "{warning:?}");
            assert!(
                warning.message.contains("only if Wally is ever run here"),
                "{warning:?}"
            );
            assert_eq!(
                warning.notes.first().map(String::as_str),
                Some("move the package to ManualPackages/ and update its $path")
            );
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn a_manual_entry_with_a_wally_manifest_names_the_delete_behaviour() {
        let root = temp_root("manual-with-wally");
        fs::create_dir_all(root.join("Packages")).unwrap();
        fs::write(root.join("Packages/Greeter.lua"), "return nil\n").unwrap();
        fs::write(root.join("wally.toml"), "[package]\nname = \"a/b\"\n").unwrap();
        let text = "{\n  \"Greeter\": {\n    \"$path\": \"Packages/Greeter.lua\",\n    \"source\": \"manual\"\n  }\n}\n";
        let mapping = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap();
        let warnings =
            manual_wally_folder_warnings(&root, Path::new("mint-packages.json"), text, &mapping);
        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0]
                .message
                .contains("deletes that folder's contents"),
            "{:?}",
            warnings[0].message
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_wally_source_entry_inside_a_wally_folder_never_warns() {
        let root = temp_root("wally-exempt");
        fs::create_dir_all(root.join("Packages")).unwrap();
        fs::write(root.join("Packages/Promise.lua"), "return nil\n").unwrap();
        let text = "{\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"from\": \"Promise\",\n    \"realm\": \"shared\",\n    \"source\": \"wally\"\n  }\n}\n";
        let mapping = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap();
        let warnings =
            manual_wally_folder_warnings(&root, Path::new("mint-packages.json"), text, &mapping);
        assert!(warnings.is_empty(), "{warnings:?}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_manual_entry_in_manual_packages_or_elsewhere_never_warns() {
        let root = temp_root("manual-fine");
        fs::create_dir_all(root.join("ManualPackages")).unwrap();
        fs::create_dir_all(root.join("lib")).unwrap();
        fs::write(root.join("ManualPackages/Greeter.luau"), "return nil\n").unwrap();
        fs::write(root.join("lib/FastSpawn.luau"), "return nil\n").unwrap();
        let text = "{\n  \"FastSpawn\": {\n    \"$path\": \"lib/FastSpawn.luau\",\n    \"source\": \"manual\"\n  },\n  \"Greeter\": {\n    \"$path\": \"./ManualPackages/Greeter.luau\",\n    \"source\": \"manual\"\n  }\n}\n";
        let mapping = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap();
        let warnings =
            manual_wally_folder_warnings(&root, Path::new("mint-packages.json"), text, &mapping);
        assert!(warnings.is_empty(), "{warnings:?}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_alias_that_is_a_service_name_is_rejected() {
        let root = temp_root("service-clash");
        fs::create_dir_all(root.join("Packages")).unwrap();
        fs::write(root.join("Packages/Players.lua"), "return nil\n").unwrap();
        let text = "{\n  \"Players\": {\n    \"$path\": \"Packages/Players.lua\",\n    \"source\": \"wally\",\n    \"from\": \"Players\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        assert!(errors.0.iter().any(|d| d.code == "MINT1603"), "{errors:?}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_alias_that_is_not_an_identifier_is_rejected() {
        let root = temp_root("bad-identifier");
        fs::create_dir_all(root.join("Packages")).unwrap();
        fs::write(root.join("Packages/My Pkg.lua"), "return nil\n").unwrap();
        let text = "{\n  \"My Pkg\": {\n    \"$path\": \"Packages/My Pkg.lua\",\n    \"source\": \"manual\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        assert!(errors.0.iter().any(|d| d.code == "MINT1601"), "{errors:?}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_manual_entry_with_from_or_dev_is_rejected() {
        let root = temp_root("manual-keys");
        fs::create_dir_all(root.join("lib")).unwrap();
        fs::write(root.join("lib/Greeter.luau"), "return {}\n").unwrap();
        let text = "{\n  \"Greeter\": {\n    \"$path\": \"lib/Greeter.luau\",\n    \"source\": \"manual\",\n    \"from\": \"Greeter\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        assert!(
            errors.0.iter().any(|d| d.message.contains("is manual")),
            "{errors:?}"
        );
        let text = "{\n  \"Greeter\": {\n    \"$path\": \"lib/Greeter.luau\",\n    \"source\": \"manual\",\n    \"dev\": true\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        assert!(
            errors.0.iter().any(|d| d.message.contains("is manual")),
            "{errors:?}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_manager_entry_without_from_is_rejected() {
        let root = temp_root("manager-no-from");
        wally_tree(&root);
        let text = "{\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"source\": \"wally\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        assert!(
            errors.0.iter().any(|d| d.message.contains("no from")),
            "{errors:?}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_unknown_realm_is_rejected() {
        let root = temp_root("realm");
        wally_tree(&root);
        let text = "{\n  \"Promise\": {\n    \"$path\": \"Packages/Promise.lua\",\n    \"source\": \"wally\",\n    \"from\": \"Promise\",\n    \"realm\": \"client\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        assert!(
            errors.0.iter().any(|d| d.message.contains("\"client\"")),
            "{errors:?}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_path_that_escapes_the_project_root_is_rejected() {
        let root = temp_root("escape");
        wally_tree(&root);
        let text = "{\n  \"Promise\": {\n    \"$path\": \"../outside/Promise.lua\",\n    \"source\": \"wally\",\n    \"from\": \"Promise\"\n  }\n}\n";
        let errors = Mapping::parse(&root, Path::new("mint-packages.json"), text).unwrap_err();
        assert!(
            errors
                .0
                .iter()
                .any(|d| d.message.contains("leaves the project root")),
            "{errors:?}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn render_is_canonical_and_round_trips() {
        let root = temp_root("render");
        wally_tree(&root);
        let mapping = Mapping::parse(&root, Path::new("mint-packages.json"), VALID).unwrap();
        let rendered = mapping.render();
        assert!(rendered.ends_with('\n'));
        // Sorted keys: $path, dev, from, realm, source — and aliases sorted.
        assert!(rendered.find("$path").unwrap() < rendered.find("from").unwrap());
        assert!(rendered.find("from").unwrap() < rendered.find("realm").unwrap());
        assert!(rendered.find("realm").unwrap() < rendered.find("source").unwrap());
        let reparsed = Mapping::parse(&root, Path::new("mint-packages.json"), &rendered).unwrap();
        assert_eq!(mapping, reparsed);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_writer_writes_atomically() {
        let root = temp_root("write");
        wally_tree(&root);
        let mapping = Mapping::parse(&root, Path::new("mint-packages.json"), VALID).unwrap();
        mapping.write(&root).unwrap();
        assert!(root.join(MAPPING_FILE_NAME).is_file());
        assert!(!root.join(".mint-packages.json.tmp-1").exists());
        let bytes = fs::read_to_string(root.join(MAPPING_FILE_NAME)).unwrap();
        assert!(bytes.ends_with('\n'));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_class_clash_names_both_places() {
        let root = temp_root("class-clash");
        wally_tree(&root);
        let mapping = Mapping::parse(&root, Path::new("mint-packages.json"), VALID).unwrap();
        let classes = [ClassNameSite {
            name: "Promise".to_owned(),
            file: "src/Promise.mint".to_owned(),
            line: 2,
            column: 1,
        }];
        let errors =
            validate_class_clash(&mapping, Path::new("mint-packages.json"), VALID, &classes);
        let diagnostic = &errors.0[0];
        assert_eq!(diagnostic.code, "MINT1604");
        assert!(
            diagnostic.related[0].contains("src/Promise.mint:2:1"),
            "{diagnostic:?}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parse_for_sync_skips_mint1602_while_keeping_mint1601_and_mint1603() {
        let root = temp_root("parse-for-sync");
        // No Packages/ directory on disk: `parse` reports MINT1602, whereas
        // `parse_for_sync` succeeds so sync can merge before `wally install`.
        let err = Mapping::parse(&root, Path::new("mint-packages.json"), VALID).unwrap_err();
        assert!(err.0.iter().any(|d| d.code == "MINT1602"), "{err:?}");

        let ok = Mapping::parse_for_sync(&root, Path::new("mint-packages.json"), VALID)
            .expect("parse_for_sync allows missing link paths");
        assert!(ok.entries.contains_key("Promise"));

        // Invalid JSON and service clashes still fail under `parse_for_sync`.
        let bad_json =
            Mapping::parse_for_sync(&root, Path::new("mint-packages.json"), "{ bad").unwrap_err();
        assert_eq!(bad_json.0[0].code, "MINT1601");

        let service_clash = Mapping::parse_for_sync(
            &root,
            Path::new("mint-packages.json"),
            "{\"Players\":{\"$path\":\"Packages/Players.lua\",\"from\":\"Players\",\"source\":\"wally\"}}\n",
        )
        .unwrap_err();
        assert!(service_clash.0.iter().any(|d| d.code == "MINT1603"));

        fs::remove_dir_all(root).unwrap();
    }
}
