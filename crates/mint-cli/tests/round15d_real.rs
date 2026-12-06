//! Round 15D Step 1 & Step 3 real-tool protocol tests (`luau-lsp 1.70.1` + `rojo 7.7.0`).
//!
//! Reproduces completion outside `func` bodies (`var`, `const`, `has`, `struct`
//! field defaults, top-level `local`) versus the same expressions inside a
//! `func` body across Zed's lifecycle (`initialize`, `didOpen`, keystroke-by-
//! keystroke `didChange`, `didSave`) and all three LSP `CompletionTriggerKind`s
//! (`Invoked` = 1 / Ctrl+Space, `TriggerCharacter` = 2, and
//! `TriggerForIncompleteCompletions` = 3) on empty prefixes, partial prefixes,
//! and mid-word cursors.
mod support;

use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use support::{Client, TempProject, build, uri};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn program(name: &str, variable: &str) -> PathBuf {
    let mut path = vec![repository().join("tools")];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::var_os(variable)
        .map(PathBuf::from)
        .or_else(|| {
            path.iter()
                .map(|directory| directory.join(name))
                .find(|candidate| candidate.is_file())
        })
        .unwrap_or_else(|| panic!("FAIL: no {name} in tools/ or on PATH; set {variable}"))
}

fn real_project(tag: &str, extra: &str, files: &[(&str, &str)]) -> (TempProject, PathBuf, String) {
    let analyzer = program("luau-lsp", "MINT_SNIPPET_LUAU_LSP");
    let rojo = program("rojo", "MINT_SNIPPET_ROJO");
    let definitions = std::env::var_os("MINT_SNIPPET_DEFINITIONS").map_or_else(
        || repository().join("spikes/analyze/globalTypes.d.luau"),
        PathBuf::from,
    );
    assert!(
        definitions.is_file(),
        "FAIL: no definitions at {}",
        definitions.display()
    );
    let mut path = vec![
        analyzer.parent().expect("analyzer parent").to_owned(),
        rojo.parent().expect("rojo parent").to_owned(),
    ];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let joined_path = std::env::join_paths(path)
        .expect("join PATH")
        .to_string_lossy()
        .into_owned();
    let project = TempProject::new(
        tag,
        &format!(
            "analyzer = {}\ndefinitions = {}\ntypeStrict = true\n{extra}",
            analyzer.display(),
            definitions.display()
        ),
        files,
    );
    (project, rojo, joined_path)
}

fn zed_capabilities() -> Value {
    json!({
        "general": {
            "positionEncodings": ["utf-16"]
        },
        "workspace": {
            "didChangeWatchedFiles": {
                "dynamicRegistration": true
            },
            "inlayHint": {
                "refreshSupport": true
            }
        },
        "textDocument": {
            "synchronization": {
                "didSave": true
            },
            "completion": {
                "contextSupport": true,
                "completionItem": {
                    "snippetSupport": true,
                    "insertReplaceSupport": true,
                    "labelDetailsSupport": true
                }
            },
            "hover": {
                "contentFormat": ["markdown", "plaintext"]
            },
            "inlayHint": {
                "dynamicRegistration": false
            }
        }
    })
}

fn start_zed_client(rojo: &Path, joined_path: &str, extra_options: Value) -> (Client, Value) {
    let mut client = Client::start_with(&[("PATH", joined_path)]);
    let mut opts = json!({
        "debounceMs": 20,
        "rojo": rojo.display().to_string(),
    });
    if let Some(map) = extra_options.as_object() {
        for (k, v) in map {
            opts[k] = v.clone();
        }
    }
    let init = client.initialize(zed_capabilities(), opts);
    (client, init)
}

fn split_cursor(marked: &str) -> (String, u64, u64) {
    let at = marked.find('|').expect("marked text contains `|`");
    let mut clean = marked[..at].to_owned();
    clean.push_str(&marked[at + 1..]);
    let before = &marked[..at];
    let line = before.bytes().filter(|&b| b == b'\n').count() as u64;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let col = before[line_start..].encode_utf16().count() as u64;
    (clean, line, col)
}

