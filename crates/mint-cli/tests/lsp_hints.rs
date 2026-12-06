//! Round 8, M4: inlay hints, taken from luau-lsp and placed in the `.mint`
//! file (D157), driven with the stand-in (`crates/fake-luau-lsp`).
//!
//! The stand-in makes hints from the generated text alone: a type after
//! every `local`, `arg:` in every call, `: Returns` after every `function`
//! signature, `: Param` after the parameters of a function value. So it
//! makes them on the lines Mint generated as well, and a session shows
//! which ones the server keeps and where it puts them. What the real
//! luau-lsp gives is tested in `lsp_hints_real.rs`.
mod support;

use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use support::{Client, TempProject, build, fake_log, fake_luau_lsp, uri};

const HERO: &str = "className Hero\n\nvar position: Vector3 = Vector3.zero\nvar hp: number = 100\nsignal Died(reason: string)\n\nfunc Damage(amount: number, cause: string)\n    local left = hp - amount\n    local note = \"é\"; local far = position.Magnitude\n    Heal(left)\n    Heal(hp)\n    Heal(-left)\n    print(\"é\", Heal(left), Died:Fire(cause))\n    local twice = function(value) return value * 2 end\n    hp = left\nend\n\nfunc Heal(amount: number): number\n    hp += amount\n    return hp\nend\n\nlocal spare = math.max(1, 2)\n";

struct Stage {
    project: TempProject,
    client: Client,
    /// What the stand-in was sent.
    log: PathBuf,
    hero: PathBuf,
    version: i64,
    /// The server's answer to `initialize`.
    hello: Value,
}

#[derive(Default)]
struct Setup<'a> {
    env: &'a [(&'a str, &'a str)],
    options: Value,
    capabilities: Value,
}

impl Stage {
    fn with(tag: &str, setup: Setup<'_>) -> Self {
        let fake = fake_luau_lsp();
        let project = TempProject::new(
            tag,
            &format!("analyzer = {}\n", fake.display()),
            &[("Hero.mint", HERO)],
        );
        build(&project.0);
        let log = project.0.join("fake.log");
        let log_text = log.display().to_string();
        let mut all_env = vec![("FAKE_LUAU_LOG", log_text.as_str())];
        all_env.extend_from_slice(setup.env);
        let mut client = Client::start_with(&all_env);
        let mut all_options = json!({"debounceMs": 20, "rojo": fake.display().to_string()});
        for (name, value) in setup.options.as_object().into_iter().flatten() {
            all_options[name] = value.clone();
        }
        let capabilities = if setup.capabilities.is_null() {
            json!({})
        } else {
            setup.capabilities
        };
        let hello = client.initialize(capabilities, all_options);
        let hero = project.path("Hero.mint");
        client.open(&hero, HERO);
        client.settle();
        Self {
            project,
            client,
            log,
            hero,
            version: 1,
            hello,
        }
    }

    fn new(tag: &str) -> Self {
        Self::with(tag, Setup::default())
    }

    /// Make `text` the buffer of `Hero.mint`.
    fn set(&mut self, text: &str) {
        self.version += 1;
        self.client.change(&self.hero, self.version, text);
    }

    fn params(&self, range: Value) -> Value {
        json!({"textDocument": {"uri": uri(&self.hero)}, "range": range})
    }

    /// The hints for a range of `Hero.mint`.
    fn hints(&mut self, range: Value) -> Value {
        let params = self.params(range);
        self.client.result("textDocument/inlayHint", params)
    }

    /// The hints for the whole file, as `(line, character, label, kind)`.
    fn all(&mut self) -> Vec<(u64, u64, String, u64)> {
        let hints = self.hints(whole());
        listed(&hints)
    }

    /// The requests of one method that the stand-in got.
    fn sent(&self, method: &str) -> Vec<Value> {
        fake_log(&self.log)
            .into_iter()
            .filter(|message| message["method"] == method)
            .collect()
    }

    /// The same, once there are `count` of them: the stand-in writes its
    /// log after the server has answered the editor.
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

    /// The hint counters of the server.
    fn counters(&mut self) -> Value {
        self.client.state()["projects"][0]["hints"].clone()
    }

    /// How often the server asked the editor to ask for hints again.
    fn refreshes(&self) -> usize {
        self.client
            .requests
            .iter()
            .filter(|request| request["method"] == "workspace/inlayHint/refresh")
            .count()
    }

    fn finish(mut self) {
        assert_eq!(self.client.shutdown(), 0, "{}", self.client.log());
    }
}

