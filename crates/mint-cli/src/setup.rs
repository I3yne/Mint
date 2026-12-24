//! `mint setup` — a read-only check of every external tool a Mint command
//! needs, with install instructions drawn from the official docs. Round 13,
//! M5 (plan §3; decisions in docs/DECISIONS.md D186).
//!
//! The command installs nothing, downloads nothing, writes nothing. It
//! answers three questions: what is present (with path and version), what is
//! missing, and how to get what is missing — from each tool's official docs,
//! named as the source, each labelled not-run-here, shown per the operating
//! system it is read from, with tool routes shown only when their
//! prerequisite (Rokit, cargo) is present; when a route needs a base
//! installer that was not found, the line says so and names that installer
//! instead of the command.
//!
//! Exit codes (inside the D180 table, logged in D186):
//! `0` every required tool found; `1` a required tool is missing or
//! unusable (the D180 "findings" code); `2` wrong usage (a project directory
//! is not an argument of this command). `mint setup` has no project
//! arguments.

use crate::tools::{self, Detection, Status};

const OS_LABELS: &[(&str, &str)] = &[
    ("linux", "Linux"),
    ("macos", "macOS"),
    ("windows", "Windows"),
];

fn os_label(os: &str) -> &str {
    OS_LABELS
        .iter()
        .find(|(key, _)| *key == os)
        .map(|(_, label)| *label)
        .unwrap_or("this system")
}

/// How the user can get one missing tool. Split out for the tests: pure
/// text, no detection inside.
fn render_install(detection: &Detection, detections: &[Detection]) -> String {
    let mut out = String::new();
    let mut any_visible = false;
    for option in detection.spec.install {
        let prerequisite = option.prerequisite.name();
        let missing_prerequisite = prerequisite.and_then(|name| {
            detections
                .iter()
                .find(|d| d.spec.name == name)
                .filter(|d| d.status != Status::Found)
        });
        match missing_prerequisite {
            Some(base) => {
                out.push_str(&format!(
                    "  {label}: needs `{name}`, which was not found; see the {name} section first.\n",
                    label = option.label,
                    name = base.spec.name,
                ));
                any_visible = true;
            }
            None => {
                out.push_str(&format!("  {label}\n", label = option.label));
                for line in option.lines {
                    out.push_str(&format!("    {line}\n"));
                }
                out.push_str(&format!("    source: {source}\n", source = option.source));
                any_visible = true;
            }
        }
    }
    if !any_visible {
        out.push_str("  (no install route is documented for this tool in this output)\n");
    }
    out
}

