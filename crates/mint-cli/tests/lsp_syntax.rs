//! Per-project `mint.toml` in the language server: diagnostics, completion,
//! document symbols, formatting and cross-file navigation with renamed
//! keywords and brace blocks.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{Client, TempProject, uri};

const TOML: &str = r#"
[syntax]
blocks = "braces"

[syntax.keywords]
extends = "inherits"
className = "kind"
var = "field"
func = "fn"
signal = "event"
private = "hidden"
static = "shared"
interface = "contract"
"#;

const HERO: &str = "kind Hero {\ninherits Base\nfield hp: number = 1\nfield hp: string = \"x\"\nevent Died()\nfn Heal(amount: number) {\n    hp += amount\n}\n}\n";

const BASE: &str = "kind Base {\nfield level: number = 1\n}\n";

fn project(tag: &str, files: &[(&str, &str)]) -> TempProject {
    let project = TempProject::new(tag, "", files);
    std::fs::write(project.0.join("mint.toml"), TOML).unwrap();
    project
}

fn position(text: &str, line: &str, word: &str, into: usize) -> Value {
    let (number, content) = text
        .lines()
        .enumerate()
        .find(|(_, content)| content.contains(line))
        .unwrap_or_else(|| panic!("no line with {line:?}"));
    let at = content.find(line).unwrap() + line.find(word).unwrap();
    json!({"line": number, "character": content[..at].encode_utf16().count() + into})
}

fn ask(client: &mut Client, method: &str, path: &Path, position: Value) -> Value {
    client.result(
        method,
        json!({"textDocument": {"uri": uri(path)}, "position": position}),
    )
}

fn range(line: u64, start: u64, end: u64) -> Value {
    json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}})
}

#[test]
fn diagnostics_use_renamed_keywords_braces_and_original_columns() {
    let project = project("syntax-diag", &[("Hero.mint", HERO), ("Base.mint", BASE)]);
    let mut client = Client::ready();
    let hero = project.path("Hero.mint");
    client.open(&hero, HERO);
    client.settle();
    let shown = client.shown(&hero);
    let duplicate = shown
        .iter()
        .find(|diagnostic| {
            diagnostic["range"]["start"]["line"] == 3
        })
        .unwrap_or_else(|| panic!("no diagnostic on the second field in {shown:#?}"));
    // `field hp` has `hp` at column 6; canonical `var hp` would put it at 4.
    assert_eq!(duplicate["range"], range(3, 6, 8), "{shown:#?}");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn document_symbols_and_selection_ranges_use_the_original_text() {
    let project = project("syntax-symbols", &[("Hero.mint", HERO), ("Base.mint", BASE)]);
    let mut client = Client::ready();
    let hero = project.path("Hero.mint");
    client.open(&hero, HERO);
    client.settle();
    let symbols = client.result(
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri(&hero)}}),
    );
    let class = &symbols[0];
    assert_eq!(class["name"], "Hero");
    assert_eq!(class["selectionRange"], range(0, 5, 9), "{symbols:#?}");
    let children = class["children"].as_array().unwrap();
    let hp = children
        .iter()
        .find(|child| child["name"] == "hp")
        .unwrap_or_else(|| panic!("{symbols:#?}"));
    // `field hp` has `hp` at column 6; canonical `var hp` would put it at 4.
    assert_eq!(hp["selectionRange"], range(2, 6, 8), "{symbols:#?}");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn formatting_preserves_custom_keywords_and_braces() {
    let project = project("syntax-format", &[("Hero.mint", HERO)]);
    let messy = "kind Hero {\nfield hp: number = 1\nfn Heal(amount: number) {\nreturn hp + amount\n}\n}\n";
    let expected = "kind Hero {\nfield hp: number = 1\nfn Heal(amount: number) {\n    return hp + amount\n}\n}\n";
    let mut client = Client::ready();
    let hero = project.path("Hero.mint");
    client.open(&hero, messy);
    let edits = client.result(
        "textDocument/formatting",
        json!({
            "textDocument": {"uri": uri(&hero)},
            "options": {"tabSize": 4, "insertSpaces": true},
        }),
    );
    assert_eq!(edits[0]["newText"], expected, "{edits:#?}");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn completion_and_definition_work_with_custom_syntax() {
    let project = project("syntax-completion", &[("Hero.mint", HERO), ("Base.mint", BASE)]);
    let mut client = Client::ready();
    let hero = project.path("Hero.mint");
    let base = project.path("Base.mint");
    client.open(&hero, HERO);
    client.open(&base, BASE);
    client.settle();

    let definition = ask(
        &mut client,
        "textDocument/definition",
        &hero,
        position(HERO, "inherits Base", "Base", 1),
    );
    assert_eq!(
        definition,
        json!({"uri": uri(&base), "range": range(0, 5, 9)}),
        "{definition:#?}"
    );

    // At the start of a file, the keywords are the project's renamed ones,
    // not the canonical Mint spellings.
    let fresh = project.path("Fresh.mint");
    client.open(&fresh, "");
    let completion = client.result(
        "textDocument/completion",
        json!({
            "textDocument": {"uri": uri(&fresh)},
            "position": {"line": 0, "character": 0},
        }),
    );
    let labels: Vec<&str> = completion["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["label"].as_str())
        .collect();
    for expected in ["inherits", "kind", "field", "fn", "event", "contract"] {
        assert!(labels.contains(&expected), "{expected} missing from {labels:?}");
    }
    for canonical in ["extends", "className", "var", "func"] {
        assert!(!labels.contains(&canonical), "{canonical} in {labels:?}");
    }
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn invalid_syntax_config_is_reported_in_the_language_server() {
    let project = TempProject::new(
        "syntax-invalid",
        "",
        &[("Hero.mint", "className Hero\nvar hp: number = 1\n")],
    );
    std::fs::write(
        project.0.join("mint.toml"),
        "[syntax.keywords]\nvar = \"local\"\n",
    )
    .unwrap();
    let mut client = Client::ready();
    let hero = project.path("Hero.mint");
    client.open(&hero, "className Hero\nvar hp: number = 1\n");
    client.settle();
    let all = client.all_codes();
    assert!(
        all.iter()
            .any(|(file, codes)| file.ends_with("mint.toml") && codes.iter().any(|c| c == "MINT0001")
                || file.ends_with("Hero.mint") && !codes.is_empty()),
        "no syntax-config diagnostic in {all:?}\nstderr:\n{}",
        client.log()
    );
    assert_eq!(client.shutdown(), 0);
}