fn whole() -> Value {
    json!({"start": {"line": 0, "character": 0}, "end": {"line": 1000, "character": 0}})
}

fn lines(first: u64, last: u64) -> Value {
    json!({"start": {"line": first, "character": 0}, "end": {"line": last + 1, "character": 0}})
}

fn listed(hints: &Value) -> Vec<(u64, u64, String, u64)> {
    hints
        .as_array()
        .unwrap_or_else(|| panic!("a list of hints: {hints}"))
        .iter()
        .map(|hint| {
            (
                hint["position"]["line"].as_u64().expect("a line"),
                hint["position"]["character"].as_u64().expect("a character"),
                hint["label"]
                    .as_str()
                    .unwrap_or_else(|| panic!("the label is a string: {hint}"))
                    .to_owned(),
                hint["kind"].as_u64().expect("a kind"),
            )
        })
        .collect()
}

/// A hint on line `line` (0-based) of `text`, before the first `needle` on
/// it or after it, in UTF-16 units as the test client counts.
fn hint(text: &str, line: u64, needle: &str, after: bool, label: &str) -> (u64, u64, String, u64) {
    let content = text.split('\n').nth(line as usize).expect("the line");
    let at = content
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not on line {line}: {content}"));
    let end = if after { at + needle.len() } else { at };
    let kind = if label.ends_with(':') { 2 } else { 1 };
    (
        line,
        content[..end].encode_utf16().count() as u64,
        label.to_owned(),
        kind,
    )
}

/// What the server shows of the stand-in's hints for `HERO`, plus Mint's
/// own declaration hints (`: ()` on unannotated void `func Damage`).
fn expected() -> Vec<(u64, u64, String, u64)> {
    vec![
        hint(HERO, 6, "(amount: number, cause: string)", true, ": ()"),
        hint(HERO, 7, "left", true, ": TypeOf_left"),
        hint(HERO, 8, "note", true, ": TypeOf_note"),
        hint(HERO, 8, "far", true, ": TypeOf_far"),
        // `Heal(left)` is `self:Heal(left)`.
        hint(HERO, 9, "left", false, "arg:"),
        // `Heal(hp)` is `self:Heal(self.hp)`.
        hint(HERO, 10, "hp", false, "arg:"),
        hint(HERO, 11, "-left", false, "arg:"),
        hint(HERO, 12, "\"é\"", false, "arg:"),
        hint(HERO, 12, "left", false, "arg:"),
        hint(HERO, 12, "cause", false, "arg:"),
        hint(HERO, 13, "twice", true, ": TypeOf_twice"),
        hint(HERO, 13, "(value)", true, ": Returns"),
        hint(HERO, 13, "(value", true, ": Param"),
        // A `local` at the top level is Luau that Mint copies.
        hint(HERO, 22, "spare", true, ": TypeOf_spare"),
        hint(HERO, 22, "1", false, "arg:"),
    ]
}

#[test]
fn hints_stand_where_the_author_wrote_the_text() {
    // Once with the positions of luau-lsp in bytes, once in UTF-16 units:
    // line 8 and line 12 have a character of two bytes before a hint.
    for (tag, env) in [
        ("hints-utf8", &[][..]),
        ("hints-utf16", &[("FAKE_LUAU_ENCODING", "utf-16")][..]),
    ] {
        let mut stage = Stage::with(
            tag,
            Setup {
                env,
                ..Setup::default()
            },
        );
        assert_eq!(
            stage.hello["capabilities"]["inlayHintProvider"], true,
            "{}",
            stage.hello
        );
        let hints = stage.hints(whole());
        assert_eq!(listed(&hints), expected(), "{tag}: {hints:#}");
        for hint in hints.as_array().expect("a list") {
            // Text edits are for the generated file, a location points into
            // one, and `data` is for a resolve request that does not exist.
            for key in ["textEdits", "data", "tooltip"] {
                assert!(hint.get(key).is_none(), "{key} is not passed on: {hint}");
            }
            let padded = hint["kind"] == 2;
            assert_eq!(hint["paddingRight"], padded, "{hint}");
            assert_eq!(hint["paddingLeft"], false, "{hint}");
        }
        // luau-lsp was asked once, about the generated module, for whole
        // lines; and it was told which hints to make.
        let asked = stage.sent_soon("textDocument/inlayHint", 1);
        assert_eq!(asked.len(), 1, "{asked:#?}");
        let params = &asked[0]["params"];
        assert!(
            params["textDocument"]["uri"]
                .as_str()
                .is_some_and(|uri| uri.ends_with("/out/shared/Hero.luau")),
            "{params}"
        );
        assert_eq!(params["range"]["start"], json!({"line": 0, "character": 0}));
        assert_eq!(
            params["range"]["end"],
            json!({"line": HERO.split('\n').count(), "character": 0})
        );
        let configured = fake_log(&stage.log)
            .into_iter()
            .find(|message| message["id"] == "configuration")
            .expect("the configuration request was answered");
        let settings = &configured["result"][0]["inlayHints"];
        assert_eq!(settings["parameterNames"], "all", "{configured}");
        assert_eq!(settings["variableTypes"], true);
        assert_eq!(settings["parameterTypes"], true);
        assert_eq!(settings["functionReturnTypes"], true);
        assert_eq!(settings["makeInsertable"], false);
        // The stand-in made hints on every line that has a `local`, a call
        // or a `function`: most of them stand on lines Mint generated.
        let counters = stage.counters();
        assert_eq!(counters["asked"], 1, "{counters}");
        assert_eq!(counters["shown"], expected().len(), "{counters}");
        assert!(
            counters["given"].as_u64().expect("a count") > expected().len() as u64,
            "{counters}"
        );
        stage.finish();
    }
}

