//! The snippets of the Zed extension (`zed/snippets/mint.json`).
//!
//! Zed is not run here. What is checked is what can be checked without it:
//!
//! - every body parses by the rules of Zed's snippet parser, which are
//!   repeated below from `crates/snippet/src/snippet.rs` of Zed `v1.29.3`
//!   (Zed drops a snippet that does not parse, with one log line);
//! - every snippet, expanded with its default values into a template that
//!   stands for the place it is meant for, is a project that compiles.
//!
//! `mint check` is `mint build` followed by luau-lsp. CI has no luau-lsp, so
//! the test that runs everywhere uses `mint build`. The test with the real
//! analyzer is ignored by default and is run by `scripts/check-all.sh`:
//!
//! ```text
//! cargo test -p mint-cli --test zed_snippets -- --ignored --nocapture
//! ```
//!
//! It needs luau-lsp (`MINT_SNIPPET_LUAU_LSP`, else `tools/luau-lsp`, else
//! the one on `PATH`), the Roblox definitions (`MINT_SNIPPET_DEFINITIONS`,
//! default `spikes/analyze/globalTypes.d.luau`) and `rojo` on `PATH`.
mod support;

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use support::TempProject;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Name, prefix and body (lines joined with newlines) of every snippet.
fn snippets() -> Vec<(String, String, String)> {
    let path = repository().join("zed/snippets/mint.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    let value: Value = serde_json::from_str(&text).expect("zed/snippets/mint.json is JSON");
    value
        .as_object()
        .expect("an object of snippets")
        .iter()
        .map(|(name, snippet)| {
            let prefix = snippet["prefix"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: `prefix` is one string"));
            let body = match &snippet["body"] {
                Value::String(line) => line.clone(),
                Value::Array(lines) => lines
                    .iter()
                    .map(|line| line.as_str().expect("a body line is a string"))
                    .collect::<Vec<_>>()
                    .join("\n"),
                other => panic!("{name}: `body` is a string or a list, not {other}"),
            };
            assert!(
                snippet["description"]
                    .as_str()
                    .is_some_and(|text| !text.is_empty()),
                "{name}: no description"
            );
            (name.clone(), prefix.to_owned(), body)
        })
        .collect()
}

// --- Zed's snippet grammar -------------------------------------------------

/// The text a snippet inserts when every tab stop keeps its default, and the
/// numbers of its tab stops. `Err` is why Zed would drop the snippet.
fn expand(source: &str) -> Result<(String, BTreeSet<usize>), String> {
    let mut text = String::new();
    let mut stops = BTreeSet::new();
    let rest = parse_snippet(source, false, &mut text, &mut stops)?;
    debug_assert!(rest.is_empty());
    Ok((text, stops))
}

fn parse_snippet<'a>(
    mut source: &'a str,
    nested: bool,
    text: &mut String,
    stops: &mut BTreeSet<usize>,
) -> Result<&'a str, String> {
    loop {
        match source.chars().next() {
            None => return Ok(""),
            Some('$') => source = parse_tabstop(&source[1..], text, stops)?,
            Some('\\') => {
                source = &source[1..];
                match source.chars().next() {
                    Some(ch) if matches!(ch, '$' | '\\' | '}') => {
                        text.push(ch);
                        source = &source[1..];
                    }
                    _ => text.push('\\'),
                }
            }
            Some('}') => {
                if nested {
                    return Ok(source);
                }
                text.push('}');
                source = &source[1..];
            }
            Some(_) => {
                let end = source.find(['}', '$', '\\']).unwrap_or(source.len());
                text.push_str(&source[..end]);
                source = &source[end..];
            }
        }
    }
}

