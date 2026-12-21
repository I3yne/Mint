//! Round 8, M3: completion inside function bodies, through a second
//! luau-lsp (D153, D154), driven with the stand-in (`crates/fake-luau-lsp`).
//!
//! The stand-in answers with what it was asked (`asked: <the generated line
//! up to the cursor>`), so a session shows which line the compiler made of
//! the line being typed and where in it luau-lsp was asked. Its other items
//! are the ones the server has to judge. What the real luau-lsp offers is
//! tested in `lsp_body_real.rs`.
mod support;

use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use support::{Client, TempProject, build, fake_log, fake_luau_lsp, uri};

const HERO: &str = "className Hero\n\nvar position: Vector3 = Vector3.zero\nvar hp: number = 100\nsignal Died(reason: string)\n\nfunc Damage(amount: number)\n    local left = hp - amount\n    hp = left\nend\n\nstatic func Make(): number\n    return 1\nend\n";
const ENEMY: &str =
    "className Enemy\n\nvar speed: number = 1\n\nstatic func Count(): number\n    return 0\nend\n";

struct Stage {
    project: TempProject,
    client: Client,
    /// What the luau-lsp that checks types was sent.
    log: PathBuf,
    /// What the luau-lsp that answers completion was sent.
    completion_log: PathBuf,
    hero: PathBuf,
    version: i64,
    /// The server's answer to `initialize`.
    hello: Value,
}

#[derive(Default)]
struct Setup<'a> {
    env: &'a [(&'a str, &'a str)],
    options: Value,
    /// `analyzer` in mint.config; the stand-in when `None`.
    analyzer: Option<&'a str>,
    /// Leave `out/` empty.
    unbuilt: bool,
}

impl Stage {
    fn with(tag: &str, setup: Setup<'_>) -> Self {
        let fake = fake_luau_lsp();
        let analyzer = setup
            .analyzer
            .map_or_else(|| fake.display().to_string(), str::to_owned);
        let project = TempProject::new(
            tag,
            &format!("analyzer = {analyzer}\n"),
            &[("Hero.mint", HERO), ("Enemy.mint", ENEMY)],
        );
        if !setup.unbuilt {
            build(&project.0);
        }
        let log = project.0.join("fake.log");
        let completion_log = project.0.join("fake.log.completion");
        let log_text = log.display().to_string();
        let mut all_env = vec![("FAKE_LUAU_LOG", log_text.as_str())];
        all_env.extend_from_slice(setup.env);
        let mut client = Client::start_with(&all_env);
        let mut all_options = json!({"debounceMs": 20, "rojo": fake.display().to_string()});
        for (name, value) in setup.options.as_object().into_iter().flatten() {
            all_options[name] = value.clone();
        }
        let hello = client.initialize(
            json!({"textDocument": {"completion": {"completionItem": {"snippetSupport": true}}}}),
            all_options,
        );
        let hero = project.path("Hero.mint");
        client.open(&hero, HERO);
        client.settle();
        Self {
            project,
            client,
            log,
            completion_log,
            hero,
            version: 1,
            hello,
        }
    }

    fn new(tag: &str) -> Self {
        Self::with(tag, Setup::default())
    }

    /// `HERO` with `lines` after the first line of `Damage`'s body. The
    /// first of them is line 8 (0-based).
    fn hero_with(lines: &str) -> String {
        HERO.replace(
            "    local left = hp - amount\n",
            &format!("    local left = hp - amount\n{lines}\n"),
        )
    }

    /// Make `text` the buffer of `Hero.mint`.
    fn set(&mut self, text: &str) {
        self.version += 1;
        self.client.change(&self.hero, self.version, text);
    }

    fn params(&self, number: u64, line: &str) -> Value {
        json!({
            "textDocument": {"uri": uri(&self.hero)},
            "position": {"line": number, "character": line.encode_utf16().count()},
        })
    }

    /// Make `text` the buffer and ask at the end of `line`, which is line
    /// `number` (0-based) of it.
    fn ask_in(&mut self, text: &str, number: u64, line: &str) -> Value {
        assert_eq!(text.split('\n').nth(number as usize), Some(line));
        self.set(text);
        let params = self.params(number, line);
        self.client.result("textDocument/completion", params)
    }

    /// Type `line` into `Damage`, without its `|`, and ask for signature
    /// help where the `|` stands.
    fn signature(&mut self, line: &str) -> Value {
        let (before, after) = line.split_once('|').expect("a `|` marks the cursor");
        self.set(&Self::hero_with(&format!("{before}{after}")));
        let params = self.params(8, before);
        self.client.result("textDocument/signatureHelp", params)
    }

    /// The requests of one method that the completion luau-lsp got.
    fn sent(&self, method: &str) -> Vec<Value> {
        fake_log(&self.completion_log)
            .into_iter()
            .filter(|message| message["method"] == method)
            .collect()
    }