fn completion_labels(result: &Value) -> BTreeSet<String> {
    let items = if let Some(arr) = result.as_array() {
        arr
    } else if let Some(arr) = result["items"].as_array() {
        arr
    } else {
        return BTreeSet::new();
    };
    items
        .iter()
        .filter_map(|item| item["label"].as_str().map(str::to_owned))
        .collect()
}

fn ask_completion(
    client: &mut Client,
    path: &Path,
    line: u64,
    character: u64,
    context: Value,
) -> Value {
    client.result(
        "textDocument/completion",
        json!({
            "textDocument": { "uri": uri(path) },
            "position": { "line": line, "character": character },
            "context": context,
        }),
    )
}

/// Type `typed_line` character-by-character at `placeholder` via incremental/full
/// `didChange` notifications, mimicking Zed keystroke editing.
fn type_keystrokes_at(
    client: &mut Client,
    path: &Path,
    version: &mut i64,
    template: &str,
    placeholder: &str,
    typed_line: &str,
) -> String {
    let mut current = String::new();
    for ch in typed_line.chars() {
        current.push(ch);
        *version += 1;
        let doc = template.replacen(placeholder, &current, 1);
        client.change(path, *version, &doc);
    }
    template.replacen(placeholder, &current, 1)
}

#[test]
#[ignore = "needs real luau-lsp and rojo; scripts/check-all.sh runs it"]
fn r15d_step1_completion_outside_func_vs_inside_func_across_triggers_and_keystrokes() {
    let state_src = "\
enum State
    Idle
    Patrol
end
";
    let position_src = "\
struct Position
    x: number = 0
    y: number = 0
end
";
    let goblin_src = "\
className Goblin

static var MAX_HP: number = 100
var hp: number = 50

static func spawn(): Goblin
    return Goblin.new()
end

func roar(): string
    return \"grr\"
end
";
    let spawn_cfg_src = "\
struct SpawnConfig
    origin: Position = Position.new()
    material: Enum.Material = Enum.Material.Grass
end
";
    let hero_base = "\
className Hero
service Workspace

const BASE_SPEED = 16
local START_POS = Position.new()

var pos = Position.new()

func step()
    local inside = Position.new()
end
";
    let (project, rojo, joined_path) = real_project(
        "r15d-step1",
        "",
        &[
            ("State.mint", state_src),
            ("Position.mint", position_src),
            ("Goblin.mint", goblin_src),
            ("SpawnConfig.mint", spawn_cfg_src),
            ("Hero.mint", hero_base),
        ],
    );
    build(&project.0);

    let trace_path = project.0.join("mint-lsp-step1.trace");
    let (mut client, _init) = start_zed_client(
        &rojo,
        &joined_path,
        json!({
            "trace": trace_path.display().to_string(),
        }),
    );

    let hero = project.0.join("src/Hero.mint");
    let spawn_cfg = project.0.join("src/SpawnConfig.mint");
    client.open(&hero, hero_base);
    client.open(&spawn_cfg, spawn_cfg_src);
    client.settle();

    let mut version = 1i64;
    let invoked = json!({ "triggerKind": 1 });
    let incomplete = json!({ "triggerKind": 3 });
    let trig_dot = json!({ "triggerKind": 2, "triggerCharacter": "." });
    let trig_space = json!({ "triggerKind": 2, "triggerCharacter": " " });

    // 0. Baseline inside a `func` body: confirm real luau-lsp + Mint body completion works.
    let body_template = "\
className Hero
service Workspace

const BASE_SPEED = 16
local START_POS = Position.new()

var pos = Position.new()

func step()
    __SLOT__
end
";
    for (tag, expr_marked, ctx, must_have) in [
        (
            "body `local x = |` (Invoked)",
            "local x = |",
            invoked.clone(),
            vec!["Position", "Goblin", "State", "Vector3", "math", "Enum"],
        ),
        (
            "body `local x = Pos|` (Incomplete)",
            "local x = Pos|",
            incomplete.clone(),
            vec!["Position"],
        ),
        (
            "body `local x = Enum.|` (Trigger `.`)",
            "local x = Enum.|",
            trig_dot.clone(),
            vec!["Material", "KeyCode"],
        ),
        (
            "body `local x = State.|` (Trigger `.`)",
            "local x = State.|",
            trig_dot.clone(),
            vec!["Idle", "Patrol"],
        ),
        (
            "body `local x = Goblin.|` (Trigger `.`)",
            "local x = Goblin.|",
            trig_dot.clone(),
            vec!["new", "MAX_HP", "spawn"],
        ),
    ] {
        let (clean_expr, _, _) = split_cursor(expr_marked);
        let _ = type_keystrokes_at(
            &mut client,
            &hero,
            &mut version,
            body_template,
            "__SLOT__",
            &clean_expr,
        );
        let marked_doc = body_template.replacen("__SLOT__", expr_marked, 1);
        let (_, line, col) = split_cursor(&marked_doc);
        let res = ask_completion(&mut client, &hero, line, col, ctx);
        let labels = completion_labels(&res);
        eprintln!(
            "[STEP1 BASELINE] {tag}: isIncomplete={:?}, count={}, sample={:?}",
            res.get("isIncomplete"),
            labels.len(),
            labels.iter().take(10).collect::<Vec<_>>()
        );
        for want in must_have {
            assert!(
                labels.contains(want),
                "baseline {tag} must contain `{want}`, got {labels:?}"
            );
        }
    }

    // 1. Now reproduce every outside-func declaration initializer position!
    let decl_template = "\
className Hero
service Workspace

const BASE_SPEED = 16
local START_POS = Position.new()

__DECL__

func step()
    local inside = Position.new()
end
";
    let mut failures = Vec::new();
    let decl_cases: Vec<(&str, &str, Value, Vec<&str>)> = vec![
        // `var` initializers across Invoked, TriggerCharacter, Incomplete, empty/partial/mid-word
        (
            "var `var x = |` (Invoked / Ctrl+Space)",
            "var x = |",
            invoked.clone(),
            vec![
                "Position",
                "Goblin",
                "State",
                "Workspace",
                "BASE_SPEED",
                "START_POS",
                "Vector3",
                "math",
                "Enum",
            ],
        ),
        (
            "var `var x = |` (TriggerCharacter ` `)",
            "var x = |",
            trig_space.clone(),
            vec!["Position", "Goblin", "State", "Vector3"],
        ),
        (
            "var `var x = Pos|` (Invoked)",
            "var x = Pos|",
            invoked.clone(),
            vec!["Position"],
        ),
        (
            "var `var x = Pos|` (TriggerForIncompleteCompletions)",
            "var x = Pos|",
            incomplete.clone(),
            vec!["Position"],
        ),
        (
            "var `var x = Po|sition` (mid-word Invoked)",
            "var x = Po|sition",
            invoked.clone(),
            vec!["Position"],
        ),
        (
            "var `var x = Enum.|` (TriggerCharacter `.`)",
            "var x = Enum.|",
            trig_dot.clone(),
            vec!["Material", "KeyCode"],
        ),
        (
            "var `var x = Enum.|` (Invoked)",
            "var x = Enum.|",
            invoked.clone(),
            vec!["Material", "KeyCode"],
        ),
        (
            "var `var x = State.|` (Mint enum TriggerCharacter `.`)",
            "var x = State.|",
            trig_dot.clone(),
            vec!["Idle", "Patrol"],
        ),
        (
            "var `var x = Goblin.|` (Mint class TriggerCharacter `.`)",
            "var x = Goblin.|",
            trig_dot.clone(),
            vec!["new", "MAX_HP", "spawn"],
        ),
        // `const` initializers
        (
            "const `const MAX = |` (Invoked / Ctrl+Space)",
            "const MAX = |",
            invoked.clone(),
            vec![
                "Position",
                "Goblin",
                "State",
                "BASE_SPEED",
                "Vector3",
                "math",
            ],
        ),
        (
            "const `const ORIGIN = Pos|` (Incomplete)",
            "const ORIGIN = Pos|",
            incomplete.clone(),
            vec!["Position"],
        ),
        (
            "const `const MAT = Enum.|` (TriggerCharacter `.`)",
            "const MAT = Enum.|",
            trig_dot.clone(),
            vec!["Material"],
        ),
        (
            "const `const BOSS = Goblin.|` (TriggerCharacter `.`)",
            "const BOSS = Goblin.|",
            trig_dot.clone(),
            vec!["new", "MAX_HP", "spawn"],
        ),
        // `has name :=` initializers
        (
            "has `has pet := |` (Invoked / Ctrl+Space)",
            "has pet := |",
            invoked.clone(),
            vec!["Goblin"],
        ),
        (
            "has `has pet := Goblin.|` (TriggerCharacter `.`)",
            "has pet := Goblin.|",
            trig_dot.clone(),
            vec!["new", "spawn"],
        ),
        // Top-level `local` initializers
        (
            "top-level local `local origin = |` (Invoked / Ctrl+Space)",
            "local origin = |",
            invoked.clone(),
            vec![
                "Position",
                "Goblin",
                "State",
                "BASE_SPEED",
                "Vector3",
                "math",
            ],
        ),
        (
            "top-level local `local origin = Pos|` (Incomplete)",
            "local origin = Pos|",
            incomplete.clone(),
            vec!["Position"],
        ),
        (
            "top-level local `local mat = Enum.|` (TriggerCharacter `.`)",
            "local mat = Enum.|",
            trig_dot.clone(),
            vec!["Material"],
        ),
        (
            "top-level local `local boss = Goblin.|` (TriggerCharacter `.`)",
            "local boss = Goblin.|",
            trig_dot.clone(),
            vec!["new", "MAX_HP", "spawn"],
        ),
    ];

    for (tag, decl_marked, ctx, must_have) in decl_cases {
        let (clean_decl, _, _) = split_cursor(decl_marked);
        let full_clean = type_keystrokes_at(
            &mut client,
            &hero,
            &mut version,
            decl_template,
            "__DECL__",
            &clean_decl,
        );
        let marked_doc = decl_template.replacen("__DECL__", decl_marked, 1);
        let (_, line, col) = split_cursor(&marked_doc);
        let res = ask_completion(&mut client, &hero, line, col, ctx.clone());
        let labels = completion_labels(&res);
        // Also save and re-query to verify didSave does not rescue or alter broken completion.
        client.save(&hero);
        let res_saved = ask_completion(&mut client, &hero, line, col, ctx);
        let labels_saved = completion_labels(&res_saved);
        eprintln!(
            "[STEP1 REPRO] {tag}: unsaved=({}, isIncomplete={:?}, sample={:?}) | saved=({}, sample={:?})",
            labels.len(),
            res.get("isIncomplete"),
            labels.iter().take(8).collect::<Vec<_>>(),
            labels_saved.len(),
            labels_saved.iter().take(8).collect::<Vec<_>>(),
        );
        let missing: Vec<&str> = must_have
            .into_iter()
            .filter(|want| !labels.contains(*want) || !labels_saved.contains(*want))
            .collect();
        if !missing.is_empty() {
            failures.push(format!(
                "{tag}: missing {missing:?} (unsaved={labels:?}, saved={labels_saved:?})"
            ));
        }
        // Restore clean compiling state before next case.
        let _ = full_clean;
        version += 1;
        client.change(&hero, version, hero_base);
        client.save(&hero);
    }

    // 2. Reproduce `struct` field defaults in `SpawnConfig.mint`!
    let struct_template = "\
struct SpawnConfig
    __FIELD__
end
";
    let mut struct_version = 1i64;
    for (tag, field_marked, ctx, must_have) in [
        (
            "struct default `origin: Position = |` (Invoked)",
            "origin: Position = |",
            invoked.clone(),
            vec!["Position", "Vector3", "Enum"],
        ),
        (
            "struct default `origin: Position = Pos|` (Incomplete)",
            "origin: Position = Pos|",
            incomplete.clone(),
            vec!["Position"],
        ),
        (
            "struct default `origin: Position = Position.|` (TriggerCharacter `.`)",
            "origin: Position = Position.|",
            trig_dot.clone(),
            vec!["new"],
        ),
        (
            "struct default `material: Enum.Material = Enum.|` (TriggerCharacter `.`)",
            "material: Enum.Material = Enum.|",
            trig_dot.clone(),
            vec!["Material"],
        ),
    ] {
        let (clean_field, _, _) = split_cursor(field_marked);
        let _ = type_keystrokes_at(
            &mut client,
            &spawn_cfg,
            &mut struct_version,
            struct_template,
            "__FIELD__",
            &clean_field,
        );
        let marked_doc = struct_template.replacen("__FIELD__", field_marked, 1);
        let (_, line, col) = split_cursor(&marked_doc);
        let res = ask_completion(&mut client, &spawn_cfg, line, col, ctx);
        let labels = completion_labels(&res);
        eprintln!(
            "[STEP1 STRUCT REPRO] {tag}: count={}, isIncomplete={:?}, sample={:?}",
            labels.len(),
            res.get("isIncomplete"),
            labels.iter().take(8).collect::<Vec<_>>(),
        );
        let missing: Vec<&str> = must_have
            .into_iter()
            .filter(|want| !labels.contains(*want))
            .collect();
        if !missing.is_empty() {
            failures.push(format!("{tag}: missing {missing:?} (got {labels:?})"));
        }
    }

    let trace_text = std::fs::read_to_string(&trace_path).unwrap_or_default();
    let comp_traces: Vec<&str> = trace_text
        .lines()
        .filter(|l| l.contains("completion"))
        .collect();
    eprintln!(
        "[STEP1 TRACE] {} completion trace line(s):\n{}",
        comp_traces.len(),
        comp_traces.join("\n")
    );
    assert_eq!(client.shutdown(), 0);
    assert!(
        failures.is_empty(),
        "Step 1 outside-func completion gaps ({} failure(s)):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
#[ignore = "needs real luau-lsp and rojo; scripts/check-all.sh runs it"]
fn r15d_step3_real_all_gaps_and_latency() {
    use std::time::Instant;

    let inventory_src = "\
className Inventory
signal Updated(count: number)
func Add(item: string): number
    return #item
end
func Clear()
end
";
    let base_src = "\
className Base
func Hurt(amount: number): number
    return amount
end
";
    let boss_src = "\
@server
@replicated(rate = 15)
className Boss
extends Base
service Workspace

const MAX_BOSSES = 4
local OFFSET = 2
type Pair = { a: number, b: number }

@replicated var hp: number = MAX_BOSSES

has inv := Inventory.new() delegates Add

signal Defeated(score: number)

on Heartbeat(dt: number)
    local _ = dt
end

on Defeated(score: number)
    local _ = score
end

on inv.Updated(count: number)
    local _ = count
end

override func Hurt(amount: number): number
    local p: Pair = { a = amount + OFFSET, b = 1 }
    return super.Hurt(p.a)
end
";
    let (project, rojo, joined_path) = real_project(
        "r15d-step3-real",
        "plugins = replication\n",
        &[
            ("Inventory.mint", inventory_src),
            ("Base.mint", base_src),
            ("Boss.mint", boss_src),
        ],
    );
    build(&project.0);

    let (mut client, _init) = start_zed_client(&rojo, &joined_path, json!({}));
    let boss = project.0.join("src/Boss.mint");
    client.open(&boss, boss_src);
    client.settle();

    // 1. G08: Hover on Mint constructs (`@server`, `@replicated`, `service Workspace`, `on Heartbeat`)
    // and silence (`null`) on keywords (`var`, `func`) and annotation key (`rate`).
    for (needle, offset_in_needle, expect_markdown_sub) in [
        ("@server", 2usize, Some("@server")),
        ("@replicated", 3usize, Some("@replicated")),
        ("service Workspace", 10usize, Some("Workspace")),
        ("on Heartbeat", 5usize, Some("Heartbeat")),
        ("rate = 15", 1usize, None),
        ("var hp", 1usize, None),
    ] {
        let idx = boss_src.find(needle).expect("needle in boss_src") + offset_in_needle;
        let line = boss_src[..idx].bytes().filter(|&b| b == b'\n').count() as u64;
        let line_start = boss_src[..idx].rfind('\n').map_or(0, |i| i + 1);
        let col = boss_src[line_start..idx].encode_utf16().count() as u64;
        let res = client.result(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": uri(&boss) },
                "position": { "line": line, "character": col },
            }),
        );
        if let Some(sub) = expect_markdown_sub {
            let val = res["contents"]["value"].as_str().unwrap_or("");
            assert!(
                val.contains(sub),
                "G08 real hover at `{needle}` must mention `{sub}`, got {res:?}"
            );
        } else {
            assert!(
                res.is_null(),
                "G08 real hover at `{needle}` must be null, got {res:?}"
            );
        }
    }

    // 2. G09: Go-to-definition across real project (`delegates Add`, `super.Hurt`,
    // `override func Hurt`, `on Defeated`, `on inv.Updated`, `type Pair`, `const MAX_BOSSES`).
    let line_of = |prefix: &str| -> u64 {
        boss_src
            .lines()
            .position(|l| l.starts_with(prefix))
            .expect("line prefix") as u64
    };
    for (needle, offset_in_needle, want_file, want_line) in [
        ("delegates Add", 11usize, "Inventory.mint", 2u64),
        ("super.Hurt", 7usize, "Base.mint", 1u64),
        ("override func Hurt", 15usize, "Base.mint", 1u64),
        (
            "on Defeated(",
            5usize,
            "Boss.mint",
            line_of("signal Defeated"),
        ),
        ("on inv.Updated", 8usize, "Inventory.mint", 1u64),
        ("local p: Pair", 10usize, "Boss.mint", line_of("type Pair")),
        (
            "= MAX_BOSSES",
            4usize,
            "Boss.mint",
            line_of("const MAX_BOSSES"),
        ),
    ] {
        let idx = boss_src.find(needle).expect("needle in boss_src") + offset_in_needle;
        let line = boss_src[..idx].bytes().filter(|&b| b == b'\n').count() as u64;
        let line_start = boss_src[..idx].rfind('\n').map_or(0, |i| i + 1);
        let col = boss_src[line_start..idx].encode_utf16().count() as u64;
        let res = client.result(
            "textDocument/definition",
            json!({
                "textDocument": { "uri": uri(&boss) },
                "position": { "line": line, "character": col },
            }),
        );
        let loc = if res.is_array() { &res[0] } else { &res };
        let target_uri = loc["uri"].as_str().unwrap_or("");
        let target_line = loc["range"]["start"]["line"].as_u64();
        assert!(
            target_uri.ends_with(want_file) && target_line == Some(want_line),
            "G09 real definition at `{needle}` must jump to {want_file}:{want_line}, got {res:?}"
        );
    }

    // 3. G10: Document symbols include `const`, `local`, `type`, `has`, `on`, `var`, `signal`, `func`.
    let syms = client.result(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri(&boss) } }),
    );
    let children: BTreeSet<String> = syms[0]["children"]
        .as_array()
        .expect("Boss symbol children")
        .iter()
        .filter_map(|c| c["name"].as_str().map(str::to_owned))
        .collect();
    for want in [
        "MAX_BOSSES",
        "OFFSET",
        "Pair",
        "hp",
        "inv",
        "Defeated",
        "on Heartbeat",
        "on Defeated",
        "on inv.Updated",
        "Hurt",
    ] {
        assert!(
            children.contains(want),
            "G10 real documentSymbol children missing `{want}` in {children:?}"
        );
    }

    // 4. G01 + G02..G07 + warm completion latency under real `luau-lsp`:
    //    - `Instance.new("|")` inside `var` initializer
    //    - `@ready var` allows `self.hp` whereas plain `var` hides `self`
    //    - `signatureHelp` inside `var` initializer (`Inventory.new().Add(|)`)
    //    - warm completion latency < 1000ms
    let mut version = 1i64;
    let invoked = json!({ "triggerKind": 1 });
    let trig_dot = json!({ "triggerKind": 2, "triggerCharacter": "." });
    let trig_quote = json!({ "triggerKind": 2, "triggerCharacter": "\"" });

    type RealProbeCase<'a> = (&'a str, &'a str, Value, u128, Vec<&'a str>, Vec<&'a str>);
    let probe_cases: Vec<RealProbeCase<'_>> = vec![
        (
            "var Instance.new(\"|\")",
            "var part = Instance.new(\"|\")",
            trig_quote,
            500,
            vec!["Part", "Folder"],
            vec![],
        ),
        (
            "non-@ready var hides `self` (cold luau-lsp #2 startup)",
            "var initHp = |",
            invoked.clone(),
            5_000,
            vec!["MAX_BOSSES", "Inventory"],
            vec!["self"],
        ),
        (
            "non-@ready var hides `self` (warm)",
            "var initHpWarm = |",
            invoked.clone(),
            500,
            vec!["MAX_BOSSES", "Inventory"],
            vec!["self"],
        ),
        (
            "@ready var offers `self` and `self.hp` (warm)",
            "@ready var readyHp = self.|",
            trig_dot.clone(),
            500,
            vec!["hp", "Hurt"],
            vec![],
        ),
        (
            "func param default (warm)",
            "func Boost(step: number = |)\nend",
            invoked.clone(),
            500,
            vec!["MAX_BOSSES", "math"],
            vec!["self"],
        ),
        (
            "delegates member completion (warm)",
            "has extra := Inventory.new() delegates |",
            invoked.clone(),
            500,
            vec!["Clear"],
            vec!["Add"],
        ),
    ];

    for (tag, snippet_marked, ctx, budget_ms, must_have, must_lack) in probe_cases {
        version += 1;
        let doc_marked = format!("{boss_src}\n{snippet_marked}\n");
        let (clean, line, col) = split_cursor(&doc_marked);
        client.change(&boss, version, &clean);
        let t0 = Instant::now();
        let res = ask_completion(&mut client, &boss, line, col, ctx);
        let elapsed_ms = t0.elapsed().as_millis();
        let labels = completion_labels(&res);
        eprintln!(
            "[STEP3 REAL] {tag}: {}ms (budget {}ms), count={}, sample={:?}",
            elapsed_ms,
            budget_ms,
            labels.len(),
            labels.iter().take(8).collect::<Vec<_>>(),
        );
        assert!(
            elapsed_ms < budget_ms,
            "completion latency budget ({budget_ms}ms) exceeded on `{tag}`: {elapsed_ms}ms"
        );
        for want in must_have {
            assert!(
                labels.contains(want),
                "`{tag}` must contain `{want}`, got {labels:?}"
            );
        }
        for forbid in must_lack {
            assert!(
                !labels.contains(forbid),
                "`{tag}` must NOT contain `{forbid}`, got {labels:?}"
            );
        }
    }

    // 5. Real `luau-lsp` signatureHelp in a `var` initializer (`Base.new().Hurt(|)`).
    version += 1;
    let sig_marked = format!("{boss_src}\nvar dmg = Base.new():Hurt(|)\n");
    let (sig_clean, sig_line, sig_col) = split_cursor(&sig_marked);
    client.change(&boss, version, &sig_clean);
    let sig_res = client.result(
        "textDocument/signatureHelp",
        json!({
            "textDocument": { "uri": uri(&boss) },
            "position": { "line": sig_line, "character": sig_col },
            "context": { "triggerKind": 2, "triggerCharacter": "(", "isRetrigger": false }
        }),
    );
    let sigs = sig_res["signatures"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        !sigs.is_empty(),
        "G01 real signatureHelp inside `var` initializer must return signatures, got {sig_res:?}"
    );

    assert_eq!(client.shutdown(), 0);
}

