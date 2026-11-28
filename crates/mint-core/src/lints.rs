//! The lint registry and lint levels (Round 5 M5, D125, D132).
//!
//! A lint is a diagnostic whose level the project chooses. The registry
//! (`data/lints.json`) is the single list of them; hard errors are not lints
//! and cannot be turned off.
//!
//! Levels, from the least specific setting to the most specific:
//!
//! 1. the lint's default in the registry;
//! 2. the preset: `lints = relaxed | default | strict` in `mint.config`;
//! 3. the lint's category: `lint.network = deny`;
//! 4. the lint itself, by name or code: `lint.yield-in-init = allow`;
//! 5. an inline `-- mint:allow(<lint>, "reason")` for one line or one function.
//!
//! `forbid` is `deny` that nothing more specific may lower.
use crate::{
    catalog::Certainty,
    diagnostics::{Diagnostic, Diagnostics, Severity, Span, did_you_mean},
    invariant::Invariant,
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Not reported.
    Allow,
    /// Reported; the build succeeds.
    Warn,
    /// Reported as an error; the build fails and writes nothing.
    Deny,
    /// `Deny`, and no more specific setting or inline `allow` may lower it.
    Forbid,
}

impl Level {
    pub const ALL: [&'static str; 4] = ["allow", "warn", "deny", "forbid"];
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "allow" => Some(Level::Allow),
            "warn" => Some(Level::Warn),
            "deny" => Some(Level::Deny),
            "forbid" => Some(Level::Forbid),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Allow => "allow",
            Level::Warn => "warn",
            Level::Deny => "deny",
            Level::Forbid => "forbid",
        }
    }
}

/// When a lint can be reported. A `runtime` lint is detected by the runtime
/// while the game runs; the build writes its level into the debug output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    Save,
    Compile,
    PostCompile,
    Runtime,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Save => "save",
            Stage::Compile => "compile",
            Stage::PostCompile => "post-compile",
            Stage::Runtime => "runtime",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Lint {
    pub code: String,
    pub name: String,
    pub category: String,
    pub stage: Stage,
    pub default: Level,
    pub rationale: String,
}

#[derive(Deserialize)]
struct Registry {
    categories: BTreeMap<String, String>,
    lints: Vec<Lint>,
}

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        serde_json::from_str(include_str!("../../../data/lints.json"))
            .invariant("bundled lint registry must be valid")
    })
}

/// Every lint, in registry order.
pub fn lints() -> &'static [Lint] {
    &registry().lints
}

/// Category name to its one-line description. Categories may be empty.
pub fn categories() -> &'static BTreeMap<String, String> {
    &registry().categories
}

/// A lint by its code (`MINT1214`) or its name.
pub fn find(key: &str) -> Option<&'static Lint> {
    lints()
        .iter()
        .find(|lint| lint.code == key || lint.name == key)
}

fn certainty(lint: &Lint) -> Certainty {
    crate::catalog::entry(&lint.code)
        .map(|entry| entry.certainty)
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    /// Lints that may be false alarms (certainty `possible`) are off.
    Relaxed,
    /// Registry defaults.
    #[default]
    Default,
    /// Lints Mint is sure about (certainty `definite`) fail the build. A lint
    /// that may be a false alarm is never raised to an error by a preset.
    Strict,
}

impl Preset {
    pub const ALL: [&'static str; 3] = ["relaxed", "default", "strict"];
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "relaxed" => Some(Preset::Relaxed),
            "default" => Some(Preset::Default),
            "strict" => Some(Preset::Strict),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Preset::Relaxed => "relaxed",
            Preset::Default => "default",
            Preset::Strict => "strict",
        }
    }
    fn level(self, lint: &Lint) -> Level {
        match (self, certainty(lint)) {
            (Preset::Relaxed, Certainty::Possible) => Level::Allow,
            (Preset::Strict, Certainty::Definite) => lint.default.max(Level::Deny),
            _ => lint.default,
        }
    }
}

/// Where a lint's effective level was decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Default,
    Preset(Preset),
    Category(String),
    Lint(String),
}

impl Source {
    /// The setting, as the author would look for it.
    pub fn describe(&self) -> String {
        match self {
            Source::Default => "the default".into(),
            Source::Preset(preset) => format!("`lints = {}` in mint.config", preset.as_str()),
            Source::Category(name) => format!("`lint.{name}` in mint.config"),
            Source::Lint(key) => format!("`lint.{key}` in mint.config"),
        }
    }
}

/// The `lints` and `lint.*` keys of one `mint.config`.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub preset: Preset,
    /// Category name to level.
    categories: BTreeMap<String, Level>,
    /// Lint code to (the key as written, level).
    lints: BTreeMap<String, (String, Level)>,
}

