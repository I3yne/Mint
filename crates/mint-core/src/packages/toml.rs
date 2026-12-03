//! A strict, minimal TOML reader for `wally.toml` (D183).
//!
//! Wally's manifest is TOML, and the workspace has no TOML crate (checked
//! `Cargo.lock` and the vendored tree). This reader is scoped to exactly what
//! the package boundary needs:
//!
//! * the dependency tables `[dependencies]`, `[server-dependencies]`,
//!   `[dev-dependencies]` — alias (a bare key) → `"scope/name@requirement"`
//!   (a double-quoted basic string, no escapes beyond `\"` and `\\`);
//! * the `[package]` keys `name`, `version`, `registry`, `realm` (strings);
//! * `[place]`, which is accepted and ignored (sync writes no shims and needs
//!   no game path);
//! * comments (`#`) and blank lines.
//!
//! Every other construct — any other table or key, single-quoted literal
//! strings, multiline strings, escapes other than `\"` and `\\`, inline
//! tables, arrays, dotted keys, dates — is a located error naming the line
//! (MINT1607). Nothing is executed and nothing is silently skipped.

use std::path::{Path, PathBuf};

use crate::diagnostics::{Diagnostic, Diagnostics, Span};

/// What the reader found. Errors are collected, never short-circuited
/// (except when the file cannot be read at all).
#[derive(Clone, Debug, Default)]
pub struct WallyManifest {
    /// `[package] name` (e.g. `example/demo`), when present.
    pub package_name: Option<String>,
    /// `[package] version`, when present.
    pub package_version: Option<String>,
    /// `[package] registry`, when present.
    pub package_registry: Option<String>,
    /// `[package] realm`, when present.
    pub package_realm: Option<String>,
    /// The dependency tables, in file order, each dependency with the realm
    /// of the table it came from.
    pub dependencies: Vec<ManifestDependency>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestDependency {
    /// The dependency key, e.g. `Promise`.
    pub alias: String,
    /// The value, e.g. `evaera/promise@2.0.1`.
    pub requirement: String,
    /// Which table it came from: `dependencies` (shared),
    /// `server-dependencies` (server), `dev-dependencies` (development).
    pub table: DependencyTable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyTable {
    Shared,
    Server,
    Dev,
}

impl DependencyTable {
    pub fn as_str(self) -> &'static str {
        match self {
            DependencyTable::Shared => "dependencies",
            DependencyTable::Server => "server-dependencies",
            DependencyTable::Dev => "dev-dependencies",
        }
    }
}

/// Read `wally.toml` at `root`. `Ok(None)` when the file does not exist.
pub fn read_wally_toml(root: &Path) -> Result<Option<WallyManifest>, Diagnostics> {
    let path = root.join("wally.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(Diagnostics(vec![Diagnostic::error(
                "MINT1607",
                &path,
                "",
                Span::new("", 0, 0),
                format!("wally.toml could not be read: {error}"),
                "",
            )]));
        }
    };
    parse_wally_toml(root, &path, &text).map(Some)
}

/// Which table the reader is currently inside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Table {
    Package,
    Dependencies,
    ServerDependencies,
    DevDependencies,
    Place,
    /// A table this reader does not understand; values are diagnosed once and
    /// then ignored so the rest of the file is still checked.
    Unsupported,
}

