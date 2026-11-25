//! M5: hover, go-to-definition and document symbols. What goes through
//! luau-lsp is driven with the stand-in (`tests/support/fake_luau_lsp.rs`).
mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use support::{Client, TempProject, build, fake_log, fake_luau_lsp, uri};

const BASE: &str = "className Base\n\nvar level: number = 1\n\nfunc Describe(): string\n    return \"base\"\nend\n\nstatic func Twice(value: number): number\n    return value * 2\nend\n";
const HERO: &str = "@server\n@replicated(rate = 15)\nclassName Hero\nextends Base\n\n@replicated var hp: number = 100\nvar label: string = \"é\"\nsignal Died(reason: string)\n\nfunc Damage(amount: number)\n    local left = hp - amount\n    hp = left\n    Died:Fire(\"x\")\n    local doubled = Base.Twice(left)\n    local text = \"é\" .. Describe() .. label\n    level = doubled + amount\n    local HangHere = text\nend\n\nstatic func Make(): Hero\n    return Hero.new()\nend\n";

struct Stage {
    project: TempProject,
    client: Client,
    log: PathBuf,
    hero: PathBuf,
    base: PathBuf,
}

fn stage_with(tag: &str, options: Value) -> Stage {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        tag,
        &format!("plugins = replication\nanalyzer = {}\n", fake.display()),
        &[("Hero.mint", HERO), ("Base.mint", BASE)],
    );
    build(&project.0);
    let log = project.0.join("fake.log");
    let mut client = Client::start_with(&[("FAKE_LUAU_LOG", log.to_str().unwrap())]);
    let mut all = json!({"debounceMs": 20, "onChange": "all", "rojo": fake.display().to_string()});
    for (name, value) in options.as_object().into_iter().flatten() {
        all[name] = value.clone();
    }
    client.initialize(json!({}), all);
    let hero = project.path("Hero.mint");
    let base = project.path("Base.mint");
    client.open(&hero, HERO);
    client.settle();
    assert!(client.all_codes().is_empty(), "{:?}", client.all_codes());
    Stage {
        project,
        client,
        log,
        hero,
        base,
    }
}

fn stage(tag: &str) -> Stage {
    stage_with(tag, json!({}))
}

/// The UTF-16 position of `word` on the first line of `text` that contains
/// `line`, `into` characters into the word.
fn position(text: &str, line: &str, word: &str, into: usize) -> Value {
    let (number, content) = text
        .lines()
        .enumerate()
        .find(|(_, content)| content.contains(line))
        .unwrap_or_else(|| panic!("no line with {line:?}"));
    let at = content.find(line).unwrap() + line.find(word).unwrap();
    json!({"line": number, "character": content[..at].encode_utf16().count() + into})
}

/// The range of `word` on the line of `text` that contains `line`.
fn word_range(text: &str, line: &str, word: &str) -> Value {
    let start = position(text, line, word, 0);
    let mut end = start.clone();
    end["character"] =
        json!(start["character"].as_u64().unwrap() + word.encode_utf16().count() as u64);
    json!({"start": start, "end": end})
}

fn ask(client: &mut Client, method: &str, path: &Path, position: Value) -> Value {
    client.result(
        method,
        json!({"textDocument": {"uri": uri(path)}, "position": position}),
    )
}

/// How many requests with this method the stand-in luau-lsp has received.
fn forwarded(log: &Path, method: &str) -> usize {
    fake_log(log)
        .iter()
        .filter(|message| message["method"] == method)
        .count()
}

