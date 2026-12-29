//! Formatting, code actions, semantic tokens and package-alias definition in
//! `mint lsp` (default build, no luau-lsp started). What Mint's index and the
//! editor's diagnostics can answer without compiling the project or running
//! an analyzer.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{Client, TempProject, uri};

const SHOP: &str = "className Shop\npackage Greeter\nvar hp: number = 1\nsignal Died(reason: string)\nfunc Heal(amount: number)\n    local left = hp - amount\n    hp = left + Greeter.hello(\"x\")\nend\n";

fn project(tag: &str) -> (TempProject, Client, Value) {
    let project = TempProject::new(tag, "", &[("Shop.mint", SHOP)]);
    std::fs::create_dir_all(project.0.join("lib")).unwrap();
    std::fs::write(
        project.0.join("lib/Greeter.luau"),
        "local Greeter = {}\nfunction Greeter.hello(name: string): string\n    return name\nend\nreturn Greeter\n",
    )
    .unwrap();
    std::fs::write(
        project.0.join("mint-packages.json"),
        "{\n  \"Greeter\": {\n    \"$path\": \"lib/Greeter.luau\",\n    \"source\": \"manual\"\n  }\n}\n",
    )
    .unwrap();
    let mut client = Client::start();
    let initialized = client.initialize(json!({}), json!({"luauLsp": false, "debounceMs": 20}));
    (project, client, initialized["capabilities"].clone())
}

fn at(uri: &str, line: u64, character: u64) -> Value {
    json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}})
}

/// Decode the delta-encoded semantic tokens into `(line, start, length, type)`.
fn decode(data: &[u64], legend: &[String]) -> Vec<(u64, u64, u64, String)> {
    let mut out = Vec::new();
    let mut line = 0u64;
    let mut start = 0u64;
    for chunk in data.chunks(5) {
        if chunk.len() < 5 {
            continue;
        }
        let (delta_line, delta_start, length, kind) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        line += delta_line;
        start = if delta_line == 0 {
            start + delta_start
        } else {
            delta_start
        };
        let name = legend
            .get(kind as usize)
            .cloned()
            .unwrap_or_else(|| format!("?{kind}"));
        out.push((line, start, length, name));
    }
    out
}