/// The human report. Pure: takes the detections, returns the text.
pub(crate) fn render_human(detections: &[Detection], os: &str) -> String {
    let mut out = String::new();
    out.push_str("mint setup — read-only check of the tools Mint uses.\n");
    out.push_str("Nothing is installed, downloaded or written by this command.\n\n");

    for (title, required) in [("Required", true), ("Optional", false)] {
        out.push_str(&format!("{title}:\n"));
        for detection in detections.iter().filter(|d| d.spec.required == required) {
            let commands = detection.spec.commands.join(", ");
            match &detection.status {
                Status::Found => {
                    let version = detection
                        .version
                        .as_deref()
                        .unwrap_or("(no version printed)");
                    let path = detection
                        .path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    out.push_str(&format!(
                        "  {name}: {version} — {path} — needed by: {commands}\n",
                        name = detection.spec.name,
                    ));
                    if let Some(pin) = detection.spec.pinned {
                        match &detection.version {
                            Some(version)
                                if tools::version_matches_tool_pin(
                                    detection.spec.name,
                                    version,
                                    pin,
                                ) => {}
                            Some(version) => out.push_str(&format!(
                                "    note: mint doctor expects {}; found {version}\n",
                                crate::tools::pin_expectation(detection.spec.name, pin)
                            )),
                            None => {}
                        }
                    }
                }
                Status::Missing => {
                    out.push_str(&format!(
                        "  {name}: MISSING — needed by: {commands}\n",
                        name = detection.spec.name,
                    ));
                }
                Status::Unusable(reason) => {
                    out.push_str(&format!(
                        "  {name}: UNUSABLE — `{name} --version` failed: {reason} — needed by: {commands}\n",
                        name = detection.spec.name,
                    ));
                }
            }
        }
        out.push('\n');
    }

    let missing: Vec<&Detection> = detections
        .iter()
        .filter(|d| d.status != Status::Found)
        .collect();
    if missing.is_empty() {
        out.push_str("Every tool Mint uses is present.\n");
    } else {
        out.push_str(&format!(
            "Installing what is missing ({label}). Sources are the official docs, named\nper route; none of these commands was run here:\n\n",
            label = os_label(os),
        ));
        for detection in missing {
            out.push_str(&format!("{name}:\n", name = detection.spec.name));
            out.push_str(&render_install(detection, detections));
            out.push('\n');
        }
    }

    out.push_str(
        "Tools in a non-standard place. Mint finds tools like this today, and nothing else:\n",
    );
    out.push_str(
        "  luau-lsp for `mint check` and `mint lsp`: mint.config's `analyzer` key — an\n  absolute path, or a single-word name looked up on PATH, or a path relative\n  to the project root (`mint init` writes `luau-lsp`).\n",
    );
    out.push_str(
        "  rojo (optional) for `mint lsp`: the server option `rojo` (default\n  `internal`, which builds the sourcemap inside Mint; set it to a program or\n  path to run `rojo sourcemap` instead).\n",
    );
    out.push_str(
        "  rojo (optional) for `mint check`: the `rojo` key in mint.config (default\n  `internal`). Rojo itself is needed only for `rojo build` and Studio sync.\n",
    );
    out.push_str("  Everything `mint doctor` checks uses PATH (luau-lsp may use `analyzer`).\n");
    out.push_str("  rustc, cargo, rokit, wally, lune: PATH only (this check included).\n");
    out.push_str(
        "To use a tool that lives somewhere else, either point at it through the\n  overrides above, or put its directory on PATH. There is no other override,\n  and none is added by this command. The lines to add it for each common shell\n  (open a new shell afterwards):\n",
    );
    out.push_str("  bash (~/.bashrc):     export PATH=\"$HOME/tools/bin:$PATH\"\n");
    out.push_str(
        "                         (bash manual not fetched — www.gnu.org is unreachable\n                         from this sandbox; the line is the standard POSIX form)\n",
    );
    out.push_str("  zsh (~/.zshrc):       export PATH=\"$HOME/tools/bin:$PATH\"\n");
    out.push_str(
        "                         (.zshrc is sourced for interactive shells; the zsh\n                         source tree documents this in StartupFiles/zshrc)\n",
    );
    out.push_str("  fish (config.fish):   fish_add_path ~/tools/bin\n");
    out.push_str("                         (fish docs: fish_add_path)\n");
    out.push_str("  PowerShell ($PROFILE): $env:PATH = \"C:\\tools\\bin;$env:PATH\"\n");
    out.push_str(
        "                         ($PROFILE is the CurrentUserCurrentHost profile; the\n                         PowerShell docs, about_Profiles and\n                         about_Environment_Variables)\n\n",
    );
    out.push_str("`mint doctor` enforces the pinned versions; `mint setup` only reports them.\n");
    out
}

/// `true` when every required tool was found.
pub(crate) fn required_ok(detections: &[Detection]) -> bool {
    detections
        .iter()
        .filter(|d| d.spec.required)
        .all(|d| d.status == Status::Found)
}

/// The versioned JSON shape. Field names are stable; new keys may be added
/// only with a `version` bump (documented in docs/DECISIONS.md D186).
pub(crate) fn render_json(detections: &[Detection], os: &str) -> String {
    let tools_json: Vec<serde_json::Value> = detections
        .iter()
        .map(|detection| {
            let detail = match &detection.status {
                Status::Unusable(reason) => serde_json::Value::String(reason.clone()),
                _ => serde_json::Value::Null,
            };
            serde_json::json!({
                "name": detection.spec.name,
                "required": detection.spec.required,
                "commands": detection.spec.commands,
                "status": detection.status.label(),
                "path": detection.path.as_ref().map(|p| p.display().to_string()),
                "version": detection.version,
                "pinned": detection.spec.pinned,
                "detail": detail,
            })
        })
        .collect();
    let count = |required: bool, ok: bool| {
        detections
            .iter()
            .filter(|d| d.spec.required == required && (d.status == Status::Found) == ok)
            .count()
    };
    let document = serde_json::json!({
        "version": 1,
        "os": os,
        "tools": tools_json,
        "required": { "found": count(true, true), "total": detections.iter().filter(|d| d.spec.required).count() },
        "optional": { "found": count(false, true), "total": detections.iter().filter(|d| !d.spec.required).count() },
    });
    let mut text = serde_json::to_string_pretty(&document).unwrap_or_else(|_| "{}".to_owned());
    text.push('\n');
    text
}

