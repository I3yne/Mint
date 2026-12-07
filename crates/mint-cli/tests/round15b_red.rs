//! Round 15B protocol-level reproduction tests (A–D), warm-vs-cold
//! differential state harness (Step 2), and bug-hunt regression tests (Step 4).
//!
//! Runs in CI (`ubuntu-latest` and `windows-latest`) against the real `mint lsp`
//! binary over JSON-RPC pipes with Zed 1.30.x client capabilities and the
//! workspace stand-in (`crates/fake-luau-lsp`). The companion `round15b_real`
//! suite runs the identical scenarios against real `luau-lsp` and `rojo`.
mod support;

use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use support::{Client, TempProject, build, fake_log, fake_luau_lsp, uri};

fn real_project(tag: &str, extra: &str, files: &[(&str, &str)]) -> (TempProject, PathBuf, String) {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        tag,
        &format!("analyzer = {}\ntypeStrict = true\n{extra}", fake.display()),
        files,
    );
    let log = project.0.join("fake.log").to_string_lossy().into_owned();
    (project, fake, log)
}

/// Client capabilities matching Zed 1.30.x (`docs/PROGRESS.md`, `docs/ZED.md`).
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

fn start_zed_client(rojo: &Path, fake_log_path: &str, extra_options: Value) -> (Client, Value) {
    let mut client = Client::start_with(&[("FAKE_LUAU_LOG", fake_log_path)]);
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

fn ask_inlay_hints(client: &mut Client, path: &Path, line_count: u64) -> Value {
    client.result(
        "textDocument/inlayHint",
        json!({
            "textDocument": { "uri": uri(path) },
            "range": {
                "start": { "line": 0, "character": 0 },
                "end": { "line": line_count + 5, "character": 0 }
            }
        }),
    )
}

fn format_hints(hints: &Value) -> Vec<(u64, u64, String, i64)> {
    let Some(arr) = hints.as_array() else {
        return Vec::new();
    };
    let mut out: Vec<(u64, u64, String, i64)> = arr
        .iter()
        .map(|h| {
            let line = h["position"]["line"].as_u64().unwrap_or(0);
            let col = h["position"]["character"].as_u64().unwrap_or(0);
            let label = match &h["label"] {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts
                    .iter()
                    .filter_map(|p| p["value"].as_str())
                    .collect::<String>(),
                _ => String::new(),
            };
            let kind = h["kind"].as_i64().unwrap_or(0);
            (line, col, label, kind)
        })
        .collect();
    out.sort();
    out
}

fn hover_text(client: &mut Client, path: &Path, line: u64, character: u64) -> Option<String> {
    let v = client.result(
        "textDocument/hover",
        json!({
            "textDocument": { "uri": uri(path) },
            "position": { "line": line, "character": character },
        }),
    );
    if v.is_null() {
        return None;
    }
    v["contents"]["value"]
        .as_str()
        .or_else(|| v["contents"].as_str())
        .map(str::to_owned)
}

// ============================================================================
// Problem A — `var` and compound/snippet/multi-line type-position completion
// ============================================================================

#[test]
fn r15b_a_var_type_completion_zed_keystrokes_and_compound_positions() {
    let position_src = "\
className Position

var x: number = 0
var y: number = 0
";
    let initial_hello = "\
className Hello

var fallback: number =
    if true then 1 else 2

var metadata: { name: string } = {
    name = \"goblin\"
}
";
    let (project, rojo, joined_path) = real_project(
        "r15b-a",
        "",
        &[
            ("Position.mint", position_src),
            ("Hello.mint", initial_hello),
        ],
    );
    build(&project.0);

    let (mut client, init) = start_zed_client(&rojo, &joined_path, json!({}));
    let triggers: Vec<&str> = init["capabilities"]["completionProvider"]["triggerCharacters"]
        .as_array()
        .expect("triggerCharacters array")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        triggers.contains(&":") && triggers.contains(&" "),
        "A1: completionProvider.triggerCharacters must include `:` and `\" \"` so Zed re-queries after `var name: `; got {triggers:?}"
    );

    let hello_path = project.path("Hello.mint");
    client.open(&hello_path, initial_hello);
    client.settle();

    let mut version = 1i64;
    let mut check_state =
        |marked: &str, ctx: Value, must_have: &[&str], must_lack: &[&str], tag: &str| {
            version += 1;
            let (clean, line, col) = split_cursor(marked);
            client.change(&hello_path, version, &clean);
            let res = ask_completion(&mut client, &hello_path, line, col, ctx);
            let labels = completion_labels(&res);
            for want in must_have {
                assert!(
                    labels.contains(*want),
                    "{tag}: expected `{want}` at {line}:{col}, got {} items: {:?}",
                    labels.len(),
                    labels.iter().take(25).collect::<Vec<_>>()
                );
            }
            for forbid in must_lack {
                assert!(
                    !labels.contains(*forbid),
                    "{tag}: unexpected `{forbid}` at {line}:{col}, got {:?}",
                    labels.iter().take(25).collect::<Vec<_>>()
                );
            }
        };

    // A2: Incremental Zed keystrokes `var count:` -> `var count: ` -> `var count: Pos`.
    check_state(
        "className Hello\n\nvar count:|\n",
        json!({ "triggerKind": 2, "triggerCharacter": ":" }),
        &["number", "string", "boolean", "Vector3", "Position"],
        &["func", "private"],
        "A2-colon",
    );
    check_state(
        "className Hello\n\nvar count: |\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["number", "string", "boolean", "Vector3", "Position"],
        &["func", "private"],
        "A2-space-after-colon",
    );
    // Indentation spaces on a blank line must NOT pop up completions on `" "` trigger.
    check_state(
        "className Hello\n\n    |\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &[],
        &["var", "func", "number", "Position"],
        "A2-indent-space-silent",
    );
    // Space right after `var ` (typing variable name) must stay silent.
    check_state(
        "className Hello\n\nvar |\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &[],
        &["var", "func", "number", "Position"],
        "A2-var-name-silent",
    );
    check_state(
        "className Hello\n\nvar count: Pos|\n",
        json!({ "triggerKind": 3 }),
        &["Position"],
        &["func"],
        "A2-prefix-incomplete",
    );

    // A3: Snippet / existing initializer suffix (`var name: |number = 0` and mid-word `Pos|ition`).
    check_state(
        "className Hello\n\nvar count: |number = 0\n",
        json!({ "triggerKind": 1 }),
        &["number", "string", "Position", "Vector3"],
        &["func"],
        "A3-snippet-before-default-type",
    );
    check_state(
        "className Hello\n\nvar pos: Pos|ition = Position.new()\n",
        json!({ "triggerKind": 1 }),
        &["Position"],
        &["func"],
        "A3-mid-word-type-before-initializer",
    );

    // A4: Owner's multi-line table type `var Position: {\n    x: |\n} = { x = 2 }` & inline table `{ x: | }`.
    check_state(
        "className Hello\n\nvar pos: {\n    x: |\n} = {\n    x = 2\n}\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["number", "string", "Position", "Vector3"],
        &["var", "func"],
        "A4-multiline-table-type-field",
    );
    check_state(
        "className Hello\n\nvar pos: { x: | }\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["number", "string", "Position"],
        &["var", "func"],
        "A4-inline-table-type-field",
    );
    check_state(
        "className Hello\n\nvar items: { | } = {}\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["number", "string", "Position"],
        &["var", "func"],
        "A4-array-shorthand-type",
    );
    check_state(
        "className Hello\n\nvar cb: (|) -> ()\n",
        json!({ "triggerKind": 1 }),
        &["number", "string", "Position"],
        &["var", "func"],
        "A4-fn-type-param",
    );
    check_state(
        "className Hello\n\nvar cb: (x: number) -> |\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["number", "string", "Position"],
        &["var", "func"],
        "A4-fn-type-return",
    );
    check_state(
        "className Hello\n\nvar count:\n    |\n",
        json!({ "triggerKind": 1 }),
        &["number", "string", "Position"],
        &["var", "private"],
        "A4-newline-after-colon",
    );

    // A5: `late_header` (`name = "goblin"` in table literal) & continuation `if ... then ... else ...`
    // must NOT break `var` / member completion!
    check_state(
        "className Hello\n\nvar fallback: number =\n    if true then 1 else 2\n\nvar metadata: { name: string } = {\n    name = \"goblin\"\n}\n\nvar target: |\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["number", "string", "Position"],
        &["func"],
        "A5-after-if-expr-and-name-table-field",
    );

    // A6: `signal`, `struct`, `interface`, and body `local`/`const`/`::` type positions.
    check_state(
        "className Hello\n\nsignal Moved(pos: |)\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["Position", "number", "Vector3"],
        &["var"],
        "A6-signal-param-type",
    );
    check_state(
        "struct SpawnInfo\n    pos: |\nend\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["Position", "number", "Vector3"],
        &["var"],
        "A6-struct-field-type",
    );
    check_state(
        "interface Movable\n    func Move(pos: |): number\nend\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["Position", "number", "Vector3"],
        &["var"],
        "A6-interface-param-type",
    );
    check_state(
        "className Hello\n\nfunc Move()\n    local pos: | = Position.new()\nend\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["Position", "number", "Vector3"],
        &["var"],
        "A6-local-type-before-init",
    );
    check_state(
        "className Hello\n\nfunc Move(raw: any)\n    local pos = raw :: |\nend\n",
        json!({ "triggerKind": 2, "triggerCharacter": " " }),
        &["Position", "number", "Vector3"],
        &["var"],
        "A6-type-cast-rhs",
    );

    assert_eq!(client.shutdown(), 0);
}

