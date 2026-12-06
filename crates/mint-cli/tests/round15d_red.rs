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

fn completion_vec(result: &Value) -> Vec<String> {
    let items = if let Some(arr) = result.as_array() {
        arr
    } else if let Some(arr) = result["items"].as_array() {
        arr
    } else {
        return Vec::new();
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
fn r15d_step1_red_declaration_initializers_and_signature_help() {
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
        json!({ "debounceMs": 20, "rojo": fake.display().to_string() }),
    );

    let hero = project.0.join("src/Hero.mint");
    let pos_path = project.0.join("src/Position.mint");
    client.open(&hero, hero_src);
    client.open(&pos_path, pos_src);
    client.settle();

    // Non-expression positions must STILL never start the second luau-lsp (`body["started"] == 0`).
    let mut version = 1i64;
    for non_expr in [
        "className Hero\n|\n",
        "className Hero\n@|\n",
        "className Hero\nvar count: |\n",
        "className Hero\nvar |\n",
        "className Hero\nconst |\n",
        "className Hero\nlocal |\n",
    ] {
        let (clean, line, col) = split_cursor(non_expr);
        version += 1;
        client.change(&hero, version, &clean);
        let _ = ask_completion(&mut client, &hero, line, col, json!({ "triggerKind": 1 }));
    }
    assert_eq!(
        client.state()["projects"][0]["body"]["started"],
        0,
        "non-expression header/type/LHS positions must not start second luau-lsp"
    );

    // Expression & default positions outside `func` bodies (`G01`).
    for (marked, ctx, expected, forbidden) in [
        (
            "className Hero\nservice Workspace\nconst BASE_SPEED = 16\nlocal START = 4\nvar hp = 10\nvar x = |\n",
            json!({ "triggerKind": 1 }),
            vec![
                "Position",
                "Goblin",
                "State",
                "Workspace",
                "BASE_SPEED",
                "START",
                "print",
                "true",
            ],
            vec!["self", "hp"],
        ),
        (
            "className Hero\nvar x = Pos|\n",
            json!({ "triggerKind": 3 }),
            vec!["Position"],
            vec!["self"],
        ),
        (
            "className Hero\nvar x = Po|sition\n",
            json!({ "triggerKind": 1 }),
            vec!["Position"],
            vec!["self"],
        ),
        (
            "className Hero\nvar x = State.|\n",
            json!({ "triggerKind": 2, "triggerCharacter": "." }),
            vec!["Idle", "Patrol"],
            vec![],
        ),
        (
            "className Hero\nvar x = Goblin.|\n",
            json!({ "triggerKind": 2, "triggerCharacter": "." }),
            vec!["new", "MAX_HP", "spawn", "memberOne"],
            vec![],
        ),
        (
            "className Hero\nconst LIMIT = |\n",
            json!({ "triggerKind": 1 }),
            vec!["Position", "Goblin", "State", "print"],
            vec!["self"],
        ),
        (
            "className Hero\nconst LIMIT: |\n",
            json!({ "triggerKind": 1 }),
            vec!["number", "Position", "State"],
            vec![],
        ),
        (
            "className Hero\nhas pet := Goblin.|\n",
            json!({ "triggerKind": 2, "triggerCharacter": "." }),
            vec!["new", "spawn"],
            vec![],
        ),
        (
            "className Hero\nlocal start = |\n",
            json!({ "triggerKind": 1 }),
            vec!["Position", "Goblin", "State", "print"],
            vec!["self"],
        ),
        (
            "className Hero\nlocal start: |\n",
            json!({ "triggerKind": 1 }),
            vec!["number", "Position", "State"],
            vec![],
        ),
        (
            "className Hero\nfunc move(speed: number = |)\nend\n",
            json!({ "triggerKind": 1 }),
            vec!["Position", "Goblin", "State", "print"],
            vec!["self"],
        ),
        (
            "className Hero\nvar part = Instance.new(\"|\")\n",
            json!({ "triggerKind": 1 }),
            vec!["Part", "Folder", "Model"],
            vec![],
        ),
    ] {
        let (clean, line, col) = split_cursor(marked);
        version += 1;
        client.change(&hero, version, &clean);
        let res = ask_completion(&mut client, &hero, line, col, ctx);
        let vec_labels = completion_vec(&res);
        let labels: BTreeSet<String> = vec_labels.iter().cloned().collect();
        assert_eq!(
            vec_labels.len(),
            labels.len(),
            "duplicate completion items in `{marked}`: {vec_labels:?}"
        );
        for want in expected {
            assert!(
                labels.contains(want),
                "expected `{want}` in `{marked}`, got {labels:?}"
            );
        }
        for bad in forbidden {
            assert!(
                !labels.contains(bad),
                "must NOT offer `{bad}` in `{marked}`, got {labels:?}"
            );
        }
    }

    // Struct field default (`G01` on `Struct` file) — restore valid `Hero.mint` first.
    version += 1;
    client.change(&hero, version, hero_src);
    let (struct_clean, sline, scol) =
        split_cursor("struct Position\n    x: number = |\n    y: number = 0\nend\n");
    client.change(&pos_path, 2, &struct_clean);
    let sres = ask_completion(
        &mut client,
        &pos_path,
        sline,
        scol,
        json!({ "triggerKind": 1 }),
    );
    let slabels = completion_labels(&sres);
    for want in ["State", "Goblin", "print"] {
        assert!(
            slabels.contains(want),
            "expected `{want}` in struct default, got {slabels:?}"
        );
    }
    assert!(
        !slabels.contains("self"),
        "struct default must not offer self"
    );
    client.change(&pos_path, 3, pos_src);

    // Signature help in a `var` initializer call (`G01`).
    let (sig_clean, sig_line, sig_col) = split_cursor("className Hero\nvar v = Goblin.spawn(|)\n");
    version += 1;
    client.change(&hero, version, &sig_clean);
    let sig = client.result(
        "textDocument/signatureHelp",
        json!({
            "textDocument": { "uri": uri(&hero) },
            "position": { "line": sig_line, "character": sig_col }
        }),
    );
    assert!(
        sig["signatures"].as_array().is_some_and(|a| !a.is_empty()),
        "expected signatureHelp in var initializer call, got {sig}"
    );

    assert_eq!(client.shutdown(), 0);
}

#[test]
fn r15d_step3_red_annotations_clauses_and_body_constructs() {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        "r15d-red-step3-comp",
        &format!(
            "analyzer = {}\nplugins = replication, component, audit\n",
            fake.display()
        ),
        &[
            ("State.mint", "enum State\n    Idle\n    Patrol\nend\n"),
            (
                "Damageable.mint",
                "interface Damageable\n    func Hurt(amount: number): number\nend\n",
            ),
            (
                "Base.mint",
                "className Base\nfunc Hurt(amount: number): number\n    return amount\nend\n",
            ),
            (
                "Inventory.mint",
                "className Inventory\nfunc Add(item: string)\nend\n",
            ),
            (
                "Logger.mint",
                "extends System\nclassName Logger\non Heartbeat(dt: number)\nend\n",
            ),
            (
                "HealthComp.mint",
                "extends Component\nclassName HealthComp\nrequires var hp: number\n",
            ),
            (
                "Boss.mint",
                "@server\n@replicated\nclassName Boss\n@replicated var hp: number = 100\nvar localOnly: number = 1\n",
            ),
        ],
    );
    std::fs::create_dir_all(project.0.join("plugins/audit")).unwrap();
    std::fs::write(
        project.0.join("plugins/audit/plugin.config"),
        "name = audit\nannotations = audit:class, tag:field, rpc:func\n",
    )
    .unwrap();
    build(&project.0);

    let mut client = Client::start_with(&[]);
    client.initialize(
        json!({ "textDocument": { "completion": { "contextSupport": true } } }),
        json!({ "debounceMs": 20, "rojo": fake.display().to_string() }),
    );
    let boss = project.0.join("src/Boss.mint");
    let comp = project.0.join("src/HealthComp.mint");
    client.open(&boss, "@server\nclassName Boss\n");
    client.open(
        &comp,
        "extends Component\nclassName HealthComp\nrequires var hp: number\n",
    );
    client.settle();

    let mut ver = 1i64;
    for (tag, target, marked, expected, forbidden) in [
        // G03: custom & built-in plugin annotations
        (
            "G03 header @|",
            &boss,
            "@|\nclassName Boss\n",
            vec!["server", "client", "component", "audit"],
            vec!["tag", "rpc"],
        ),
        (
            "G03 member @|",
            &boss,
            "@server\nclassName Boss\nvar hp: number = 1\n@|\n",
            vec!["ready", "replicated", "remote", "tag", "rpc"],
            vec!["audit", "component"],
        ),
        // G02: @replicated(...) & @remote(...) arg keys and values
        (
            "G02 @replicated(|)",
            &boss,
            "@server\n@replicated(|)\nclassName Boss\n",
            vec!["rate", "chunk"],
            vec!["to"],
        ),
        (
            "G02 server @remote(|)",
            &boss,
            "@server\nclassName Boss\n@remote(|)\nstatic func Buy(player: Player, qty: number)\nend\n",
            vec!["rate", "window", "timeout", "reliable", "qty"],
            vec!["to", "player"],
        ),
        (
            "G02 client @remote(|)",
            &boss,
            "@client\nclassName Boss\n@remote(|)\nstatic func Notify()\nend\n",
            vec!["to", "reliable"],
            vec![],
        ),
        (
            "G02 @remote(to = |)",
            &boss,
            "@client\nclassName Boss\n@remote(to = |)\nstatic func Notify()\nend\n",
            vec!["all", "player", "except"],
            vec![],
        ),
        (
            "G02 @remote(reliable = |)",
            &boss,
            "@server\nclassName Boss\n@remote(reliable = |)\nstatic func Buy(player: Player)\nend\n",
            vec!["true", "false"],
            vec![],
        ),
        (
            "G02 @remote(qty = { | })",
            &boss,
            "@server\nclassName Boss\n@remote(qty = { | })\nstatic func Buy(player: Player, qty: number)\nend\n",
            vec!["min", "max"],
            vec!["maxLen"],
        ),
        // G04: requires |
        (
            "G04 requires |",
            &comp,
            "extends Component\nclassName HealthComp\nrequires |\n",
            vec!["var", "func"],
            vec!["signal"],
        ),
        // G05: has ... delegates keyword
        (
            "G05 has after new() |",
            &boss,
            "className Boss\nhas inv := Inventory.new() |\n",
            vec!["delegates"],
            vec![],
        ),
        // G06: on order clauses
        (
            "G06 on order |",
            &boss,
            "className Boss\non Heartbeat(dt: number) |\nend\n",
            vec!["before", "after", "priority"],
            vec![],
        ),
        (
            "G06 on after |",
            &boss,
            "className Boss\non Heartbeat(dt: number) after |\nend\n",
            vec!["Logger"],
            vec!["Boss", "State", "Damageable"],
        ),
        // G07: match, case, is, replicate
        (
            "G07 match |",
            &boss,
            "className Boss\nvar cur: State = State.Idle\nfunc F()\n    match |\n    end\nend\n",
            vec!["cur", "State"],
            vec![],
        ),
        (
            "G07 case |",
            &boss,
            "className Boss\nfunc F(s: State)\n    match s\n    case |\n    end\nend\n",
            vec!["State.Idle", "State.Patrol"],
            vec![],
        ),
        (
            "G07 case after Idle, |",
            &boss,
            "className Boss\nfunc F(s: State)\n    match s\n    case State.Idle, |\n    end\nend\n",
            vec!["State.Patrol"],
            vec!["State.Idle"],
        ),
        (
            "G07 is |",
            &boss,
            "className Boss\nextends Base\nfunc F(x: any)\n    if x is |\n    end\nend\n",
            vec!["Base", "Damageable"],
            vec!["State"],
        ),
        (
            "G07 replicate(|)",
            &boss,
            "@server\n@replicated\nclassName Boss\n@replicated var hp: number = 100\nvar localOnly: number = 1\nfunc F()\n    replicate(|)\nend\n",
            vec!["hp"],
            vec!["localOnly"],
        ),
    ] {
        let (clean, line, col) = split_cursor(marked);
        ver += 1;
        client.change(target, ver, &clean);
        let res = ask_completion(&mut client, target, line, col, json!({ "triggerKind": 1 }));
        let labels = completion_labels(&res);
        for want in expected {
            assert!(
                labels.contains(want),
                "[{tag}] expected `{want}` in `{marked}`, got {labels:?}"
            );
        }
        for bad in forbidden {
            assert!(
                !labels.contains(bad),
                "[{tag}] must NOT offer `{bad}` in `{marked}`, got {labels:?}"
            );
        }
    }

    assert_eq!(client.shutdown(), 0);
}

