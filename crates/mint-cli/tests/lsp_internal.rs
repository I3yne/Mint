//! End-to-end check of `luauEngine: "internal"` (Cargo feature `internal-luau`):
//! `mint lsp` type-checks generated Luau in-process and publishes diagnostics
//! that map back to the `.mint` source, without starting luau-lsp.
#![cfg(feature = "internal-luau")]

mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{Client, TempProject, uri};

const HERO: &str = "className Hero\n\nvar hp: number = 100\nvar score = 1\n\nfunc Damage(amount: number): number\n    local left = hp - amount\n    local doubled = left * 2\n    local values = { a = 1, b = 2 }\n    local pick = values.a\n    local combine = function(first: number, second: string): number\n        return first\n    end\n    local call = combine(left, \"x\")\n    local healed = Heal(left)\n    return doubled + pick + call + healed\nend\n\nfunc Heal(amount: number): number\n    return hp + amount\nend\n";

fn internal_client(tag: &str) -> (TempProject, Client, std::path::PathBuf) {
    let project = TempProject::new(tag, "definitions = defs.d.luau\n", &[("Hero.mint", HERO)]);
    std::fs::write(
        project.0.join("defs.d.luau"),
        "declare game: any\ndeclare workspace: any\ndeclare script: any\n",
    )
    .unwrap();
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "luauEngine": "internal",
            "luauDiagnostics": "live",
            "debounceMs": 20,
        }),
    );
    let hero = project.path("Hero.mint");
    client.open(&hero, HERO);
    client.settle();
    (project, client, hero)
}

fn position(text: &str, line: &str, needle: &str, into: usize) -> Value {
    let (number, content) = text
        .lines()
        .enumerate()
        .find(|(_, content)| content.contains(line))
        .unwrap_or_else(|| panic!("no line with {line:?}"));
    let base = content.find(line).unwrap();
    let at = base + content[base..].find(needle).unwrap() + into;
    json!({"line": number, "character": content[..at].encode_utf16().count()})
}

fn word_range(text: &str, line: &str, word: &str) -> Value {
    let start = position(text, line, word, 0);
    let mut end = start.clone();
    end["character"] =
        json!(start["character"].as_u64().unwrap() + word.encode_utf16().count() as u64);
    json!({"start": start, "end": end})
}

fn ask(client: &mut Client, method: &str, path: &Path, position: Value, extra: Value) -> Value {
    let mut params = json!({"textDocument": {"uri": uri(path)}, "position": position});
    for (key, value) in extra.as_object().into_iter().flatten() {
        params[key] = value.clone();
    }
    client.result(method, params)
}