// ============================================================================
// Problem B — Inlay hints for Mint `var` and `func` declarations
// ============================================================================

#[test]
fn r15b_b_inlay_hints_on_var_and_func_declarations_real_luau_lsp() {
    let position_src = "\
className Position

var x: number = 0
var y: number = 0
";
    let hero_src = "\
className Hero

var count = 42
var title = \"knight\"
private var active = true
static var limit = 10
reactive var hp = 100
var spawnPos = Position.new()
var explicit: number = 5

func _init()
    count = 1
end

func move(pos: Position)
    spawnPos = pos
    local doubled = count * 2
    print(doubled)
end

func teleport(
    x: number,
    y: number
)
    count = x + y
end

func getCount(): number
    return count
end

func computeUntyped(bonus: number)
    return count + bonus
end
";
    let (project, rojo, joined_path) = real_project(
        "r15b-b",
        "",
        &[("Position.mint", position_src), ("Hero.mint", hero_src)],
    );
    build(&project.0);

    let (mut client, init) = start_zed_client(&rojo, &joined_path, json!({}));
    assert_eq!(init["capabilities"]["inlayHintProvider"], json!(true));

    let hero_path = project.path("Hero.mint");
    client.open(&hero_path, hero_src);
    client.settle();

    let line_count = hero_src.lines().count() as u64;
    let raw_hints = ask_inlay_hints(&mut client, &hero_path, line_count);
    let hints = format_hints(&raw_hints);

    let hint_on_line = |one_based_line: u64| -> Vec<(u64, String, i64)> {
        hints
            .iter()
            .filter(|(l, _, _, _)| *l == one_based_line - 1)
            .map(|(_, c, label, k)| (*c, label.clone(), *k))
            .collect()
    };

    // Unannotated `var` declarations receive exact compiler-inferred type hints (`kind == 1`).
    assert_eq!(
        hint_on_line(3),
        vec![(9, ": number".to_owned(), 1)],
        "B1: `var count = 42` hint; all hints = {hints:?}"
    );
    assert_eq!(
        hint_on_line(4),
        vec![(9, ": string".to_owned(), 1)],
        "B1: `var title = \"knight\"` hint; all hints = {hints:?}"
    );
    assert_eq!(
        hint_on_line(5),
        vec![(18, ": boolean".to_owned(), 1)],
        "B1: `private var active = true` hint; all hints = {hints:?}"
    );
    assert_eq!(
        hint_on_line(6),
        vec![(16, ": number".to_owned(), 1)],
        "B1: `static var limit = 10` hint; all hints = {hints:?}"
    );
    assert_eq!(
        hint_on_line(7),
        vec![(15, ": number".to_owned(), 1)],
        "B1: `reactive var hp = 100` hint; all hints = {hints:?}"
    );
    assert_eq!(
        hint_on_line(8),
        vec![(12, ": Position".to_owned(), 1)],
        "B1: `var spawnPos = Position.new()` hint; all hints = {hints:?}"
    );
    // Explicitly typed `var explicit: number = 5` gets NO duplicate type hint.
    assert!(
        hint_on_line(9).is_empty(),
        "B2: annotated `var explicit: number = 5` must not get duplicate hint: {:?}",
        hint_on_line(9)
    );

    // Lifecycle `_init()` gets NO `: ()` hint.
    assert!(
        hint_on_line(11).is_empty(),
        "B3: lifecycle `func _init()` must not get `: ()` hint: {:?}",
        hint_on_line(11)
    );

    // Unannotated void `func move(pos: Position)` gets `: ()` right after `)`!
    assert_eq!(
        hint_on_line(15),
        vec![(24, ": ()".to_owned(), 1)],
        "B4: `func move(pos: Position)` return hint; all hints = {hints:?}"
    );
    // Body `local doubled = count * 2` still gets luau-lsp's local type hint!
    assert!(
        hint_on_line(17)
            .iter()
            .any(|(_, l, _)| l.contains("number") || l.contains("TypeOf_doubled")),
        "B5: body `local doubled = count * 2` keeps Luau type hint; got {:?}",
        hint_on_line(17)
    );
    // Multi-line `func teleport(\n x: number,\n y: number\n)` gets `: ()` on closing `)` line!
    assert_eq!(
        hint_on_line(24),
        vec![(1, ": ()".to_owned(), 1)],
        "B6: multi-line `func teleport(...)` closing `)` gets `: ()`; got {:?}",
        hint_on_line(24)
    );
    // Annotated `func getCount(): number` gets NO duplicate hint.
    assert!(
        hint_on_line(28).is_empty(),
        "B7: annotated `func getCount(): number` must not get duplicate hint: {:?}",
        hint_on_line(28)
    );
    // Unannotated `func computeUntyped` with `return count + bonus` gets neither false `: ()` nor `: ...any`.
    assert!(
        hint_on_line(32).is_empty(),
        "B8: unannotated value-returning `func computeUntyped` must omit misleading hint: {:?}",
        hint_on_line(32)
    );

    assert_eq!(client.shutdown(), 0);
}