fn parse_tabstop<'a>(
    mut source: &'a str,
    text: &mut String,
    stops: &mut BTreeSet<usize>,
) -> Result<&'a str, String> {
    let index;
    if let Some(rest) = source.strip_prefix('{') {
        (index, source) = parse_int(rest)?;
        if let Some(rest) = source.strip_prefix('|') {
            source = parse_choices(rest, text)?;
        }
        if let Some(rest) = source.strip_prefix(':') {
            source = parse_snippet(rest, true, text, stops)?;
        }
        source = source
            .strip_prefix('}')
            .ok_or_else(|| "expected a closing brace".to_owned())?;
    } else {
        (index, source) = parse_int(source)?;
    }
    stops.insert(index);
    Ok(source)
}

fn parse_int(source: &str) -> Result<(usize, &str), String> {
    let length = source
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(source.len());
    if length == 0 {
        // `$TM_FILENAME` and the other variables of VS Code end here.
        return Err("expected an integer".to_owned());
    }
    let (digits, rest) = source.split_at(length);
    Ok((
        digits
            .parse()
            .map_err(|_| "a tab stop number is too large".to_owned())?,
        rest,
    ))
}

/// `a,b,c|`: the first choice is the default text.
fn parse_choices<'a>(mut source: &'a str, text: &mut String) -> Result<&'a str, String> {
    let mut first = true;
    loop {
        match source.chars().next() {
            None => return Ok(""),
            Some('\\') => {
                source = &source[1..];
                if let Some(ch) = source.chars().next() {
                    if first {
                        text.push(ch);
                    }
                    source = &source[ch.len_utf8()..];
                }
            }
            Some(',') => {
                first = false;
                source = &source[1..];
            }
            Some('|') => return Ok(&source[1..]),
            Some(ch) => {
                if first {
                    text.push(ch);
                }
                source = &source[ch.len_utf8()..];
            }
        }
    }
}

// --- Templates ---------------------------------------------------------------

/// Where a snippet is meant to be expanded: the file it goes into, the text
/// before and after it there, the other files the project needs, and extra
/// lines for `mint.config`.
struct Template {
    file: &'static str,
    before: &'static str,
    after: &'static str,
    support: &'static [(&'static str, &'static str)],
    config: &'static str,
}

const REPLICATION: &str = "plugins = replication\n";
const HOST: &str = "className Host\n";