    /// The same, once there are `count` of them: the stand-in writes its log
    /// after the server has answered the editor.
    fn sent_soon(&self, method: &str, count: usize) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let found = self.sent(method);
            if found.len() >= count || Instant::now() >= deadline {
                return found;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Wait until the completion luau-lsp has been asked `count` times.
    fn until_asked(&mut self, count: u64) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.body()["asked"] != count {
            assert!(
                Instant::now() < deadline,
                "luau-lsp was not asked {count} time(s)"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Type `line` into `Damage` and ask at its end.
    fn ask(&mut self, line: &str) -> Value {
        self.ask_in(&Self::hero_with(line), 8, line)
    }

    fn body(&mut self) -> Value {
        self.client.state()["projects"][0]["body"].clone()
    }

    /// The text the completion luau-lsp holds for a generated module.
    fn given(&self, module: &str) -> Option<String> {
        let mut text = None;
        for message in fake_log(&self.completion_log) {
            let params = &message["params"];
            if !params["textDocument"]["uri"]
                .as_str()
                .is_some_and(|uri| uri.ends_with(module))
            {
                continue;
            }
            match message["method"].as_str() {
                Some("textDocument/didOpen") => {
                    text = params["textDocument"]["text"].as_str().map(str::to_owned);
                }
                Some("textDocument/didChange") => {
                    text = params["contentChanges"][0]["text"]
                        .as_str()
                        .map(str::to_owned);
                }
                Some("textDocument/didClose") => text = None,
                _ => {}
            }
        }
        text
    }

    /// The completion requests luau-lsp received.
    fn asked(&self) -> Vec<Value> {
        fake_log(&self.completion_log)
            .into_iter()
            .filter(|message| message["method"] == "textDocument/completion")
            .collect()
    }

    /// Every document text either luau-lsp was given.
    fn every_text(&self) -> Vec<String> {
        fake_log(&self.log)
            .into_iter()
            .chain(fake_log(&self.completion_log))
            .filter_map(|message| {
                let params = &message["params"];
                params["textDocument"]["text"]
                    .as_str()
                    .or_else(|| params["contentChanges"][0]["text"].as_str())
                    .map(str::to_owned)
            })
            .collect()
    }

    fn messages_shown(&self) -> Vec<String> {
        self.client
            .notifications
            .iter()
            .filter(|note| note["method"] == "window/showMessage")
            .map(|note| note["params"]["message"].as_str().unwrap_or("").to_owned())
            .collect()
    }

    fn finish(mut self) {
        assert_eq!(self.client.shutdown(), 0, "{}", self.client.log());
        // Neither luau-lsp was left to read the end of its input without a
        // `shutdown`: the real one prints `terminate called without an
        // active exception` then. The second process is killed (D156).
        let closed: Vec<Value> = fake_log(&self.log)
            .into_iter()
            .chain(fake_log(&self.completion_log))
            .filter(|entry| !entry["end"].is_null())
            .collect();
        assert!(closed.is_empty(), "{closed:#?}");
        drop(self.project);
    }
}

fn labels(result: &Value) -> Vec<String> {
    result["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items in {result:#}"))
        .iter()
        .map(|item| item["label"].as_str().unwrap_or("?").to_owned())
        .collect()
}

fn item<'a>(result: &'a Value, label: &str) -> &'a Value {
    result["items"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["label"] == label))
        .unwrap_or_else(|| panic!("no item `{label}` in {result:#}"))
}

fn has(result: &Value, wanted: &[&str]) {
    let found = labels(result);
    for label in wanted {
        assert!(
            found.iter().any(|known| known == label),
            "`{label}` is missing in {found:?}"
        );
    }
}

fn lacks(result: &Value, unwanted: &[&str]) {
    let found = labels(result);
    for label in unwanted {
        assert!(
            !found.iter().any(|known| known == label),
            "`{label}` is offered in {found:?}"
        );
    }
}

fn range(line: u64, from: u64, to: u64) -> Value {
    json!({"start": {"line": line, "character": from}, "end": {"line": line, "character": to}})
}

/// The answer when there is nothing to offer.
fn nothing() -> Value {
    json!({"isIncomplete": false, "items": []})
}

#[test]
fn a_member_of_a_field_is_asked_about_on_the_line_the_compiler_made() {
    let mut stage = Stage::new("body-field");
    assert_eq!(
        stage.hello["capabilities"]["completionProvider"]["triggerCharacters"],
        json!(["@", ".", ":", " "])
    );
    // The first request starts luau-lsp and waits for it.
    let result = stage.ask("    position.");
    assert_eq!(result["isIncomplete"], false);
    // `position` is a field: only the compiler knows it is `self.position`.
    has(
        &result,
        &["asked: self.position.", "memberOne", "memberTwo"],
    );
    // The items keep what luau-lsp said of them, after Mint's own.
    assert_eq!(item(&result, "memberOne")["kind"], 5);
    assert_eq!(item(&result, "memberOne")["sortText"], "10");
    assert_eq!(item(&result, "memberTwo")["sortText"], "11");

    // What luau-lsp was given is a module that compiled, without the marker
    // and without the word the compiler needed in its place.
    let given = stage.given("Hero.luau").expect("Hero.luau was given");
    assert_eq!(
        given.split('\n').nth(8),
        Some("    self.position."),
        "{given}"
    );
    assert!(given.contains("function Hero.Damage("), "{given}");
    for text in stage.every_text() {
        assert!(!text.contains("__mint_cursor__"), "{text}");
    }
    // Asked once, at the end of that line, as the character that was typed.
    let asked = stage.asked();
    assert_eq!(asked.len(), 1, "{asked:#?}");
    assert_eq!(
        asked[0]["params"]["position"],
        json!({"line": 8, "character": 18})
    );
    assert_eq!(
        asked[0]["params"]["context"],
        json!({"triggerKind": 2, "triggerCharacter": "."})
    );
    let body = stage.body();
    assert_eq!(body["state"], "Ready");
    assert_eq!(body["started"], 1);
    assert_eq!(body["asked"], 1);

    // A second request uses the same process.
    let again = stage.ask("    position:");
    has(&again, &["asked: self.position:", "memberOne"]);
    assert_eq!(stage.body()["started"], 1);
    assert_eq!(
        stage.asked()[1]["params"]["context"],
        json!({"triggerKind": 2, "triggerCharacter": ":"})
    );
    stage.finish();
}