#[test]
fn formatting_indents_and_keeps_the_text_unchanged_when_clean() {
    let (project, mut client, _) = project("extras-format");
    let shop = project.path("Shop.mint");
    let messy = "className Shop\nfunc Heal(amount: number)\nif amount > 0 then\nprint(amount)\nend   \n\n\nend\n";
    client.open(&shop, messy);
    client.settle();
    let edits = client.result(
        "textDocument/formatting",
        json!({
            "textDocument": {"uri": uri(&shop)},
            "options": {"tabSize": 4, "insertSpaces": true},
        }),
    );
    let list = edits.as_array().cloned().unwrap_or_default();
    assert_eq!(list.len(), 1, "{edits}");
    assert_eq!(
        list[0]["newText"],
        "className Shop\nfunc Heal(amount: number)\n    if amount > 0 then\n        print(amount)\n    end\n\n\nend\n",
        "blank lines stay, trailing spaces go: {edits}"
    );
    assert_eq!(
        list[0]["range"]["start"],
        json!({"line": 0, "character": 0})
    );
    // The text that is already formatted gets no edit.
    client.change(&shop, 2, SHOP);
    client.settle();
    let again = client.result(
        "textDocument/formatting",
        json!({
            "textDocument": {"uri": uri(&shop)},
            "options": {"tabSize": 4, "insertSpaces": true},
        }),
    );
    assert_eq!(again, json!([]));
    // A file outside any project still formats what is open.
    let loose_project = TempProject::empty("extras-format-loose");
    let loose = loose_project.0.join("Loose.mint");
    std::fs::write(&loose, "className A\nfunc F()\nprint(1)\nend\n").unwrap();
    client.open(&loose, "className A\nfunc F()\nprint(1)\nend\n");
    let edits = client.result(
        "textDocument/formatting",
        json!({
            "textDocument": {"uri": uri(&loose)},
            "options": {"tabSize": 4, "insertSpaces": true},
        }),
    );
    assert_eq!(
        edits[0]["newText"], "className A\nfunc F()\n    print(1)\nend\n",
        "{edits}"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn formatting_covers_every_example_without_a_change() {
    fn collect(directory: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "mint") {
                out.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut files = Vec::new();
    collect(&root, &mut files);
    files.sort();
    assert!(files.len() > 20);
    let (_project, mut client, _) = project("extras-format-examples");
    let mut checked = 0;
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        if text.lines().any(|line| line.starts_with('\t')) {
            continue;
        }
        checked += 1;
        client.open(&path, &text);
        let edits = client.result(
            "textDocument/formatting",
            json!({
                "textDocument": {"uri": uri(&path)},
                "options": {"tabSize": 4, "insertSpaces": true},
            }),
        );
        assert_eq!(edits, json!([]), "formatting changed {}", path.display());
    }
    assert!(checked > 20, "checked {checked} examples");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn code_actions_prefix_an_unused_local_with_an_underscore() {
    let (project, mut client, _) = project("extras-actions");
    let shop = project.path("Shop.mint");
    client.open(&shop, SHOP);
    client.settle();
    let unused = json!({
        "range": {"start": {"line": 5, "character": 10}, "end": {"line": 5, "character": 14}},
        "severity": 2,
        "code": "Luau.LocalUnused",
        "source": "luau-lsp",
        "message": "Variable 'left' is never used; prefix with '_' to silence",
    });
    let ask = |client: &mut Client, diagnostics: Vec<Value>| {
        client.result(
            "textDocument/codeAction",
            json!({
                "textDocument": {"uri": uri(&shop)},
                "range": {"start": {"line": 5, "character": 0}, "end": {"line": 5, "character": 20}},
                "context": {"diagnostics": diagnostics, "only": ["quickfix"]},
            }),
        )
    };
    let actions = ask(&mut client, vec![unused.clone(), unused.clone()]);
    let list = actions.as_array().cloned().unwrap_or_default();
    assert_eq!(
        list.len(),
        1,
        "one action for a repeated diagnostic: {actions}"
    );
    assert_eq!(list[0]["kind"], "quickfix");
    assert_eq!(
        list[0]["title"], "Prefix unused variable 'left' with '_'",
        "{actions}"
    );
    let edits = &list[0]["edit"]["changes"][uri(&shop)];
    assert_eq!(edits.as_array().map(Vec::len), Some(1), "{actions}");
    assert_eq!(
        edits[0],
        json!({
            "range": {"start": {"line": 5, "character": 10}, "end": {"line": 5, "character": 14}},
            "newText": "_left",
        })
    );

    // A diagnostic that does not start on the quoted name offers nothing, nor
    // does another code, nor a name that already has the underscore.
    let mut off_name = unused.clone();
    off_name["range"] =
        json!({"start": {"line": 5, "character": 4}, "end": {"line": 5, "character": 9}});
    let mut other = unused.clone();
    other["code"] = json!("Luau.TypeError");
    other["message"] = json!("Type 'number' could not be converted into 'string'");
    let mut already = unused.clone();
    already["message"] = json!("Variable '_left' is never used; prefix with '_' to silence");
    already["range"] =
        json!({"start": {"line": 5, "character": 10}, "end": {"line": 5, "character": 15}});
    let none = ask(&mut client, vec![off_name, other, already]);
    assert_eq!(none, json!([]));

    // A second function's unused local has its own range.
    let unused_other_line = json!({
        "range": {"start": {"line": 5, "character": 10}, "end": {"line": 5, "character": 14}},
        "severity": 2,
        "code": "Luau.LocalUnused",
        "source": "luau-lsp",
        "message": "Variable 'left' is never used; prefix with '_' to silence",
    });
    let ranges: Vec<Value> = ask(&mut client, vec![unused_other_line])
        .as_array()
        .unwrap_or_else(|| panic!("actions"))
        .iter()
        .map(|action| action["edit"]["changes"][uri(&shop)][0]["range"].clone())
        .collect();
    assert_eq!(
        ranges,
        vec![json!({"start": {"line": 5, "character": 10}, "end": {"line": 5, "character": 14}})]
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn semantic_tokens_mark_type_names_package_aliases_and_members() {
    let (project, mut client, capabilities) = project("extras-semantic");
    let shop = project.path("Shop.mint");
    client.open(&shop, SHOP);
    client.settle();
    let inline = "className Hero\nvar hp: number = 1\nsignal Died(reason: string)\nfunc Heal(amount: number)\n    hp = amount\nend\n";
    let hero = project.path("Hero.mint");
    client.open(&hero, inline);
    let answer = client.result(
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri(&shop)}}),
    );
    let data: Vec<u64> = answer["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    assert_eq!(data.len() % 5, 0, "{answer}");
    let legend: Vec<String> = capabilities["semanticTokensProvider"]["legend"]["tokenTypes"]
        .as_array()
        .unwrap_or_else(|| panic!("no semantic legend: {capabilities}"))
        .iter()
        .filter_map(|value| value.as_str().map(str::to_owned))
        .collect();
    let words = |text: &str, tokens: &[(u64, u64, u64, String)]| -> Vec<(String, String)> {
        let lines: Vec<&str> = text.lines().collect();
        tokens
            .iter()
            .map(|(line, start, length, kind)| {
                let content = lines[*line as usize];
                let start = *start as usize;
                let end = start + *length as usize;
                (content[start..end].to_owned(), kind.clone())
            })
            .collect()
    };
    let tokens = decode(&data, &legend);
    let shop_words = words(SHOP, &tokens);
    for wanted in [
        ("Shop", "class"),
        ("Greeter", "namespace"),
        ("hp", "property"),
        ("Died", "event"),
        ("Heal", "method"),
    ] {
        assert!(
            shop_words
                .iter()
                .any(|(word, kind)| word == wanted.0 && kind == wanted.1),
            "missing {wanted:?} in {shop_words:?}"
        );
    }
    // `Greeter` is in the header and in the body: both are coloured, and a
    // string literal is not.
    assert_eq!(
        shop_words
            .iter()
            .filter(|(word, _)| word == "Greeter")
            .count(),
        2,
        "{shop_words:?}"
    );
    assert!(
        !shop_words.iter().any(|(word, _)| word == "x"),
        "a string literal is not a token: {shop_words:?}"
    );

    let answer = client.result(
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri(&hero)}}),
    );
    let data: Vec<u64> = answer["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    let hero_words = words(inline, &decode(&data, &legend));
    assert!(
        hero_words.contains(&("Hero".into(), "class".into())),
        "{hero_words:?}"
    );
    assert_eq!(
        hero_words
            .iter()
            .filter(|(word, kind)| word == "hp" && kind == "property")
            .count(),
        2,
        "the declaration and the use: {hero_words:?}"
    );
    // The enum's name and its variants are coloured in the enum's own file.
    let state = "enum State\n    Idle\n    Run\nend\n";
    let state_path = project.path("State.mint");
    client.open(&state_path, state);
    let answer = client.result(
        "textDocument/semanticTokens/full",
        json!({"textDocument": {"uri": uri(&state_path)}}),
    );
    let data: Vec<u64> = answer["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    let state_words = words(state, &decode(&data, &legend));
    assert!(
        state_words.contains(&("State".into(), "enum".into())),
        "{state_words:?}"
    );
    assert!(
        state_words.contains(&("Idle".into(), "enumMember".into())),
        "{state_words:?}"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn definition_of_a_package_alias_opens_its_module_or_the_mapping_entry() {
    let (project, mut client, _) = project("extras-package");
    let shop = project.path("Shop.mint");
    client.open(&shop, SHOP);
    client.settle();
    let locations = |answer: Value| -> Vec<Value> {
        match answer {
            Value::Array(list) => list,
            Value::Object(_) => vec![answer],
            _ => Vec::new(),
        }
    };
    // Cursor on `Greeter` in the body (`hp = left + Greeter.hello("x")`).
    let found = client.result("textDocument/definition", at(&uri(&shop), 6, 17));
    let found = locations(found);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0]["uri"],
        uri(&project.0.join("lib/Greeter.luau")),
        "{found:?}"
    );
    assert_eq!(
        found[0]["range"]["start"],
        json!({"line": 0, "character": 0})
    );
    // Cursor on the alias in the `package Greeter` header line.
    let header = locations(client.result("textDocument/definition", at(&uri(&shop), 1, 10)));
    assert_eq!(
        header[0]["uri"],
        uri(&project.0.join("lib/Greeter.luau")),
        "{header:?}"
    );
    // Cursor on the member `hello` of the alias (`Greeter.hello`): the
    // declaration line in the package file, same in both engines.
    let member = locations(client.result("textDocument/definition", at(&uri(&shop), 6, 27)));
    assert_eq!(member.len(), 1, "{member:?}");
    assert_eq!(
        member[0]["uri"],
        uri(&project.0.join("lib/Greeter.luau")),
        "{member:?}"
    );
    assert_eq!(
        member[0]["range"],
        json!({"start": {"line": 1, "character": 17}, "end": {"line": 1, "character": 22}}),
        "{member:?}"
    );

    // When the mapped file is missing, the definition opens the mapping entry.
    std::fs::write(
        project.0.join("mint-packages.json"),
        "{\n  \"Greeter\": {\n    \"$path\": \"lib/Missing.luau\",\n    \"source\": \"manual\"\n  }\n}\n",
    )
    .unwrap();
    let fallback = locations(client.result("textDocument/definition", at(&uri(&shop), 6, 17)));
    assert_eq!(fallback.len(), 1, "{fallback:?}");
    assert_eq!(
        fallback[0]["uri"],
        uri(&project.0.join("mint-packages.json")),
        "{fallback:?}"
    );
    assert_eq!(
        fallback[0]["range"]["start"],
        json!({"line": 1, "character": 3}),
        "{fallback:?}"
    );
    assert_eq!(
        fallback[0]["range"]["end"],
        json!({"line": 1, "character": 10}),
        "{fallback:?}"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn the_capabilities_announce_the_new_providers() {
    let (_project, mut client, capabilities) = project("extras-capabilities");
    assert_eq!(
        capabilities["documentFormattingProvider"], true,
        "{capabilities}"
    );
    assert_eq!(
        capabilities["codeActionProvider"]["codeActionKinds"],
        json!(["quickfix"]),
        "{capabilities}"
    );
    assert_eq!(
        capabilities["semanticTokensProvider"]["full"], true,
        "{capabilities}"
    );
    assert_eq!(client.shutdown(), 0);
}