/// One template per snippet, by the snippet's name. A snippet without a
/// template fails the test, so a new snippet cannot go untested.
fn templates() -> BTreeMap<&'static str, Template> {
    let whole = |file: &'static str, config: &'static str| Template {
        file,
        before: "",
        after: "",
        support: &[],
        config,
    };
    let member = |before: &'static str| Template {
        file: "Host.mint",
        before,
        after: "",
        support: &[],
        config: "",
    };
    BTreeMap::from([
        ("Class", whole("Name.mint", "")),
        ("Field", member(HOST)),
        ("Function", member(HOST)),
        ("Signal", member(HOST)),
        ("Event handler", member(HOST)),
        ("Enum", whole("State.mint", "")),
        ("Struct", whole("DamageRecord.mint", "")),
        (
            "Match",
            Template {
                file: "Host.mint",
                before: "className Host\nfunc Check(value: State)\n",
                after: "end\n",
                support: &[("State.mint", "enum State\n    Idle\nend\n")],
                config: "",
            },
        ),
        (
            "Remote (client to server)",
            Template {
                file: "Shop.mint",
                before: "@server\nclassName Shop\n",
                after: "",
                support: &[],
                config: REPLICATION,
            },
        ),
        (
            "Remote request",
            Template {
                file: "Shop.mint",
                before: "@server\nclassName Shop\n",
                after: "",
                support: &[],
                config: REPLICATION,
            },
        ),
        (
            "Remote to clients",
            Template {
                file: "Hud.mint",
                before: "@client\nclassName Hud\n",
                after: "",
                support: &[],
                config: REPLICATION,
            },
        ),
        ("Replicated class", whole("Name.mint", REPLICATION)),
        (
            "Replicated field",
            Template {
                file: "Enemy.mint",
                before: "@server\n@replicated\nclassName Enemy\n",
                after: "",
                support: &[],
                config: REPLICATION,
            },
        ),
        (
            "Mark replicated",
            Template {
                file: "Enemy.mint",
                before: "@server\n@replicated\nclassName Enemy\n@replicated var field: { string } = {}\nfunc Add(item: string)\n    table.insert(field, item)\n    ",
                after: "end\n",
                support: &[],
                config: REPLICATION,
            },
        ),
        ("System", whole("Name.mint", "")),
        ("Component", whole("ComponentName.mint", "")),
        (
            "Use component",
            Template {
                file: "Host.mint",
                before: HOST,
                after: "var hp: number = 1\n",
                support: &[(
                    "ComponentName.mint",
                    "extends Component\nclassName ComponentName\nrequires var hp: number\n",
                )],
                config: "",
            },
        ),
        (
            "Owned object",
            Template {
                file: "Host.mint",
                before: HOST,
                after: "",
                support: &[(
                    "Inventory.mint",
                    "className Inventory\nfunc Add(item: string)\n    print(item)\nend\n",
                )],
                config: "",
            },
        ),
        ("Interface", whole("Contract.mint", "")),
        (
            "Implement interface",
            Template {
                file: "Host.mint",
                before: HOST,
                after: "func Method(): boolean\n    return true\nend\n",
                support: &[(
                    "Contract.mint",
                    "interface Contract\nfunc Method(): boolean\nend\n",
                )],
                config: "",
            },
        ),
        (
            "Bind replica",
            Template {
                file: "EnemyView.mint",
                before: "",
                after: "",
                support: &[(
                    "Enemy.mint",
                    "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 100\n",
                )],
                config: REPLICATION,
            },
        ),
        (
            "Shutdown handler",
            Template {
                file: "Closer.mint",
                before: "@server\nextends System\nclassName Closer\n",
                after: "",
                support: &[],
                config: "",
            },
        ),
        (
            "Constant",
            Template {
                file: "Host.mint",
                before: "className Host\n",
                after: "var n: number = MAX_COUNT\n",
                support: &[],
                config: "",
            },
        ),
        ("Ready field", member(HOST)),
        ("Reactive field", member(HOST)),
        (
            "Service",
            Template {
                file: "Host.mint",
                before: HOST,
                after: "func Count(): number\n    return #Players:GetPlayers()\nend\n",
                support: &[],
                config: "",
            },
        ),
        (
            "Tagged component",
            whole("Door.mint", "plugins = component\n"),
        ),
        (
            "Type alias",
            Template {
                file: "Host.mint",
                before: HOST,
                after: "var entry: Pair = { key = \"a\", value = 1 }\n",
                support: &[],
                config: "",
            },
        ),
        (
            "Component requirement",
            Template {
                file: "HealthComp.mint",
                before: "extends Component\nclassName HealthComp\n",
                after: "",
                support: &[],
                config: "",
            },
        ),
    ])
}

/// A project that holds one expanded snippet in its template.
fn project_for(template: &Template, expanded: &str, extra_config: &str) -> TempProject {
    let project = TempProject::new(
        "snippet",
        &format!("{}{extra_config}", template.config),
        template.support,
    );
    project.write(
        template.file,
        &format!("{}{expanded}\n{}", template.before, template.after),
    );
    project
}