#[test]
fn a_member_of_a_local_keeps_an_edit_on_text_the_author_wrote() {
    let mut stage = Stage::new("body-local");
    // A two-byte character before the cursor: the stand-in counts in bytes
    // (utf-8), the editor in UTF-16 units.
    let line = "    local note = \"é\"; left.";
    let result = stage.ask(line);
    has(&result, &["asked: local note = \"é\"; left.", "memberOne"]);
    let end = line.encode_utf16().count() as u64;
    assert_eq!(end, 27);
    // An edit at the cursor: the same place in the source line.
    assert_eq!(
        item(&result, "EditHere")["textEdit"]["range"],
        range(8, end, end)
    );
    assert_eq!(item(&result, "EditHere")["textEdit"]["newText"], "EditHere");
    // An edit over the whole line so far: the line is the same text in the
    // generated module, so the edit means the same in the source.
    assert_eq!(
        item(&result, "EditLine")["textEdit"]["range"],
        range(8, 4, end)
    );
    assert_eq!(
        stage.asked()[0]["params"]["position"],
        json!({"line": 8, "character": line.len()})
    );
    stage.finish();
}

#[test]
fn positions_are_converted_when_luau_lsp_only_speaks_utf16() {
    let mut stage = Stage::with(
        "body-utf16",
        Setup {
            env: &[("FAKE_LUAU_ENCODING", "utf-16")],
            ..Setup::default()
        },
    );
    let line = "    local note = \"é\"; left.";
    let result = stage.ask(line);
    has(&result, &["asked: local note = \"é\"; left.", "memberOne"]);
    assert_eq!(
        item(&result, "EditLine")["textEdit"]["range"],
        range(8, 4, 27)
    );
    assert_eq!(
        stage.asked()[0]["params"]["position"],
        json!({"line": 8, "character": 27})
    );
    stage.finish();
}

#[test]
fn a_member_of_a_project_class_is_asked_about_in_a_module_that_requires_it() {
    let mut stage = Stage::new("body-class");
    // `Hero.mint` does not mention `Enemy` anywhere else: the `require` is
    // in the generated module only because the copy with the marker was
    // compiled.
    let result = stage.ask("    Enemy.");
    has(&result, &["asked: Enemy.", "memberOne", "memberTwo"]);
    let given = stage.given("Hero.luau").unwrap();
    assert!(
        given.contains("local Enemy = require(script.Parent.Enemy)"),
        "{given}"
    );
    assert_eq!(given.split('\n').nth(8), Some("    Enemy."));
    // The module on disk is what luau-lsp reads for `Enemy`: not opened.
    assert_eq!(stage.given("Enemy.luau"), None);
    stage.finish();
}

#[test]
fn a_half_typed_member_is_asked_about_with_what_was_typed() {
    let mut stage = Stage::new("body-half");
    let line = "    local size = position.Mag";
    let result = stage.ask(line);
    has(
        &result,
        &["asked: local size = self.position.Mag", "memberOne"],
    );
    // The typed word is replaced: in the source it stands at 26..29.
    assert_eq!(
        item(&result, "EditHere")["textEdit"]["range"],
        range(8, 26, 29)
    );
    // The line is not the same text up to the cursor (`self.` was added):
    // an edit over all of it has no place in the source.
    lacks(&result, &["EditLine"]);
    let asked = stage.asked();
    assert_eq!(asked[0]["params"]["context"], json!({"triggerKind": 1}));
    // More statements may follow on the line.
    let result = stage.ask("    if position.");
    has(&result, &["asked: if self.position.", "memberOne"]);
    let result = stage.ask("    print(position.X, position.");
    has(&result, &["asked: print(self.position.X, self.position."]);
    stage.finish();
}

#[test]
fn items_that_map_nowhere_are_dropped_and_the_rest_is_cleaned() {
    let mut stage = Stage::new("body-nowhere");
    let result = stage.ask("    position.");
    // A generated name; an import at the top of the generated module; an
    // edit on another line; an edit over text that is not in the source.
    lacks(
        &result,
        &["__generated", "ImportMe", "EditElsewhere", "EditLine"],
    );
    // No item edits anything but the cursor's line.
    for item in result["items"].as_array().unwrap() {
        assert!(item.get("additionalTextEdits").is_none(), "{item}");
        if let Some(edit) = item.get("textEdit") {
            assert_eq!(edit["range"], range(8, 13, 13), "{item}");
        }
    }
    // A VS Code command and luau-lsp's own data mean nothing to the editor.
    let kept = item(&result, "WithCommand");
    assert!(kept.get("command").is_none(), "{kept}");
    assert!(kept.get("data").is_none(), "{kept}");
    assert_eq!(kept["insertText"], "WithCommand($1)");
    assert_eq!(kept["insertTextFormat"], 2);
    let body = stage.body();
    assert_eq!(body["received"], 9, "{body}");
    assert_eq!(body["kept"], 5, "{body}");
    stage.finish();
}