#[test]
fn hover_inside_a_body_is_answered_by_luau_lsp_with_the_range_mapped_back() {
    let mut stage = stage("nav-hover");
    // A local: the same column in both texts.
    let hover = ask(
        &mut stage.client,
        "textDocument/hover",
        &stage.hero,
        position(HERO, "local doubled = Base.Twice(left)", "left", 2),
    );
    assert_eq!(hover["contents"]["value"], "fake: left", "{hover}");
    assert_eq!(
        hover["range"],
        word_range(HERO, "local doubled = Base.Twice(left)", "left")
    );

    // A member after a two-byte character: `label` is `self.label` in the
    // generated code, and the columns differ in every encoding.
    let hover = ask(
        &mut stage.client,
        "textDocument/hover",
        &stage.hero,
        position(HERO, "Describe() .. label", "label", 0),
    );
    assert_eq!(hover["contents"]["value"], "fake: label", "{hover}");
    assert_eq!(
        hover["range"],
        word_range(HERO, "Describe() .. label", "label")
    );

    // What luau-lsp was asked is a position in the generated module.
    let sent = fake_log(&stage.log);
    let asked: Vec<&Value> = sent
        .iter()
        .filter(|message| message["method"] == "textDocument/hover")
        .collect();
    assert_eq!(asked.len(), 2);
    let generated = std::fs::read_to_string(stage.project.0.join("out/server/Hero.luau")).unwrap();
    let line = generated
        .lines()
        .position(|line| line.contains("self:Describe() .. self.label"))
        .unwrap();
    let content = generated.lines().nth(line).unwrap();
    assert!(
        asked[1]["params"]["textDocument"]["uri"]
            .as_str()
            .unwrap()
            .ends_with("out/server/Hero.luau")
    );
    assert_eq!(
        asked[1]["params"]["position"],
        json!({"line": line, "character": content.rfind("label").unwrap()}),
        "utf-8 was negotiated with luau-lsp: a byte offset"
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn hover_on_text_that_maps_nowhere_answers_nothing_and_asks_nobody() {
    let mut stage = stage("nav-hover-nowhere");
    for (line, word, why) in [
        ("@replicated var hp", "var", "a declaration keyword"),
        (
            "@replicated var hp",
            "hp",
            "a field declaration is rewritten",
        ),
        (
            "func Damage(amount: number)",
            "amount",
            "a signature is rewritten",
        ),
        (
            "signal Died",
            "Died",
            "a signal declaration generates code elsewhere",
        ),
        ("className Hero", "Hero", "the class header"),
        ("@replicated(rate = 15)", "rate", "an annotation"),
    ] {
        let hover = ask(
            &mut stage.client,
            "textDocument/hover",
            &stage.hero,
            position(HERO, line, word, 1),
        );
        assert!(hover.is_null(), "{why}: {hover}");
    }
    // Past the end of a line, past the end of the file, on blank space.
    for position in [
        json!({"line": 10, "character": 400}),
        json!({"line": 4000, "character": 0}),
        json!({"line": 4, "character": 0}),
        json!({"line": 10, "character": 1}),
    ] {
        let hover = ask(
            &mut stage.client,
            "textDocument/hover",
            &stage.hero,
            position.clone(),
        );
        assert!(hover.is_null(), "{position}: {hover}");
    }
    assert_eq!(forwarded(&stage.log, "textDocument/hover"), 0);
    // A document that is not open, and a malformed request.
    let hover = ask(
        &mut stage.client,
        "textDocument/hover",
        &stage.base,
        json!({"line": 5, "character": 5}),
    );
    assert!(hover.is_null());
    let hover = stage
        .client
        .result("textDocument/hover", json!({"textDocument": 7}));
    assert!(hover.is_null());
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn hover_is_not_answered_from_a_text_luau_lsp_has_not_seen() {
    // A long debounce: the edit is in the buffer, the check has not run.
    let mut stage = stage_with("nav-hover-stale", json!({"debounceMs": 1500}));
    let edited = HERO.replace(
        "    local left = hp - amount\n",
        "\n\n    local left = hp - amount\n",
    );
    stage.client.change(&stage.hero, 2, &edited);
    let hover = ask(
        &mut stage.client,
        "textDocument/hover",
        &stage.hero,
        position(&edited, "local doubled = Base.Twice(left)", "left", 0),
    );
    assert!(
        hover.is_null(),
        "positions of the old text do not apply: {hover}"
    );
    assert_eq!(forwarded(&stage.log, "textDocument/hover"), 0);
    // Once the check has run and luau-lsp has the new text, it is answered.
    stage.client.settle();
    let hover = ask(
        &mut stage.client,
        "textDocument/hover",
        &stage.hero,
        position(&edited, "local doubled = Base.Twice(left)", "left", 0),
    );
    assert_eq!(hover["contents"]["value"], "fake: left");
    assert_eq!(
        hover["range"],
        word_range(&edited, "local doubled = Base.Twice(left)", "left")
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn definition_of_a_local_comes_from_luau_lsp_mapped_to_the_source() {
    let mut stage = stage("nav-def-local");
    let hero_uri = uri(&stage.hero);
    // `left` used on a line Mint rewrites around it; declared two lines up.
    let found = ask(
        &mut stage.client,
        "textDocument/definition",
        &stage.hero,
        position(HERO, "local doubled = Base.Twice(left)", "left", 1),
    );
    assert_eq!(
        found,
        json!([{"uri": hero_uri, "range": word_range(HERO, "local left = hp - amount", "left")}])
    );
    // A parameter: luau-lsp points at the generated signature, which stands
    // for the `func` line; the name is found on that line.
    let found = ask(
        &mut stage.client,
        "textDocument/definition",
        &stage.hero,
        position(HERO, "level = doubled + amount", "amount", 0),
    );
    assert_eq!(
        found,
        json!([{"uri": hero_uri, "range": word_range(HERO, "func Damage(amount: number)", "amount")}])
    );
    assert_eq!(forwarded(&stage.log, "textDocument/definition"), 2);
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn definition_of_classes_and_members_comes_from_mints_index_across_files() {
    let mut stage = stage("nav-def-mint");
    let hero_uri = uri(&stage.hero);
    let base_uri = uri(&stage.base);
    let definition = |client: &mut Client, line: &str, word: &str| {
        ask(
            client,
            "textDocument/definition",
            &stage.hero,
            position(HERO, line, word, 1),
        )
    };
    // A class name: its `className` line, in a file that is not open.
    assert_eq!(
        definition(&mut stage.client, "Base.Twice(left)", "Base"),
        json!({"uri": base_uri, "range": word_range(BASE, "className Base", "Base")})
    );
    assert_eq!(
        definition(&mut stage.client, "extends Base", "Base"),
        json!({"uri": base_uri, "range": word_range(BASE, "className Base", "Base")})
    );
    assert_eq!(
        definition(&mut stage.client, "return Hero.new()", "Hero"),
        json!({"uri": hero_uri, "range": word_range(HERO, "className Hero", "Hero")})
    );
    // `Class.member`: a static func of another class.
    assert_eq!(
        definition(&mut stage.client, "Base.Twice(left)", "Twice"),
        json!({"uri": base_uri, "range": word_range(BASE, "static func Twice", "Twice")})
    );
    assert_eq!(
        forwarded(&stage.log, "textDocument/definition"),
        0,
        "none of these need luau-lsp"
    );

    // A bare member name may be shadowed by a local, so luau-lsp is asked
    // first; it points into generated code, and Mint's index gives the line.
    assert_eq!(
        definition(&mut stage.client, "hp = left", "hp"),
        json!({"uri": hero_uri, "range": word_range(HERO, "@replicated var hp", "hp")})
    );
    assert_eq!(
        definition(&mut stage.client, "Died:Fire", "Died"),
        json!({"uri": hero_uri, "range": word_range(HERO, "signal Died", "Died")})
    );
    // Inherited members: the parent's file.
    assert_eq!(
        definition(&mut stage.client, "Describe() .. label", "Describe"),
        json!({"uri": base_uri, "range": word_range(BASE, "func Describe", "Describe")})
    );
    assert_eq!(
        definition(&mut stage.client, "level = doubled", "level"),
        json!({"uri": base_uri, "range": word_range(BASE, "var level", "level")})
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn definition_of_something_that_maps_nowhere_is_nothing() {
    let mut stage = stage("nav-def-nowhere");
    for (line, word, why) in [
        ("func Damage(amount: number)", "func", "a keyword"),
        (
            "Died:Fire(\"x\")",
            "Fire",
            "a member of something that is not a class",
        ),
        ("Died:Fire(\"x\")", "x", "inside a string"),
        (
            "var label: string",
            "string",
            "a built-in type on a rewritten line",
        ),
        (
            "return Hero.new()",
            "new",
            "generated by Mint, declared nowhere",
        ),
        ("@replicated(rate = 15)", "rate", "an annotation argument"),
    ] {
        let found = ask(
            &mut stage.client,
            "textDocument/definition",
            &stage.hero,
            position(HERO, line, word, 0),
        );
        assert!(found.is_null(), "{why}: {found}");
    }
    let found = ask(
        &mut stage.client,
        "textDocument/definition",
        &stage.hero,
        json!({"line": 900, "character": 3}),
    );
    assert!(found.is_null());
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn definitions_follow_unsaved_edits_and_survive_a_broken_file() {
    let mut stage = stage("nav-def-unsaved");
    let base_uri = uri(&stage.base);
    // Base is open with three new lines above `Twice`, not saved.
    let moved = BASE.replace(
        "static func Twice",
        "-- one\n-- two\n-- three\nstatic func Twice",
    );
    stage.client.open(&stage.base, BASE);
    stage.client.change(&stage.base, 2, &moved);
    stage.client.settle();
    let found = ask(
        &mut stage.client,
        "textDocument/definition",
        &stage.hero,
        position(HERO, "Base.Twice(left)", "Twice", 0),
    );
    assert_eq!(
        found,
        json!({"uri": base_uri, "range": word_range(&moved, "static func Twice", "Twice")})
    );

    // Hero does not compile now; the index of the last good check, with the
    // open buffers read again, still answers, on the lines as they are.
    let broken = HERO.replace(
        "func Damage(amount: number)\n",
        "func Damage(amount: number)\n    local = = 3\n",
    );
    stage.client.change(&stage.hero, 2, &broken);
    stage.client.settle();
    assert!(
        !stage.client.codes(&stage.hero).is_empty(),
        "the file is broken"
    );
    let found = ask(
        &mut stage.client,
        "textDocument/definition",
        &stage.hero,
        position(&broken, "Base.Twice(left)", "Twice", 0),
    );
    assert_eq!(
        found,
        json!({"uri": base_uri, "range": word_range(&moved, "static func Twice", "Twice")})
    );
    let found = ask(
        &mut stage.client,
        "textDocument/definition",
        &stage.hero,
        position(&broken, "    hp = left", "hp", 0),
    );
    assert_eq!(
        found,
        json!({"uri": uri(&stage.hero), "range": word_range(&broken, "@replicated var hp", "hp")}),
        "luau-lsp has no text for a broken file; Mint's index answers"
    );
    // Hover has nothing to stand on while the file does not compile.
    let hover = ask(
        &mut stage.client,
        "textDocument/hover",
        &stage.hero,
        position(&broken, "Base.Twice(left)", "left", 0),
    );
    assert!(hover.is_null());
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn document_symbols_list_the_class_and_its_members() {
    let mut stage = stage("nav-symbols");
    let symbols = stage.client.result(
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri(&stage.hero)}}),
    );
    let class = &symbols[0];
    assert_eq!(symbols.as_array().unwrap().len(), 1);
    assert_eq!(class["name"], "Hero");
    assert_eq!(class["kind"], 5);
    assert_eq!(class["detail"], "extends Base");
    assert_eq!(
        class["selectionRange"],
        word_range(HERO, "className Hero", "Hero")
    );
    assert_eq!(class["range"]["start"], json!({"line": 0, "character": 0}));
    assert_eq!(class["range"]["end"], json!({"line": 21, "character": 3}));
    let listed: Vec<(String, u64, String)> = class["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|child| {
            (
                child["name"].as_str().unwrap().to_owned(),
                child["kind"].as_u64().unwrap(),
                child["detail"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    let expected = [
        ("hp", 8, "@replicated number"),
        ("label", 8, "string"),
        ("Died", 24, "signal(reason)"),
        ("Damage", 6, "(amount: number)"),
        ("Make", 12, "(): Hero"),
    ];
    assert_eq!(
        listed,
        expected
            .iter()
            .map(|(name, kind, detail)| (name.to_string(), *kind, detail.to_string()))
            .collect::<Vec<_>>()
    );
    let hp = &class["children"][0];
    assert_eq!(
        hp["selectionRange"],
        word_range(HERO, "@replicated var hp", "hp")
    );
    assert_eq!(hp["range"]["start"], json!({"line": 5, "character": 0}));
    assert_eq!(hp["range"]["end"], json!({"line": 5, "character": 32}));
    // Every selection range lies inside its range, which LSP requires.
    for child in class["children"].as_array().unwrap() {
        let (range, selection) = (&child["range"], &child["selectionRange"]);
        assert_eq!(range["start"]["line"], selection["start"]["line"]);
        assert!(range["start"]["character"].as_u64() <= selection["start"]["character"].as_u64());
        assert!(selection["end"]["character"].as_u64() <= range["end"]["character"].as_u64());
    }

    // A file that does not parse still has an outline, from what can be read.
    let broken = HERO.replace(
        "signal Died(reason: string)\n",
        "signal Died(reason: string)\nvar = = =\nfunc Later()\nend\n",
    );
    stage.client.change(&stage.hero, 2, &broken);
    stage.client.settle();
    let symbols = stage.client.result(
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri(&stage.hero)}}),
    );
    let names: Vec<&str> = symbols[0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|child| child["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"Later") && names.contains(&"Damage") && names.contains(&"hp"),
        "{names:?}"
    );
    let later = symbols[0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|child| child["name"] == "Later")
        .unwrap();
    assert_eq!(
        later["selectionRange"],
        word_range(&broken, "func Later()", "Later")
    );

    // Not open: nothing, not an error.
    let none = stage.client.result(
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri(&stage.base)}}),
    );
    assert!(none.is_null());
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn navigation_works_without_luau_lsp_as_far_as_mint_knows() {
    let project = TempProject::new(
        "nav-no-luau",
        "plugins = replication\n",
        &[("Hero.mint", HERO), ("Base.mint", BASE)],
    );
    let mut client = Client::start();
    client.initialize(json!({}), json!({"debounceMs": 20, "luauLsp": false}));
    let hero = project.path("Hero.mint");
    client.open(&hero, HERO);
    client.settle();
    let found = ask(
        &mut client,
        "textDocument/definition",
        &hero,
        position(HERO, "Base.Twice(left)", "Twice", 0),
    );
    assert_eq!(found["uri"], uri(&project.path("Base.mint")));
    let found = ask(
        &mut client,
        "textDocument/definition",
        &hero,
        position(HERO, "hp = left", "hp", 0),
    );
    assert_eq!(found["range"], word_range(HERO, "@replicated var hp", "hp"));
    // A local is luau-lsp's to answer.
    let found = ask(
        &mut client,
        "textDocument/definition",
        &hero,
        position(HERO, "Base.Twice(left)", "left", 0),
    );
    assert!(found.is_null());
    let hover = ask(
        &mut client,
        "textDocument/hover",
        &hero,
        position(HERO, "Base.Twice(left)", "left", 0),
    );
    assert!(hover.is_null());
    let symbols = client.result(
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri(&hero)}}),
    );
    assert_eq!(symbols[0]["children"].as_array().unwrap().len(), 5);
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn a_request_luau_lsp_never_answers_is_cancelled_or_times_out() {
    let mut stage = stage("nav-hang");
    let params = json!({
        "textDocument": {"uri": uri(&stage.hero)},
        "position": position(HERO, "local HangHere = text", "HangHere", 2),
    });
    // Cancelled by the editor: answered at once with RequestCancelled.
    stage.client.send(
        &json!({"jsonrpc": "2.0", "id": "h1", "method": "textDocument/hover", "params": params}),
    );
    stage.client.notify("$/cancelRequest", json!({"id": "h1"}));
    let started = std::time::Instant::now();
    let reply = stage.client.response(&json!("h1"));
    assert_eq!(reply["error"]["code"], -32800, "{reply}");
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    // luau-lsp was told too.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while forwarded(&stage.log, "$/cancelRequest") == 0 && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(forwarded(&stage.log, "$/cancelRequest"), 1);

    // Not cancelled: nothing after the patience runs out, and the server
    // has gone on serving meanwhile.
    stage.client.send(
        &json!({"jsonrpc": "2.0", "id": "h2", "method": "textDocument/hover", "params": params}),
    );
    let other = ask(
        &mut stage.client,
        "textDocument/definition",
        &stage.hero,
        position(HERO, "Base.Twice(left)", "Base", 0),
    );
    assert!(other["uri"].as_str().unwrap().ends_with("Base.mint"));
    let started = std::time::Instant::now();
    let reply = stage.client.response(&json!("h2"));
    assert!(
        reply["result"].is_null() && reply.get("error").is_none(),
        "{reply}"
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
    assert_eq!(stage.client.shutdown(), 0);
}