#[test]
fn lines_mint_rewrote_get_no_hint() {
    let mut stage = Stage::new("hints-dropped");
    let shown = stage.all();
    // The stand-in gives these, and none of them is shown:
    let generated = std::fs::read_to_string(stage.project.0.join("out/shared/Hero.luau"))
        .expect("the generated module");
    let generated: Vec<&str> = generated.lines().collect();
    // the prologue on line 1 (`local Hero = ...`, `require(...)`),
    assert!(generated[0].contains("local Hero") && generated[0].contains("require("));
    assert!(shown.iter().all(|hint| hint.0 != 0), "{shown:#?}");
    // the two `func` lines, which are `function Hero.Name(self: ...)` there:
    // luau-lsp's `: Returns` is dropped on both; unannotated void `Damage`
    // gets Mint's own `: ()`, while annotated `Heal` gets nothing,
    for line in [6, 17] {
        assert!(
            generated[line].starts_with("function Hero."),
            "{}",
            generated[line]
        );
        assert!(
            shown
                .iter()
                .all(|hint| !(hint.0 == line as u64 && hint.2 == ": Returns")),
            "{shown:#?}"
        );
    }
    assert!(shown.iter().all(|hint| hint.0 != 17), "{shown:#?}");
    // the constructor and what else stands below the last source line,
    let source_lines = HERO.split('\n').count();
    assert!(
        generated[source_lines..]
            .iter()
            .any(|line| line.contains("local self =")),
        "the constructor is generated below the source"
    );
    assert!(
        shown.iter().all(|hint| (hint.0 as usize) < source_lines),
        "{shown:#?}"
    );
    // and a type after the `self` that Mint wrote: no hint stands inside
    // `hp`, `Heal` or `position`, which are longer in the generated line.
    assert_eq!(shown, expected());

    // A `var` line, a signal, an annotation: declarations have no hints,
    // whatever stands on the generated line.
    let text = HERO.replace(
        "signal Died(reason: string)\n",
        "signal Died(reason: string)\nvar names: {string} = {}\n",
    );
    stage.set(&text);
    stage.client.settle();
    let shown = stage.all();
    let generated = stage
        .sent("textDocument/didChange")
        .last()
        .and_then(|change| {
            change["params"]["contentChanges"][0]["text"]
                .as_str()
                .map(str::to_owned)
        })
        .expect("luau-lsp was given the new module");
    let line = generated.lines().nth(5).expect("line 6");
    assert!(line.contains("function __def_names()"), "{line}");
    assert!(shown.iter().all(|hint| hint.0 != 5), "{shown:#?}");
    assert_eq!(shown.len(), expected().len(), "{shown:#?}");

    // A call that goes over lines: the name of the function stands above
    // the argument, and is still looked for.
    let text = HERO.replace("    Heal(left)\n", "    Heal(\n        left)\n");
    stage.set(&text);
    stage.client.settle();
    let shown = stage.all();
    assert!(
        shown.contains(&hint(&text, 10, "left", false, "arg:")),
        "{shown:#?}"
    );
    stage.finish();
}