#[test]
fn a_free_name_gets_mints_names_and_the_names_luau_lsp_and_the_compiler_share() {
    let mut stage = Stage::new("body-free");
    let result = stage.ask("    le");
    // Mint's own: statement keywords, the class's members without `self`,
    // the classes of the project.
    has(
        &result,
        &[
            "local", "if", "position", "hp", "Damage", "Died", "Hero", "Enemy",
        ],
    );
    assert_eq!(item(&result, "hp")["kind"], 5);
    assert_eq!(item(&result, "hp")["detail"], "var hp: number");
    assert_eq!(item(&result, "hp")["textEdit"]["range"], range(8, 4, 6));
    // luau-lsp's: a local of the function, a global the compiler knows,
    // `self`, a keyword that is a value.
    has(&result, &["left", "print", "self", "true"]);
    assert_eq!(item(&result, "left")["kind"], 6);
    // Not kept: a global the compiler rejects (MINT0320), the locals of the
    // generated module, luau-lsp's statement keywords (Mint's `local` is the
    // one in the list), names that are not in the file.
    lacks(
        &result,
        &["_G", "mt", "__mint_Object", "WithCommand", "EditHere"],
    );
    assert_eq!(
        labels(&result)
            .iter()
            .filter(|label| *label == "local")
            .count(),
        1
    );
    assert_eq!(item(&result, "local")["kind"], 14);
    assert_eq!(item(&result, "local")["detail"], "a local variable");
    let given = stage.given("Hero.luau").unwrap();
    assert_eq!(given.split('\n').nth(8), Some("    le"), "{given}");
    assert_eq!(
        stage.asked()[0]["params"]["position"],
        json!({"line": 8, "character": 6})
    );

    // In a value: no statement keywords.
    let result = stage.ask("    local size = ");
    has(
        &result,
        &["hp", "position", "Enemy", "left", "print", "true"],
    );
    lacks(&result, &["local", "if"]);
    // In a static function: no instance members.
    let text = HERO.replace("    return 1\n", "    return \n");
    let result = stage.ask_in(&text, 12, "    return ");
    has(&result, &["Make", "Hero", "Enemy", "print"]);
    lacks(&result, &["hp", "position", "Damage", "Died"]);
    stage.finish();
}

#[test]
fn outside_a_function_body_luau_lsp_is_not_asked() {
    let mut stage = Stage::new("body-outside");
    let text = HERO.replace("signal Died", "@\nsignal Died");
    let result = stage.ask_in(&text, 4, "@");
    has(&result, &["ready"]);
    // A name being declared, a comment, a string.
    for line in ["    local na", "    -- position.", "    print(\"position."] {
        assert_eq!(stage.ask(line), nothing(), "{line}");
    }
    let body = stage.body();
    assert_eq!(body["started"], 0, "{body}");
    assert_eq!(body["state"], "Idle");
    assert!(!stage.completion_log.exists());
    stage.finish();
}

#[test]
fn another_file_that_does_not_compile_leaves_mints_own_items() {
    let mut stage = Stage::new("body-broken");
    let enemy = stage.project.path("Enemy.mint");
    stage
        .client
        .open(&enemy, "className Enemy\n\nvar speed: number = \n");
    stage.client.settle();
    assert!(!stage.client.codes(&enemy).is_empty());
    // No copy of the buffer compiles: there is no generated line to ask
    // about, and nothing is guessed.
    assert_eq!(stage.ask("    position."), nothing());
    let result = stage.ask("    le");
    has(&result, &["local", "hp", "Hero"]);
    lacks(&result, &["left", "print"]);
    let body = stage.body();
    assert_eq!(body["asked"], 0, "{body}");
    assert_eq!(body["started"], 0, "{body}");

    // Mended (unsaved): the next request is answered in full.
    stage.client.change(&enemy, 2, ENEMY);
    let result = stage.ask("    position.");
    has(&result, &["asked: self.position.", "memberOne"]);
    stage.finish();
}

#[test]
fn unsaved_text_of_another_file_is_what_luau_lsp_reads() {
    let mut stage = Stage::new("body-unsaved");
    let enemy = stage.project.path("Enemy.mint");
    let changed = format!("{ENEMY}\nfunc Roar()\nend\n");
    stage.client.open(&enemy, &changed);
    let result = stage.ask("    Enemy.new():");
    has(&result, &["asked: Enemy.new():", "memberOne"]);
    // `Enemy.luau` on disk is the built one, without `Roar`: the checked
    // text is given in its place.
    let given = stage.given("Enemy.luau").expect("Enemy.luau was given");
    assert!(given.contains("function Enemy.Roar("), "{given}");
    let on_disk = std::fs::read_to_string(stage.project.0.join("out/shared/Enemy.luau")).unwrap();
    assert!(!on_disk.contains("Roar"));

    // Saved and built: luau-lsp reads the file again.
    std::fs::write(&enemy, &changed).unwrap();
    stage.client.save(&enemy);
    build(&stage.project.0);
    stage.client.settle();
    let result = stage.ask("    Enemy.");
    has(&result, &["asked: Enemy."]);
    assert_eq!(stage.given("Enemy.luau"), None);
    stage.finish();
}

#[test]
fn the_text_for_completion_never_reaches_the_diagnostics() {
    let mut stage = Stage::new("body-diagnostics");
    // The line being typed does not compile, so the luau-lsp that checks
    // types keeps the last text that did. The copy that compiles for
    // completion holds a word the stand-in reports as a type error.
    let lines = "    position.\n    local TypeErrorHere = 1";
    let text = Stage::hero_with(lines);
    let result = stage.ask_in(&text, 8, "    position.");
    has(&result, &["asked: self.position.", "memberOne"]);
    stage.client.settle();
    let shown = stage.client.shown(&stage.hero);
    assert!(
        shown
            .iter()
            .all(|diagnostic| diagnostic["source"] == "mint"),
        "{shown:#?}"
    );
    assert!(
        stage
            .client
            .codes(&stage.hero)
            .contains(&"MINT0301".to_owned())
    );
    // The completion process was given the word; the other was not.
    assert!(stage.given("Hero.luau").unwrap().contains("TypeErrorHere"));
    for message in fake_log(&stage.log) {
        assert!(!message.to_string().contains("TypeErrorHere"), "{message}");
        assert_ne!(message["method"], "textDocument/completion");
    }
    stage.finish();
}