impl Settings {
    /// Apply one `lint.<target> = <level>` or `lints = <preset>` line.
    /// On a mistake, returns the diagnostic code, message and fix.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), (&'static str, String, String)> {
        if key == "lints" {
            self.preset = Preset::parse(value)
                .ok_or_else(|| unknown("lint preset", value, Preset::ALL.iter().copied()))?;
            return Ok(());
        }
        let target = key.strip_prefix("lint.").unwrap_or(key);
        let level = Level::parse(value)
            .ok_or_else(|| unknown("lint level", value, Level::ALL.iter().copied()))?;
        if categories().contains_key(target) {
            self.categories.insert(target.to_owned(), level);
        } else if let Some(lint) = find(target) {
            self.lints
                .insert(lint.code.clone(), (target.to_owned(), level));
        } else {
            return Err(unknown("lint or lint category", target, targets()));
        }
        Ok(())
    }

    /// `forbid` on a category cannot be lowered by a setting for one of its
    /// lints. Checked once all lines are read, so line order does not matter.
    /// Returns the offending `lint.<key>` keys with the message for each.
    pub fn forbid_conflicts(&self) -> Vec<(String, String)> {
        self.lints
            .iter()
            .filter_map(|(code, (key, level))| {
                let lint = find(code)?;
                (self.categories.get(&lint.category) == Some(&Level::Forbid)
                    && *level != Level::Forbid)
                    .then(|| {
                        (
                            format!("lint.{key}"),
                            format!(
                                "`lint.{key} = {}` lowers `{}`, which `lint.{} = forbid` forbids",
                                level.as_str(),
                                lint.name,
                                lint.category
                            ),
                        )
                    })
            })
            .collect()
    }

    /// The level of `lint` under these settings and the setting that decided it.
    pub fn level(&self, lint: &Lint) -> (Level, Source) {
        let mut result = (lint.default, Source::Default);
        let preset = self.preset.level(lint);
        if self.preset != Preset::Default && preset != lint.default {
            result = (preset, Source::Preset(self.preset));
        }
        if let Some(level) = self.categories.get(&lint.category) {
            result = (*level, Source::Category(lint.category.clone()));
            if *level == Level::Forbid {
                return result;
            }
        }
        if let Some((key, level)) = self.lints.get(&lint.code) {
            result = (*level, Source::Lint(key.clone()));
        }
        result
    }
}