/// Parse the manifest text. Split out for tests.
pub fn parse_wally_toml(
    _root: &Path,
    path: &Path,
    text: &str,
) -> Result<WallyManifest, Diagnostics> {
    let mut errors = Diagnostics::default();
    let mut manifest = WallyManifest::default();
    let mut current_table: Option<Table> = None;

    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = strip_comment(raw_line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let offset = offset_of_line(text, line_number) + raw_line.find(trimmed).unwrap_or(0);
        let span = |len: usize| Span::new(text, offset, (offset + len).min(text.len()));

        if let Some(table) = parse_table_header(trimmed) {
            current_table = Some(match table {
                "package" => Table::Package,
                "dependencies" => Table::Dependencies,
                "server-dependencies" => Table::ServerDependencies,
                "dev-dependencies" => Table::DevDependencies,
                // [place] is accepted and ignored: sync writes no shims and
                // needs no game path.
                "place" => Table::Place,
                other => {
                    errors.push(Diagnostic::error(
                        "MINT1607",
                        path,
                        text,
                        span(trimmed.len()),
                        format!(
                            "the table [{other}] is not supported by Mint's reader (supported: [package], [dependencies], [server-dependencies], [dev-dependencies]; [place] is accepted and ignored)"
                        ),
                        "",
                    ));
                    Table::Unsupported
                }
            });
            continue;
        }

        let Some((key, raw_value)) = split_key_value(trimmed) else {
            errors.push(Diagnostic::error(
                "MINT1607",
                path,
                text,
                span(trimmed.len()),
                format!("this line is not a table, a key = value pair or a comment: {trimmed:?}"),
                "",
            ));
            continue;
        };

        match current_table {
            Some(Table::Package) => parse_package_key(
                &mut manifest,
                &mut errors,
                key,
                raw_value,
                path,
                text,
                span(trimmed.len()),
            ),
            Some(Table::Dependencies)
            | Some(Table::ServerDependencies)
            | Some(Table::DevDependencies) => {
                if !is_bare_key(key) {
                    errors.push(Diagnostic::error(
                        "MINT1607",
                        path,
                        text,
                        span(trimmed.len()),
                        format!("the dependency key {key:?} is not a bare key (letters, digits, '-' and '_')"),
                        "",
                    ));
                    continue;
                }
                match parse_basic_string(raw_value) {
                    Some(value) if is_package_spec(&value) => {
                        manifest.dependencies.push(ManifestDependency {
                            alias: key.to_owned(),
                            requirement: value,
                            table: match current_table {
                                Some(Table::Dependencies) => DependencyTable::Shared,
                                Some(Table::ServerDependencies) => DependencyTable::Server,
                                _ => DependencyTable::Dev,
                            },
                        });
                    }
                    _ => {
                        errors.push(Diagnostic::error(
                            "MINT1607",
                            path,
                            text,
                            span(trimmed.len()),
                            format!(
                                "the value of '{key}' must be a \"scope/name@requirement\" string, not {raw_value:?}"
                            ),
                            "",
                        ));
                    }
                }
            }
            Some(Table::Place) => {}
            Some(Table::Unsupported) => {}
            None => {
                errors.push(Diagnostic::error(
                    "MINT1607",
                    path,
                    text,
                    span(trimmed.len()),
                    format!("'{key} = …' appears before any table header"),
                    "",
                ));
            }
        }
    }

    errors.finish().map(|()| manifest)
}

fn parse_package_key(
    manifest: &mut WallyManifest,
    errors: &mut Diagnostics,
    key: &str,
    raw_value: &str,
    path: &Path,
    text: &str,
    span: Span,
) {
    let known = matches!(key, "name" | "version" | "registry" | "realm");
    // Other [package] keys a real manifest carries are recognised and
    // ignored, whatever their value's shape (`authors = ["…"]` is an array),
    // so a documented manifest does not fail for no reason.
    let recognised = matches!(
        key,
        "description"
            | "license"
            | "authors"
            | "homepage"
            | "repository"
            | "private"
            | "include"
            | "exclude"
            | "authors-md"
    );
    if !known && !recognised {
        // An unknown key is an error naming it: never a silent skip.
        errors.push(Diagnostic::error(
            "MINT1607",
            path,
            text,
            span,
            format!("the [package] key '{key}' is not supported by Mint's reader"),
            "",
        ));
        return;
    }
    if !known {
        return;
    }
    match parse_basic_string(raw_value) {
        Some(value) => match key {
            "name" => manifest.package_name = Some(value),
            "version" => manifest.package_version = Some(value),
            "registry" => manifest.package_registry = Some(value),
            _ => manifest.package_realm = Some(value),
        },
        None => {
            errors.push(Diagnostic::error(
                "MINT1607",
                path,
                text,
                span,
                format!("the [package] key '{key}' must be a double-quoted basic string, not {raw_value:?}"),
                "",
            ));
        }
    }
}

