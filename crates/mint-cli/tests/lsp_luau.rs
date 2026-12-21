//! M4: type checking through luau-lsp, driven with a stand-in luau-lsp
//! (`crates/fake-luau-lsp`). Nothing here runs the real program;
//! `docs/LSP.md` lists what that leaves unproven.
mod support;

use serde_json::{Value, json};
use std::path::PathBuf;
use support::{Client, TempProject, build, fake_log, fake_luau_lsp, uri};

const HERO: &str = "className Hero\n\nvar label: string\nvar hp: number = 100\nsignal Died(reason: string)\n\nfunc Damage(amount: number)\n    local note = \"é\"; local left = hp - amount\n    hp = left\nend\n";

struct Stage {
    project: TempProject,
    client: Client,
    log: PathBuf,
    hero: PathBuf,
}

/// A built project with `Hero.mint`, a server whose luau-lsp and Rojo are
/// the stand-in, and `Hero.mint` open with `text`.
fn stage_with(tag: &str, config: &str, env: &[(&str, &str)], options: Value, text: &str) -> Stage {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        tag,
        &format!("analyzer = {}\n{config}", fake.display()),
        &[("Hero.mint", HERO)],
    );
    build(&project.0);
    let log = project.0.join("fake.log");
    let log_text = log.display().to_string();
    let mut all_env = vec![("FAKE_LUAU_LOG", log_text.as_str())];
    all_env.extend_from_slice(env);
    let mut client = Client::start_with(&all_env);
    let mut all_options =
        json!({"debounceMs": 20, "onChange": "all", "rojo": fake.display().to_string()});
    for (name, value) in options.as_object().into_iter().flatten() {
        all_options[name] = value.clone();
    }
    client.initialize(json!({}), all_options);
    let hero = project.path("Hero.mint");
    client.open(&hero, text);
    client.settle();
    Stage {
        project,
        client,
        log,
        hero,
    }
}

fn stage(tag: &str, text: &str) -> Stage {
    stage_with(tag, "", &[], json!({}), text)
}

fn range(line: u64, from: u64, to: u64) -> Value {
    json!({"start": {"line": line, "character": from}, "end": {"line": line, "character": to}})
}

fn from(list: &[Value], source: &str) -> Vec<Value> {
    list.iter()
        .filter(|diagnostic| diagnostic["source"] == source)
        .cloned()
        .collect()
}