/// The body of the Luau table a debug build writes into `Mint/Explain`: the
/// level of every runtime lint under `settings`, in code order.
pub fn runtime_levels(settings: &Settings) -> String {
    lints()
        .iter()
        .filter(|lint| lint.stage == Stage::Runtime)
        .map(|lint| format!("{} = \"{}\"", lint.code, settings.level(lint).0.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Two runtime lints are detected by generated code, not by a runtime module:
/// a second `Destroy` on a pooled object (`MINT2101`) and a reactive field
/// written from its own `Changed` handler (`MINT2103`). The code generator
/// writes the statement that reports each as a plain `warn`; this gives that
/// statement the level `settings` asks for, in the text of one debug class
/// module. `allow` removes the statement, `warn` adds the code to the message,
/// `deny` and `forbid` turn it into an `error`. No line is added or removed.
pub fn apply_generated_levels(
    output: &str,
    offsets: &[usize],
    settings: &Settings,
) -> (String, Vec<usize>) {
    let level = |code: &str| find(code).map_or(Level::Warn, |lint| settings.level(lint).0);
    let (output, offsets) = rewrite_call(
        output,
        offsets,
        " then warn(\"double Destroy on pooled ",
        "MINT2101",
        level("MINT2101"),
        2,
    );
    rewrite_call(
        &output,
        &offsets,
        " then warn(\"Mint: suppressed reentrant ",
        "MINT2103",
        level("MINT2103"),
        1,
    )
}

/// Rewrite every `<lead>NAME")` of `text`, where `lead` ends in the start of a
/// string literal and NAME is an identifier. `offsets` has the source offset
/// of each byte of `text`; the rewritten bytes take the offset of the first
/// byte they replace.
fn rewrite_call(
    text: &str,
    offsets: &[usize],
    lead: &str,
    code: &str,
    level: Level,
    depth: u8,
) -> (String, Vec<usize>) {
    const KEEP: &str = " then ";
    let message = lead.split_once('"').map_or("", |(_, message)| message);
    let mut out = String::with_capacity(text.len() + 64);
    let mut mapped = Vec::with_capacity(offsets.len() + 64);
    let offset_at = |byte: usize| offsets.get(byte).or(offsets.last()).copied().unwrap_or(0);
    let mut from = 0;
    while let Some(found) = text[from..].find(lead) {
        let at = from + found;
        let name_start = at + lead.len();
        let name = text[name_start..]
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
            .count();
        let end = name_start + name + 2;
        if name == 0 || !text[name_start + name..].starts_with("\")") {
            out.push_str(&text[from..name_start]);
            mapped.extend((from..name_start).map(offset_at));
            from = name_start;
            continue;
        }
        out.push_str(&text[from..at]);
        mapped.extend((from..at).map(offset_at));
        let name = &text[name_start..name_start + name];
        let call = match level {
            Level::Allow => String::new(),
            Level::Warn => format!("warn(\"[{code}] {message}{name}\")"),
            Level::Deny | Level::Forbid => {
                format!("error(\"[{code}] {message}{name}\", {depth})")
            }
        };
        let replacement = format!("{KEEP}{call}");
        mapped.extend(std::iter::repeat_n(offset_at(at), replacement.len()));
        out.push_str(&replacement);
        from = end;
    }
    out.push_str(&text[from..]);
    if !offsets.is_empty() {
        mapped.extend((from..text.len()).map(offset_at));
    } else {
        mapped.clear();
    }
    (out, mapped)
}

/// Every name a `lint.` key or an inline `allow` may use.
fn targets() -> impl Iterator<Item = &'static str> {
    categories()
        .keys()
        .map(String::as_str)
        .chain(lints().iter().map(|lint| lint.name.as_str()))
        .chain(lints().iter().map(|lint| lint.code.as_str()))
}

fn unknown(
    what: &str,
    written: &str,
    known: impl Iterator<Item = &'static str>,
) -> (&'static str, String, String) {
    let known: Vec<&str> = known.collect();
    let fix = match did_you_mean(written, known.iter().copied()) {
        Some(near) => format!("did you mean '{near}'?"),
        None if what == "lint or lint category" => {
            "use a lint or category listed by `mint lints`".to_owned()
        }
        None => format!("use one of: {}", known.join(", ")),
    };
    ("MINT0005", format!("unknown {what} '{written}'"), fix)
}

/// One `-- mint:allow(<lint>, "reason")` comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allow {
    /// Lint code, or `None` when the directive names a category.
    pub code: Option<String>,
    pub category: Option<String>,
    pub reason: String,
    /// The line of the comment.
    pub line: usize,
    /// The lines it covers, inclusive.
    pub first: usize,
    pub last: usize,
}

impl Allow {
    fn covers(&self, lint: &Lint, line: usize) -> bool {
        (self.first..=self.last).contains(&line)
            && (self.code.as_deref() == Some(lint.code.as_str())
                || self.category.as_deref() == Some(lint.category.as_str()))
    }
}

const DIRECTIVE: &str = "mint:allow";

/// Read the inline `allow` comments of one source file.
///
/// A comment at the end of a line of code covers that line. A comment on a
/// line of its own covers the next line of code; when that line starts a
/// function (`items` holds the first and last line of each), it covers the
/// whole function.
pub fn directives(
    path: &Path,
    source: &str,
    items: &[(usize, usize)],
) -> (Vec<Allow>, Vec<Diagnostic>) {
    let mut allows = Vec::new();
    let mut errors = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let mut offset = 0;
    for (index, raw) in source.split_inclusive('\n').enumerate() {
        let line_start = offset;
        offset += raw.len();
        let text = raw.trim_end_matches(['\n', '\r']);
        let Some(at) = text.find(DIRECTIVE) else {
            continue;
        };
        // Only a comment that starts with the directive counts, so prose that
        // mentions `mint:allow` is left alone.
        let before = text[..at].trim_end();
        if !before.ends_with("--") {
            continue;
        }
        let comment = before.len() - 2;
        let span = Span::new(source, line_start + at, line_start + text.trim_end().len());
        let mut fail = |code: &'static str, message: String, fix: String| {
            errors.push(Diagnostic::error(
                code,
                path,
                source,
                span.clone(),
                message,
                fix,
            ));
        };
        let rest = text[at + DIRECTIVE.len()..].trim();
        let inner = rest
            .strip_prefix('(')
            .and_then(|rest| rest.rfind(')').map(|close| &rest[..close]));
        let Some(inner) = inner else {
            fail(
                "MINT0006",
                "a lint directive is written `-- mint:allow(<lint>, \"reason\")`".into(),
                "add the parentheses, the lint name and a quoted reason".into(),
            );
            continue;
        };
        let (target, reason) = match inner.split_once(',') {
            Some((target, reason)) => (target.trim(), reason.trim()),
            None => (inner.trim(), ""),
        };
        let quoted = reason.len() >= 2 && reason.starts_with('"') && reason.ends_with('"');
        let reason = if quoted {
            reason[1..reason.len() - 1].trim()
        } else {
            ""
        };
        if reason.is_empty() {
            fail(
                "MINT0006",
                format!("`mint:allow({target})` needs a reason"),
                format!("write `-- mint:allow({target}, \"why this is safe here\")`"),
            );
            continue;
        }
        let (code, category) = if categories().contains_key(target) {
            (None, Some(target.to_owned()))
        } else if let Some(lint) = find(target) {
            if lint.stage == Stage::Runtime {
                // Reported while the game runs: there is no source line that
                // a comment could cover.
                fail(
                    "MINT0005",
                    format!(
                        "`{}` is a runtime lint; an inline `mint:allow` cannot apply to it",
                        lint.name
                    ),
                    format!("set `lint.{} = allow` in mint.config", lint.name),
                );
                continue;
            }
            (Some(lint.code.clone()), None)
        } else {
            let (code, message, fix) = unknown("lint or lint category", target, targets());
            fail(code, message, fix);
            continue;
        };
        let own_line = text[..comment].trim().is_empty();
        let number = index + 1;
        let (first, last) = if own_line {
            let next = lines
                .iter()
                .enumerate()
                .skip(index + 1)
                .find(|(_, line)| {
                    let line = line.trim();
                    !line.is_empty() && !line.starts_with("--")
                })
                .map(|(next, _)| next + 1);
            match next {
                Some(next) => {
                    let end = items
                        .iter()
                        .find(|(start, _)| *start == next)
                        .map_or(next, |(_, end)| *end);
                    (number, end)
                }
                None => (number, number),
            }
        } else {
            (number, number)
        };
        allows.push(Allow {
            code,
            category,
            reason: reason.to_owned(),
            line: number,
            first,
            last,
        });
    }
    (allows, errors)
}