#[test]
fn only_the_asked_range_is_answered() {
    let mut stage = Stage::new("hints-range");
    let all = expected();
    let within = |from: (u64, u64), to: (u64, u64)| -> Vec<(u64, u64, String, u64)> {
        all.iter()
            .filter(|hint| (hint.0, hint.1) >= from && (hint.0, hint.1) <= to)
            .cloned()
            .collect()
    };
    // Whole lines, as an editor asks for the rows it shows.
    let found = listed(&stage.hints(lines(8, 10)));
    assert_eq!(found, within((8, 0), (11, 0)));
    assert_eq!(found.len(), 4, "{found:#?}");
    // One line.
    let found = listed(&stage.hints(lines(12, 12)));
    assert_eq!(found.len(), 3, "{found:#?}");
    // Part of a line: the second hint of line 8 only. The range is in the
    // editor's units, after a character of two bytes.
    let far = hint(HERO, 8, "far", true, "");
    let range = json!({"start": {"line": 8, "character": far.1 - 1}, "end": {"line": 8, "character": far.1}});
    let found = listed(&stage.hints(range));
    assert_eq!(found, vec![hint(HERO, 8, "far", true, ": TypeOf_far")]);
    // A hint at the end of the range is in it; one before its start is not.
    let range =
        json!({"start": {"line": 8, "character": far.1 + 1}, "end": {"line": 9, "character": 9}});
    let found = listed(&stage.hints(range));
    assert_eq!(found, vec![hint(HERO, 9, "left", false, "arg:")]);
    // Lines without hints, an empty range, a range below the file, a range
    // the wrong way round.
    for range in [
        lines(0, 5),
        lines(14, 21),
        json!({"start": {"line": 7, "character": 0}, "end": {"line": 7, "character": 0}}),
        lines(500, 600),
        json!({"start": {"line": 12, "character": 0}, "end": {"line": 8, "character": 0}}),
    ] {
        assert_eq!(stage.hints(range.clone()), json!([]), "{range}");
    }
    // No range, or one that is not a range: the whole file.
    for range in [
        Value::Null,
        json!("everything"),
        json!({"start": {"line": 3}}),
    ] {
        assert_eq!(listed(&stage.hints(range)), all);
    }
    // luau-lsp was asked for whole lines each time, never for a column of
    // the source.
    let asked = stage.sent_soon("textDocument/inlayHint", 12);
    assert_eq!(asked.len(), 12, "{asked:#?}");
    // The line the range ends on is asked for as a whole.
    assert_eq!(asked[0]["params"]["range"], lines(8, 11));
    assert_eq!(asked[2]["params"]["range"], lines(8, 8));
    assert!(
        asked.iter().all(|request| {
            request["params"]["range"]["start"]["character"] == 0
                && request["params"]["range"]["end"]["character"] == 0
        }),
        "{asked:#?}"
    );

    // Two requests on their way at once (an editor asks per stretch of
    // rows): each gets its own answer.
    let first = stage.params(lines(7, 8));
    let second = stage.params(lines(9, 13));
    stage.client.send(
        &json!({"jsonrpc": "2.0", "id": "first", "method": "textDocument/inlayHint", "params": first}),
    );
    stage.client.send(
        &json!({"jsonrpc": "2.0", "id": "second", "method": "textDocument/inlayHint", "params": second}),
    );
    let second = stage.client.response(&json!("second"));
    assert_eq!(listed(&second["result"]).len(), 9, "{second}");
    let first = stage
        .client
        .responses
        .iter()
        .find(|response| response["id"] == "first")
        .cloned()
        .unwrap_or_else(|| stage.client.response(&json!("first")));
    assert_eq!(listed(&first["result"]).len(), 3, "{first}");
    stage.finish();
}