/// `window/showMessage` texts.
fn shown_messages(client: &Client) -> Vec<(u64, String)> {
    client
        .notifications
        .iter()
        .filter(|note| note["method"] == "window/showMessage")
        .map(|note| {
            (
                note["params"]["type"].as_u64().unwrap_or(0),
                note["params"]["message"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

fn luau_state(client: &mut Client) -> Value {
    client.state()["projects"][0]["luau"].clone()
}

#[test]
fn a_finding_on_text_the_author_wrote_is_shown_at_that_text() {
    // The line has a two-byte character before the marker, and `hp` becomes
    // `self.hp` in the generated code: the column differs in bytes, in
    // UTF-16 units and by the inserted `self.`.
    let text = HERO.replace("hp - amount", "hp - amount; local TypeErrorHere = left");
    let mut stage = stage("luau-exact", &text);
    let shown = stage.client.shown(&stage.hero);
    let luau = from(&shown, "luau-lsp");
    assert_eq!(luau.len(), 1, "{shown:#?}");
    let line = "    local note = \"é\"; local left = hp - amount; local TypeErrorHere";
    let start = line.encode_utf16().count() as u64 - 13;
    assert_eq!(luau[0]["range"], range(7, start, start + 13));
    assert_eq!(luau[0]["code"], "Luau.TypeError");
    assert_eq!(luau[0]["severity"], 1);
    assert_eq!(luau[0]["data"]["certainty"], "definite");
    assert_eq!(luau[0]["data"]["generated"], false);
    // A path a person reads: the system's own separator (docs/WINDOWS.md).
    let file = format!("shared{}Hero.luau", std::path::MAIN_SEPARATOR);
    assert_eq!(luau[0]["data"]["luau"]["file"], file);
    assert_eq!(luau[0]["data"]["luau"]["line"], 8);
    let message = luau[0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("Type 'string' could not be converted into 'number'"),
        "{message}"
    );
    assert!(!message.contains("possible causes"), "{message}");
    // Mint's own warning about `label` is still there.
    assert_eq!(from(&shown, "mint").len(), 1, "{shown:#?}");
    assert_eq!(luau_state(&mut stage.client)["encoding"], "utf-8");
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn the_internal_rojo_sourcemap_needs_no_rojo_program() {
    let mut stage = stage_with(
        "luau-internal-rojo",
        "",
        &[],
        json!({"rojo": "internal"}),
        HERO,
    );
    let log = fake_log(&stage.log);
    assert!(
        !log.iter().any(|entry| entry["argv"][0] == "sourcemap"),
        "internal sourcemap must not run rojo: {log:#?}"
    );
    assert!(
        log.iter().any(|entry| entry["argv"][0] == "lsp"),
        "luau-lsp still starts with the internal sourcemap: {log:#?}"
    );
    let sourcemap = stage.project.0.join(".mint/lsp/sourcemap.json");
    let text = std::fs::read_to_string(&sourcemap).expect("sourcemap.json written");
    let json: Value = serde_json::from_str(&text).expect("valid sourcemap JSON");
    assert_eq!(json["name"], "L");
    let shared = &json["children"][0]["children"][0]["children"];
    assert!(
        shared
            .as_array()
            .unwrap()
            .iter()
            .any(|node| node["name"] == "Hero"
                && node["className"] == "ModuleScript"
                && node["filePaths"][0] == "out/shared/Hero.luau"),
        "{json:#}"
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn positions_are_converted_when_luau_lsp_only_speaks_utf16() {
    let text = HERO.replace("hp - amount", "hp - amount; local TypeErrorHere = left");
    let mut stage = stage_with(
        "luau-utf16",
        "",
        &[("FAKE_LUAU_ENCODING", "utf-16")],
        json!({}),
        &text,
    );
    assert_eq!(luau_state(&mut stage.client)["encoding"], "utf-16");
    let luau = from(&stage.client.shown(&stage.hero), "luau-lsp");
    let line = "    local note = \"é\"; local left = hp - amount; local TypeErrorHere";
    let start = line.encode_utf16().count() as u64 - 13;
    assert_eq!(luau.len(), 1);
    assert_eq!(luau[0]["range"], range(7, start, start + 13));
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn a_finding_in_generated_code_goes_on_the_declaration_and_claims_little() {
    // `setmetatable` is in the constructor Mint generates; the source map
    // attributes the constructor to the first field.
    let mut stage = stage_with(
        "luau-generated",
        "",
        &[("FAKE_LUAU_WORDS", "setmetatable")],
        json!({}),
        HERO,
    );
    let shown = stage.client.shown(&stage.hero);
    let luau = from(&shown, "luau-lsp");
    assert_eq!(luau.len(), 1, "{shown:#?}");
    assert_eq!(luau[0]["range"], range(2, 0, 17), "the `var label` line");
    assert_eq!(luau[0]["data"]["certainty"], "possible");
    assert_eq!(luau[0]["data"]["applicability"], "none");
    assert_eq!(luau[0]["data"]["generated"], true);
    assert!(luau[0]["data"].get("fix").is_none(), "no invented fix");
    assert_eq!(luau[0]["data"]["causes"].as_array().unwrap().len(), 2);
    let message = luau[0]["message"].as_str().unwrap();
    assert!(
        message.contains("\npossible causes (Mint cannot tell which applies; check each):\n- "),
        "{message}"
    );
    assert!(
        message.contains(&format!(
            "luau-lsp reported this in the code Mint generates for this declaration (shared{}Hero.luau:",
            std::path::MAIN_SEPARATOR
        )) && message.contains("not in text you wrote"),
        "{message}"
    );
    assert!(!message.contains("help:"), "{message}");

    // Mint's warning about the same field has the same range; both are kept
    // and each says where it comes from.
    let mint = from(&shown, "mint");
    assert_eq!(mint.len(), 1, "{shown:#?}");
    assert_eq!(mint[0]["code"], "MINT0410");
    assert_eq!(mint[0]["range"], luau[0]["range"]);
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn a_finding_the_map_cannot_place_goes_on_the_class_declaration() {
    // `getmetatable` is in `Hero.is`, which no declaration stands for. The
    // file starts with a comment, so line 1 is not the class declaration.
    let text = format!("-- A hero.\n{HERO}");
    let mut stage = stage_with(
        "luau-nowhere",
        "",
        &[("FAKE_LUAU_WORDS", "getmetatable")],
        json!({}),
        &text,
    );
    let shown = stage.client.shown(&stage.hero);
    let luau = from(&shown, "luau-lsp");
    assert_eq!(luau.len(), 1, "{shown:#?}");
    assert_eq!(luau[0]["range"], range(1, 0, 14), "`className Hero`");
    assert_eq!(luau[0]["data"]["certainty"], "possible");
    assert!(luau[0]["data"].get("fix").is_none());
    let message = luau[0]["message"].as_str().unwrap();
    assert!(
        message.contains("the code Mint generates for this class"),
        "{message}"
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn unsaved_text_is_type_checked_and_the_output_folder_is_not_written() {
    let mut stage = stage_with(
        "luau-unsaved",
        "",
        &[],
        json!({"luauDiagnostics": "live"}),
        HERO,
    );
    let output = stage.project.0.join("out/shared/Hero.luau");
    let before = std::fs::read(&output).unwrap();
    assert!(from(&stage.client.shown(&stage.hero), "luau-lsp").is_empty());

    let broken = HERO.replace(
        "hp = left",
        "hp = left\n    local UnusedHere = 1; local TypeErrorHere = 2",
    );
    stage.client.change(&stage.hero, 2, &broken);
    stage.client.settle();
    let luau = from(&stage.client.shown(&stage.hero), "luau-lsp");
    let mut codes: Vec<&str> = luau.iter().map(|d| d["code"].as_str().unwrap()).collect();
    codes.sort();
    assert_eq!(codes, ["Luau.LocalUnused", "Luau.TypeError"], "{luau:#?}");
    let unused = luau
        .iter()
        .find(|d| d["code"] == "Luau.LocalUnused")
        .unwrap();
    assert_eq!(unused["severity"], 2);
    assert_eq!(unused["range"], range(9, 10, 20));
    assert_eq!(unused["tags"], json!([1]), "shown as unnecessary code");
    assert_eq!(std::fs::read(&output).unwrap(), before, "out/ was written");
    assert_eq!(
        std::fs::read_to_string(&stage.hero).unwrap(),
        HERO,
        "the source was written"
    );

    // The stand-in was sent the new generated text in memory.
    let sent = fake_log(&stage.log);
    let change = sent
        .iter()
        .rev()
        .find(|message| message["method"] == "textDocument/didChange")
        .expect("a didChange");
    let generated = change["params"]["contentChanges"][0]["text"]
        .as_str()
        .unwrap();
    assert!(
        generated.contains("local UnusedHere = 1; local TypeErrorHere = 2"),
        "{generated}"
    );

    // Mended: the findings go.
    stage.client.change(&stage.hero, 3, HERO);
    stage.client.settle();
    assert!(from(&stage.client.shown(&stage.hero), "luau-lsp").is_empty());
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn while_mint_reports_an_error_the_last_findings_do_not_point_at_moved_lines() {
    let text = HERO.replace("hp - amount", "hp - amount; local TypeErrorHere = left");
    let mut stage = stage("luau-stale", &text);
    assert_eq!(from(&stage.client.shown(&stage.hero), "luau-lsp").len(), 1);
    // A syntax error two lines above: nothing is generated, so luau-lsp has
    // nothing new to say, and its old finding would be on the wrong line.
    let broken = text.replace("var hp: number = 100", "var hp: number = 100\nfunc (\n");
    stage.client.change(&stage.hero, 2, &broken);
    stage.client.settle();
    let shown = stage.client.shown(&stage.hero);
    assert!(from(&shown, "luau-lsp").is_empty(), "{shown:#?}");
    assert!(!from(&shown, "mint").is_empty(), "{shown:#?}");
    // Back to the text it was reported for: shown again.
    stage.client.change(&stage.hero, 3, &text);
    stage.client.settle();
    assert_eq!(from(&stage.client.shown(&stage.hero), "luau-lsp").len(), 1);
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn stale_generated_modules_are_removed_before_the_sourcemap_is_built() {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        "luau-stale-out",
        &format!("analyzer = {}\n", fake.display()),
        &[("Hero.mint", HERO)],
    );
    build(&project.0);
    let stale = project.0.join("out/shared/Old.luau");
    let user_file = project.0.join("out/shared/user.luau");
    std::fs::write(&stale, "return {}\n").unwrap();
    std::fs::write(&user_file, "return {}\n").unwrap();
    let manifest_path = project.0.join(".mint/manifest.json");
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).expect("build manifest"))
            .unwrap();
    manifest["outputs"]
        .as_array_mut()
        .unwrap()
        .push(json!("out/shared/Old.luau"));
    std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let log = project.0.join("fake.log");
    let log_text = log.display().to_string();
    let mut client = Client::start_with(&[("FAKE_LUAU_LOG", log_text.as_str())]);
    client.initialize(json!({}), json!({"debounceMs": 20, "rojo": "internal"}));
    let hero = project.path("Hero.mint");
    client.open(&hero, HERO);
    client.settle();
    assert!(!stale.exists(), "stale generated module must be removed");
    assert!(user_file.exists(), "an unrecorded file in out/ must stay");
    let sourcemap = project.0.join(".mint/lsp/sourcemap.json");
    let map: Value = serde_json::from_str(&std::fs::read_to_string(sourcemap).unwrap()).unwrap();
    let text = map.to_string();
    assert!(
        !text.contains("Old"),
        "sourcemap still lists the stale module: {text}"
    );
    assert_eq!(client.shutdown(), 0);
}

/// `typeStrict = true` (D161): `luau-lsp lsp` is started with a base
/// `.luaurc` that says strict, written next to the sourcemap.
#[test]
fn type_strict_starts_luau_lsp_with_a_base_luaurc() {
    let base_of = |stage: &Stage| {
        let sent = fake_log(&stage.log);
        let lsp: Vec<&Value> = sent
            .iter()
            .filter(|entry| entry["argv"][0] == "lsp")
            .collect();
        assert_eq!(lsp.len(), 1, "one luau-lsp process: {sent:#?}");
        let argv: Vec<String> = lsp[0]["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|argument| argument.as_str().unwrap().to_owned())
            .collect();
        argv.iter()
            .position(|argument| argument == "--base-luaurc")
            .map(|at| std::path::PathBuf::from(&argv[at + 1]))
    };
    let mut on = stage_with("luau-strict", "typeStrict = true\n", &[], json!({}), HERO);
    let base = base_of(&on).expect("--base-luaurc and a path");
    assert_eq!(base, on.project.0.join(".mint/lsp/strict.luaurc"));
    let parsed: Value =
        serde_json::from_str(&std::fs::read_to_string(&base).expect("the file exists")).unwrap();
    assert_eq!(parsed, json!({"languageMode": "strict"}));
    assert_eq!(on.client.shutdown(), 0);
    // Negative control: without the key there is no such argument and no file.
    let mut off = stage("luau-not-strict", HERO);
    assert_eq!(base_of(&off), None);
    assert!(!off.project.0.join(".mint/lsp/strict.luaurc").exists());
    assert_eq!(off.client.shutdown(), 0);
}

#[test]
fn flags_and_settings_from_mint_config_reach_luau_lsp() {
    let mut stage = stage_with(
        "luau-flags",
        "analyzerFlags = LuauSolverV2=true, LuauTypeInferRecursionLimit=300\ndefinitions = types/globalTypes.d.luau\n",
        &[],
        json!({}),
        HERO,
    );
    // The stand-in reads the answer to its configuration request after the
    // document it was opened with, so its log can lack that line for a
    // moment after the diagnostics have arrived.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let sent = loop {
        let sent = fake_log(&stage.log);
        let answered = sent.iter().any(|message| message["id"] == "configuration");
        if answered || std::time::Instant::now() >= deadline {
            break sent;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let lsp: Vec<&Value> = sent
        .iter()
        .filter(|entry| entry["argv"][0] == "lsp")
        .collect();
    assert_eq!(lsp.len(), 1, "one luau-lsp process: {sent:#?}");
    let argv: Vec<&str> = lsp[0]["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|argument| argument.as_str().unwrap())
        .collect();
    assert!(argv.contains(&"--flag:LuauSolverV2=true"), "{argv:?}");
    assert!(
        argv.contains(&"--flag:LuauTypeInferRecursionLimit=300"),
        "{argv:?}"
    );
    assert!(
        argv.iter()
            .any(|argument| argument.starts_with("--definitions=@roblox=")
                && argument
                    .replace('\\', "/")
                    .ends_with("types/globalTypes.d.luau")),
        "{argv:?}"
    );
    // Rojo was asked for the sourcemap once, and luau-lsp was pointed at it.
    let rojo: Vec<&Value> = sent
        .iter()
        .filter(|entry| entry["argv"][0] == "sourcemap")
        .collect();
    assert_eq!(rojo.len(), 1, "{sent:#?}");
    let sourcemap = stage.project.0.join(".mint/lsp/sourcemap.json");
    assert!(sourcemap.is_file());
    let configuration = sent
        .iter()
        .find(|message| message["id"] == "configuration")
        .expect("the configuration request was answered");
    assert_eq!(
        configuration["result"][0]["sourcemap"]["sourcemapFile"],
        ".mint/lsp/sourcemap.json"
    );
    assert_eq!(
        configuration["result"][0]["sourcemap"]["autogenerate"],
        false
    );
    assert_eq!(configuration["result"][0]["platform"]["type"], "roblox");

    // An edit that changes no file list does not run Rojo again.
    stage
        .client
        .change(&stage.hero, 2, &HERO.replace("hp = left", "hp = left + 1"));
    stage.client.settle();
    let again = fake_log(&stage.log);
    assert_eq!(
        again
            .iter()
            .filter(|entry| entry["argv"][0] == "sourcemap")
            .count(),
        1
    );
    assert_eq!(stage.client.shutdown(), 0);
    // luau-lsp was shut down in order, not killed.
    let end = fake_log(&stage.log);
    assert!(end.iter().any(|message| message["method"] == "shutdown"));
    assert!(end.iter().any(|message| message["method"] == "exit"));
}

/// The owner saw `terminate called without an active exception` in Zed's
/// log. That line is luau-lsp's when its input ends and no `shutdown` came
/// first. A changed flag makes Mint start luau-lsp again; the old process is
/// killed without being asked, so it must never be left to read the end of
/// its input. The stand-in writes a line to its log when it reads it.
///
/// What this catches: a stop that closes the pipe and does not kill (tried:
/// 12 of 13 starts wrote the line). What it does not catch: the pipe being
/// closed a moment before the kill, which is the order `kill()` had; the
/// stand-in is dead before it can write.
#[test]
fn a_restarted_luau_lsp_is_not_left_to_read_the_end_of_its_input() {
    let mut stage = stage_with(
        "luau-restart-order",
        "analyzerFlags = LuauSolverV2=true\n",
        &[],
        json!({}),
        HERO,
    );
    let config = stage.project.0.join("mint.config");
    let original = std::fs::read_to_string(&config).unwrap();
    let rounds = 12;
    for round in 0..rounds {
        let text = original.replace(
            "LuauSolverV2=true",
            &format!(
                "LuauSolverV2=true, LuauTypeInferRecursionLimit={}",
                300 + round
            ),
        );
        std::fs::write(&config, text).unwrap();
        stage.client.notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri(&config), "type": 2}]}),
        );
        // The check runs, and luau-lsp is started with the new flag.
        let wanted = format!("--flag:LuauTypeInferRecursionLimit={}", 300 + round);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            stage.client.settle();
            let started = fake_log(&stage.log).iter().any(|entry| {
                entry["argv"][0] == "lsp"
                    && entry["argv"]
                        .as_array()
                        .is_some_and(|argv| argv.iter().any(|argument| argument == wanted.as_str()))
            });
            if started {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "luau-lsp was not started with {wanted}: {:#?}",
                fake_log(&stage.log)
            );
        }
    }
    assert_eq!(stage.client.shutdown(), 0);
    let log = fake_log(&stage.log);
    let started = log.iter().filter(|entry| entry["argv"][0] == "lsp").count();
    assert_eq!(started, rounds + 1, "one start per flag change: {log:#?}");
    let closed: Vec<&Value> = log.iter().filter(|entry| !entry["end"].is_null()).collect();
    assert!(
        closed.is_empty(),
        "luau-lsp saw the end of its input without a shutdown {} times in {started} starts",
        closed.len()
    );
}

#[test]
fn without_luau_lsp_there_is_one_notice_and_mint_diagnostics_still_work() {
    let project = TempProject::new(
        "luau-missing",
        "analyzer = tools/no-such-luau-lsp\n",
        &[("Hero.mint", HERO)],
    );
    build(&project.0);
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({"debounceMs": 20, "onChange": "all", "rojo": fake_luau_lsp().display().to_string()}),
    );
    let hero = project.path("Hero.mint");
    client.open(&hero, HERO);
    client.settle();
    for version in 2..5 {
        client.change(
            &hero,
            version,
            &HERO.replace("100", &format!("10{version}")),
        );
        client.settle();
    }
    assert_eq!(client.codes(&hero), ["MINT0410"]);
    let messages = shown_messages(&client);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert_eq!(messages[0].0, 3, "informational");
    assert!(
        messages[0].1.contains("luau-lsp could not be started")
            && messages[0].1.contains("no-such-luau-lsp")
            && messages[0].1.contains("Mint's own diagnostics still work"),
        "{}",
        messages[0].1
    );
    assert_eq!(luau_state(&mut client)["state"], "Missing");
    // Hover has nobody to ask; it answers nothing rather than failing.
    let hover = client.result(
        "textDocument/hover",
        json!({"textDocument": {"uri": support::uri(&hero)}, "position": {"line": 8, "character": 5}}),
    );
    assert!(hover.is_null());
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn luau_lsp_can_be_switched_off() {
    let mut stage = stage_with(
        "luau-off",
        "",
        &[],
        json!({"luauLsp": false}),
        &HERO.replace("hp - amount", "hp - amount; local TypeErrorHere = left"),
    );
    assert_eq!(stage.client.codes(&stage.hero), ["MINT0410"]);
    assert!(fake_log(&stage.log).is_empty(), "nothing was started");
    assert!(shown_messages(&stage.client).is_empty());
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn luau_lsp_is_started_again_after_it_crashes() {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        "luau-crash",
        &format!("analyzer = {}\n", fake.display()),
        &[("Hero.mint", HERO)],
    );
    build(&project.0);
    let budget = project.0.join("crashes");
    std::fs::write(&budget, "1").unwrap();
    let log = project.0.join("fake.log");
    let mut client = Client::start_with(&[
        ("FAKE_LUAU_LOG", log.to_str().unwrap()),
        ("FAKE_LUAU_CRASHES", budget.to_str().unwrap()),
    ]);
    client.initialize(
        json!({}),
        json!({"debounceMs": 20, "onChange": "all", "rojo": fake.display().to_string()}),
    );
    let hero = project.path("Hero.mint");
    // The first process dies on this text; the second one answers.
    let text = HERO.replace(
        "hp = left",
        "hp = left\n    local CrashHere = 1; local TypeErrorHere = 2",
    );
    client.open(&hero, &text);
    client.settle();
    let luau = from(&client.shown(&hero), "luau-lsp");
    assert_eq!(luau.len(), 1, "{:#?}", client.shown(&hero));
    assert_eq!(luau[0]["range"], range(9, 31, 44));
    let state = luau_state(&mut client);
    assert_eq!(state["state"], "Ready");
    assert_eq!(state["restarts"], 1);
    let started = fake_log(&log)
        .iter()
        .filter(|entry| entry["argv"][0] == "lsp")
        .count();
    assert_eq!(started, 2);
    assert!(
        shown_messages(&client).is_empty(),
        "a recovered crash is only logged"
    );
    assert!(
        client
            .notifications
            .iter()
            .any(|note| note["method"] == "window/logMessage"
                && note["params"]["message"]
                    .as_str()
                    .is_some_and(|text| text.contains("luau-lsp exited unexpectedly"))),
        "{:#?}",
        client.notifications
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn a_luau_lsp_that_keeps_crashing_is_left_off_with_one_warning() {
    let text = HERO.replace("hp = left", "hp = left\n    local CrashHere = 1");
    let mut stage = stage("luau-crashloop", &text);
    let state = luau_state(&mut stage.client);
    assert_eq!(state["state"], "GaveUp", "{state}");
    let started = fake_log(&stage.log)
        .iter()
        .filter(|entry| entry["argv"][0] == "lsp")
        .count();
    assert_eq!(started, 3);
    let messages = shown_messages(&stage.client);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert_eq!(messages[0].0, 2, "a warning");
    assert!(
        messages[0].1.contains("exited unexpectedly three times"),
        "{}",
        messages[0].1
    );
    // Mint's diagnostics keep working, and nothing more is started.
    stage.client.change(
        &stage.hero,
        2,
        &text.replace(
            "var label: string\n",
            "var label: string\nvar other: number\n",
        ),
    );
    stage.client.settle();
    assert_eq!(stage.client.codes(&stage.hero), ["MINT0410", "MINT0410"]);
    assert_eq!(shown_messages(&stage.client).len(), 1);
    assert_eq!(
        fake_log(&stage.log)
            .iter()
            .filter(|entry| entry["argv"][0] == "lsp")
            .count(),
        3
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn type_checking_does_not_wait_for_a_build() {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        "luau-unbuilt",
        &format!("analyzer = {}\n", fake.display()),
        &[("Hero.mint", HERO)],
    );
    let log = project.0.join("fake.log");
    let mut client = Client::start_with(&[("FAKE_LUAU_LOG", log.to_str().unwrap())]);
    client.initialize(
        json!({}),
        json!({"debounceMs": 20, "onChange": "all", "rojo": fake.display().to_string()}),
    );
    let hero = project.path("Hero.mint");
    let text = HERO.replace("hp - amount", "hp - amount; local TypeErrorHere = left");
    client.open(&hero, &text);
    client.settle();
    // No prior `mint build`: the server writes the generated modules into
    // `out/` so luau-lsp can resolve them, and reports its findings.
    let shown = client.shown(&hero);
    assert_eq!(from(&shown, "luau-lsp").len(), 1, "{shown:#?}");
    assert!(
        !client
            .codes(&hero)
            .contains(&"type-checking-paused".to_owned()),
        "type checking pauses for no build"
    );
    assert!(
        shown_messages(&client)
            .iter()
            .all(|(_, message)| !message.contains("waiting for a build")),
        "{:#?}",
        shown_messages(&client)
    );
    assert!(project.0.join("out").exists());
    assert!(
        fake_log(&log).iter().any(|entry| entry["argv"][0] == "lsp"),
        "luau-lsp starts without a build"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn a_failing_rojo_turns_type_checking_off_with_one_notice() {
    let mut stage = stage_with(
        "luau-rojo",
        "",
        &[("FAKE_ROJO_FAILS", "1")],
        json!({}),
        &HERO.replace("hp - amount", "hp - amount; local TypeErrorHere = left"),
    );
    stage.client.change(&stage.hero, 2, HERO);
    stage.client.settle();
    assert_eq!(
        stage.client.codes(&stage.hero),
        ["MINT0410", "type-checking-paused"]
    );
    let note = stage
        .client
        .shown(&stage.hero)
        .into_iter()
        .find(|diagnostic| diagnostic["code"] == "type-checking-paused")
        .unwrap();
    assert!(
        note["message"]
            .as_str()
            .unwrap()
            .starts_with("type checking is off: `rojo sourcemap` failed"),
        "{note:#}"
    );
    let messages = shown_messages(&stage.client);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(
        messages[0].1.contains("`rojo sourcemap` failed")
            && messages[0].1.contains("the project file is broken"),
        "{}",
        messages[0].1
    );
    assert!(
        !fake_log(&stage.log)
            .iter()
            .any(|entry| entry["argv"][0] == "lsp"),
        "luau-lsp is not started without a sourcemap"
    );
    assert_eq!(stage.client.shutdown(), 0);
}