// ============================================================================
// Problem C — Unstable class names in type positions across lifecycles
// ============================================================================

#[test]
fn r15b_c_class_names_in_types_across_lifecycle_subfolders_init_errors() {
    let goblin_src = "\
-- Goblin enemy file whose stem `Goblin` differs from `GoblinKind`
className GoblinKind

var hp: number = 10
";
    let hello_clean = "\
className Hello

var speed: number = 16
";
    let (project, rojo, joined_path) = real_project(
        "r15b-c",
        "",
        &[
            ("enemies/Goblin.mint", goblin_src),
            ("Hello.mint", hello_clean),
        ],
    );
    build(&project.0);

    let (mut client, _) = start_zed_client(&rojo, &joined_path, json!({}));
    let hello_path = project.path("Hello.mint");
    client.open(&hello_path, hello_clean);
    client.settle();

    // Now create `world/Position.mint` (which mentions `Hello` in a comment, a string, and a local —
    // triggering the old raw-word `leads_back` false positive!) and `Spatial/init.mint` AFTER the
    // initial clean compile, plus an unrelated broken file `BrokenSibling.mint`!
    let position_src = "\
-- Used by Hello to track coordinates
className Position

var x: number = 0
var y: number = 0

func label(): string
    local Hello = \"Hello\"
    return Hello
end
";
    let spatial_init_src = "\
className Spatial

var cellSize: number = 8
";
    let broken_sibling_src = "\
className BrokenSibling

func oops(
";
    project.write("world/Position.mint", position_src);
    project.write("Spatial/init.mint", spatial_init_src);
    project.write("BrokenSibling.mint", broken_sibling_src);

    let pos_path = project.path("world/Position.mint");
    let spatial_path = project.path("Spatial/init.mint");
    let broken_path = project.path("BrokenSibling.mint");
    client.notify(
        "workspace/didChangeWatchedFiles",
        json!({
            "changes": [
                { "uri": uri(&pos_path), "type": 1 },
                { "uri": uri(&spatial_path), "type": 1 },
                { "uri": uri(&broken_path), "type": 1 }
            ]
        }),
    );
    // Open `Position.mint` briefly as a preview tab and close it, like Zed's project panel.
    client.open(&pos_path, position_src);
    client.close(&pos_path);
    client.settle();

    // Now edit `Hello.mint` so the active file itself is temporarily unparsed at `func move(position: |)`!
    let mut version = 1i64;
    for (attempt, marked) in [
        (
            "attempt-1-empty-prefix",
            "className Hello\n\nvar speed: number = 16\n\nfunc move(position: |)\n",
        ),
        (
            "attempt-2-Pos-prefix",
            "className Hello\n\nvar speed: number = 16\n\nfunc move(position: Pos|)\n",
        ),
        (
            "attempt-3-multiline-sig",
            "className Hello\n\nvar speed: number = 16\n\nfunc move(\n    position: |\n)\nend\n",
        ),
        (
            "attempt-4-midword",
            "className Hello\n\nvar speed: number = 16\n\nfunc move(position: Pos|ition)\nend\n",
        ),
        (
            "attempt-5-repeat",
            "className Hello\n\nvar speed: number = 16\n\nfunc move(position: |)\n",
        ),
    ] {
        version += 1;
        let (clean, line, col) = split_cursor(marked);
        client.change(&hello_path, version, &clean);
        let res = ask_completion(
            &mut client,
            &hello_path,
            line,
            col,
            json!({ "triggerKind": 1 }),
        );
        let labels = completion_labels(&res);
        assert!(
            labels.contains("Position"),
            "C ({attempt}): `Position` missing! labels = {:?}",
            labels
                .iter()
                .filter(|s| s.starts_with('P') || s.starts_with('G') || s.starts_with('S'))
                .collect::<Vec<_>>()
        );
        assert!(
            labels.contains("GoblinKind"),
            "C ({attempt}): `GoblinKind` missing! labels = {:?}",
            labels
        );
        assert!(
            !labels.contains("Goblin"),
            "C ({attempt}): file stem `Goblin` must NOT leak when `className GoblinKind` is declared!"
        );
        assert!(
            labels.contains("Spatial"),
            "C ({attempt}): `Spatial` (`Spatial/init.mint`) missing! labels = {:?}",
            labels
        );
        assert!(
            !labels.contains("init"),
            "C ({attempt}): `init` stem must NEVER appear as a type!"
        );
    }

    assert_eq!(client.shutdown(), 0);
}

// ============================================================================
// Problem D — Unstable class references in code (`World`, `Goblin`, `.new()`)
// ============================================================================

#[test]
fn r15b_d_class_references_in_code_world_goblin_warm_cold_and_cancel() {
    let goblin_src = "\
className Goblin

var hp: number = 25
";
    let position_src = "\
className Position

var x: number = 0
var y: number = 0
";
    // `World/init.mint` mentions `"Hello"` in `print("Hello")` — which previously caused
    // `leads_back` to drop `World` from `Hello.mint`'s fallback completions!
    let world_src = "\
className World

var gravity: number = 196.2

static func current(): World
    print(\"Hello from World\")
    return World.new()
end
";
    let hello_src = "\
className Hello

func move(position: Position)
    local goblin = Goblin.new()
end
";
    let (project, rojo, joined_path) = real_project(
        "r15b-d",
        "",
        &[
            ("Goblin.mint", goblin_src),
            ("Position.mint", position_src),
            ("World/init.mint", world_src),
            ("Hello.mint", hello_src),
        ],
    );
    build(&project.0);

    let (mut client, _) = start_zed_client(&rojo, &joined_path, json!({}));
    let hello_path = project.path("Hello.mint");
    let world_path = project.path("World/init.mint");

    client.open(&world_path, world_src);
    client.open(&hello_path, hello_src);
    client.settle();

    // Attempt 1 (warm): free-name `Wor` inside `func move`, then close `World/init.mint` and repeat.
    let mut version = 1i64;
    for round in 1..=3 {
        if round == 2 {
            client.close(&world_path);
            client.settle();
        }
        if round == 3 {
            // Fire a rapid request and cancel it immediately via `$/cancelRequest`, then ask again!
            version += 1;
            let (clean_cancel, line_c, col_c) = split_cursor(
                "className Hello\n\nfunc move(position: Position)\n    local g = Gob|\nend\n",
            );
            client.change(&hello_path, version, &clean_cancel);
            let cancel_id = json!(900_000 + round);
            client.send(&json!({
                "jsonrpc": "2.0",
                "id": cancel_id,
                "method": "textDocument/completion",
                "params": {
                    "textDocument": { "uri": uri(&hello_path) },
                    "position": { "line": line_c, "character": col_c },
                    "context": { "triggerKind": 1 }
                }
            }));
            client.notify("$/cancelRequest", json!({ "id": cancel_id }));
            let _ = client.response(&cancel_id);
        }

        version += 1;
        let (clean, line, col) = split_cursor(
            "className Hello\n\nfunc move(position: Position)\n    local w = Wor|\nend\n",
        );
        client.change(&hello_path, version, &clean);
        let labels = completion_labels(&ask_completion(
            &mut client,
            &hello_path,
            line,
            col,
            json!({ "triggerKind": 1 }),
        ));
        assert!(
            labels.contains("World"),
            "D1 (round {round}): `World` must appear in body free-name completion; got {:?}",
            labels
        );

        // Member completion on `World.|` must offer `new` and `current` on every attempt!
        version += 1;
        let (clean_dot, line_d, col_d) = split_cursor(
            "className Hello\n\nfunc move(position: Position)\n    local w = World.|\nend\n",
        );
        client.change(&hello_path, version, &clean_dot);
        let dot_labels = completion_labels(&ask_completion(
            &mut client,
            &hello_path,
            line_d,
            col_d,
            json!({ "triggerKind": 2, "triggerCharacter": "." }),
        ));
        assert!(
            dot_labels.contains("memberOne") || dot_labels.contains("new"),
            "D2 (round {round}): `World.` must receive body completion from luau-lsp; got {:?}",
            dot_labels
        );
    }

    // Now add a brand-new class `Zone.mint` while `Body` (`luau-lsp #2`) is already warm,
    // WITHOUT initially running `mint build` (simulating `buildOnSave: false` / unsaved class),
    // and verify `Zone` appears in free-name completion; then run `mint build` and verify `Zone.luau`
    // is notified (`type == 1`) BEFORE `sourcemap.json` (`type == 2`) on the warm server!
    let zone_src = "\
className Zone

var radius: number = 50

static func spawn(): Zone
    return Zone.new()
end
";
    project.write("Zone.mint", zone_src);
    let zone_path = project.path("Zone.mint");
    client.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": uri(&zone_path), "type": 1 }] }),
    );
    client.settle();

    version += 1;
    let (clean_z1, line_z1, col_z1) =
        split_cursor("className Hello\n\nfunc move(position: Position)\n    local z = Zon|\nend\n");
    client.change(&hello_path, version, &clean_z1);
    let z1_labels = completion_labels(&ask_completion(
        &mut client,
        &hello_path,
        line_z1,
        col_z1,
        json!({ "triggerKind": 1 }),
    ));
    assert!(
        z1_labels.contains("Zone"),
        "D3: newly created unbuilt `Zone` must appear in free-name completion; got {:?}",
        z1_labels
    );

    // Build `Zone.mint` to disk while `luau-lsp #2` is already warm, then ask `Zone.|`!
    build(&project.0);
    version += 1;
    let (clean_z2, line_z2, col_z2) = split_cursor(
        "className Hello\n\nfunc move(position: Position)\n    local z = Zone.|\nend\n",
    );
    client.change(&hello_path, version, &clean_z2);
    let z2_labels = completion_labels(&ask_completion(
        &mut client,
        &hello_path,
        line_z2,
        col_z2,
        json!({ "triggerKind": 2, "triggerCharacter": "." }),
    ));
    assert!(
        z2_labels.contains("memberOne") || z2_labels.contains("new"),
        "D4: warm `luau-lsp #2` must answer on `Zone.`; got {:?}",
        z2_labels
    );

    // Verify protocol ordering in `fake.log.completion`: `Zone.luau` (`type: 1`) arrived
    // BEFORE the accompanying `sourcemap.json` (`type: 2`)!
    let comp_log = fake_log(&PathBuf::from(format!("{joined_path}.completion")));
    let mut saw_zone_created = false;
    let mut saw_sourcemap_after_zone = false;
    for entry in &comp_log {
        if entry["method"] == "workspace/didChangeWatchedFiles"
            && let Some(changes) = entry["params"]["changes"].as_array()
        {
            let zone_idx = changes.iter().position(|c| {
                c["uri"].as_str().is_some_and(|u| u.ends_with("Zone.luau")) && c["type"] == 1
            });
            let map_idx = changes.iter().position(|c| {
                c["uri"]
                    .as_str()
                    .is_some_and(|u| u.ends_with("sourcemap.json"))
            });
            if let Some(zi) = zone_idx {
                saw_zone_created = true;
                if let Some(mi) = map_idx {
                    assert!(
                        zi < mi,
                        "D4 ordering: `Zone.luau` (idx {zi}) must precede `sourcemap.json` (idx {mi}) in batch: {changes:?}"
                    );
                    saw_sourcemap_after_zone = true;
                }
            } else if saw_zone_created && map_idx.is_some() {
                saw_sourcemap_after_zone = true;
            }
        }
    }
    assert!(
        saw_zone_created && saw_sourcemap_after_zone,
        "D4 ordering: expected `Zone.luau` created notification followed by `sourcemap.json` in body luau-lsp log; got {comp_log:#?}"
    );

    assert_eq!(client.shutdown(), 0);
}

// ============================================================================
// Step 2 — Warm-vs-Cold Differential Check (`completion`, `hover`, `inlayHint`)
// ============================================================================

#[test]
fn r15b_step2_warm_vs_cold_differential_check() {
    let files_initial = [
        (
            "shared/Position.mint",
            "className Position\n\nvar x: number = 0\nvar y: number = 0\n",
        ),
        (
            "enemies/Goblin.mint",
            "className GoblinKind\n\nvar hp: number = 30\n\nfunc roar()\n    local msg = \"Hello\"\n    print(msg)\nend\n",
        ),
        (
            "World/init.mint",
            "className World\n\nvar gravity = 196.2\n\nstatic func instance(): World\n    return World.new()\nend\n",
        ),
        (
            "Hello.mint",
            "className Hello\n\nvar origin = Position.new()\n\nfunc move(position: Position)\n    origin = position\n    local g = GoblinKind.new()\n    print(g.hp)\nend\n",
        ),
    ];

    let (project, rojo, joined_path) = real_project("r15b-diff", "", &files_initial);
    build(&project.0);

    let (mut warm, _) = start_zed_client(&rojo, &joined_path, json!({}));
    let hello_path = project.path("Hello.mint");
    let world_path = project.path("World/init.mint");

    warm.open(&hello_path, files_initial[3].1);
    warm.open(&world_path, files_initial[2].1);
    warm.close(&world_path);
    warm.settle();

    let mut divergences: Vec<String> = Vec::new();
    let mut version = 1i64;

    // Checkpoint helper: compares warm `mint lsp` against a freshly spawned cold `mint lsp`
    // given the exact same disk state and open buffer contents.
    let mut compare_warm_vs_cold = |warm: &mut Client,
                                    step_name: &str,
                                    active_hello: &str,
                                    comp_probes: &[(&str, u64, u64, Value)],
                                    hover_probes: &[(&str, u64, u64)],
                                    check_hints: bool| {
        warm.settle();
        let (mut cold, _) = start_zed_client(&rojo, &joined_path, json!({}));
        cold.open(&hello_path, active_hello);
        cold.settle();

        for (probe_tag, line, col, ctx) in comp_probes {
            let warm_labels =
                completion_labels(&ask_completion(warm, &hello_path, *line, *col, ctx.clone()));
            let cold_labels = completion_labels(&ask_completion(
                &mut cold,
                &hello_path,
                *line,
                *col,
                ctx.clone(),
            ));
            if warm_labels != cold_labels {
                let only_warm: Vec<_> = warm_labels.difference(&cold_labels).cloned().collect();
                let only_cold: Vec<_> = cold_labels.difference(&warm_labels).cloned().collect();
                divergences.push(format!(
                    "[{step_name}] completion `{probe_tag}` ({line}:{col}): only_warm={only_warm:?}, only_cold={only_cold:?}"
                ));
            }
        }

        for (probe_tag, line, col) in hover_probes {
            let warm_h = hover_text(warm, &hello_path, *line, *col);
            let cold_h = hover_text(&mut cold, &hello_path, *line, *col);
            if warm_h != cold_h {
                divergences.push(format!(
                    "[{step_name}] hover `{probe_tag}` ({line}:{col}): warm={warm_h:?} vs cold={cold_h:?}"
                ));
            }
        }

        if check_hints {
            let lines_n = active_hello.lines().count() as u64;
            let warm_ih = format_hints(&ask_inlay_hints(warm, &hello_path, lines_n));
            let cold_ih = format_hints(&ask_inlay_hints(&mut cold, &hello_path, lines_n));
            if warm_ih != cold_ih {
                divergences.push(format!(
                    "[{step_name}] inlayHint: warm={warm_ih:?} vs cold={cold_ih:?}"
                ));
            }
            let warm_def = warm.result(
                "textDocument/definition",
                json!({
                    "textDocument": { "uri": uri(&hello_path) },
                    "position": { "line": 5, "character": 22 }
                }),
            );
            let cold_def = cold.result(
                "textDocument/definition",
                json!({
                    "textDocument": { "uri": uri(&hello_path) },
                    "position": { "line": 5, "character": 22 }
                }),
            );
            if warm_def != cold_def {
                divergences.push(format!(
                    "[{step_name}] definition (5:22): warm={warm_def} vs cold={cold_def}"
                ));
            }
        }

        let warm_sym = warm.result(
            "textDocument/documentSymbol",
            json!({ "textDocument": { "uri": uri(&hello_path) } }),
        );
        let cold_sym = cold.result(
            "textDocument/documentSymbol",
            json!({ "textDocument": { "uri": uri(&hello_path) } }),
        );
        if warm_sym != cold_sym {
            divergences.push(format!(
                "[{step_name}] documentSymbol: warm={warm_sym} vs cold={cold_sym}"
            ));
        }

        assert_eq!(cold.shutdown(), 0);
    };

    // Step A: Create a new class `Zone.mint` on disk + build, then edit `Hello.mint` to an
    // unparsed signature `func teleport(pos: )`!
    let zone_src = "className Zone\n\nvar name = \"arena\"\n\nstatic func make(): Zone\n    return Zone.new()\nend\n";
    project.write("Zone.mint", zone_src);
    build(&project.0);
    let zone_path = project.path("Zone.mint");
    warm.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": uri(&zone_path), "type": 1 }] }),
    );

    let step_a_hello = "\
className Hello

var origin = Position.new()

func teleport(pos: )
";
    version += 1;
    warm.change(&hello_path, version, step_a_hello);
    compare_warm_vs_cold(
        &mut warm,
        "step-A-new-file-and-broken-sig",
        step_a_hello,
        &[("param-type", 4, 19, json!({ "triggerKind": 1 }))],
        &[],
        false,
    );

    // Step B: Introduce a broken unrelated file, cancel an in-flight completion, then edit
    // `Hello.mint` to query `Zone.` and `World.` in a function body!
    let broken_path = project.path("Broken.mint");
    project.write("Broken.mint", "className Broken\n\nfunc bad(\n");
    warm.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": uri(&broken_path), "type": 1 }] }),
    );
    version += 1;
    let step_b_hello = "\
className Hello

