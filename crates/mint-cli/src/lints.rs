//! `mint lints`: the lint registry, with the level each lint has in a project.
use mint_core::{
    config::Config,
    lints::{self, Settings},
};
use serde_json::json;
use std::path::Path;

/// The settings of the project at `root`, or the defaults when `root` holds no
/// `mint.config` (the command is also the reference list, usable anywhere).
fn settings(root: &Path) -> Result<(Settings, bool), String> {
    if !root.join("mint.config").is_file() {
        return Ok((Settings::default(), false));
    }
    let (config, _) = Config::load(root).map_err(|errors| crate::format_diagnostics(&errors))?;
    Ok((config.lints, true))
}

/// The human table. One block per category, in name order; categories without
/// a lint are listed so that their names are known to be valid.
pub fn text(settings: &Settings, in_project: bool) -> String {
    let mut out = String::new();
    out.push_str(if in_project {
        "Lint levels for this project (mint.config).\n"
    } else {
        "Lint levels by default (no mint.config in this directory).\n"
    });
    out.push_str(&format!("Preset: {}\n", settings.preset.as_str()));
    for (category, description) in lints::categories() {
        out.push_str(&format!("\n{category}: {description}\n"));
        for lint in lints::lints()
            .iter()
            .filter(|lint| &lint.category == category)
        {
            let (level, source) = settings.level(lint);
            out.push_str(&format!(
                "  {:<6} {}  {}  [{}; {}]\n         {}\n",
                level.as_str(),
                lint.code,
                lint.name,
                lint.stage.as_str(),
                source.describe(),
                lint.rationale
            ));
        }
    }
    out.push_str(
        "\nSet a level in mint.config:\n  lints = relaxed | default | strict\n  lint.<name, code or category> = allow | warn | deny | forbid\nSilence one place, with a reason:\n  -- mint:allow(<name, code or category>, \"why this is safe here\")\nA more specific setting wins: preset, then category, then lint, then the inline comment.\n`forbid` is `deny` that nothing more specific may lower.\nA `runtime` lint is reported while the game runs: its level is written into a debug build\n(`deny` raises an error there), a release build ignores it, and no inline comment applies.\n`mint explain <code>` describes one lint in full.\n",
    );
    out
}

pub fn json(settings: &Settings) -> String {
    let lints: Vec<_> = lints::lints()
        .iter()
        .map(|lint| {
            let (level, source) = settings.level(lint);
            json!({
                "code": lint.code, "name": lint.name, "category": lint.category,
                "stage": lint.stage.as_str(), "default": lint.default.as_str(),
                "level": level.as_str(), "source": source.describe(),
                "rationale": lint.rationale,
            })
        })
        .collect();
    json!({
        "schema_version": 1,
        "preset": settings.preset.as_str(),
        "categories": lints::categories(),
        "lints": lints,
    })
    .to_string()
}

pub fn run(root: &Path, json_format: bool) -> Result<(), String> {
    let (settings, in_project) = settings(root)?;
    if json_format {
        println!("{}", json(&settings));
    } else {
        print!("{}", text(&settings, in_project));
    }
    Ok(())
}