#[test]
fn internal_engine_answers_hover_definition_completion_and_signature() {
    let (project, mut client, hero) = internal_client("internal-nav");
    assert!(
        client.all_codes().is_empty(),
        "{:?}: {:?}",
        client.all_codes(),
        client.shown(&hero)
    );
    assert!(
        !project.0.join("out").exists(),
        "the internal engine needs no generated files on disk"
    );
    assert!(
        !project.0.join(".mint/lsp/sourcemap.json").exists(),
        "the internal engine needs no sourcemap on disk"
    );

    let hover = ask(
        &mut client,
        "textDocument/hover",
        &hero,
        position(HERO, "local doubled = left * 2", "left", 2),
        json!({}),
    );
    let contents = hover["contents"]["value"].as_str().unwrap_or("");
    assert!(contents.contains("number"), "hover: {hover}");
    assert_eq!(
        hover["range"],
        word_range(HERO, "local doubled = left * 2", "left"),
        "hover range maps back to the .mint word"
    );

    let definition = ask(
        &mut client,
        "textDocument/definition",
        &hero,
        position(HERO, "local doubled = left * 2", "left", 1),
        json!({}),
    );
    assert_eq!(
        definition,
        json!([{"uri": uri(&hero), "range": word_range(HERO, "local left = hp - amount", "left")}]),
        "definition of a local"
    );

    let completion = ask(
        &mut client,
        "textDocument/completion",
        &hero,
        position(HERO, "local pick = values.a", "values.a", 7),
        json!({"context": {"triggerKind": 2, "triggerCharacter": "."}}),
    );
    let items = completion["items"].as_array().cloned().unwrap_or_default();
    let has = |label: &str| {
        items.iter().any(|item| {
            item["label"] == label
                && item["detail"].as_str() == Some("number")
                && item["textEdit"]["newText"] == label
        })
    };
    assert!(has("a"), "completion items: {completion:#?}");
    assert!(has("b"), "completion items: {completion:#?}");

    let help = ask(
        &mut client,
        "textDocument/signatureHelp",
        &hero,
        position(HERO, "local call = combine", "combine(left, \"x\")", 14),
        json!({"context": {"triggerKind": 1}}),
    );
    assert_eq!(help["activeParameter"], 1, "signature help: {help}");
    let label = help["signatures"][0]["label"].as_str().unwrap_or("");
    assert!(label.contains("first: number"), "{label}");
    assert!(label.contains("second: string"), "{label}");

    // A method call passes `self` implicitly; the signature lists it first,
    // so the first explicit argument is at parameter 1.
    let help = ask(
        &mut client,
        "textDocument/signatureHelp",
        &hero,
        position(HERO, "local healed = Heal(left)", "Heal(left)", 5),
        json!({"context": {"triggerKind": 1}}),
    );
    assert_eq!(help["activeParameter"], 1, "signature help: {help}");
    let label = help["signatures"][0]["label"].as_str().unwrap_or("");
    assert!(label.contains("Heal"), "{label}");
    assert!(label.contains("amount: number"), "{label}");

    assert!(
        !client.log().contains("luau-lsp start"),
        "internal engine must not start luau-lsp:\n{}",
        client.log()
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn internal_engine_answers_local_references_and_rename() {
    let (_project, mut client, hero) = internal_client("internal-refs");
    let references = |client: &mut Client, include: bool| {
        client.result(
            "textDocument/references",
            json!({
                "textDocument": {"uri": uri(&hero)},
                "position": position(HERO, "local doubled = left * 2", "left", 1),
                "context": {"includeDeclaration": include},
            }),
        )
    };
    let refs = references(&mut client, true);
    let entries = refs.as_array().cloned().unwrap_or_default();
    assert_eq!(entries.len(), 4, "{refs}");
    let expected = [
        word_range(HERO, "local left = hp - amount", "left"),
        word_range(HERO, "local doubled = left * 2", "left"),
        word_range(HERO, "local call = combine", "left"),
        word_range(HERO, "local healed = Heal(left)", "left"),
    ];
    for range in &expected {
        assert!(
            entries
                .iter()
                .any(|entry| entry["uri"] == uri(&hero) && &entry["range"] == range),
            "missing {range}: {refs}"
        );
    }
    let without = references(&mut client, false);
    assert_eq!(without.as_array().map(Vec::len), Some(3), "{without}");

    // A parameter declaration and its use.
    let param = ask(
        &mut client,
        "textDocument/references",
        &hero,
        position(HERO, "local combine = function", "first", 1),
        json!({"context": {"includeDeclaration": true}}),
    );
    assert_eq!(param.as_array().map(Vec::len), Some(2), "{param}");

    let prepared = ask(
        &mut client,
        "textDocument/prepareRename",
        &hero,
        position(HERO, "local doubled = left * 2", "left", 1),
        json!({}),
    );
    assert_eq!(prepared["placeholder"], "left", "{prepared}");
    assert_eq!(
        prepared["range"],
        word_range(HERO, "local doubled = left * 2", "left"),
        "{prepared}"
    );

    let rename = client.result(
        "textDocument/rename",
        json!({
            "textDocument": {"uri": uri(&hero)},
            "position": position(HERO, "local doubled = left * 2", "left", 1),
            "newName": "total",
        }),
    );
    let edits = rename["changes"][uri(&hero)]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(edits.len(), 4, "{rename}");
    let renamed: Vec<&Value> = edits.iter().map(|edit| &edit["range"]).collect();
    for range in &expected {
        assert!(renamed.contains(&&range), "missing {range}: {rename}");
    }
    assert!(
        edits.iter().all(|edit| edit["newText"] == "total"),
        "{rename}"
    );

    // A class member declared in this module: bare `hp` uses, the declaration
    // in the class body included.
    let refs = ask(
        &mut client,
        "textDocument/references",
        &hero,
        position(HERO, "local left = hp - amount", "hp - amount", 0),
        json!({"context": {"includeDeclaration": true}}),
    );
    let entries = refs.as_array().cloned().unwrap_or_default();
    let member_ranges = [
        word_range(HERO, "var hp: number = 100", "hp"),
        word_range(HERO, "local left = hp - amount", "hp"),
        word_range(HERO, "return hp + amount", "hp"),
    ];
    assert_eq!(entries.len(), member_ranges.len(), "{refs}");
    for range in &member_ranges {
        assert!(
            entries.iter().any(|entry| &entry["range"] == range),
            "missing {range}: {refs}"
        );
    }
    let rename = client.result(
        "textDocument/rename",
        json!({
            "textDocument": {"uri": uri(&hero)},
            "position": position(HERO, "local left = hp - amount", "hp - amount", 0),
            "newName": "health",
        }),
    );
    let edits = rename["changes"][uri(&hero)]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(edits.len(), member_ranges.len(), "{rename}");
    for range in &member_ranges {
        assert!(
            edits
                .iter()
                .any(|edit| &edit["range"] == range && edit["newText"] == "health"),
            "missing {range}: {rename}"
        );
    }
    let prepared = ask(
        &mut client,
        "textDocument/prepareRename",
        &hero,
        position(HERO, "local left = hp - amount", "hp - amount", 0),
        json!({}),
    );
    assert_eq!(prepared["placeholder"], "hp", "{prepared}");
    assert_eq!(
        prepared["range"],
        word_range(HERO, "local left = hp - amount", "hp"),
        "{prepared}"
    );

    // A method call `Heal(left)` (generated `self:Heal(left)`).
    let refs = ask(
        &mut client,
        "textDocument/references",
        &hero,
        position(HERO, "local healed = Heal(left)", "Heal(left)", 1),
        json!({"context": {"includeDeclaration": true}}),
    );
    let entries = refs.as_array().cloned().unwrap_or_default();
    let method_ranges = [
        word_range(HERO, "func Heal(amount: number): number", "Heal"),
        word_range(HERO, "local healed = Heal(left)", "Heal"),
    ];
    assert_eq!(entries.len(), method_ranges.len(), "{refs}");
    for range in &method_ranges {
        assert!(
            entries.iter().any(|entry| &entry["range"] == range),
            "missing {range}: {refs}"
        );
    }

    // A field of a local table: declaration inside the table and the use.
    let refs = ask(
        &mut client,
        "textDocument/references",
        &hero,
        position(HERO, "local pick = values.a", "values.a", 7),
        json!({"context": {"includeDeclaration": true}}),
    );
    let entries = refs.as_array().cloned().unwrap_or_default();
    let table_declaration = json!({
        "start": position(HERO, "local values = { a = 1, b = 2 }", "a = 1", 0),
        "end": {
            "line": position(HERO, "local values = { a = 1, b = 2 }", "a = 1", 0)["line"],
            "character": position(HERO, "local values = { a = 1, b = 2 }", "a = 1", 0)["character"].as_u64().unwrap() + 1,
        },
    });
    let use_start = position(HERO, "local pick = values.a", "values.a", 7);
    let table_use = json!({
        "start": use_start,
        "end": {
            "line": use_start["line"],
            "character": use_start["character"].as_u64().unwrap() + 1,
        },
    });
    assert_eq!(entries.len(), 2, "{refs}");
    assert!(
        entries
            .iter()
            .any(|entry| entry["range"] == table_declaration),
        "missing {table_declaration}: {refs}"
    );
    assert!(
        entries.iter().any(|entry| entry["range"] == table_use),
        "missing {table_use}: {refs}"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn internal_engine_answers_member_references_across_files() {
    const SHOP: &str = "className Shop\n\nvar hp: number = 100\n\nfunc Heal(amount: number): number\n    return hp + amount\nend\n";
    const BUYER: &str = "className Buyer\n\nvar shop: Shop = Shop.new()\n\nfunc Run(): number\n    return shop.hp\nend\n";
    let project = TempProject::new(
        "internal-cross-refs",
        "definitions = defs.d.luau\n",
        &[("Shop.mint", SHOP), ("Buyer.mint", BUYER)],
    );
    std::fs::write(
        project.0.join("defs.d.luau"),
        "declare game: any\ndeclare workspace: any\ndeclare script: any\n",
    )
    .unwrap();
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "luauEngine": "internal",
            "luauDiagnostics": "live",
            "debounceMs": 20,
        }),
    );
    let shop = project.path("Shop.mint");
    let buyer = project.path("Buyer.mint");
    client.open(&shop, SHOP);
    client.open(&buyer, BUYER);
    client.settle();
    assert!(
        client.all_codes().is_empty(),
        "{:?}: {:?}",
        client.all_codes(),
        client.shown(&buyer)
    );

    let definition = ask(
        &mut client,
        "textDocument/definition",
        &buyer,
        position(BUYER, "return shop.hp", "shop.hp", 6),
        json!({}),
    );
    assert_eq!(
        definition,
        json!([{"uri": uri(&shop), "range": word_range(SHOP, "var hp: number = 100", "hp")}]),
        "definition of a member declared in another class file"
    );
    let created = ask(
        &mut client,
        "textDocument/definition",
        &buyer,
        position(BUYER, "var shop: Shop = Shop.new()", "new", 1),
        json!({}),
    );
    assert_eq!(
        created,
        json!({"uri": uri(&shop), "range": word_range(SHOP, "className Shop", "Shop")}),
        "definition of the generated Class.new is the class declaration"
    );

    let refs = ask(
        &mut client,
        "textDocument/references",
        &buyer,
        position(BUYER, "return shop.hp", "shop.hp", 6),
        json!({"context": {"includeDeclaration": true}}),
    );
    let entries = refs.as_array().cloned().unwrap_or_default();
    let expected = [
        (uri(&shop), word_range(SHOP, "var hp: number = 100", "hp")),
        (uri(&shop), word_range(SHOP, "return hp + amount", "hp")),
        (uri(&buyer), word_range(BUYER, "return shop.hp", "hp")),
    ];
    assert_eq!(entries.len(), expected.len(), "{refs}");
    for (wanted_uri, wanted_range) in &expected {
        assert!(
            entries
                .iter()
                .any(|entry| entry["uri"].as_str() == Some(wanted_uri.as_str())
                    && &entry["range"] == wanted_range),
            "missing {wanted_uri} {wanted_range}: {refs}"
        );
    }

    let rename = client.result(
        "textDocument/rename",
        json!({
            "textDocument": {"uri": uri(&buyer)},
            "position": position(BUYER, "return shop.hp", "shop.hp", 6),
            "newName": "health",
        }),
    );
    let changes = rename["changes"].as_object().cloned().unwrap_or_default();
    assert_eq!(changes.len(), 2, "{rename}");
    for (wanted_uri, wanted_range) in &expected {
        let file = changes
            .get(wanted_uri)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(
            file.iter()
                .any(|edit| &edit["range"] == wanted_range && edit["newText"] == "health"),
            "missing {wanted_range} in {wanted_uri}: {rename}"
        );
    }

    // The same references and rename from the member declaration line in
    // Shop.mint (matched by class and member name).
    let refs = ask(
        &mut client,
        "textDocument/references",
        &shop,
        position(SHOP, "var hp: number = 100", "hp", 1),
        json!({"context": {"includeDeclaration": true}}),
    );
    let entries = refs.as_array().cloned().unwrap_or_default();
    assert_eq!(entries.len(), expected.len(), "{refs}");
    for (wanted_uri, wanted_range) in &expected {
        assert!(
            entries
                .iter()
                .any(|entry| entry["uri"].as_str() == Some(wanted_uri.as_str())
                    && &entry["range"] == wanted_range),
            "missing {wanted_uri} {wanted_range}: {refs}"
        );
    }
    let prepared = ask(
        &mut client,
        "textDocument/prepareRename",
        &shop,
        position(SHOP, "var hp: number = 100", "hp", 1),
        json!({}),
    );
    assert_eq!(prepared["placeholder"], "hp", "{prepared}");
    assert_eq!(
        prepared["range"],
        word_range(SHOP, "var hp: number = 100", "hp"),
        "{prepared}"
    );
    let rename = client.result(
        "textDocument/rename",
        json!({
            "textDocument": {"uri": uri(&shop)},
            "position": position(SHOP, "var hp: number = 100", "hp", 1),
            "newName": "health",
        }),
    );
    let changes = rename["changes"].as_object().cloned().unwrap_or_default();
    assert_eq!(changes.len(), 2, "{rename}");
    for (wanted_uri, wanted_range) in &expected {
        let file = changes
            .get(wanted_uri)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(
            file.iter()
                .any(|edit| &edit["range"] == wanted_range && edit["newText"] == "health"),
            "missing {wanted_range} in {wanted_uri}: {rename}"
        );
    }
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn internal_engine_finds_inherited_member_references() {
    const BASE: &str = "className Base\n\nvar level: number = 1\n\nfunc Describe(): string\n    return \"base\"\nend\n";
    const HERO: &str = "className Hero\nextends Base\n\nfunc Bump(): string\n    level += 1\n    return Describe()\nend\n";
    const BUYER: &str = "className Buyer\n\nvar hero: Hero = Hero.new()\n\nfunc Read(): number\n    return hero.level\nend\n";
    let project = TempProject::new(
        "internal-inherited-refs",
        "definitions = defs.d.luau\n",
        &[
            ("Base.mint", BASE),
            ("Hero.mint", HERO),
            ("Buyer.mint", BUYER),
        ],
    );
    std::fs::write(
        project.0.join("defs.d.luau"),
        "declare game: any\ndeclare workspace: any\ndeclare script: any\n",
    )
    .unwrap();
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "luauEngine": "internal",
            "luauDiagnostics": "live",
            "debounceMs": 20,
        }),
    );
    let base = project.path("Base.mint");
    let hero = project.path("Hero.mint");
    let buyer = project.path("Buyer.mint");
    client.open(&base, BASE);
    client.open(&hero, HERO);
    client.open(&buyer, BUYER);
    client.settle();
    assert!(
        client.all_codes().is_empty(),
        "{:?}: {:?}",
        client.all_codes(),
        client.shown(&hero)
    );

    // A use through the subclass points at the parent's declaration.
    let definition = ask(
        &mut client,
        "textDocument/definition",
        &hero,
        position(HERO, "level += 1", "level", 1),
        json!({}),
    );
    assert_eq!(
        definition,
        json!([{"uri": uri(&base), "range": word_range(BASE, "var level: number = 1", "level")}]),
        "definition of an inherited member"
    );

    // References from the parent's declaration include the subclass and its
    // caller.
    let refs = ask(
        &mut client,
        "textDocument/references",
        &base,
        position(BASE, "var level: number = 1", "level", 1),
        json!({"context": {"includeDeclaration": true}}),
    );
    let entries = refs.as_array().cloned().unwrap_or_default();
    let expected = [
        (
            uri(&base),
            word_range(BASE, "var level: number = 1", "level"),
        ),
        (uri(&hero), word_range(HERO, "level += 1", "level")),
        (uri(&buyer), word_range(BUYER, "return hero.level", "level")),
    ];
    assert_eq!(entries.len(), expected.len(), "{refs}");
    for (wanted_uri, wanted_range) in &expected {
        assert!(
            entries
                .iter()
                .any(|entry| entry["uri"].as_str() == Some(wanted_uri.as_str())
                    && &entry["range"] == wanted_range),
            "missing {wanted_uri} {wanted_range}: {refs}"
        );
    }
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn internal_engine_index_follows_unsaved_edits_in_another_file() {
    const SHOP: &str = "className Shop\n\nvar hp: number = 100\n";
    const MOVED: &str = "className Shop\n\n-- moved\n\nvar hp: number = 100\n";
    const BUYER: &str = "className Buyer\n\nvar shop: Shop = Shop.new()\n\nfunc Run(): number\n    return shop.hp\nend\n";
    let project = TempProject::new(
        "internal-index-unsaved",
        "definitions = defs.d.luau\n",
        &[("Shop.mint", SHOP), ("Buyer.mint", BUYER)],
    );
    std::fs::write(
        project.0.join("defs.d.luau"),
        "declare game: any\ndeclare workspace: any\ndeclare script: any\n",
    )
    .unwrap();
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "luauEngine": "internal",
            "luauDiagnostics": "live",
            "debounceMs": 20,
        }),
    );
    let shop = project.path("Shop.mint");
    let buyer = project.path("Buyer.mint");
    client.open(&shop, SHOP);
    client.open(&buyer, BUYER);
    client.settle();
    let definition = |client: &mut Client, shop_text: &str| {
        let found = ask(
            client,
            "textDocument/definition",
            &buyer,
            position(BUYER, "return shop.hp", "shop.hp", 6),
            json!({}),
        );
        assert_eq!(
            found,
            json!([{"uri": uri(&shop), "range": word_range(shop_text, "var hp: number = 100", "hp")}]),
            "definition of a member after an edit in another file"
        );
    };
    definition(&mut client, SHOP);
    // Shop is moved on in the editor, not saved: the cached index must follow.
    client.change(&shop, 2, MOVED);
    client.settle();
    definition(&mut client, MOVED);
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn internal_engine_highlights_locals_and_members() {
    let (_project, mut client, hero) = internal_client("internal-highlight");
    let highlights = ask(
        &mut client,
        "textDocument/documentHighlight",
        &hero,
        position(HERO, "local doubled = left * 2", "left", 1),
        json!({}),
    );
    let expected = [
        (word_range(HERO, "local left = hp - amount", "left"), 3),
        (word_range(HERO, "local doubled = left * 2", "left"), 2),
        (
            word_range(HERO, "local call = combine(left, \"x\")", "left"),
            2,
        ),
        (word_range(HERO, "local healed = Heal(left)", "left"), 2),
    ];
    let entries = highlights.as_array().cloned().unwrap_or_default();
    assert_eq!(entries.len(), expected.len(), "{highlights}");
    for (range, kind) in &expected {
        assert!(
            entries
                .iter()
                .any(|entry| &entry["range"] == range && entry["kind"] == json!(kind)),
            "missing {range} kind {kind}: {highlights}"
        );
    }
    let member = ask(
        &mut client,
        "textDocument/documentHighlight",
        &hero,
        position(HERO, "local left = hp - amount", "hp - amount", 0),
        json!({}),
    );
    let member_entries = member.as_array().cloned().unwrap_or_default();
    assert_eq!(member_entries.len(), 3, "{member}");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn internal_engine_finds_definitions_in_the_definitions_file() {
    const SOURCE: &str =
        "className BagUser\n\nfunc Run(): number\n    return workspace.gravity\nend\n";
    const DEFS: &str =
        "declare game: any\ndeclare script: any\ndeclare workspace: { gravity: number }\n";
    let project = TempProject::new(
        "internal-defs-definition",
        "definitions = defs.d.luau\n",
        &[("BagUser.mint", SOURCE)],
    );
    let defs = project.0.join("defs.d.luau");
    std::fs::write(&defs, DEFS).unwrap();
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "luauEngine": "internal",
            "luauDiagnostics": "live",
            "debounceMs": 20,
        }),
    );
    let user = project.path("BagUser.mint");
    client.open(&user, SOURCE);
    client.settle();
    assert!(
        client.all_codes().is_empty(),
        "{:?}: {:?}",
        client.all_codes(),
        client.shown(&user)
    );
    let definition = ask(
        &mut client,
        "textDocument/definition",
        &user,
        position(SOURCE, "return workspace.gravity", "workspace.gravity", 10),
        json!({}),
    );
    assert_eq!(
        definition,
        json!([{"uri": uri(&defs), "range": word_range(DEFS, "declare workspace", "gravity")}]),
        "definition of a property declared in the definitions file"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn internal_engine_shows_mint_declaration_hints() {
    let (_project, mut client, hero) = internal_client("internal-hints");
    let hints = client.result(
        "textDocument/inlayHint",
        json!({
            "textDocument": {"uri": uri(&hero)},
            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 100, "character": 0}},
        }),
    );
    let list = hints.as_array().cloned().unwrap_or_default();
    let line_of = |text: &str| json!(HERO.lines().position(|line| line == text).unwrap());
    assert!(
        list.iter().any(|hint| {
            hint["label"] == ": number" && hint["position"]["line"] == line_of("var score = 1")
        }),
        "expected a declaration hint on `var score = 1`: {hints:#?}"
    );
    assert!(
        list.iter().any(|hint| {
            hint["label"] == ": number"
                && hint["position"]["line"] == line_of("    local left = hp - amount")
                && hint["position"]["character"] == json!(14)
        }),
        "expected a body type hint on `local left`: {hints:#?}"
    );
    let call_line = line_of("    local call = combine(left, \"x\")");
    for label in ["first:", "second:"] {
        assert!(
            list.iter().any(|hint| {
                hint["label"] == label
                    && hint["kind"] == json!(2)
                    && hint["position"]["line"] == call_line
            }),
            "expected a parameter-name hint {label:?} on the call: {hints:#?}"
        );
    }
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn internal_engine_reports_luau_type_errors_without_luau_lsp() {
    const SOURCE: &str =
        "className Two\n\nvar hp: number = 1\n\nfunc Set()\n    hp = \"no\"\nend\n";
    let project = TempProject::new(
        "internal-engine",
        "definitions = defs.d.luau\n",
        &[("Two.mint", SOURCE)],
    );
    std::fs::write(
        project.0.join("defs.d.luau"),
        "declare game: any\ndeclare workspace: any\n",
    )
    .unwrap();
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "luauEngine": "internal",
            "luauDiagnostics": "live",
            "debounceMs": 20,
        }),
    );
    let two = project.path("Two.mint");
    client.open(&two, SOURCE);
    client.settle();
    let shown = client.shown(&two);
    assert!(
        shown.iter().any(|diagnostic| {
            diagnostic["source"] == "luau-lsp"
                && diagnostic["code"]
                    .as_str()
                    .is_some_and(|code| code.starts_with("Luau."))
        }),
        "expected a Luau type diagnostic mapped to {two:?}: {shown:#?}\nlog:\n{}",
        client.log()
    );
    assert!(
        !client.log().contains("luau-lsp start"),
        "internal engine must not start luau-lsp:\n{}",
        client.log()
    );
    assert_eq!(client.shutdown(), 0);
}