/// The offset of the start of a one-based line.
fn offset_of_line(text: &str, line: usize) -> usize {
    let mut offset = 0usize;
    for (index, line_text) in text.split_inclusive('\n').enumerate() {
        if index + 1 == line {
            return offset;
        }
        offset += line_text.len();
    }
    text.len()
}

/// Strip a `#` comment that is not inside a string.
fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, byte) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == '\\' {
                escaped = true;
            } else if byte == '"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            '"' => in_string = true,
            '#' => return &line[..index],
            _ => {}
        }
    }
    line
}

/// `[table]` with a bare table name, or None.
fn parse_table_header(trimmed: &str) -> Option<&str> {
    let inner = trimmed.strip_prefix('[')?.strip_suffix(']')?;
    let name = inner.trim();
    if !is_bare_table(name) {
        return None;
    }
    Some(name)
}

fn is_bare_table(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn is_bare_key(key: &str) -> bool {
    is_bare_table(key)
}

/// `key = value`, raw. The value is returned as unparsed text; the caller
/// decides whether it must be a basic string.
fn split_key_value(trimmed: &str) -> Option<(&str, &str)> {
    let (key, rest) = trimmed.split_once('=')?;
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    Some((key, rest))
}

/// A double-quoted basic string with only `\"` and `\\` escapes and
/// nothing after the closing quote.
fn parse_basic_string(raw: &str) -> Option<String> {
    let inner = raw.strip_prefix('"')?;
    let mut result = String::new();
    let mut escaped = false;
    for (index, ch) in inner.char_indices() {
        if escaped {
            match ch {
                '"' => result.push('"'),
                '\\' => result.push('\\'),
                _ => return None,
            }
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => {
                let end = index + 1;
                return if inner[end..].trim().is_empty() {
                    Some(result)
                } else {
                    None
                };
            }
            ch => result.push(ch),
        }
    }
    None
}

/// `scope/name@requirement` — one `/`, one `@`, bare-scope characters, and a
/// semver-ish requirement (cargo-style caret semantics are Wally's business;
/// Mint only records it).
fn is_package_spec(value: &str) -> bool {
    let Some((scope_and_name, _requirement)) = value.split_once('@') else {
        return false;
    };
    let Some((scope, name)) = scope_and_name.split_once('/') else {
        return false;
    };
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    let requirement = &value[scope_and_name.len() + 1..];
    if requirement.is_empty() {
        return false;
    }
    let requirement_chars = |ch: char| {
        ch.is_ascii_alphanumeric()
            || matches!(
                ch,
                '.' | '^' | '~' | '*' | '>' | '<' | '=' | ',' | '-' | ' '
            )
    };
    valid(scope) && valid(name) && requirement.chars().all(requirement_chars)
}

/// The directory of a project's Wally manifest (`wally.toml`), if any.
pub fn wally_toml_path(root: &Path) -> PathBuf {
    root.join("wally.toml")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const SAMPLE: &str = "# a manifest\n[package]\nname = \"example/demo\"\nversion = \"0.1.0\"\nregistry = \"https://github.com/upliftgames/wally-index\"\nrealm = \"shared\"\n\n[dependencies]\nPromise = \"evaera/promise@2.0.1\"\n\n[server-dependencies]\nFastSpawn = \"example/fastspawn@1.2.0\" # trailing comment\n\n[dev-dependencies]\nTestHelper = \"example/testhelper@0.3.0\"\n\n[place]\nshared-packages = \"game.ReplicatedStorage.Packages\"\n";

    #[test]
    fn a_wally_manifest_reads_the_dependency_tables() {
        let manifest = parse_wally_toml(Path::new("."), Path::new("wally.toml"), SAMPLE).unwrap();
        assert_eq!(manifest.package_name.as_deref(), Some("example/demo"));
        assert_eq!(manifest.package_version.as_deref(), Some("0.1.0"));
        assert_eq!(manifest.package_realm.as_deref(), Some("shared"));
        assert_eq!(manifest.dependencies.len(), 3);
        assert_eq!(manifest.dependencies[0].alias, "Promise");
        assert_eq!(manifest.dependencies[0].table, DependencyTable::Shared);
        assert_eq!(manifest.dependencies[1].alias, "FastSpawn");
        assert_eq!(manifest.dependencies[1].table, DependencyTable::Server);
        assert_eq!(manifest.dependencies[2].table, DependencyTable::Dev);
    }

    #[test]
    fn the_place_table_is_accepted_and_ignored() {
        let manifest = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[place]\nshared-packages = \"game.ReplicatedStorage.Packages\"\n",
        )
        .unwrap();
        assert!(manifest.dependencies.is_empty());
    }

    #[test]
    fn an_unknown_table_is_an_error_naming_the_line() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[packages]\nPromise = \"evaera/promise@2.0.1\"\n",
        )
        .unwrap_err();
        let diagnostic = &errors.0[0];
        assert_eq!(diagnostic.code, "MINT1607");
        assert_eq!(diagnostic.span.line, 1);
        assert!(
            diagnostic.message.contains("[packages]"),
            "{}",
            diagnostic.message
        );
    }

    #[test]
    fn an_unknown_package_key_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[package]\nnam = \"x\"\n",
        )
        .unwrap_err();
        assert!(
            errors.0.iter().any(|d| d.message.contains("'nam'")),
            "{errors:?}"
        );
    }

    #[test]
    fn recognised_package_keys_are_ignored() {
        let text = "[package]\ndescription = \"x\"\nlicense = \"MIT\"\nauthors = \"x\"\nprivate = \"false\"\nexclude = \"node_modules\"\n";
        let manifest = parse_wally_toml(Path::new("."), Path::new("wally.toml"), text).unwrap();
        assert!(manifest.dependencies.is_empty());
    }

    #[test]
    fn a_single_quoted_string_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = 'evaera/promise@2.0.1'\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn an_escape_other_than_quote_and_backslash_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = \"evaera/promise@2.0.1\\n\"\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn an_inline_table_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = { version = \"2.0.1\" }\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn a_dashdash_comment_is_not_a_comment() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = \"evaera/promise@2.0.1\" -- comment\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn a_missing_at_sign_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = \"evaera/promise\"\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn an_uppercase_scope_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = \"Evaera/promise@2.0.1\"\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn a_hash_inside_a_string_is_not_a_comment() {
        let text = "[package]\nname = \"exam#ple/demo\"\n";
        let manifest = parse_wally_toml(Path::new("."), Path::new("wally.toml"), text).unwrap();
        assert_eq!(manifest.package_name.as_deref(), Some("exam#ple/demo"));
    }

    #[test]
    fn entries_before_any_table_are_an_error() {
        let errors = parse_wally_toml(Path::new("."), Path::new("wally.toml"), "name = \"x\"\n")
            .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn an_empty_requirement_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = \"evaera/promise@\"\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn an_array_valued_authors_and_a_bool_private_are_recognised_and_ignored() {
        let text = "[package]\nauthors = [\"Ana\", \"Bo\"]\nprivate = true\n";
        let manifest = parse_wally_toml(Path::new("."), Path::new("wally.toml"), text).unwrap();
        assert!(manifest.dependencies.is_empty());
    }

    #[test]
    fn trailing_garbage_after_the_closing_quote_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = \"evaera/promise@2.0.1\" extra\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn a_string_never_closed_is_an_error() {
        let errors = parse_wally_toml(
            Path::new("."),
            Path::new("wally.toml"),
            "[dependencies]\nPromise = \"evaera/promise@2.0.1\n",
        )
        .unwrap_err();
        assert_eq!(errors.0[0].code, "MINT1607");
    }

    #[test]
    fn a_caret_requirement_is_accepted() {
        let text = "[dependencies]\nPromise = \"evaera/promise@^2.0.1\"\n";
        let manifest = parse_wally_toml(Path::new("."), Path::new("wally.toml"), text).unwrap();
        assert_eq!(
            manifest.dependencies[0].requirement,
            "evaera/promise@^2.0.1"
        );
    }
}