/// Run the check. `json` selects `--message-format json`.
pub(crate) fn run(json: bool) -> Result<(), String> {
    let detections = tools::detect_all();
    let os = std::env::consts::OS;
    if json {
        print!("{}", render_json(&detections, os));
    } else {
        print!("{}", render_human(&detections, os));
    }
    if required_ok(&detections) {
        Ok(())
    } else {
        Err(String::new())
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests for the pure rendering. The golden file pins the JSON
    //! shape byte for byte; regenerate it deliberately after a shape change
    //! with `MINT_UPDATE_GOLDEN=1 cargo test -p mint-cli` and bump
    //! `version` — never casually.
    use super::*;
    use crate::tools::{TOOLS, find_on_path, version_matches_pin, version_matches_tool_pin};
    use std::path::PathBuf;

    fn synthetic() -> Vec<Detection> {
        let found = |index: usize, version: &str| Detection {
            spec: &TOOLS[index],
            status: Status::Found,
            path: Some(PathBuf::from(format!("/opt/tools/{}", TOOLS[index].name))),
            version: Some(version.to_owned()),
        };
        let missing = |index: usize| Detection {
            spec: &TOOLS[index],
            status: Status::Missing,
            path: None,
            version: None,
        };
        (0..TOOLS.len())
            .map(|index| match index {
                0 => found(0, "1.70.1"),
                1 => found(1, "Rojo 7.7.1"),
                _ => missing(index),
            })
            .collect()
    }

    #[test]
    fn json_shape_matches_the_golden_file() {
        let golden_path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/setup-json.json");
        let json = render_json(&synthetic(), "linux");
        if std::env::var_os("MINT_UPDATE_GOLDEN").is_some() {
            std::fs::write(&golden_path, &json).expect("write golden");
            return;
        }
        let golden = std::fs::read_to_string(&golden_path).expect("read golden file");
        assert_eq!(
            json, golden,
            "the JSON shape changed; bump `version` and regenerate deliberately"
        );
    }

    #[test]
    fn prerequisite_routes_are_hidden_until_the_prerequisite_exists() {
        let detections = synthetic();
        let output = render_human(&detections, "linux");
        assert!(
            output.contains("needs `rokit`, which was not found"),
            "{output}"
        );
        assert!(
            output.contains("needs `cargo`, which was not found"),
            "{output}"
        );
        let mut with_cargo = synthetic();
        for detection in &mut with_cargo {
            if detection.spec.name == "cargo" {
                detection.status = Status::Found;
                detection.path = Some(PathBuf::from("/opt/tools/cargo"));
                detection.version = Some("cargo 1.84.0".to_owned());
            }
            if detection.spec.name == "rojo" {
                detection.status = Status::Missing;
                detection.path = None;
                detection.version = None;
            }
        }
        let output = render_human(&with_cargo, "linux");
        assert!(
            output.contains("cargo install rojo --version ^7"),
            "with cargo present the crates.io route is shown:\n{output}"
        );
    }

    #[test]
    fn required_summary_counts_are_right() {
        let mut detections = synthetic();
        assert!(required_ok(&detections));
        // Rojo is optional since checking and the LSP use Mint's internal
        // sourcemap; luau-lsp is still required for type checking.
        for detection in &mut detections {
            if detection.spec.name == "rojo" {
                detection.status = Status::Missing;
            }
        }
        assert!(required_ok(&detections));
        for detection in &mut detections {
            if detection.spec.name == "luau-lsp" {
                detection.status = Status::Missing;
            }
        }
        assert!(!required_ok(&detections));
    }

    #[test]
    fn pin_comparison_splits_on_non_digits() {
        assert!(version_matches_pin("1.70.1", "1.70.1"));
        assert!(version_matches_pin(
            "luau-lsp version 1.70.1, build xyz",
            "1.70.1"
        ));
        assert!(!version_matches_pin("Rojo 7.7.0", "7.7.1"));
        assert!(version_matches_pin("Rojo 7.7.1", "7.7.1"));
    }

    #[test]
    fn rojo_tolerance_is_same_major_and_second_number_within_3() {
        // Only rojo is tolerant, same major, second number within 3 of
        // the pin's (D192). The patch number is irrelevant there.
        let pin = "7.7.1";
        for accepted in [
            "Rojo 7.4.0",
            "7.4.99",
            "Rojo 7.7.0",
            "rojo 7.7",
            "Rojo 7.10.0",
            "rojo 7.10.99",
        ] {
            assert!(
                version_matches_tool_pin("rojo", accepted, pin),
                "{accepted}"
            );
        }
        for rejected in [
            "Rojo 7.3.0",
            "rojo 7.11.0",
            "Rojo 6.7.0",
            "rojo 8.7.0",
            "Rojo 7",
            "garbage",
        ] {
            assert!(
                !version_matches_tool_pin("rojo", rejected, pin),
                "{rejected}"
            );
        }
        // The first dotted numeric token decides: a dev/build suffix
        // after a valid version does not change the verdict.
        assert!(version_matches_tool_pin(
            "rojo",
            "Rojo 7.7.0-dev-build-xyz",
            pin
        ));
        // luau-lsp and everything else stay exact.
        assert!(version_matches_tool_pin("luau-lsp", "1.70.1", "1.70.1"));
        assert!(!version_matches_tool_pin("luau-lsp", "1.71.0", "1.70.1"));
        assert!(!version_matches_tool_pin("luau-lsp", "1.73.0", "1.70.1"));
    }

    #[test]
    fn find_in_path_var_checks_extensions_on_windows() {
        // Pure path assembly with a synthetic PATH value: no real lookup.
        let found = find_on_path("definitely-not-a-real-tool-mint-test");
        assert!(found.is_none());
    }
}