#[test]
fn body_completion_can_be_switched_off() {
    let mut stage = Stage::with(
        "body-off",
        Setup {
            options: json!({"bodyCompletion": false}),
            ..Setup::default()
        },
    );
    assert_eq!(
        stage.hello["capabilities"]["completionProvider"]["triggerCharacters"],
        json!(["@", ":", " "])
    );
    assert_eq!(stage.ask("    position."), nothing());
    let result = stage.ask("    le");
    has(&result, &["local", "hp", "Enemy"]);
    lacks(&result, &["left", "print"]);
    let body = stage.body();
    assert_eq!(body["started"], 0, "{body}");
    assert!(!stage.completion_log.exists());
    stage.finish();
}

#[test]
fn without_luau_lsp_mints_items_are_the_answer_and_the_message_comes_once() {
    for (tag, options) in [
        ("body-missing", json!({})),
        ("body-luau-off", json!({"luauLsp": false})),
    ] {
        let mut stage = Stage::with(
            tag,
            Setup {
                options: options.clone(),
                analyzer: Some("/nonexistent/luau-lsp"),
                ..Setup::default()
            },
        );
        let before = stage.messages_shown();
        if options["luauLsp"] == false {
            assert!(before.is_empty(), "{before:?}");
            assert_eq!(
                stage.hello["capabilities"]["completionProvider"]["triggerCharacters"],
                json!(["@", ":", " "])
            );
        } else {
            assert_eq!(before.len(), 1, "{before:?}");
            assert!(before[0].contains("luau-lsp"), "{before:?}");
        }
        let started = Instant::now();
        assert_eq!(stage.ask("    position."), nothing());
        let result = stage.ask("    le");
        has(&result, &["local", "hp"]);
        lacks(&result, &["left"]);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "answered at once"
        );
        stage.client.settle();
        // Nothing is said a second time.
        assert_eq!(stage.messages_shown(), before);
        assert_eq!(stage.body()["started"], 0);
        stage.finish();
    }
}

#[test]
fn type_checking_and_completion_work_without_a_build() {
    let mut stage = Stage::with(
        "body-unbuilt",
        Setup {
            unbuilt: true,
            ..Setup::default()
        },
    );
    assert_eq!(stage.messages_shown(), Vec::<String>::new());
    let result = stage.ask("    le");
    has(&result, &["local", "hp"]);
    let body = stage.body();
    assert!(body["asked"].as_u64().unwrap_or(0) >= 1, "{body}");
    stage.finish();
}

#[test]
fn while_external_rojo_fails_no_item_of_luau_lsp_is_shown() {
    let tag = "body-rojo";
    let mut stage = Stage::with(
        tag,
        Setup {
            env: &[("FAKE_ROJO_FAILS", "1")],
            ..Setup::default()
        },
    );
    let before = stage.messages_shown();
    assert_eq!(before.len(), 1, "{before:?}");
    assert!(before[0].contains("rojo sourcemap"), "{before:?}");
    assert_eq!(stage.ask("    position."), nothing(), "{tag}");
    let result = stage.ask("    le");
    has(&result, &["local", "hp"]);
    lacks(&result, &["left"]);
    stage.client.settle();
    assert_eq!(stage.messages_shown(), before, "{tag}");
    let body = stage.body();
    assert_eq!(body["asked"], 0, "{tag}: {body}");
    assert!(stage.asked().is_empty());
    stage.finish();
}

#[test]
fn a_luau_lsp_that_exits_is_started_again_three_times_and_then_left() {
    let mut stage = Stage::new("body-crash");
    let lines = "    position.\n    local CompletionCrashHere = 1";
    let text = Stage::hero_with(lines);
    for round in 1..=3 {
        assert_eq!(
            stage.ask_in(&text, 8, "    position."),
            nothing(),
            "round {round}"
        );
        let body = stage.body();
        assert_eq!(body["started"], round, "{body}");
        assert_eq!(
            body["state"],
            if round < 3 { "Idle" } else { "GaveUp" },
            "{body}"
        );
    }
    // Not started a fourth time, and answered at once.
    let started = Instant::now();
    assert_eq!(stage.ask("    position."), nothing());
    let result = stage.ask("    le");
    has(&result, &["local", "hp"]);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(stage.body()["started"], 3);
    let logged: Vec<&str> = stage
        .client
        .notifications
        .iter()
        .filter(|note| note["method"] == "window/logMessage")
        .filter_map(|note| note["params"]["message"].as_str())
        .filter(|message| message.contains("completion"))
        .collect();
    assert_eq!(logged.len(), 3, "{logged:?}");
    assert!(logged[2].contains("not started again"), "{logged:?}");
    // The server and its diagnostics live on.
    stage.set(&HERO.replace("hp = left", "hp = "));
    stage.client.settle();
    assert!(
        stage
            .client
            .codes(&stage.hero)
            .contains(&"MINT0301".to_owned())
    );
    stage.finish();
}