var origin = Position.new()

func move(position: Position)
    local z = Zone.
    local w = World.
end
";
    warm.change(&hello_path, version, step_b_hello);
    let cid = json!(777_001);
    warm.send(&json!({
        "jsonrpc": "2.0",
        "id": cid,
        "method": "textDocument/completion",
        "params": {
            "textDocument": { "uri": uri(&hello_path) },
            "position": { "line": 5, "character": 19 },
            "context": { "triggerKind": 2, "triggerCharacter": "." }
        }
    }));
    warm.notify("$/cancelRequest", json!({ "id": cid }));
    let _ = warm.response(&cid);

    compare_warm_vs_cold(
        &mut warm,
        "step-B-after-cancel-and-broken-sibling",
        step_b_hello,
        &[
            (
                "Zone-dot",
                5,
                19,
                json!({ "triggerKind": 2, "triggerCharacter": "." }),
            ),
            (
                "World-dot",
                6,
                20,
                json!({ "triggerKind": 2, "triggerCharacter": "." }),
            ),
        ],
        &[],
        false,
    );

    // Step C: Remove `Broken.mint`, restore clean compiling `Hello.mint`, save, and compare
    // `completion`, `hover`, and `inlayHint`!
    std::fs::remove_file(&broken_path).unwrap();
    warm.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": uri(&broken_path), "type": 3 }] }),
    );
    let step_c_hello = "\
className Hello

