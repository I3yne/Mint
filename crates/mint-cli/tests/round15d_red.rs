//! Round 15D Step 1 & Step 3 CI protocol tests (`fake-luau-lsp`, no external tools required).
mod support;

use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use support::{Client, TempProject, build, fake_luau_lsp, uri};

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

#[test]
#[ignore = "Round 15D Step 1 red test; un-ignored in Step 3"]
fn r15d_step1_red_declaration_initializers_and_trace_reason() {
    let fake = fake_luau_lsp();
    let state_src = "enum State\n    Idle\n    Patrol\nend\n";
    let pos_src = "struct Position\n    x: number = 0\n    y: number = 0\nend\n";
    let goblin_src = "\
className Goblin
static var MAX_HP: number = 100
static func spawn(): Goblin
    return Goblin.new()
end
";
    let hero_src = "\
className Hero
service Workspace
const BASE_SPEED = 16
local START_POS = Position.new()
var pos = Position.new()
func step()
    local inside = Position.new()
end
";
    let project = TempProject::new(
        "r15d-red-step1",
        &format!("analyzer = {}\ntypeStrict = true\n", fake.display()),
        &[
            ("State.mint", state_src),
            ("Position.mint", pos_src),
            ("Goblin.mint", goblin_src),
            ("Hero.mint", hero_src),
        ],
    );
    build(&project.0);

    let trace_path = project.0.join("step1.trace");
    let mut client = Client::start_with(&[]);
    client.initialize(
        json!({
            "textDocument": {
                "completion": {
                    "contextSupport": true,
                    "completionItem": { "snippetSupport": true, "insertReplaceSupport": true }
                }
            }
        }),
        json!({
            "debounceMs": 20,
            "trace": trace_path.display().to_string(),
        }),
    );

    let hero = project.0.join("src/Hero.mint");
    client.open(&hero, hero_src);
    client.settle();

    let mut version = 1i64;
    for (marked, ctx, expected) in [
        (
            "className Hero\nservice Workspace\nconst BASE_SPEED = 16\nvar x = |\n",
            json!({ "triggerKind": 1 }),
            vec![
                "Position",
                "Goblin",
                "State",
                "Workspace",
                "BASE_SPEED",
                "Vector3",
            ],
        ),
        (
            "className Hero\nvar x = Pos|\n",
            json!({ "triggerKind": 3 }),
            vec!["Position"],
        ),
        (
            "className Hero\nvar x = State.|\n",
            json!({ "triggerKind": 2, "triggerCharacter": "." }),
            vec!["Idle", "Patrol"],
        ),
        (
            "className Hero\nvar x = Goblin.|\n",
            json!({ "triggerKind": 2, "triggerCharacter": "." }),
            vec!["new", "MAX_HP", "spawn"],
        ),
        (
            "className Hero\nconst LIMIT = |\n",
            json!({ "triggerKind": 1 }),
            vec!["Position", "Goblin", "State", "Vector3"],
        ),
        (
            "className Hero\nhas pet := Goblin.|\n",
            json!({ "triggerKind": 2, "triggerCharacter": "." }),
            vec!["new", "spawn"],
        ),
        (
            "className Hero\nlocal start = |\n",
            json!({ "triggerKind": 1 }),
            vec!["Position", "Goblin", "State", "Vector3"],
        ),
    ] {
        let (clean, line, col) = split_cursor(marked);
        version += 1;
        client.change(&hero, version, &clean);
        let res = ask_completion(&mut client, &hero, line, col, ctx);
        let labels = completion_labels(&res);
        for want in expected {
            assert!(
                labels.contains(want),
                "expected `{want}` in `{marked}`, got {labels:?}"
            );
        }
    }
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn r15d_step1_trace_explains_completion_decision() {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        "r15d-trace-reason",
        &format!("analyzer = {}\ntypeStrict = true\n", fake.display()),
        &[
            (
                "SpawnConfig.mint",
                "struct SpawnConfig\n    x: number = 0\nend\n",
            ),
            ("Hero.mint", "className Hero\nvar count: number = 1\n"),
        ],
    );
    build(&project.0);

    let trace_path = project.0.join("reason.trace");
    let mut client = Client::start_with(&[]);
    client.initialize(
        json!({
            "textDocument": { "completion": { "contextSupport": true } }
        }),
        json!({
            "debounceMs": 20,
            "trace": trace_path.display().to_string(),
        }),
    );

    let hero = project.0.join("src/Hero.mint");
    client.open(&hero, "className Hero\nvar count: \n");
    client.settle();
    let _ = ask_completion(&mut client, &hero, 1, 11, json!({ "triggerKind": 1 }));
    assert_eq!(client.shutdown(), 0);

    let trace_text = std::fs::read_to_string(&trace_path).expect("trace file written");
    assert!(
        trace_text.contains("trigger=Invoked") && trace_text.contains("mint_context="),
        "trace must record trigger kind, line:column, and decision reason:\n{trace_text}"
    );
}