#[test]
fn a_luau_lsp_that_does_not_answer_costs_five_seconds_once() {
    let mut stage = Stage::new("body-hang");
    let lines = "    le\n    local CompletionHangHere = 1";
    let text = Stage::hero_with(lines);
    let started = Instant::now();
    let result = stage.ask_in(&text, 8, "    le");
    let took = started.elapsed();
    // Mint's own items, after the wait.
    has(&result, &["local", "hp"]);
    lacks(&result, &["left", "print"]);
    assert_eq!(result["isIncomplete"], false);
    assert!(took >= Duration::from_secs(4), "{took:?}");
    assert!(took < Duration::from_secs(12), "{took:?}");
    // luau-lsp is told the answer is not wanted any more.
    let cancelled = stage.sent_soon("$/cancelRequest", 1);
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0]["params"]["id"], stage.asked()[0]["id"]);
    // The process is kept, and answers the next request.
    let result = stage.ask("    position.");
    has(&result, &["memberOne"]);
    assert_eq!(stage.body()["started"], 1);
    stage.finish();
}

#[test]
fn a_cancelled_request_is_answered_as_cancelled_and_luau_lsp_is_told() {
    let mut stage = Stage::new("body-cancel");
    let lines = "    position.\n    local CompletionHangHere = 1";
    let text = Stage::hero_with(lines);
    stage.set(&text);
    let params = stage.params(8, "    position.");
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "typed", "method": "textDocument/completion", "params": params,
    }));
    // Until luau-lsp has been asked.
    let deadline = Instant::now() + Duration::from_secs(20);
    while stage.body()["asked"] != 1 {
        assert!(Instant::now() < deadline, "luau-lsp was never asked");
        std::thread::sleep(Duration::from_millis(20));
    }
    stage
        .client
        .notify("$/cancelRequest", json!({"id": "typed"}));
    let response = stage.client.response(&json!("typed"));
    assert_eq!(response["error"]["code"], -32800, "{response}");
    stage.client.settle();
    assert_eq!(stage.sent_soon("$/cancelRequest", 1).len(), 1);
    stage.finish();
}

#[test]
fn a_newer_request_takes_the_place_of_an_older_one() {
    let mut stage = Stage::new("body-newer");
    stage.set(&Stage::hero_with("    position."));
    let first = stage.params(8, "    position.");
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "first", "method": "textDocument/completion", "params": first,
    }));
    stage.set(&Stage::hero_with("    position.Ma"));
    let second = stage.params(8, "    position.Ma");
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "second", "method": "textDocument/completion", "params": second,
    }));
    // Both are answered; the newer one in full.
    let first = stage.client.response(&json!("first"));
    assert!(first.get("error").is_none(), "{first}");
    assert!(first["result"]["items"].is_array(), "{first}");
    let second = stage.client.response(&json!("second"));
    has(&second["result"], &["asked: self.position.Ma", "memberOne"]);
    stage.finish();
}