#[test]
#[ignore = "needs real luau-lsp and rojo; scripts/check-all.sh runs it"]
fn r15d_step4_real_luau_diagnostic_honesty_multiline_types() {
    // R15D-BH3: Multi-line type declarations (`var`, `struct`, `func`) emit internal
    // `__mint_fty_*` / `__mint_sty_*` / `__mint_mp_*` / `__mint_mr_*` aliases in
    // generated Luau so Luau line counts match 1-to-1. When strict `luau-lsp` reports a
    // `Luau.TypeError` mentioning one of those synthetic aliases, both `mint check` and
    // `mint lsp` must rewrite it back to the user's declared type (`{ x: number }`)
    // rather than leaking `__mint_*` to the author.
    let hero_src = "className Hero\nvar pos: {\n    x: number\n} = \"wrong\"\n";
    let (project, rojo, joined_path) = real_project(
        "mint-r15d-step4-honesty",
        "",
        &[("shared/Hero.mint", hero_src)],
    );
    let hero = project.0.join("src/shared/Hero.mint");

    // 1. Real `mint check` CLI output must never leak `__mint_fty_pos`.
    let cli_out = std::process::Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("check")
        .current_dir(&project.0)
        .env("PATH", &joined_path)
        .output()
        .expect("run mint check");
    assert!(
        !cli_out.status.success(),
        "mint check on ill-typed Hero.mint must fail"
    );
    let stderr = String::from_utf8_lossy(&cli_out.stderr);
    assert!(
        !stderr.contains("__mint_"),
        "R15D-BH3: `mint check` leaked internal `__mint_*` type alias in stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("{ x: number }"),
        "R15D-BH3: `mint check` must show user's declared type `{{ x: number }}`:\n{stderr}"
    );

    // 2. Real `mint lsp` `publishDiagnostics` must also humanize `__mint_fty_pos`.
    build(&project.0);
    let (mut client, _) = start_zed_client(&rojo, &joined_path, json!({}));
    client.open(&hero, hero_src);
    client.settle();
    let msgs: Vec<String> = client
        .shown(&hero)
        .into_iter()
        .filter_map(|d| d["message"].as_str().map(str::to_owned))
        .collect();
    assert!(
        !msgs.is_empty(),
        "real `mint lsp` must publish Luau.TypeError on ill-typed Hero.mint"
    );
    assert!(
        msgs.iter().all(|m| !m.contains("__mint_")),
        "R15D-BH3: `mint lsp` leaked internal `__mint_*` type alias in diagnostics: {msgs:?}"
    );
    assert!(
        msgs.iter().any(|m| m.contains("{ x: number }")),
        "R15D-BH3: `mint lsp` must show user's declared type `{{ x: number }}`: {msgs:?}"
    );
    assert_eq!(client.shutdown(), 0);
}