/// `mint build` in the project: `Ok`, or what it printed.
fn build(project: &TempProject) -> Result<(), String> {
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .current_dir(&project.0)
        .env("NO_COLOR", "1")
        .output()
        .expect("run mint build");
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

// --- Tests -------------------------------------------------------------------

#[test]
fn the_manifest_names_the_snippet_file_of_the_language() {
    let manifest = std::fs::read_to_string(repository().join("zed/extension.toml")).unwrap();
    // A top-level key: it must stand before the first table.
    let top = manifest.split("\n[").next().unwrap();
    assert!(
        top.lines()
            .any(|line| line.trim() == r#"snippets = ["./snippets/mint.json"]"#),
        "zed/extension.toml has no top-level `snippets = [\"./snippets/mint.json\"]`"
    );
    // Zed finds a language's snippets by the file's name: the language name
    // in lower case (`mint.json` for the language `Mint`).
    let config =
        std::fs::read_to_string(repository().join("zed/languages/mint/config.toml")).unwrap();
    assert!(
        config.lines().any(|line| line.trim() == r#"name = "Mint""#),
        "the language is no longer named `Mint`; the snippet file must be renamed with it"
    );
    assert!(repository().join("zed/snippets/mint.json").is_file());
}

#[test]
fn every_snippet_is_one_zed_accepts() {
    let snippets = snippets();
    assert!(snippets.len() >= 20, "only {} snippets", snippets.len());
    let mut prefixes = BTreeSet::new();
    let mut failures = Vec::new();
    for (name, prefix, body) in &snippets {
        // Zed shows a snippet in the menu when at least two characters of
        // its prefix are typed (`has_strong_snippet_prefix_match`).
        if prefix.chars().count() < 2 {
            failures.push(format!(
                "{name}: the prefix `{prefix}` is shorter than 2 characters"
            ));
        }
        if !prefixes.insert(prefix.clone()) {
            failures.push(format!("{name}: the prefix `{prefix}` is used twice"));
        }
        // The language is configured with spaces (`hard_tabs = false`).
        if body.contains('\t') {
            failures.push(format!("{name}: the body has a tab; use four spaces"));
        }
        match expand(body) {
            Ok((text, stops)) => {
                if text.trim().is_empty() {
                    failures.push(format!("{name}: expands to nothing"));
                }
                // Numbered stops are visited in order; a gap is a mistake.
                let numbered: Vec<usize> = stops.iter().copied().filter(|n| *n != 0).collect();
                let expected: Vec<usize> = (1..=numbered.len()).collect();
                if numbered != expected {
                    failures.push(format!("{name}: tab stops {numbered:?} are not 1..n"));
                }
            }
            Err(reason) => failures.push(format!("{name}: Zed would drop it: {reason}")),
        }
    }
    assert!(failures.is_empty(), "FAIL:\n{}", failures.join("\n"));
}

#[test]
fn the_snippet_parser_rejects_what_zed_rejects() {
    // Negative controls for the parser above.
    assert_eq!(
        expand("className ${1:${TM_FILENAME_BASE}}").unwrap_err(),
        "expected an integer"
    );
    assert_eq!(expand("func $name()").unwrap_err(), "expected an integer");
    assert_eq!(
        expand("func ${1:Name").unwrap_err(),
        "expected a closing brace"
    );
    // And what it accepts.
    let (text, stops) = expand("a ${1:b ${2:c}} ${3|x,y|} \\$ $0").unwrap();
    assert_eq!(text, "a b c x $ ");
    assert_eq!(stops, BTreeSet::from([0, 1, 2, 3]));
}

#[test]
fn every_snippet_expands_to_text_that_compiles() {
    let templates = templates();
    let snippets = snippets();
    let mut failures = Vec::new();
    for (name, _, body) in &snippets {
        let Some(template) = templates.get(name.as_str()) else {
            failures.push(format!("{name}: no template in this test; add one"));
            continue;
        };
        let (expanded, _) = match expand(body) {
            Ok(expanded) => expanded,
            Err(reason) => {
                failures.push(format!("{name}: does not parse: {reason}"));
                continue;
            }
        };
        let project = project_for(template, &expanded, "");
        if let Err(output) = build(&project) {
            failures.push(format!(
                "{name}: `mint build` reports errors for\n{}{expanded}\n{}\n{output}",
                template.before, template.after
            ));
        }
    }
    for name in templates.keys() {
        if !snippets.iter().any(|(known, _, _)| known == name) {
            failures.push(format!(
                "{name}: a template for a snippet that does not exist"
            ));
        }
    }
    assert!(failures.is_empty(), "FAIL:\n{}", failures.join("\n\n"));
}

#[test]
fn a_snippet_that_does_not_compile_is_caught() {
    // Negative controls: three bodies of the legacy VS Code extension
    // (`extension/snippets/mint.json`) that were corrected for Zed. Each
    // must fail in the template its corrected form passes in.
    let templates = templates();
    for (name, body, code) in [
        (
            "Match",
            "match ${1:value}\n    case ${2:State.Idle} then\n        $0\nend",
            "MINT0811",
        ),
        (
            "System",
            "--!strict\nextends System\nclassName ${1:Name}\n\non Startup()\n    $0\nend\n\non Shutdown()\nend",
            "MINT1403",
        ),
        (
            "Struct",
            "struct ${1:Stats}\n    ${2:health}: ${3:number} = ${4:100}\nend",
            "MINT0111",
        ),
    ] {
        let (expanded, _) = expand(body).unwrap();
        let project = project_for(&templates[name], &expanded, "");
        let output = build(&project).expect_err(&format!("the legacy `{name}` snippet compiles"));
        assert!(
            output.contains(code),
            "{name}: expected {code} in\n{output}"
        );
    }
}

/// `mint check` with the real luau-lsp on every expanded snippet.
#[test]
#[ignore = "needs the real luau-lsp and rojo; scripts/check-all.sh runs it"]
fn every_snippet_passes_mint_check_with_the_real_luau_lsp() {
    let root = repository();
    let from_env = |name: &str, default: &str| {
        std::env::var_os(name).map_or_else(|| root.join(default), PathBuf::from)
    };
    let mut path = vec![root.join("tools")];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    // `mint.config` takes a path, so `luau-lsp` on PATH is looked up here.
    let analyzer = std::env::var_os("MINT_SNIPPET_LUAU_LSP")
        .map(PathBuf::from)
        .or_else(|| {
            path.iter()
                .map(|directory| directory.join("luau-lsp"))
                .find(|candidate| candidate.is_file())
        })
        .expect("FAIL: no luau-lsp in tools/ or on PATH; set MINT_SNIPPET_LUAU_LSP");
    let definitions = from_env(
        "MINT_SNIPPET_DEFINITIONS",
        "spikes/analyze/globalTypes.d.luau",
    );
    assert!(analyzer.is_file(), "FAIL: no luau-lsp at {analyzer:?}");
    assert!(
        definitions.is_file(),
        "FAIL: no definitions at {definitions:?}"
    );
    let path = std::env::join_paths(path).unwrap();
    let templates = templates();
    let mut failures = Vec::new();
    let mut checked = 0;
    for (name, _, body) in snippets() {
        let (expanded, _) = expand(&body).unwrap();
        let project = project_for(
            &templates[name.as_str()],
            &expanded,
            &format!(
                "analyzer = {}\ndefinitions = {}\n",
                analyzer.display(),
                definitions.display()
            ),
        );
        let output = Command::new(env!("CARGO_BIN_EXE_mint"))
            .args(["check", ".", "--message-format", "json"])
            .current_dir(&project.0)
            .env("NO_COLOR", "1")
            .env("PATH", &path)
            .output()
            .expect("run mint check");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let Ok(value) = serde_json::from_str::<Value>(stdout.trim()) else {
            failures.push(format!(
                "{name}: `mint check` printed no JSON:\n{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            ));
            continue;
        };
        let errors: Vec<String> = value["diagnostics"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter(|item| item["severity"] == "error")
                    .map(|item| {
                        format!(
                            "  {} {}:{} {}",
                            item["code"].as_str().unwrap_or(""),
                            item["file"].as_str().unwrap_or(""),
                            item["line"],
                            item["message"].as_str().unwrap_or("")
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        if errors.is_empty() {
            checked += 1;
        } else {
            failures.push(format!("{name}:\n{}", errors.join("\n")));
        }
    }
    println!(
        "{checked} snippet(s) pass `mint check` with {}",
        analyzer.display()
    );
    assert!(failures.is_empty(), "FAIL:\n{}", failures.join("\n"));
}