#[test]
fn a_request_that_waits_when_the_server_shuts_down_is_answered() {
    let mut stage = Stage::new("body-stop");
    let lines = "    le\n    local CompletionHangHere = 1";
    stage.set(&Stage::hero_with(lines));
    let params = stage.params(8, "    le");
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "waiting", "method": "textDocument/completion", "params": params,
    }));
    let deadline = Instant::now() + Duration::from_secs(20);
    while stage.body()["asked"] != 1 {
        assert!(Instant::now() < deadline, "luau-lsp was never asked");
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = fake_log(&stage.completion_log)[0]["params"]["processId"].clone();
    assert!(pid.is_number());
    // `shutdown` answers the waiting request with Mint's items first.
    stage
        .client
        .send(&json!({"jsonrpc": "2.0", "id": "bye", "method": "shutdown"}));
    let waiting = stage.client.response(&json!("waiting"));
    has(&waiting["result"], &["local", "hp"]);
    let bye = stage.client.response(&json!("bye"));
    assert!(bye.get("error").is_none(), "{bye}");
    stage.client.notify("exit", Value::Null);
    assert_eq!(stage.client.wait(), 0);
    // The luau-lsp that checks types is asked to stop; the one for
    // completion holds nothing of value and is ended.
    let methods: Vec<String> = fake_log(&stage.log)
        .iter()
        .filter_map(|message| message["method"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(
        methods.last().map(String::as_str),
        Some("exit"),
        "{methods:?}"
    );
}

fn label(result: &Value) -> &str {
    result["signatures"][0]["label"].as_str().unwrap_or("")
}

#[test]
fn signature_help_is_luau_lsps_answer_for_the_call_the_compiler_made() {
    let mut stage = Stage::new("sign");
    assert_eq!(
        stage.hello["capabilities"]["signatureHelpProvider"],
        json!({"triggerCharacters": ["(", ","]})
    );
    // A method called as Mint writes it is a call on `self` in the module;
    // the bracket that is still open is not luau-lsp's to wonder about.
    let result = stage.signature("    Damage(|");
    assert_eq!(label(&result), "asked: self:Damage(|)", "{result}");
    // The whole answer is passed on: it has no position of the module in it.
    assert_eq!(
        result,
        json!({
            "signatures": [{"label": "asked: self:Damage(|)", "parameters": [{"label": [0, 5]}]}],
            "activeSignature": 0,
            "activeParameter": 0,
        })
    );
    // With the bracket an editor closes by itself; with a name, a number
    // and a string being typed; at a later argument.
    for (line, wanted) in [
        ("    Damage(|)", "asked: self:Damage(|)"),
        ("    Damage(le|)", "asked: self:Damage(le|)"),
        ("    Damage(left|, 2)", "asked: self:Damage(left|, 2)"),
        ("    Damage(12|)", "asked: self:Damage(12|)"),
        ("    Damage(1.5|)", "asked: self:Damage(1.5|)"),
        ("    Damage(1, |", "asked: self:Damage(1, |)"),
        (
            "    Damage(position.X, hp|)",
            "asked: self:Damage(self.position.X, hp|)",
        ),
        ("    print(\"so|me\")", "asked: print(\"so|me\")"),
        ("    print(\"so|", "asked: print(\"so|\")"),
        ("    print(\"it's\", |", "asked: print(\"it's\", |)"),
        (
            "    local low = math.min(hp, |)",
            "asked: local low = math.min(self.hp, |)",
        ),
        ("    if Enemy.Count(|", "asked: if Enemy.Count(|) then end"),
    ] {
        let result = stage.signature(line);
        assert_eq!(label(&result), wanted, "`{line}`: {result}");
    }
    // The module that was asked about is the one of the file.
    let asked = stage.sent("textDocument/signatureHelp");
    assert_eq!(asked.len(), 13);
    for request in &asked {
        let uri = request["params"]["textDocument"]["uri"].as_str().unwrap();
        assert!(uri.ends_with("/out/shared/Hero.luau"), "{uri}");
        assert!(request["params"].get("context").is_none());
    }
    // Nothing of it reached the luau-lsp that checks types.
    assert!(
        !fake_log(&stage.log)
            .iter()
            .any(|message| message["method"] == "textDocument/signatureHelp")
    );
    assert!(
        stage
            .every_text()
            .iter()
            .all(|text| !text.contains("__mint_cursor__"))
    );
    stage.finish();
}

#[test]
fn signature_help_is_nothing_where_no_call_is_open_or_luau_lsp_knows_none() {
    let mut stage = Stage::new("sign-none");
    // No bracket is open at the cursor: luau-lsp is not asked at all.
    for line in [
        "    Damage(1)|",
        "    hp = le|",
        "    |",
        "    -- Damage(|",
        "    local text = \"Damage(|\"",
    ] {
        assert_eq!(stage.signature(line), Value::Null, "`{line}`");
    }
    assert_eq!(stage.body()["asked"], 0);
    // Outside an expression (signature parameter list, annotation parens): luau-lsp is not asked.
    let params = stage.params(6, "func Damage(");
    assert_eq!(
        stage.client.result("textDocument/signatureHelp", params),
        Value::Null
    );
    assert_eq!(stage.body()["asked"], 0);
    // A line that does not compile whatever stands at the cursor.
    assert_eq!(stage.signature("    local = Damage(|"), Value::Null);
    assert_eq!(stage.body()["asked"], 0);
    // A document the server does not know.
    let result = stage.client.result(
        "textDocument/signatureHelp",
        json!({
            "textDocument": {"uri": "file:///nowhere/Other.mint"},
            "position": {"line": 0, "character": 0},
        }),
    );
    assert_eq!(result, Value::Null);
    // Round 15D: inside a `var` initializer call expression, signatureHelp DOES answer.
    stage.set(&HERO.replace("var hp: number = 100", "var hp: number = math.max(1, 2)"));
    let params = stage.params(3, "var hp: number = math.max(");
    let init_sig = stage.client.result("textDocument/signatureHelp", params);
    assert!(init_sig["signatures"].is_array(), "{init_sig}");
    stage.finish();
}

#[test]
fn signature_help_is_not_announced_without_luau_lsp() {
    for (tag, options) in [
        ("sign-off-body", json!({"bodyCompletion": false})),
        ("sign-off-luau", json!({"luauLsp": false})),
    ] {
        let mut stage = Stage::with(
            tag,
            Setup {
                options,
                ..Setup::default()
            },
        );
        assert!(
            stage.hello["capabilities"]
                .get("signatureHelpProvider")
                .is_none(),
            "{}",
            stage.hello
        );
        // An editor that asks all the same gets nothing, not an error.
        assert_eq!(stage.signature("    Damage(|"), Value::Null);
        assert_eq!(stage.body()["started"], 0);
        assert!(!stage.completion_log.exists());
        stage.finish();
    }
}

#[test]
fn signature_help_and_completion_wait_side_by_side() {
    // An editor asks for both after `(`: neither takes the other's place.
    let mut stage = Stage::new("sign-both");
    stage.set(&Stage::hero_with("    Damage("));
    let params = stage.params(8, "    Damage(");
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "menu", "method": "textDocument/completion", "params": params,
    }));
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "help", "method": "textDocument/signatureHelp", "params": params,
    }));
    let menu = stage.client.response(&json!("menu"));
    has(&menu["result"], &["hp", "left", "print"]);
    let help = stage.client.response(&json!("help"));
    assert_eq!(label(&help["result"]), "asked: self:Damage(|)", "{help}");
    // A newer request for signature help takes the place of an older one,
    // which is answered with nothing.
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "older", "method": "textDocument/signatureHelp", "params": params,
    }));
    stage.set(&Stage::hero_with("    Damage(1, "));
    let params = stage.params(8, "    Damage(1, ");
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "newer", "method": "textDocument/signatureHelp", "params": params,
    }));
    let older = stage.client.response(&json!("older"));
    assert!(older.get("error").is_none(), "{older}");
    let newer = stage.client.response(&json!("newer"));
    assert_eq!(
        label(&newer["result"]),
        "asked: self:Damage(1, |)",
        "{newer}"
    );
    stage.finish();
}