#[test]
fn an_unsaved_buffer_gets_hints_for_its_text() {
    let mut stage = Stage::new("hints-unsaved");
    let module = stage.project.0.join("out/shared/Hero.luau");
    let built = std::fs::read(&module).expect("the built module");
    // A line typed into the body, not saved.
    let text = HERO.replace(
        "    local left = hp - amount\n",
        "    local extra = Heal(hp)\n    local left = hp - amount\n",
    );
    stage.set(&text);
    stage.client.settle();
    let shown = stage.all();
    let mut wanted = vec![
        hint(&text, 6, "(amount: number, cause: string)", true, ": ()"),
        hint(&text, 7, "extra", true, ": TypeOf_extra"),
        hint(&text, 7, "hp", false, "arg:"),
    ];
    // Everything below line 6 moved down by one line.
    wanted.extend(
        expected()
            .into_iter()
            .filter(|(line, _, _, _)| *line > 6)
            .map(|(line, character, label, kind)| (line + 1, character, label, kind)),
    );
    assert_eq!(shown, wanted);
    // Nothing was written: the file and the build are as they were (D136).
    assert_eq!(
        std::fs::read_to_string(&stage.hero).expect("the source"),
        HERO
    );
    assert_eq!(std::fs::read(&module).expect("the module"), built);
    // The text luau-lsp answered from is the text of the buffer.
    let given = stage
        .sent("textDocument/didChange")
        .last()
        .map(|change| change["params"]["contentChanges"][0]["text"].to_string())
        .unwrap_or_default();
    assert!(
        given.contains("local extra = self:Heal(self.hp)"),
        "{given}"
    );

    // A buffer that does not compile has no generated text: no hints, and
    // luau-lsp is not asked.
    let asked = stage.sent_soon("textDocument/inlayHint", 1).len();
    stage.set(&text.replace("local extra = Heal(hp)", "local extra = Heal("));
    stage.client.settle();
    assert_eq!(stage.hints(whole()), json!([]));
    // They are back when it compiles again.
    stage.set(&text);
    stage.client.settle();
    assert_eq!(stage.all(), wanted);
    assert_eq!(
        stage.sent_soon("textDocument/inlayHint", asked + 1).len(),
        asked + 1
    );

    // A file that is not open, or not in a project, has none.
    let other = json!({"textDocument": {"uri": "file:///nowhere/Other.mint"}, "range": whole()});
    assert_eq!(
        stage.client.result("textDocument/inlayHint", other),
        json!([])
    );
    assert_eq!(
        stage.client.result("textDocument/inlayHint", json!({})),
        json!([])
    );
    stage.client.close(&stage.hero.clone());
    assert_eq!(stage.hints(whole()), json!([]));
    stage.finish();
}

#[test]
fn the_editor_is_told_to_ask_again_when_luau_lsp_has_caught_up() {
    // The check waits two seconds after a change, so a request that comes
    // right behind the change finds luau-lsp with the text before it.
    let mut stage = Stage::with(
        "hints-refresh",
        Setup {
            options: json!({"debounceMs": 2000}),
            capabilities: json!({"workspace": {"inlayHint": {"refreshSupport": true}}}),
            ..Setup::default()
        },
    );
    assert_eq!(stage.all(), expected());
    assert_eq!(stage.refreshes(), 0);
    let text = HERO.replace(
        "local left = hp - amount",
        "local remaining = hp - amount; local left = remaining",
    );
    stage.set(&text);
    assert_eq!(stage.hints(whole()), json!([]), "the check has not run yet");
    assert_eq!(stage.refreshes(), 0);
    assert_eq!(stage.counters()["owed"], 1);
    // Asked twice before the check: still one refresh.
    assert_eq!(stage.hints(lines(0, 5)), json!([]));
    stage.client.settle();
    assert_eq!(stage.refreshes(), 1, "{:#?}", stage.client.requests);
    let request = stage
        .client
        .requests
        .iter()
        .find(|request| request["method"] == "workspace/inlayHint/refresh")
        .expect("the refresh request");
    assert!(request.get("params").is_none(), "{request}");
    assert_eq!(stage.counters()["owed"], 0);
    let shown = stage.all();
    assert!(
        shown.contains(&hint(&text, 7, "remaining", true, ": TypeOf_remaining")),
        "{shown:#?}"
    );
    // Answered requests owe nothing: the next check asks for no refresh.
    stage.set(&text.replace("remaining", "rest"));
    stage.client.settle();
    assert_eq!(stage.refreshes(), 1);

    // Text that does not compile: nothing to show, and no refresh until
    // it compiles again.
    stage.set(&text.replace("local left = remaining", "local left = ("));
    stage.client.settle();
    assert_eq!(stage.hints(whole()), json!([]));
    stage.client.settle();
    assert_eq!(stage.refreshes(), 1);
    stage.set(&text);
    stage.client.settle();
    assert_eq!(stage.refreshes(), 2);
    assert_eq!(stage.all().len(), expected().len() + 1);
    stage.finish();

    // An editor that does not take the request is not sent it.
    let mut stage = Stage::with(
        "hints-no-refresh",
        Setup {
            options: json!({"debounceMs": 2000}),
            ..Setup::default()
        },
    );
    stage.set(&text);
    assert_eq!(stage.hints(whole()), json!([]));
    stage.client.settle();
    assert_eq!(stage.refreshes(), 0, "{:#?}", stage.client.requests);
    assert_eq!(stage.counters()["owed"], 0);
    assert_eq!(stage.all().len(), expected().len() + 1);
    stage.finish();
}