var origin = Position.new()
var steps = 0

func move(position: Position)
    origin = position
    steps += 1
    local z = Zone.make()
    print(z.name)
end
";
    project.write("Hello.mint", step_c_hello);
    build(&project.0);
    version += 1;
    warm.change(&hello_path, version, step_c_hello);
    warm.save(&hello_path);

    compare_warm_vs_cold(
        &mut warm,
        "step-C-clean-saved-compile",
        step_c_hello,
        &[("body-free", 7, 4, json!({ "triggerKind": 1 }))],
        &[
            ("hover-origin", 6, 4),
            ("hover-position", 6, 13),
            ("hover-z", 9, 10),
        ],
        true,
    );

    // Step D (Round 15D): Warm-vs-cold parity on outside-`func` declaration initializers,
    // `func` parameter default expressions, and Mint header hover (`service Workspace`).
    let step_d_hello = "\
className Hello
service Workspace

const START = Zone.
var origin = Position.

func move(position: Position = Position.)
    local _ = position
end
";
    version += 1;
    warm.change(&hello_path, version, step_d_hello);
    compare_warm_vs_cold(
        &mut warm,
        "step-D-outside-func-initializers-and-param-default",
        step_d_hello,
        &[
            (
                "const-init-dot",
                3,
                19,
                json!({ "triggerKind": 2, "triggerCharacter": "." }),
            ),
            (
                "var-init-dot",
                4,
                22,
                json!({ "triggerKind": 2, "triggerCharacter": "." }),
            ),
            (
                "param-default-dot",
                6,
                40,
                json!({ "triggerKind": 2, "triggerCharacter": "." }),
            ),
        ],
        &[("hover-service-workspace", 1, 10)],
        false,
    );

    assert_eq!(warm.shutdown(), 0);
    assert!(
        divergences.is_empty(),
        "Step 2 warm-vs-cold divergences ({}):\n{}",
        divergences.len(),
        divergences.join("\n")
    );
}