/// `docs/LINTS.md`, generated from the registry.
#[cfg(test)]
fn markdown() -> String {
    let mut out = String::from(
        "# Mint lints\n\nGenerated from `data/lints.json`. Do not edit by hand; run `MINT_BLESS=1 cargo test -p mint-cli lints_document`.\n\nA lint is a check whose level the project chooses. Everything else Mint reports is a hard error and cannot be switched off. Mint does not type-check Luau itself: `mint check` runs luau-lsp on the generated code and reports its findings as `Luau.*` diagnostics, which are not lints.\n\n## Levels\n\n| Level | Effect |\n|---|---|\n| `allow` | Not reported. |\n| `warn` | Reported. The build succeeds. |\n| `deny` | Reported as an error. The build fails and writes nothing. |\n| `forbid` | `deny`, and no more specific setting or inline comment may lower it. |\n\nFor a lint of stage `runtime` the levels mean something else, because the lint is reported while the game runs and not by the build; see \"Runtime lints\" below.\n\n## Setting levels\n\nIn `mint.config`:\n\n```\nlints = strict                     -- preset: relaxed | default | strict\nlint.network = deny                -- a whole category\nlint.yield-in-init = allow         -- one lint, by name or by code (lint.MINT0420)\n```\n\nIn a source file, for one line or one function, with a reason:\n\n```\nvar hp: number -- mint:allow(uninitialized-field, \"assigned by the pool before use\")\n\n-- mint:allow(yield-in-init, \"the asset must be loaded before the object exists\")\nfunc _init()\n    self.model = Assets:WaitForChild(\"Enemy\")\nend\n```\n\nA comment at the end of a line covers that line. A comment on its own line covers the next line of code, and the whole function when that line starts one.\n\nA more specific setting wins: preset, then category, then lint, then the inline comment. `forbid` cannot be lowered: a `lint.<name>` line below a forbidden category and an inline `mint:allow` for a forbidden lint are errors (`MINT0007`). An unknown lint, category, level or preset is an error with a suggestion (`MINT0005`). An inline directive without a quoted reason is an error (`MINT0006`).\n\nPresets follow how sure Mint is (see `docs/ERRORS.md`):\n\n| Preset | Effect |\n|---|---|\n| `relaxed` | Lints that may be false alarms (certainty `possible`) are `allow`. |\n| `default` | Each lint has the default below. |\n| `strict` | Lints Mint is sure about (certainty `definite`) are `deny`. A lint that may be a false alarm is never made an error by a preset. |\n\n`mint lints` prints this list with the level each lint has in the current project and the setting that decided it.\n\n## Lints\n\n| Code | Name | Category | Stage | Default | relaxed | strict | Certainty |\n|---|---|---|---|---|---|---|---|\n",
    );
    let preset = |name: &str| {
        let mut settings = Settings::default();
        settings.set("lints", name).unwrap();
        settings
    };
    let (relaxed, strict) = (preset("relaxed"), preset("strict"));
    for lint in lints::lints() {
        let certainty = mint_core::catalog::entry(&lint.code).unwrap().certainty;
        out.push_str(&format!(
            "| `{}` | `{}` | {} | {} | {} | {} | {} | {} |\n",
            lint.code,
            lint.name,
            lint.category,
            lint.stage.as_str(),
            lint.default.as_str(),
            relaxed.level(lint).0.as_str(),
            strict.level(lint).0.as_str(),
            serde_json::to_value(certainty).unwrap().as_str().unwrap(),
        ));
    }
    out.push_str("\n## Runtime lints\n\nA lint of stage `runtime` is a condition the Mint runtime detects while the game runs. It cannot fail a build. The build writes the level of each runtime lint into the debug output, and the runtime acts on it when the condition occurs:\n\n| Level | Effect in a debug build |\n|---|---|\n| `allow` | Nothing is printed. Where the check exists only to report (use after Destroy, a client write to replicated state), the code behaves as in a release build. |\n| `warn` | One line in the Output: `[MINT21xx] message`. |\n| `deny` | The same text is raised as an error, in the code that Mint was running when it detected the condition. Whether that stops the caller depends on the lint; `docs/LANGUAGE.md`, \"Runtime lints\", has the table. |\n| `forbid` | `deny`, and no more specific line in mint.config may lower it. |\n\nA release build does not read the levels. It keeps the behaviour it had before the lints had levels; `mint explain <code>` says what that is for each lint (most are silent, four print the same message without the code). An inline `-- mint:allow` cannot name a runtime lint (`MINT0005`): there is no source line for it to cover. A preset does not change a runtime lint. Changing a level rebuilds the debug output; it does not need a clean build.\n\nThe message after the code is the text Mint printed before the lint had a code. `mint explain <code>` gives possible causes; Mint does not know which one applies, so it names no fix.\n\n## Why each lint exists\n\n");
    for lint in lints::lints() {
        out.push_str(&format!(
            "- `{}` (`{}`): {}\n",
            lint.name, lint.code, lint.rationale
        ));
    }
    out.push_str("\n## Categories\n\n");
    for (category, description) in lints::categories() {
        out.push_str(&format!("- `{category}`: {description}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lints_document_matches_the_registry() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/LINTS.md");
        let expected = markdown();
        if std::env::var_os("MINT_BLESS").is_some() {
            std::fs::write(&path, &expected).unwrap();
        }
        let actual = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            actual.replace("\r\n", "\n") == expected,
            "docs/LINTS.md is stale; run `MINT_BLESS=1 cargo test -p mint-cli lints_document`"
        );
    }

    #[test]
    fn table_shows_the_effective_level_and_where_it_was_set() {
        let mut settings = Settings::default();
        let plain = text(&settings, false);
        assert!(plain.starts_with(
            "Lint levels by default (no mint.config in this directory).\nPreset: default\n"
        ));
        assert!(plain.contains("  warn   MINT0420  yield-in-init  [compile; the default]\n"));
        // Every lint and every category appears, including the empty ones.
        for lint in lints::lints() {
            assert!(plain.contains(&format!("  {}  {}  [", lint.code, lint.name)));
        }
        for category in lints::categories().keys() {
            assert!(plain.contains(&format!("\n{category}: ")));
        }
        settings.set("lint.lifecycle", "deny").unwrap();
        settings.set("lint.MINT1214", "allow").unwrap();
        let project = text(&settings, true);
        assert!(project.contains(
            "  deny   MINT0420  yield-in-init  [compile; `lint.lifecycle` in mint.config]\n"
        ));
        assert!(project.contains("  allow  MINT1214  possible-external-replicated-write  [compile; `lint.MINT1214` in mint.config]\n"));
        // An untouched lint still says it is at its default.
        assert!(
            project.contains("  warn   MINT0711  yield-in-frame-handler  [compile; the default]\n")
        );
    }

    #[test]
    fn json_lists_every_lint_with_its_level() {
        let mut settings = Settings::default();
        settings.set("lints", "strict").unwrap();
        let value: serde_json::Value = serde_json::from_str(&json(&settings)).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["preset"], "strict");
        let listed = value["lints"].as_array().unwrap();
        assert_eq!(listed.len(), lints::lints().len());
        let limit = listed
            .iter()
            .find(|lint| lint["name"] == "remote-default-limit")
            .unwrap();
        assert_eq!(limit["default"], "warn");
        assert_eq!(limit["level"], "deny");
        assert_eq!(limit["source"], "`lints = strict` in mint.config");
    }
}