/// The inclusive line range of every function of a parsed class.
pub fn function_lines(source: &str, class: &crate::skeleton::ParsedClass) -> Vec<(usize, usize)> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let line_of = |offset: usize| starts.partition_point(|start| *start <= offset);
    class
        .functions
        .iter()
        .map(|function| {
            (
                line_of(function.header.start),
                line_of(function.end.end.min(source.len()).saturating_sub(1)),
            )
        })
        .collect()
}

/// Apply the levels to the warnings of a build.
///
/// Returns the warnings that remain, and the errors: lints at `deny` or
/// `forbid`, and mistakes in the inline directives themselves.
pub fn apply(
    settings: &Settings,
    inputs: &[(PathBuf, String)],
    parsed: &[crate::skeleton::ParsedClass],
    warnings: Vec<Diagnostic>,
) -> (Vec<Diagnostic>, Diagnostics) {
    let mut errors = Diagnostics::default();
    let mut allows: BTreeMap<String, Vec<Allow>> = BTreeMap::new();
    for ((path, source), class) in inputs.iter().zip(parsed) {
        // The scan is a substring search; most files have no directive.
        if !source.contains(DIRECTIVE) {
            continue;
        }
        let (found, mistakes) = directives(path, source, &function_lines(source, class));
        errors.0.extend(mistakes);
        for allow in &found {
            // `forbid` means exactly that an inline `allow` does not apply.
            let forbidden = lints().iter().find(|lint| {
                (allow.code.as_deref() == Some(lint.code.as_str())
                    || allow.category.as_deref() == Some(lint.category.as_str()))
                    && settings.level(lint).0 == Level::Forbid
            });
            if let Some(lint) = forbidden {
                let (_, source_of_level) = settings.level(lint);
                errors.push(Diagnostic::error(
                    "MINT0007",
                    path,
                    source,
                    Span::line(source, allow.line),
                    format!(
                        "`{}` is forbidden by {} and cannot be allowed here",
                        lint.name,
                        source_of_level.describe()
                    ),
                    "remove this directive and fix what the lint reports, or change the level in mint.config",
                ));
            }
        }
        allows.insert(crate::paths::display_path(path), found);
    }
    let mut kept = Vec::new();
    for mut warning in warnings {
        let Some(lint) = find(warning.code) else {
            kept.push(warning);
            continue;
        };
        let (level, source) = settings.level(lint);
        let allowed_inline = level != Level::Forbid
            && allows.get(&warning.file).is_some_and(|allows| {
                allows
                    .iter()
                    .any(|allow| allow.covers(lint, warning.span.line))
            });
        if level == Level::Allow || allowed_inline {
            continue;
        }
        warning.notes.push(format!(
            "lint `{}::{}` is `{}` ({})",
            lint.category,
            lint.name,
            level.as_str(),
            source.describe()
        ));
        if level == Level::Warn {
            warning.severity = Severity::Warning;
            kept.push(warning);
        } else {
            warning.severity = Severity::Error;
            errors.push(warning);
        }
    }
    (kept, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::valid_identifier;

    fn settings(lines: &[(&str, &str)]) -> Settings {
        let mut settings = Settings::default();
        for (key, value) in lines {
            settings.set(key, value).unwrap();
        }
        settings
    }

    fn lint(name: &str) -> &'static Lint {
        find(name).unwrap()
    }

    #[test]
    fn registry_entries_are_complete_and_consistent_with_the_catalog() {
        assert!(!lints().is_empty());
        let mut names = std::collections::BTreeSet::new();
        for lint in lints() {
            assert!(
                crate::catalog::entry(&lint.code).is_some(),
                "{} is not in the diagnostic catalog",
                lint.code
            );
            assert!(categories().contains_key(&lint.category), "{}", lint.name);
            assert!(names.insert(&lint.name) && names.insert(&lint.code));
            assert!(
                lint.name
                    .split('-')
                    .all(|part| !part.is_empty() && valid_identifier(part)),
                "{} is not kebab-case",
                lint.name
            );
            assert!(lint.rationale.ends_with('.') && !lint.rationale.contains('\n'));
            // A default of `forbid` or `allow` would make the entry a hard
            // error or dead; neither is a lint.
            assert!(matches!(lint.default, Level::Warn | Level::Deny));
            assert!(!categories().contains_key(&lint.name));
        }
        for category in [
            "type",
            "memory",
            "syntax",
            "lifecycle",
            "network",
            "performance",
            "compat",
            "project",
        ] {
            assert!(categories().contains_key(category), "{category}");
        }
    }

    #[test]
    fn find_accepts_code_and_name() {
        assert_eq!(lint("MINT1214").name, "possible-external-replicated-write");
        assert_eq!(lint("possible-external-replicated-write").code, "MINT1214");
        assert!(find("network").is_none());
    }

    #[test]
    fn each_level_of_precedence_overrides_the_one_before() {
        let target = lint("yield-in-init");
        assert_eq!(
            Settings::default().level(target),
            (Level::Warn, Source::Default)
        );
        assert_eq!(
            settings(&[("lint.lifecycle", "deny")]).level(target),
            (Level::Deny, Source::Category("lifecycle".into()))
        );
        assert_eq!(
            settings(&[("lint.lifecycle", "deny"), ("lint.yield-in-init", "allow")]).level(target),
            (Level::Allow, Source::Lint("yield-in-init".into()))
        );
        // By code is the same lint.
        assert_eq!(
            settings(&[("lint.MINT0420", "deny")]).level(target).0,
            Level::Deny
        );
        // Another category does not touch it.
        assert_eq!(
            settings(&[("lint.network", "deny")]).level(target).0,
            Level::Warn
        );
    }

    #[test]
    fn presets_follow_certainty() {
        let relaxed = settings(&[("lints", "relaxed")]);
        let strict = settings(&[("lints", "strict")]);
        for lint in lints() {
            // A preset never changes a lint Mint is only fairly sure about,
            // which is every runtime lint: those keep their own default.
            let expected = match certainty(lint) {
                Certainty::Definite => (Level::Warn, Level::Deny),
                Certainty::Probable => (lint.default, lint.default),
                Certainty::Possible => (Level::Allow, Level::Warn),
            };
            assert_eq!(
                (relaxed.level(lint).0, strict.level(lint).0),
                expected,
                "{}",
                lint.name
            );
        }
        // The preset is the least specific setting.
        let overridden = settings(&[("lints", "strict"), ("lint.remote-default-limit", "warn")]);
        assert_eq!(
            overridden.level(lint("remote-default-limit")).0,
            Level::Warn
        );
        assert_eq!(
            strict.level(lint("remote-default-limit")),
            (Level::Deny, Source::Preset(Preset::Strict))
        );
    }

    #[test]
    fn forbid_on_a_category_cannot_be_lowered_by_a_lint_setting() {
        let conflicted = settings(&[("lint.network", "forbid"), ("lint.MINT1214", "allow")]);
        assert_eq!(
            conflicted.level(lint("MINT1214")),
            (Level::Forbid, Source::Category("network".into()))
        );
        let conflicts = conflicted.forbid_conflicts();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].0, "lint.MINT1214");
        // Order of the lines does not matter.
        let reversed = settings(&[("lint.MINT1214", "allow"), ("lint.network", "forbid")]);
        assert_eq!(reversed.forbid_conflicts().len(), 1);
        // Repeating `forbid` is not a conflict, and neither is another category.
        assert!(
            settings(&[("lint.network", "forbid"), ("lint.MINT1214", "forbid")])
                .forbid_conflicts()
                .is_empty()
        );
        assert!(
            settings(&[("lint.network", "forbid"), ("lint.yield-in-init", "allow")])
                .forbid_conflicts()
                .is_empty()
        );
    }

    #[test]
    fn unknown_names_are_errors_with_a_suggestion() {
        let mut target = Settings::default();
        let (code, message, fix) = target.set("lint.netwrok", "deny").unwrap_err();
        assert_eq!(code, "MINT0005");
        assert_eq!(message, "unknown lint or lint category 'netwrok'");
        assert_eq!(fix, "did you mean 'network'?");
        let (_, _, fix) = target.set("lint.yeild-in-init", "deny").unwrap_err();
        assert_eq!(fix, "did you mean 'yield-in-init'?");
        let (_, message, fix) = target.set("lint.network", "denny").unwrap_err();
        assert_eq!(message, "unknown lint level 'denny'");
        assert_eq!(fix, "did you mean 'deny'?");
        let (_, _, fix) = target.set("lints", "strct").unwrap_err();
        assert_eq!(fix, "did you mean 'strict'?");
        // Nothing close: the fix says where the names are listed.
        let (_, _, fix) = target.set("lint.zzzzzzzzzz", "deny").unwrap_err();
        assert_eq!(fix, "use a lint or category listed by `mint lints`");
        // A failed line changes nothing.
        assert_eq!(target.level(lint("yield-in-init")).0, Level::Warn);
    }

    fn read(source: &str, items: &[(usize, usize)]) -> (Vec<Allow>, Vec<Diagnostic>) {
        directives(Path::new("A.mint"), source, items)
    }

    #[test]
    fn a_directive_covers_its_own_line_the_next_line_or_a_whole_function() {
        let source = "\
var a: number -- mint:allow(uninitialized-field, \"set by the pool\")
-- mint:allow(MINT0410, \"set by the pool\")

-- an ordinary comment
var b: number
-- mint:allow(lifecycle, \"measured\")
func _init()
    task.wait()
end
";
        let (allows, errors) = read(source, &[(7, 9)]);
        assert!(errors.is_empty(), "{errors:?}");
        let ranges: Vec<(usize, usize)> = allows.iter().map(|a| (a.first, a.last)).collect();
        assert_eq!(ranges, vec![(1, 1), (2, 5), (6, 9)]);
        assert_eq!(allows[0].code.as_deref(), Some("MINT0410"));
        assert_eq!(allows[2].category.as_deref(), Some("lifecycle"));
        assert_eq!(allows[0].reason, "set by the pool");
        let field = lint("uninitialized-field");
        assert!(allows[0].covers(field, 1) && !allows[0].covers(field, 2));
        assert!(allows[1].covers(field, 5) && !allows[1].covers(field, 6));
        assert!(allows[2].covers(lint("yield-in-init"), 8));
        // A category directive does not cover a lint of another category.
        assert!(!allows[2].covers(field, 8));
    }

    #[test]
    fn a_directive_without_a_reason_or_with_an_unknown_lint_is_an_error() {
        for (source, code, column) in [
            ("-- mint:allow(yield-in-init)\n", "MINT0006", 4),
            ("-- mint:allow(yield-in-init, \"\")\n", "MINT0006", 4),
            ("-- mint:allow(yield-in-init, because)\n", "MINT0006", 4),
            ("-- mint:allow yield-in-init\n", "MINT0006", 4),
            (
                "x = 1 -- mint:allow(yeild-in-init, \"ok\")\n",
                "MINT0005",
                10,
            ),
        ] {
            let (allows, errors) = read(source, &[]);
            assert!(allows.is_empty(), "{source}");
            assert_eq!(errors.len(), 1, "{source}");
            assert_eq!(
                (errors[0].code, errors[0].span.line, errors[0].span.column),
                (code, 1, column),
                "{source}"
            );
        }
        let (_, errors) = read("-- mint:allow(yeild-in-init, \"ok\")\n", &[]);
        assert_eq!(errors[0].fix, "did you mean 'yield-in-init'?");
        // Prose about the directive is not a directive.
        let (allows, errors) = read("-- see mint:allow(yield-in-init) in the docs\n", &[]);
        assert!(allows.is_empty() && errors.is_empty());
    }

    #[test]
    fn a_directive_after_a_string_that_contains_dashes_is_still_read() {
        let (allows, errors) = read("print(\"--\") -- mint:allow(lifecycle, \"ok\")\n", &[]);
        assert!(errors.is_empty());
        assert_eq!((allows[0].first, allows[0].last), (1, 1));
        // Windows line endings: the span stays on the directive.
        let (_, errors) = read("var a = 1\r\nvar b = 2 -- mint:allow(nope, \"x\")\r\n", &[]);
        assert_eq!((errors[0].span.line, errors[0].span.column), (2, 14));
    }

    #[test]
    fn arbitrary_comment_text_never_panics_and_spans_stay_inside_the_source() {
        const PIECES: [&str; 18] = [
            "--",
            " ",
            "mint:allow",
            "(",
            ")",
            ",",
            "\"",
            "yield-in-init",
            "network",
            "MINT0420",
            "\n",
            "\r\n",
            "é",
            "日本",
            "x",
            "func f()",
            "end",
            "\t",
        ];
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % bound as u64) as usize
        };
        for _ in 0..20_000 {
            let source: String = (0..next(14)).map(|_| PIECES[next(PIECES.len())]).collect();
            let lines = source.lines().count();
            let (allows, errors) = read(&source, &[(1, 2)]);
            for error in &errors {
                assert!(error.span.start <= error.span.end && error.span.end <= source.len());
                assert!(source.is_char_boundary(error.span.start));
                assert!(matches!(error.code, "MINT0005" | "MINT0006"), "{source:?}");
                assert!(error.obeys_honesty_rule());
            }
            for allow in &allows {
                assert!(
                    allow.first == allow.line && allow.last >= allow.first,
                    "{source:?}"
                );
                assert!(allow.last <= lines.max(2), "{source:?}");
                assert!(!allow.reason.is_empty());
                assert!(allow.code.is_some() != allow.category.is_some());
            }
        }
    }

    fn runtime_lints() -> Vec<&'static Lint> {
        lints()
            .iter()
            .filter(|lint| lint.stage == Stage::Runtime)
            .collect()
    }

    #[test]
    fn the_runtime_levels_table_lists_every_runtime_lint_at_its_effective_level() {
        let default = runtime_levels(&Settings::default());
        for lint in runtime_lints() {
            assert!(
                default.contains(&format!("{} = \"{}\"", lint.code, lint.default.as_str())),
                "{}",
                lint.code
            );
        }
        assert_eq!(default.matches(" = ").count(), runtime_lints().len());
        assert!(!default.contains("MINT1214"));
        // One lint by name, a category, and `forbid` on a category that a
        // more specific line may not lower.
        let table = runtime_levels(&settings(&[
            ("lint.use-after-destroy", "warn"),
            ("lint.network", "allow"),
            ("lint.remote-violation", "deny"),
        ]));
        assert!(table.contains("MINT2102 = \"warn\""));
        assert!(table.contains("MINT2104 = \"allow\""));
        assert!(table.contains("MINT2113 = \"deny\""));
        let forbidden = settings(&[
            ("lint.lifecycle", "forbid"),
            ("lint.slow-startup-phase", "allow"),
        ]);
        assert!(runtime_levels(&forbidden).contains("MINT2109 = \"forbid\""));
        assert_eq!(forbidden.forbid_conflicts().len(), 1);
        // A preset leaves the runtime lints where they are.
        for preset in ["relaxed", "strict"] {
            assert_eq!(runtime_levels(&settings(&[("lints", preset)])), default);
        }
    }

    /// Every `lint("CODE", "default", ...)` call in a runtime module names a
    /// runtime lint and repeats its default from the registry (the default is
    /// what a release build and a test that loads the module as it is use),
    /// and every runtime lint has a call or is one of the two that generated
    /// code reports.
    #[test]
    fn runtime_modules_name_registered_lints_with_their_defaults() {
        let mut seen = std::collections::BTreeSet::new();
        for (name, module) in [
            ("Object", include_str!("../../../runtime/Object.luau")),
            (
                "Replication",
                include_str!("../../../runtime/Replication.luau"),
            ),
            ("Mint", include_str!("../../../runtime/Mint.luau")),
            ("Net", include_str!("../../../runtime/Net.luau")),
        ] {
            let flat: String = module
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace("lint( \"MINT", "lint(\"MINT");
            let mut rest = flat.as_str();
            let mut calls = 0;
            while let Some(at) = rest.find("lint(\"MINT") {
                let quote = at + rest[at..].find('"').unwrap();
                let code = &rest[quote + 1..quote + 9];
                let after = &rest[quote + 10..];
                let default = after
                    .trim_start_matches([',', ' '])
                    .trim_start_matches('"')
                    .split('"')
                    .next()
                    .unwrap();
                let lint = find(code).unwrap_or_else(|| panic!("{name}: {code} is not a lint"));
                assert_eq!(lint.stage, Stage::Runtime, "{name}: {code}");
                assert_eq!(lint.default.as_str(), default, "{name}: {code}");
                seen.insert(code.to_owned());
                calls += 1;
                rest = &rest[quote + 9..];
            }
            assert!(calls > 0, "{name}");
            // Nothing prints one of these messages past the hook.
            for text in [
                "use after Destroy",
                "unknown replication",
                "before onReady",
                "read-only",
                "desync: ",
                "still running",
                "timed out",
                "did not appear",
                "never arrived",
                "[mint net] %s from",
            ] {
                for line in module.lines().filter(|line| line.contains(text)) {
                    let line = line.trim_start();
                    assert!(
                        !line.starts_with("warn(") && !line.starts_with("error("),
                        "{name}: {line}"
                    );
                }
            }
        }
        seen.extend(["MINT2101".to_owned(), "MINT2103".to_owned()]);
        let registered: std::collections::BTreeSet<String> = runtime_lints()
            .iter()
            .map(|lint| lint.code.clone())
            .collect();
        assert_eq!(seen, registered);
    }

    #[test]
    fn generated_reports_take_the_level_of_their_lint() {
        let pooled = "    if rawget(self, \"__destroyed\") then\n        if Bullet.__debug then warn(\"double Destroy on pooled Bullet\") end\n        return\n    end\n";
        let reactive = "self.hp = 1; if self.hp ~= old then if rawget(self :: any, \"__reactive_hp\") then warn(\"Mint: suppressed reentrant HpChanged\") else self.HpChanged:Fire(self.hp, old) end end end\n";
        let text = format!("{pooled}{reactive}{reactive}");
        let offsets: Vec<usize> = (0..text.len()).collect();
        let run =
            |lines: &[(&str, &str)]| apply_generated_levels(&text, &offsets, &settings(lines));

        let (warned, map) = run(&[]);
        assert!(warned.contains(
            "if Bullet.__debug then warn(\"[MINT2101] double Destroy on pooled Bullet\") end\n"
        ));
        assert_eq!(
            warned
                .matches("then warn(\"[MINT2103] Mint: suppressed reentrant HpChanged\") else self.HpChanged:Fire")
                .count(),
            2
        );
        assert_eq!(map.len(), warned.len());

        let (allowed, map) = run(&[
            ("lint.double-destroy-pooled", "allow"),
            ("lint.MINT2103", "allow"),
        ]);
        assert!(allowed.contains("if Bullet.__debug then  end\n"));
        assert!(allowed.contains("\"__reactive_hp\") then  else self.HpChanged:Fire"));
        assert!(!allowed.contains("warn(") && !allowed.contains("MINT21"));
        assert_eq!(map.len(), allowed.len());

        for level in ["deny", "forbid"] {
            let (denied, map) = run(&[("lint.memory", level), ("lint.lifecycle", level)]);
            assert!(denied.contains(
                "if Bullet.__debug then error(\"[MINT2101] double Destroy on pooled Bullet\", 2) end\n"
            ));
            assert_eq!(
                denied
                    .matches(
                        "then error(\"[MINT2103] Mint: suppressed reentrant HpChanged\", 1) else"
                    )
                    .count(),
                2
            );
            assert!(!denied.contains("warn("));
            assert_eq!(map.len(), denied.len());
        }

        // No line is added or removed, the text around a report is kept byte
        // for byte, and every byte that was not rewritten keeps its offset.
        for output in [&warned, &allowed] {
            assert_eq!(output.lines().count(), text.lines().count());
        }
        let tail = "self.HpChanged:Fire(self.hp, old) end end end\n";
        let (at_old, at_new) = (text.rfind(tail).unwrap(), warned.rfind(tail).unwrap());
        let (_, map) = run(&[]);
        assert_eq!(map[at_new], offsets[at_old]);
        assert_eq!(map[0], 0);

        // Text that only looks like a report is left alone: a message that is
        // not followed by a name and the end of the call.
        let other = "if x then warn(\"double Destroy on pooled \" .. name) end\nif y then warn(\"Mint: suppressed reentrant \") end\n";
        let offsets: Vec<usize> = (0..other.len()).collect();
        let (same, map) =
            apply_generated_levels(other, &offsets, &settings(&[("lint.memory", "deny")]));
        assert_eq!(same, other);
        assert_eq!(map, offsets);
    }

    #[test]
    fn an_inline_allow_cannot_name_a_runtime_lint() {
        let (allows, errors) = read(
            "class A\nvar a = 1 -- mint:allow(use-after-destroy, \"the owner is gone\")\nend\n",
            &[],
        );
        assert!(allows.is_empty());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, "MINT0005");
        assert!(
            errors[0]
                .message
                .contains("`use-after-destroy` is a runtime lint")
        );
        assert!(errors[0].obeys_honesty_rule());
        // A category that has runtime lints may still be named: the comment
        // covers the compile-time lints of the category on that line.
        let (allows, errors) = read(
            "class A\nvar a = 1 -- mint:allow(network, \"checked by hand\")\nend\n",
            &[],
        );
        assert!(errors.is_empty() && allows.len() == 1);
    }
}