// ===========================================================================
// Step 4 — Bug-Hunt Red-First Repros (BH-1..BH-4, BH-6)
// ===========================================================================

#[test]
fn r15b_step4_bughunt_navigation_symbols_and_salvage() {
    let goblin_v1 = "\
className GoblinKind
var hp: number = 50
";
    let pos_src = "\
-- 2D grid coordinates
struct Position
    x: number = 0
    y: number = 0
end
";
    let state_src = "\
-- Lifecycle state
enum State
    Idle
    Running
end
";
    let dmg_src = "\
-- Shared damage contract
interface Damageable
    func TakeDamage(amount: number): boolean
    func Heal(amount: number): boolean
    signal Died()
end
";
    let unnamed_init = "\
var ready: boolean = true
";
    let hello_src = "\
className Hello

func check(pos:Position):Position
    local init = 42
    local casted = (pos::Position)
    return init :: any
end
";
    let (project, rojo, joined_path) = real_project(
        "r15b-step4",
        "",
        &[
            ("Goblin.mint", goblin_v1),
            ("Position.mint", pos_src),
            ("State.mint", state_src),
            ("Damageable.mint", dmg_src),
            ("Sub/init.mint", unnamed_init),
            ("Hello.mint", hello_src),
        ],
    );
    build(&project.0);

    let (mut lsp, _) = start_zed_client(&rojo, &joined_path, json!({ "debounceMs": 0 }));
    let goblin_path = project.path("Goblin.mint");
    let pos_path = project.path("Position.mint");
    let state_path = project.path("State.mint");
    let dmg_path = project.path("Damageable.mint");
    let hello_path = project.path("Hello.mint");

    lsp.open(&hello_path, hello_src);
    lsp.settle();
    // Wait until luau-lsp is ready (hover on `init` at line 3, char 11 returns non-null).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let hover = lsp.result(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": uri(&hello_path) },
                "position": { "line": 3, "character": 11 }
            }),
        );
        if !hover.is_null() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "luau-lsp did not become ready in r15b_step4"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // --- BH-4 & BH-3: Spaceless `:Position` / `::Position` Go-To-Definition must jump to
    // line 1 (0-based, `struct Position`), NOT line 0 (`-- 2D grid coordinates`) or `null`!
    let def_spaceless_param = lsp.result(
        "textDocument/definition",
        json!({
            "textDocument": { "uri": uri(&hello_path) },
            "position": { "line": 2, "character": 17 }
        }),
    );
    assert_eq!(
        def_spaceless_param["uri"],
        uri(&pos_path),
        "BH-4: Go-To-Definition on spaceless `pos:Position` failed: {def_spaceless_param}"
    );
    assert_eq!(
        def_spaceless_param["range"]["start"]["line"], 1,
        "BH-3: Go-To-Definition on `struct Position` jumped to comment line instead of `struct Position`: {def_spaceless_param}"
    );

    let def_spaceless_cast = lsp.result(
        "textDocument/definition",
        json!({
            "textDocument": { "uri": uri(&hello_path) },
            "position": { "line": 4, "character": 27 }
        }),
    );
    assert_eq!(
        def_spaceless_cast["uri"],
        uri(&pos_path),
        "BH-4: Go-To-Definition on spaceless `pos::Position` failed: {def_spaceless_cast}"
    );

    // --- BH-2: Go-To-Definition on `return init` (line 5) must jump to `local init = 42`
    // in `Hello.mint` (line 3), NOT to unnamed `Sub/init.mint`!
    let def_local_init = lsp.result(
        "textDocument/definition",
        json!({
            "textDocument": { "uri": uri(&hello_path) },
            "position": { "line": 5, "character": 12 }
        }),
    );
    let def_target = if def_local_init.is_array() {
        &def_local_init[0]
    } else {
        &def_local_init
    };
    assert_eq!(
        def_target["uri"],
        uri(&hello_path),
        "BH-2: Go-To-Definition on local `init` hijacked by unnamed `Sub/init.mint`: {def_local_init}"
    );
    assert_eq!(
        def_target["range"]["start"]["line"], 3,
        "BH-2: Go-To-Definition on local `init` did not land on `local init = 42` (line 3): {def_local_init}"
    );

    // --- BH-6 & BH-3: Unsaved edits in `Position.mint` (`struct`), `State.mint` (`enum`), and
    // `Damageable.mint` (`interface`) while `Hello.mint` has a syntax error (`last.sources` empty,
    // forcing `salvage::parse_schema`) must preserve symbol `kind`, `name`, `selectionRange` on
    // the header line, and ALL fields / variants / methods / signals in `documentSymbol`!
    let hello_broken = "\
className Hello