#[test]
fn the_option_switches_hints_off() {
    // `inlayHints: false`: not announced, not answered, and luau-lsp is
    // not told to make any.
    let mut stage = Stage::with(
        "hints-off",
        Setup {
            options: json!({"inlayHints": false}),
            ..Setup::default()
        },
    );
    assert!(
        stage.hello["capabilities"]
            .get("inlayHintProvider")
            .is_none(),
        "{}",
        stage.hello
    );
    assert_eq!(stage.hints(whole()), Value::Null);
    // Hover still goes to luau-lsp: only the hints are off.
    let hover = stage.client.result(
        "textDocument/hover",
        json!({"textDocument": {"uri": uri(&stage.hero)}, "position": {"line": 7, "character": 11}}),
    );
    assert_eq!(hover["contents"]["value"], "fake: left", "{hover}");
    assert!(stage.sent("textDocument/inlayHint").is_empty());
    assert_eq!(stage.sent_soon("textDocument/hover", 1).len(), 1);
    // The stand-in has read the hover request, so it has read the answer
    // to its configuration request, which was sent before.
    let configured = fake_log(&stage.log)
        .into_iter()
        .find(|message| message["id"] == "configuration")
        .expect("the configuration request was answered");
    assert!(
        configured["result"][0].is_object() && configured["result"][0].get("inlayHints").is_none(),
        "{configured}"
    );
    assert_eq!(stage.counters()["asked"], 0);
    stage.finish();

    // Without luau-lsp there is nobody to make them.
    let mut stage = Stage::with(
        "hints-no-luau",
        Setup {
            options: json!({"luauLsp": false}),
            ..Setup::default()
        },
    );
    assert!(
        stage.hello["capabilities"]
            .get("inlayHintProvider")
            .is_none(),
        "{}",
        stage.hello
    );
    assert_eq!(stage.hints(whole()), Value::Null);
    assert!(fake_log(&stage.log).is_empty(), "luau-lsp was not started");
    stage.finish();

    // A value that is not a boolean is ignored: the default is on.
    let mut stage = Stage::with(
        "hints-default",
        Setup {
            options: json!({"inlayHints": "no"}),
            ..Setup::default()
        },
    );
    assert_eq!(stage.hello["capabilities"]["inlayHintProvider"], true);
    assert_eq!(stage.all(), expected());
    stage.finish();
}

#[test]
fn a_request_luau_lsp_does_not_answer_is_still_answered() {
    // Cancelled by the editor while luau-lsp is silent.
    let mut stage = Stage::new("hints-hang");
    let text = HERO.replace(
        "local left = hp - amount",
        "local HintHangHere = 1; local left = hp - amount",
    );
    stage.set(&text);
    stage.client.settle();
    let params = stage.params(whole());
    stage.client.send(
        &json!({"jsonrpc": "2.0", "id": "hints", "method": "textDocument/inlayHint", "params": params}),
    );
    stage.sent_soon("textDocument/inlayHint", 1);
    stage
        .client
        .notify("$/cancelRequest", json!({"id": "hints"}));
    let response = stage.client.response(&json!("hints"));
    assert_eq!(response["error"]["code"], -32800, "{response}");
    assert_eq!(stage.sent_soon("$/cancelRequest", 1).len(), 1);
    // The next request is answered as usual.
    stage.set(HERO);
    stage.client.settle();
    assert_eq!(stage.all(), expected());
    stage.finish();

    // luau-lsp exits on the request: an empty answer, once, and the
    // server goes on.
    let mut stage = Stage::new("hints-crash");
    let text = HERO.replace(
        "local left = hp - amount",
        "local HintCrashHere = 1; local left = hp - amount",
    );
    stage.set(&text);
    stage.client.settle();
    let response = stage
        .client
        .request("textDocument/inlayHint", stage.params(whole()));
    assert_eq!(response["result"], json!([]), "{response}");
    stage.set(HERO);
    stage.client.settle();
    assert_eq!(stage.all(), expected(), "luau-lsp was started again");
    assert!(
        stage.client.responses.is_empty(),
        "every request was answered once: {:#?}",
        stage.client.responses
    );
    stage.finish();
}