#[test]
fn signature_help_that_gets_no_answer_is_nothing_after_five_seconds() {
    let mut stage = Stage::new("sign-hang");
    let started = Instant::now();
    let result = stage.signature("    Damage(|\n    local CompletionHangHere = 1");
    let took = started.elapsed();
    assert_eq!(result, Value::Null);
    assert!(took >= Duration::from_secs(4), "{took:?}");
    assert!(took < Duration::from_secs(12), "{took:?}");
    let cancelled = stage.sent_soon("$/cancelRequest", 1);
    assert_eq!(cancelled.len(), 1);
    assert_eq!(
        cancelled[0]["params"]["id"],
        stage.sent("textDocument/signatureHelp")[0]["id"]
    );
    // The process is kept.
    let result = stage.signature("    Damage(|");
    assert_eq!(label(&result), "asked: self:Damage(|)");
    assert_eq!(stage.body()["started"], 1);
    stage.finish();
}

#[test]
fn waiting_signature_help_is_answered_when_cancelled_and_at_shutdown() {
    let mut stage = Stage::new("sign-stop");
    stage.set(&Stage::hero_with(
        "    Damage(\n    local CompletionHangHere = 1",
    ));
    let params = stage.params(8, "    Damage(");
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "dropped", "method": "textDocument/signatureHelp", "params": params,
    }));
    stage.until_asked(1);
    stage
        .client
        .notify("$/cancelRequest", json!({"id": "dropped"}));
    let response = stage.client.response(&json!("dropped"));
    assert_eq!(response["error"]["code"], -32800, "{response}");
    // Both kinds wait when the server is told to shut down.
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "help", "method": "textDocument/signatureHelp", "params": params,
    }));
    stage.client.send(&json!({
        "jsonrpc": "2.0", "id": "menu", "method": "textDocument/completion", "params": params,
    }));
    stage.until_asked(3);
    stage
        .client
        .send(&json!({"jsonrpc": "2.0", "id": "bye", "method": "shutdown"}));
    let help = stage.client.response(&json!("help"));
    assert!(help.get("error").is_none(), "{help}");
    assert_eq!(help["result"], Value::Null, "{help}");
    let menu = stage.client.response(&json!("menu"));
    has(&menu["result"], &["hp"]);
    let bye = stage.client.response(&json!("bye"));
    assert!(bye.get("error").is_none(), "{bye}");
    stage.client.notify("exit", Value::Null);
    assert_eq!(stage.client.wait(), 0);
}

#[test]
fn every_request_is_answered_once_whatever_comes_between() {
    // An editor waits for an answer without limit, so each request gets
    // exactly one: here 300 steps of edits, requests of both kinds that are
    // not waited for, and cancellations, in an order fixed by the seed.
    let mut stage = Stage::new("body-storm");
    let lines = [
        "    position.",
        "    position.Ma",
        "    le",
        "    Damage(",
        "    Damage(1, ",
        "    Enemy.new():",
        "    print(\"so",
        "    local = (",
        "    if position.",
        "",
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    let mut line = lines[0];
    stage.set(&Stage::hero_with(line));
    let mut sent: Vec<(String, &str)> = Vec::new();
    let mut cancelled: Vec<String> = Vec::new();
    for step in 0..300 {
        match random(8) {
            0 | 1 => {
                line = lines[random(lines.len())];
                stage.set(&Stage::hero_with(line));
            }
            2..=4 => {
                let id = format!("menu-{step}");
                let params = stage.params(8, line);
                stage.client.send(&json!({
                    "jsonrpc": "2.0", "id": id, "method": "textDocument/completion", "params": params,
                }));
                sent.push((id, "textDocument/completion"));
            }
            5 | 6 => {
                let id = format!("help-{step}");
                let params = stage.params(8, line);
                stage.client.send(&json!({
                    "jsonrpc": "2.0", "id": id, "method": "textDocument/signatureHelp", "params": params,
                }));
                sent.push((id, "textDocument/signatureHelp"));
            }
            _ => {
                if !sent.is_empty() {
                    let id = sent[sent.len() - 1 - random(sent.len().min(3))].0.clone();
                    stage.client.notify("$/cancelRequest", json!({"id": id}));
                    cancelled.push(id);
                }
            }
        }
    }
    assert!(sent.len() > 100, "{}", sent.len());
    stage.client.settle();
    let mut answers: std::collections::HashMap<String, Vec<Value>> = Default::default();
    for response in &stage.client.responses {
        if let Some(id) = response["id"].as_str() {
            answers
                .entry(id.to_owned())
                .or_default()
                .push(response.clone());
        }
    }
    let mut full = 0;
    for (id, method) in &sent {
        let found = answers.get(id).map_or(&[][..], Vec::as_slice);
        assert_eq!(found.len(), 1, "{id} ({method}): {found:?}");
        let response = &found[0];
        if let Some(error) = response.get("error") {
            // Only a request the editor withdrew.
            assert_eq!(error["code"], -32800, "{id}: {response}");
            assert!(cancelled.contains(id), "{id}: {response}");
        } else if *method == "textDocument/completion" {
            assert!(response["result"]["items"].is_array(), "{id}: {response}");
            full += usize::from(
                labels(&response["result"])
                    .iter()
                    .any(|label| label == "memberOne" || label == "print"),
            );
        } else {
            let result = &response["result"];
            assert!(
                result.is_null() || label(result).starts_with("asked: "),
                "{id}: {response}"
            );
            full += usize::from(!result.is_null());
        }
    }
    // Not all of them were pushed aside: luau-lsp did answer.
    assert!(full > 0);
    // One process did it, and nothing typed for it reached the other.
    let body = stage.body();
    assert_eq!(body["started"], 1, "{body}");
    assert_eq!(body["state"], "Ready", "{body}");
    assert!(
        stage
            .every_text()
            .iter()
            .all(|text| !text.contains("__mint_cursor__"))
    );
    stage.finish();
}