var g: Goblin
var z: Zone
func broken(
";
    lsp.change(&hello_path, 2, hello_broken);
    lsp.settle();

    lsp.open(&pos_path, pos_src);
    let pos_dirty = "\
-- 2D grid coordinates
struct Position
    x: number = 0
    y: number = 0
    z: number = 0
end
";
    lsp.change(&pos_path, 2, pos_dirty);

    let pos_symbols = lsp.result(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri(&pos_path) } }),
    );
    assert_eq!(
        pos_symbols[0]["name"], "Position",
        "BH-6 struct name: {pos_symbols}"
    );
    assert_eq!(
        pos_symbols[0]["kind"], 23,
        "BH-6 struct SymbolKind::STRUCT (23): {pos_symbols}"
    );
    assert_eq!(
        pos_symbols[0]["selectionRange"]["start"]["line"], 1,
        "BH-3 struct selectionRange line: {pos_symbols}"
    );
    let pos_children: Vec<&str> = pos_symbols[0]["children"]
        .as_array()
        .expect("children array")
        .iter()
        .filter_map(|c| c["name"].as_str())
        .collect();
    assert_eq!(
        pos_children,
        vec!["x", "y", "z"],
        "BH-6 unsaved struct fields missing in documentSymbol: {pos_symbols}"
    );

    lsp.open(&state_path, state_src);
    let state_dirty = "\
-- Lifecycle state
enum State
    Idle
    Running
    Paused