#[test]
fn r15d_step3_red_hover_definition_symbols_and_zed_assets() {
    let fake = fake_luau_lsp();
    let files = [
        ("State.mint", "enum State\n    Idle\n    Patrol\nend\n"),
        (
            "Damageable.mint",
            "interface Damageable\n    func Hurt(amount: number): number\nend\n",
        ),
        (
            "Base.mint",
            "className Base\nfunc Hurt(amount: number): number\n    return amount\nend\n",
        ),
        (
            "Inventory.mint",
            "className Inventory\nsignal Updated()\nfunc Add(item: string)\nend\n",
        ),
        (
            "HealthComp.mint",
            "extends Component\nclassName HealthComp\nrequires var hp: number\nrequires func Ping(): boolean\nvar shield: number = 10\n",
        ),
        (
            "Boss.mint",
            "@server\n@replicated(rate = 15)\nclassName Boss\nextends Base\nimplements Damageable\nuse HealthComp\nservice Workspace\n\nconst MAX_BOSSES = 4\nlocal OFFSET = 2\ntype Pair = { a: number }\nexport type PublicPair = { b: string }\n\n@replicated var hp: number = MAX_BOSSES\nhas inv := Inventory.new() delegates Add\nsignal Defeated()\n\non Heartbeat(dt: number)\nend\n\non Defeated()\nend\n\non inv.Updated()\nend\n\nfunc Ping(): boolean\n    return true\nend\n\noverride func Hurt(amount: number): number\n    local p: Pair = { a = OFFSET }\n    local _ = p\n    return super.Hurt(amount)\nend\n",
        ),
    ];
    let project = TempProject::new(
        "r15d-red-step3-nav",
        &format!("analyzer = {}\nplugins = replication\n", fake.display()),
        &files,
    );
    build(&project.0);

    let mut client = Client::start_with(&[]);
    client.initialize(
        json!({}),
        json!({ "debounceMs": 20, "rojo": fake.display().to_string() }),
    );
    let boss = project.0.join("src/Boss.mint");
    let comp = project.0.join("src/HealthComp.mint");
    let inv = project.0.join("src/Inventory.mint");
    let base = project.0.join("src/Base.mint");
    client.open(&boss, files[5].1);
    client.open(&comp, files[4].1);
    client.settle();

    let boss_lines: Vec<&str> = files[5].1.lines().collect();
    let pos_in_boss = |line_sub: &str, word: &str| -> Value {
        let l = boss_lines
            .iter()
            .position(|line| line.contains(line_sub))
            .unwrap();
        let c = boss_lines[l].find(word).unwrap();
        json!({ "line": l, "character": c })
    };

    // G08: Hover on annotations, service, and `on` engine event; null on bare keywords & arg keys (`D155`).
    for (line_sub, word, expect_substr) in [
        ("@server", "server", "@server"),
        ("@replicated(rate = 15)", "replicated", "@replicated"),
        ("service Workspace", "Workspace", "Workspace"),
        ("on Heartbeat", "Heartbeat", "Heartbeat"),
    ] {
        let h = client.result(
            "textDocument/hover",
            json!({ "textDocument": { "uri": uri(&boss) }, "position": pos_in_boss(line_sub, word) }),
        );
        let text = h["contents"]["value"].as_str().unwrap_or("");
        assert!(
            text.contains(expect_substr),
            "expected hover on `{word}` in `{line_sub}` to contain `{expect_substr}`, got {h}"
        );
    }
    for (line_sub, word) in [
        ("@replicated var hp", "var"),
        ("@replicated(rate = 15)", "rate"),
        ("func Ping()", "func"),
    ] {
        let h = client.result(
            "textDocument/hover",
            json!({ "textDocument": { "uri": uri(&boss) }, "position": pos_in_boss(line_sub, word) }),
        );
        assert!(
            h.is_null(),
            "D155 invariant: `{word}` must stay null, got {h}"
        );
    }

    // G09: Go-to-Definition targets.
    let def_at = |client: &mut Client, line_sub: &str, word: &str| -> Value {
        let res = client.result(
            "textDocument/definition",
            json!({ "textDocument": { "uri": uri(&boss) }, "position": pos_in_boss(line_sub, word) }),
        );
        if let Some(arr) = res.as_array() {
            arr.first().cloned().unwrap_or(Value::Null)
        } else {
            res
        }
    };

    // `delegates Add` -> `Inventory.mint` (NOT `Boss.mint`!)
    let d_add = def_at(&mut client, "delegates Add", "Add");
    assert_eq!(
        d_add["uri"],
        uri(&inv),
        "delegates Add must jump to Inventory.mint: {d_add}"
    );
    assert_eq!(d_add["range"]["start"]["line"], 2);

    // `super` -> `className Base` in `Base.mint`; `super.Hurt` -> `func Hurt` in `Base.mint`
    let d_super = def_at(&mut client, "super.Hurt", "super");
    assert_eq!(
        d_super["uri"],
        uri(&base),
        "super must jump to Base.mint: {d_super}"
    );
    assert_eq!(d_super["range"]["start"]["line"], 0);
    let d_super_hurt = def_at(&mut client, "super.Hurt", "Hurt");
    assert_eq!(
        d_super_hurt["uri"],
        uri(&base),
        "super.Hurt must jump to Base.mint: {d_super_hurt}"
    );
    assert_eq!(d_super_hurt["range"]["start"]["line"], 1);

    // `override func Hurt` -> `Base.mint` `func Hurt`
    let d_override = def_at(&mut client, "override func Hurt", "Hurt");
    assert_eq!(
        d_override["uri"],
        uri(&base),
        "override func Hurt must jump to Base.mint: {d_override}"
    );
    assert_eq!(d_override["range"]["start"]["line"], 1);

    // `on Defeated()` -> `signal Defeated()` in `Boss.mint`
    let d_sig = def_at(&mut client, "on Defeated()", "Defeated");
    assert_eq!(d_sig["uri"], uri(&boss));
    let sig_line = boss_lines
        .iter()
        .position(|l| l.starts_with("signal Defeated"))
        .unwrap() as u64;
    assert_eq!(d_sig["range"]["start"]["line"], sig_line);

    // `on inv.Updated()` -> `inv` jumps to `has inv`, `Updated` jumps to `Inventory.mint` `signal Updated`
    let d_inv = def_at(&mut client, "on inv.Updated()", "inv");
    assert_eq!(d_inv["uri"], uri(&boss));
    let has_line = boss_lines
        .iter()
        .position(|l| l.starts_with("has inv"))
        .unwrap() as u64;
    assert_eq!(d_inv["range"]["start"]["line"], has_line);
    let d_upd = def_at(&mut client, "on inv.Updated()", "Updated");
    assert_eq!(d_upd["uri"], uri(&inv));
    assert_eq!(d_upd["range"]["start"]["line"], 1);

    // Same-file `type Pair` and `const MAX_BOSSES`
    let d_pair = def_at(&mut client, "local p: Pair", "Pair");
    assert_eq!(d_pair["uri"], uri(&boss));
    let pair_line = boss_lines
        .iter()
        .position(|l| l.starts_with("type Pair"))
        .unwrap() as u64;
    assert_eq!(d_pair["range"]["start"]["line"], pair_line);
    let d_const = def_at(
        &mut client,
        "@replicated var hp: number = MAX_BOSSES",
        "MAX_BOSSES",
    );
    assert_eq!(d_const["uri"], uri(&boss));
    let const_line = boss_lines
        .iter()
        .position(|l| l.starts_with("const MAX_BOSSES"))
        .unwrap() as u64;
    assert_eq!(d_const["range"]["start"]["line"], const_line);

    // G10: `documentSymbol` includes `const`, `local`, `type`, `export type`, `on`, and `requires`.
    let boss_syms = client.result(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri(&boss) } }),
    );
    let boss_names: BTreeSet<String> = boss_syms[0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["name"].as_str().map(str::to_owned))
        .collect();
    for want in [
        "MAX_BOSSES",
        "OFFSET",
        "Pair",
        "PublicPair",
        "hp",
        "inv",
        "Defeated",
        "on Heartbeat",
        "on Defeated",
        "on inv.Updated",
        "Ping",
        "Hurt",
    ] {
        assert!(
            boss_names.contains(want),
            "expected `{want}` in Boss documentSymbol children, got {boss_names:?}"
        );
    }

    let comp_syms = client.result(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri(&comp) } }),
    );
    let comp_names: BTreeSet<String> = comp_syms[0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["name"].as_str().map(str::to_owned))
        .collect();
    for want in ["hp", "Ping", "shield"] {
        assert!(
            comp_names.contains(want),
            "expected `{want}` in HealthComp documentSymbol children, got {comp_names:?}"
        );
    }

    assert_eq!(client.shutdown(), 0);

    // G11 & G12: Zed outline.scm and snippets/mint.json checks.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let outline_scm = std::fs::read_to_string(root.join("zed/languages/mint/outline.scm")).unwrap();
    assert!(
        outline_scm.contains("\"export\"? @context")
            && outline_scm.contains("\"function\"? @context")
            && outline_scm.contains("variable_declaration"),
        "outline.scm should capture optional export/function on type_definition and top-level variable_declaration"
    );
    let snippets_raw = std::fs::read_to_string(root.join("zed/snippets/mint.json")).unwrap();
    let snippets: Value = serde_json::from_str(&snippets_raw).unwrap();
    let prefixes: BTreeSet<String> = snippets
        .as_object()
        .unwrap()
        .values()
        .filter_map(|v| v["prefix"].as_str().map(str::to_owned))
        .collect();
    for want_prefix in [
        "const", "ready", "reactive", "service", "tagcomp", "type", "requires",
    ] {
        assert!(
            prefixes.contains(want_prefix),
            "missing snippet prefix `{want_prefix}` in zed/snippets/mint.json: {prefixes:?}"
        );
    }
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

    let trace = std::fs::read_to_string(&trace_path).unwrap();
    assert!(
        trace.contains("mint_context=matched") && trace.contains("no_probe=type_annotation"),
        "expected enriched completion trace on type-annotation position, got:\n{trace}"
    );
}