end
";
    lsp.change(&state_path, 2, state_dirty);
    let state_symbols = lsp.result(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri(&state_path) } }),
    );
    assert_eq!(
        state_symbols[0]["name"], "State",
        "BH-6 enum name: {state_symbols}"
    );
    assert_eq!(
        state_symbols[0]["kind"], 10,
        "BH-6 enum SymbolKind::ENUM (10): {state_symbols}"
    );
    let state_children: Vec<&str> = state_symbols[0]["children"]
        .as_array()
        .expect("children array")
        .iter()
        .filter_map(|c| c["name"].as_str())
        .collect();
    assert_eq!(
        state_children,
        vec!["Idle", "Running", "Paused"],
        "BH-6 unsaved enum variants missing in documentSymbol: {state_symbols}"
    );

    lsp.open(&dmg_path, dmg_src);
    let dmg_dirty = "\
-- Shared damage contract
interface Damageable
    func TakeDamage(amount: number): boolean
    func Heal(amount: number): boolean
    signal Died()
end
";
    lsp.change(&dmg_path, 2, dmg_dirty);
    let dmg_symbols = lsp.result(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri(&dmg_path) } }),
    );
    assert_eq!(
        dmg_symbols[0]["name"], "Damageable",
        "BH-6 interface name: {dmg_symbols}"
    );
    assert_eq!(
        dmg_symbols[0]["kind"], 11,
        "BH-6 interface SymbolKind::INTERFACE (11): {dmg_symbols}"
    );
    let dmg_children: Vec<&str> = dmg_symbols[0]["children"]
        .as_array()
        .expect("children array")
        .iter()
        .filter_map(|c| c["name"].as_str())
        .collect();
    assert_eq!(
        dmg_children,
        vec!["TakeDamage", "Heal", "Died"],
        "BH-6 unsaved interface members missing in documentSymbol: {dmg_symbols}"
    );

    // --- BH-1: Rename `GoblinKind` -> `Goblin` AND open a brand-new tab `Zone.mint` while
    // `Hello.mint` has syntax error `func broken(` (`last.sources` is empty!).
    // Go-To-Definition on `Goblin` and `Zone` in `Hello.mint` must STILL resolve!
    let goblin_v2 = "\
className Goblin
var hp: number = 50
";
    project.write("Goblin.mint", goblin_v2);
    lsp.open(&goblin_path, goblin_v2);
    let zone_src = "\
struct Zone
    id: number = 1
end
";
    project.write("Zone.mint", zone_src);
    let zone_path = project.path("Zone.mint");
    lsp.open(&zone_path, zone_src);
    lsp.settle();

    let def_goblin = lsp.result(
        "textDocument/definition",
        json!({
            "textDocument": { "uri": uri(&hello_path) },
            "position": { "line": 2, "character": 8 }
        }),
    );
    assert_eq!(
        def_goblin["uri"],
        uri(&goblin_path),
        "BH-1: Go-To-Definition on renamed `Goblin` failed when active buffer had syntax error (fell back to stale `project.compiled`): {def_goblin}"
    );

    let def_zone = lsp.result(
        "textDocument/definition",
        json!({
            "textDocument": { "uri": uri(&hello_path) },
            "position": { "line": 3, "character": 8 }
        }),
    );
    assert_eq!(
        def_zone["uri"],
        uri(&zone_path),
        "BH-1: Go-To-Definition on newly opened `Zone` failed when active buffer had syntax error: {def_zone}"
    );

    assert_eq!(lsp.shutdown(), 0);
}
