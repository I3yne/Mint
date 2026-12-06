//! Round 15C red-first regression suite for inlay hints (`docs/ROUND15C_HINTS.md`).
//!
//! Runs in CI (`ubuntu-latest` and `windows-latest`) against the real `mint` and
//! `mint lsp` binary with the workspace stand-in (`crates/fake-luau-lsp`).
//! Companion real-tool suite: `crates/mint-cli/tests/round15c_real.rs` (`#[ignore]`,
//! invoked by `scripts/check-all.sh`).
mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Client, TempProject, build, fake_luau_lsp, uri};

fn zed_capabilities() -> Value {
    json!({
        "general": {
            "positionEncodings": ["utf-16"]
        },
        "workspace": {
            "configuration": true,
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
            "inlayHint": {
                "resolveSupport": {
                    "properties": []
                }
            }
        }
    })
}

fn setup_fake_project(tag: &str, extra: &str, files: &[(&str, &str)]) -> (TempProject, PathBuf) {
    let fake = fake_luau_lsp();
    let project = TempProject::new(
        tag,
        &format!("analyzer = {}\n{extra}", fake.display()),
        files,
    );
    (project, fake)
}

fn start_zed_client(fake: &Path, extra_opts: Value) -> Client {
    let mut client = Client::start();
    let mut opts = json!({
        "debounceMs": 20,
        "rojo": fake.display().to_string(),
    });
    if let Some(map) = extra_opts.as_object() {
        for (k, v) in map {
            opts[k] = v.clone();
        }
    }
    client.initialize(zed_capabilities(), opts);
    client
}

fn all_hints(client: &mut Client, file: &Path) -> Vec<(u64, u64, String, u64)> {
    let raw = client.result(
        "textDocument/inlayHint",
        json!({
            "textDocument": { "uri": uri(file) },
            "range": {
                "start": { "line": 0, "character": 0 },
                "end": { "line": 2000, "character": 0 }
            }
        }),
    );
    raw.as_array()
        .unwrap_or_else(|| panic!("expected inlayHint array, got {raw}"))
        .iter()
        .map(|h| {
            (
                h["position"]["line"].as_u64().expect("line"),
                h["position"]["character"].as_u64().expect("character"),
                h["label"].as_str().expect("string label").to_owned(),
                h["kind"].as_u64().expect("kind"),
            )
        })
        .collect()
}

fn utf16_col(line_text: &str, needle: &str, after: bool) -> u64 {
    let clean = line_text.strip_suffix('\r').unwrap_or(line_text);
    let idx = clean
        .find(needle)
        .unwrap_or_else(|| panic!("needle `{needle}` not found in `{clean}`"));
    let byte_pos = if after { idx + needle.len() } else { idx };
    clean[..byte_pos].encode_utf16().count() as u64
}

fn expected_hint(
    text: &str,
    line0: u64,
    needle: &str,
    after: bool,
    label: &str,
) -> (u64, u64, String, u64) {
    let line_text = text.split('\n').nth(line0 as usize).expect("line exists");
    let kind = if label.ends_with(':') { 2 } else { 1 };
    (
        line0,
        utf16_col(line_text, needle, after),
        label.to_owned(),
        kind,
    )
}

fn mint_check_json(root: &Path) -> (Option<i32>, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["check", "--message-format", "json"])
        .current_dir(root)
        .output()
        .expect("run mint check --message-format json");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "invalid json ({e}): stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status.code(), report)
}

#[test]
fn r15c_array_dict_nested_enum_and_expr_var_hints_across_file_kinds() {
    let mode_src = "enum Mode\n    Idle\n    Fast\nend\n";
    let coords_src = "struct Coords\n    x: number = 0\n    y: number = 0\nend\n";
    let comp_src = "\
extends Component
className LootComp
var weights = {10, 20, 30}
var labels = {a = \"one\", b = \"two\"}
";
    let sys_src = "\
extends System
className MatchSys
var queue = {1, 2, 3}
var scores = {bob = 20, alice = 10}
var mode = Mode.Fast
";
    let showcase_src = "\
className Showcase
use LootComp
var nums = {1, 2, 3}
var words = {\"alpha\", \"beta\"}
var points = {Vector3.zero, Vector3.one}
var rec = {b = 2, a = 1}
var strRec = {[\"y\"] = \"no\", [\"x\"] = \"yes\"}
var nonIdentMap = {[\"a-b\"] = 10, [\"c-d\"] = 20}
var dynMap = {[\"k\" .. \"1\"] = true}
var numMap = {[1] = \"a\", [2] = \"b\"}
var grid = {{1, 2}, {3, 4}}
var cfg = {pos = {x = 1, y = 2}, tags = {\"ok\"}}
var mode = Mode.Fast
var partTwo = Instance.new(\"Part\", workspace)
var scale = UDim2.fromScale(0.5, 0.5)
var hsv = Color3.fromHSV(0, 1, 1)
var total = 1 + 2 * 3
var joined = \"a\" .. \"b\"
var less = 1 < 2
var negated = not false
var sameIf = if true then 10 else 20
var sameOr = \"left\" or \"right\"
var casted = ({} :: { [string]: number })
private var privDict = {k = \"v\"}
static var statArr = {true, false}
";

    let (project, fake) = setup_fake_project(
        "r15c-tables-vars",
        "",
        &[
            ("Mode.mint", mode_src),
            ("Coords.mint", coords_src),
            ("LootComp.mint", comp_src),
            ("MatchSys.mint", sys_src),
            ("Showcase.mint", showcase_src),
        ],
    );
    build(&project.0);

    let mut client = start_zed_client(&fake, json!({}));
    let show_path = project.path("Showcase.mint");
    let sys_path = project.path("MatchSys.mint");
    let comp_path = project.path("LootComp.mint");

    client.open(&show_path, showcase_src);
    client.open(&sys_path, sys_src);
    client.open(&comp_path, comp_src);
    client.settle();

    let show_hints = all_hints(&mut client, &show_path);
    for expected in [
        expected_hint(showcase_src, 2, "nums", true, ": {number}"),
        expected_hint(showcase_src, 3, "words", true, ": {string}"),
        expected_hint(showcase_src, 4, "points", true, ": {Vector3}"),
        expected_hint(showcase_src, 5, "rec", true, ": { a: number, b: number }"),
        expected_hint(
            showcase_src,
            6,
            "strRec",
            true,
            ": { x: string, y: string }",
        ),
        expected_hint(
            showcase_src,
            7,
            "nonIdentMap",
            true,
            ": { [string]: number }",
        ),
        expected_hint(showcase_src, 8, "dynMap", true, ": { [string]: boolean }"),
        expected_hint(showcase_src, 9, "numMap", true, ": {string}"),
        expected_hint(showcase_src, 10, "grid", true, ": {{number}}"),
        expected_hint(
            showcase_src,
            11,
            "cfg",
            true,
            ": { pos: { x: number, y: number }, tags: {string} }",
        ),
        expected_hint(showcase_src, 12, "mode", true, ": Mode"),
        expected_hint(showcase_src, 13, "partTwo", true, ": Part"),
        expected_hint(showcase_src, 14, "scale", true, ": UDim2"),
        expected_hint(showcase_src, 15, "hsv", true, ": Color3"),
        expected_hint(showcase_src, 16, "total", true, ": number"),
        expected_hint(showcase_src, 17, "joined", true, ": string"),
        expected_hint(showcase_src, 18, "less", true, ": boolean"),
        expected_hint(showcase_src, 19, "negated", true, ": boolean"),
        expected_hint(showcase_src, 20, "sameIf", true, ": number"),
        expected_hint(showcase_src, 21, "sameOr", true, ": string"),
        expected_hint(showcase_src, 22, "casted", true, ": { [string]: number }"),
        expected_hint(showcase_src, 23, "privDict", true, ": { k: string }"),
        expected_hint(showcase_src, 24, "statArr", true, ": {boolean}"),
    ] {
        assert!(
            show_hints.contains(&expected),
            "Showcase.mint missing {expected:?}\ngot: {show_hints:#?}"
        );
    }

    let sys_hints = all_hints(&mut client, &sys_path);
    for expected in [
        expected_hint(sys_src, 2, "queue", true, ": {number}"),
        expected_hint(
            sys_src,
            3,
            "scores",
            true,
            ": { alice: number, bob: number }",
        ),
        expected_hint(sys_src, 4, "mode", true, ": Mode"),
    ] {
        assert!(
            sys_hints.contains(&expected),
            "MatchSys.mint missing {expected:?}\ngot: {sys_hints:#?}"
        );
    }

    let comp_hints = all_hints(&mut client, &comp_path);
    for expected in [
        expected_hint(comp_src, 2, "weights", true, ": {number}"),
        expected_hint(comp_src, 3, "labels", true, ": { a: string, b: string }"),
    ] {
        assert!(
            comp_hints.contains(&expected),
            "LootComp.mint missing {expected:?}\ngot: {comp_hints:#?}"
        );
    }

    assert_eq!(client.shutdown(), 0);
}

#[test]
fn r15c_conservative_limits_never_guess_mixed_or_ambiguous_types() {
    let mode_src = "enum Mode\n    Idle\n    Fast\nend\n";
    let bad_src = "\
className Ambiguous
var mixedArr = {1, \"two\", true}
var nilArr = {1, nil, 2}
var mixedMap = {[\"a-b\"] = 1, [\"c-d\"] = \"two\"}
var mixedTbl = {1, key = true}
var emptyTbl = {}
var bareNil = nil
var diffIf = if true then 1 else \"two\"
var diffAnd = true and 5
var castAny = (1 :: any)
var castUnknown = (1 :: unknown)
var vecAdd = Vector3.zero + Vector3.one
";
    let project = TempProject::new(
        "r15c-conservative-limits",
        "analyzer = none\n",
        &[("Mode.mint", mode_src), ("Ambiguous.mint", bad_src)],
    );
    let (code, report) = mint_check_json(&project.0);
    assert_eq!(code, Some(1));
    let diags = report["diagnostics"].as_array().expect("diagnostics");
    let mint0401_lines: Vec<u64> = diags
        .iter()
        .filter(|d| d["code"] == "MINT0401")
        .filter_map(|d| d["line"].as_u64())
        .collect();
    for expected_line in 2..=12 {
        assert!(
            mint0401_lines.contains(&expected_line),
            "line {expected_line} must be rejected with MINT0401 (never guessed), got {diags:#?}"
        );
    }
}

#[test]
fn r15c_has_owned_top_level_tables_on_handlers_and_brace_call_args() {
    let bag_src = "\
className Bag
var slots = 8
signal Emitted(item: string, count: number)
func _init(capacity: number, label: string)
    slots = capacity
end
func Put(item: string, qty: number): boolean
    return qty > 0
end
";
    let sys_src = "\
@server
className WaveSys
extends System
signal WaveStarted(wave: number, label: string)
";
    let host_src = "\
@server
className Host
local TOP_ARR = {1, 2, 3}
const TOP_DICT = {b = 2, a = 1}
has bag := Bag.new(4, \"canvas\") delegates Put
var typedBag: Bag = Bag.new(8, \"silk\")
var directBag = Bag.new(12, \"leather\")
reactive var score = 0
signal Scored(points: number, bonus: boolean)

func TakeItems(items: {number})
    local n = #items
end

func Run()
    TakeItems({ 7, 8 })
    TakeItems({})
    Put(\"\", 1)
end

on Scored(points, bonus)
    local p = points
end

on ScoreChanged(newVal, oldVal)
    local d = newVal
end

on Heartbeat(dt)
    local s = dt
end

on WaveSys.WaveStarted(wave, label)
    local w = wave
end

on bag.Emitted(item, count)
    local i = item
end

on Scored(explicitPts: number, explicitBon: boolean)
    local ep = explicitPts
end
";

    let plugins_project = setup_fake_project(
        "r15c-has-on-calls",
        "",
        &[
            ("shared/Bag.mint", bag_src),
            ("server/WaveSys.mint", sys_src),
            ("server/Host.mint", host_src),
        ],
    );
    build(&plugins_project.0.0);

    let mut client = start_zed_client(&plugins_project.1, json!({}));
    let host_path = plugins_project.0.path("server/Host.mint");
    client.open(&host_path, host_src);
    client.settle();

    let hints = all_hints(&mut client, &host_path);

    // 1. Unannotated `has bag := Bag.new(4, "canvas")` gets `: Bag` + `capacity:`, `label:`.
    assert!(
        hints.contains(&expected_hint(host_src, 4, "bag", true, ": Bag")),
        "missing `: Bag` on `has bag`: {hints:#?}"
    );
    assert!(
        hints.contains(&expected_hint(host_src, 4, "4", false, "capacity:")),
        "missing `capacity:` on `has bag := Bag.new(4, ...)`: {hints:#?}"
    );
    assert!(
        hints.contains(&expected_hint(host_src, 4, "\"canvas\"", false, "label:")),
        "missing `label:` on `has bag := Bag.new(..., \"canvas\")`: {hints:#?}"
    );

    // 2. Annotated `has typedBag: Bag = Bag.new(8, "silk")` gets NO `: Bag`, but DOES get `capacity:`, `label:`.
    assert!(
        !hints.iter().any(|h| h.0 == 5 && h.3 == 1),
        "annotated `has typedBag: Bag` must not get a duplicate Type hint: {hints:#?}"
    );
    assert!(
        hints.contains(&expected_hint(host_src, 5, "8", false, "capacity:")),
        "missing `capacity:` on `has typedBag`: {hints:#?}"
    );
    assert!(
        hints.contains(&expected_hint(host_src, 6, "12", false, "capacity:")),
        "missing `capacity:` on `var directBag = Bag.new(12, ...)`: {hints:#?}"
    );

    // 3. Call-site parameter-name hints on `{ 7, 8 }`, `{}`, and `""` in body calls!
    assert!(
        hints.contains(&expected_hint(host_src, 15, "{ 7, 8 }", false, "arg:")),
        "missing parameter hint before `{{ 7, 8 }}`: {hints:#?}"
    );
    assert!(
        hints.contains(&expected_hint(host_src, 16, "{}", false, "arg:")),
        "missing parameter hint before empty table `{{}}`: {hints:#?}"
    );
    assert!(
        hints.contains(&expected_hint(host_src, 17, "\"\"", false, "arg:")),
        "missing parameter hint before empty string `\"\"`: {hints:#?}"
    );

    // 4. `on` handler untyped parameters get exact resolved types; annotated `on` params get none!
    for expected in [
        expected_hint(host_src, 20, "points", true, ": number"),
        expected_hint(host_src, 20, "bonus", true, ": boolean"),
        expected_hint(host_src, 24, "newVal", true, ": number"),
        expected_hint(host_src, 24, "oldVal", true, ": number"),
        expected_hint(host_src, 28, "dt", true, ": number"),
        expected_hint(host_src, 32, "wave", true, ": number"),
        expected_hint(host_src, 32, "label", true, ": string"),
        expected_hint(host_src, 36, "item", true, ": string"),
        expected_hint(host_src, 36, "count", true, ": number"),
    ] {
        assert!(
            hints.contains(&expected),
            "missing `on` parameter hint {expected:?}: {hints:#?}"
        );
    }
    assert!(
        !hints.iter().any(|h| h.0 == 40),
        "annotated `on Scored(explicitPts: number, ...)` must emit no parameter hints: {hints:#?}"
    );

    // 5. Top-level `local`/`const` has exact 1 hint per variable (never duplicated when luau-lsp also emits one).
    let line2_type_hints: Vec<_> = hints.iter().filter(|h| h.0 == 2 && h.3 == 1).collect();
    assert_eq!(
        line2_type_hints.len(),
        1,
        "top-level `local TOP_ARR` must have exactly 1 type hint (no duplicate): {hints:#?}"
    );
    let line3_type_hints: Vec<_> = hints.iter().filter(|h| h.0 == 3 && h.3 == 1).collect();
    assert_eq!(
        line3_type_hints.len(),
        1,
        "top-level `const TOP_DICT` must have exactly 1 type hint: {hints:#?}"
    );

    plugins_project.0.path("server/Host.mint");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn r15c_per_kind_settings_and_dynamic_did_change_configuration() {
    let bag_src = "\
className Bag
func _init(capacity: number)
end
";
    let src = "\
className Switches
var arr = {1, 2}
has bag := Bag.new(4)
signal Hit(dmg: number)
func Reset()
    local bodyVal = 10
    local fn = function(x) return x end
    Bag.new(bodyVal)
end
on Hit(dmg)
    local d = dmg
end
";
    let (project, fake) = setup_fake_project(
        "r15c-switches",
        "",
        &[("Bag.mint", bag_src), ("Switches.mint", src)],
    );
    build(&project.0);
    let file = project.path("Switches.mint");

    // Start with fieldTypes = false, parameterTypes = false.
    let mut client = start_zed_client(
        &fake,
        json!({
            "inlayHints": {
                "fieldTypes": false,
                "parameterTypes": false
            }
        }),
    );
    client.open(&file, src);
    client.settle();

    let h1 = all_hints(&mut client, &file);
    assert!(
        !h1.iter().any(|h| (h.0 == 1 || h.0 == 2) && h.3 == 1),
        "fieldTypes=false must hide `var` and `has` type hints: {h1:#?}"
    );
    assert!(
        !h1.iter().any(|h| h.0 == 9 && h.3 == 1),
        "parameterTypes=false must hide `on Hit(dmg)` parameter type hint: {h1:#?}"
    );
    assert!(
        !h1.iter().any(|h| h.2 == ": Param"),
        "parameterTypes=false must hide closure parameter type hint: {h1:#?}"
    );
    assert!(
        h1.contains(&expected_hint(src, 4, "()", true, ": ()")),
        "functionReturnTypes=true must still show `func Reset(): ()`: {h1:#?}"
    );
    assert!(
        h1.iter().any(|h| h.0 == 5 && h.3 == 1),
        "variableTypes=true must still show body `local bodyVal` hint: {h1:#?}"
    );

    // Dynamically switch via workspace/didChangeConfiguration: enable fieldTypes & parameterTypes,
    // disable functionReturnTypes and set parameterNames = "literals"!
    let refreshes_before = client
        .requests
        .iter()
        .filter(|r| r["method"] == "workspace/inlayHint/refresh")
        .count();
    client.notify(
        "workspace/didChangeConfiguration",
        json!({
            "settings": {
                "inlayHints": {
                    "fieldTypes": true,
                    "parameterTypes": true,
                    "functionReturnTypes": false,
                    "parameterNames": "literals"
                }
            }
        }),
    );
    client.settle();
    let refreshes_after = client
        .requests
        .iter()
        .filter(|r| r["method"] == "workspace/inlayHint/refresh")
        .count();
    assert!(
        refreshes_after > refreshes_before,
        "didChangeConfiguration must trigger workspace/inlayHint/refresh"
    );

    let h2 = all_hints(&mut client, &file);
    assert!(
        h2.contains(&expected_hint(src, 1, "arr", true, ": {number}")),
        "fieldTypes=true must restore `var arr: {{number}}`: {h2:#?}"
    );
    assert!(
        h2.contains(&expected_hint(src, 2, "bag", true, ": Bag")),
        "fieldTypes=true must restore `has bag: Bag`: {h2:#?}"
    );
    assert!(
        h2.contains(&expected_hint(src, 2, "4", false, "capacity:")),
        "parameterNames='literals' must keep literal `4` hint: {h2:#?}"
    );
    assert!(
        !h2.iter().any(|h| h.0 == 7 && h.3 == 2),
        "parameterNames='literals' must hide non-literal `Bag.new(bodyVal)` hint: {h2:#?}"
    );
    assert!(
        h2.contains(&expected_hint(src, 9, "dmg", true, ": number")),
        "parameterTypes=true must restore `on Hit(dmg: number)`: {h2:#?}"
    );
    assert!(
        !h2.iter().any(|h| h.0 == 4 && h.2 == ": ()"),
        "functionReturnTypes=false must hide `func Reset(): ()`: {h2:#?}"
    );
    assert!(
        !h2.iter().any(|h| h.2 == ": Returns"),
        "functionReturnTypes=false must hide closure `: Returns`: {h2:#?}"
    );

    assert_eq!(client.shutdown(), 0);
}

#[test]
fn r15c_utf16_tabs_crlf_multiline_declarations_and_multibyte_offsets() {
    let bag_src = "className Bag\nfunc _init(capacity: number, label: string)\nend\n";
    // Combines CRLF (`\r\n`), tabs (`\t`), Thai (`สวัสดี`), astral emoji (`🧪` = 2 UTF-16 code units),
    // multi-line `var` (S11/S12), multi-line `has` (S24), multi-line `func` (S04), and multi-line `on` (S06).
    let raw_lf = "\
className UnicodeTabs
\tlocal lead, items = \"สวัสดี 🧪\", {1, 2}
\tvar multiTbl = {
\t\tx = 1,
\t\ty = 2,
\t}
\tvar inlineBag = Bag.new(4, \"สวัสดี 🧪\")
\thas bag := Bag.new(
\t\t4,
\t\t\"🧪\"
\t)
\tsignal Ping(
\t\tmsg: string,
\t\tcode: number
\t)
\tfunc MultiVoid(
\t\ta: number,
\t\tb: string
\t)
\t\tlocal prefix = \"สวัสดี 🧪\"; local copy = a
\tend
\ton Ping(
\t\tmsg,
\t\tcode
\t)
\t\tlocal seen = msg
\tend
";
    let crlf_src = raw_lf.replace('\n', "\r\n");

    let (project, fake) = setup_fake_project(
        "r15c-utf16-crlf",
        "",
        &[("Bag.mint", bag_src), ("UnicodeTabs.mint", &crlf_src)],
    );
    build(&project.0);

    let mut client = start_zed_client(&fake, json!({}));
    let file = project.path("UnicodeTabs.mint");
    client.open(&file, &crlf_src);
    client.settle();

    let hints = all_hints(&mut client, &file);
    for expected in [
        // Same line AFTER `"สวัสดี 🧪"` (Thai + astral emoji = 2 UTF-16 code units + tab)!
        expected_hint(&crlf_src, 1, "items", true, ": {number}"),
        expected_hint(&crlf_src, 2, "multiTbl", true, ": { x: number, y: number }"),
        expected_hint(&crlf_src, 6, "inlineBag", true, ": Bag"),
        expected_hint(&crlf_src, 6, "\"สวัสดี 🧪\"", false, "label:"),
        expected_hint(&crlf_src, 7, "bag", true, ": Bag"),
        expected_hint(&crlf_src, 8, "4", false, "capacity:"),
        expected_hint(&crlf_src, 9, "\"🧪\"", false, "label:"),
        expected_hint(&crlf_src, 18, ")", true, ": ()"),
        expected_hint(&crlf_src, 19, "copy", true, ": TypeOf_copy"),
        expected_hint(&crlf_src, 22, "msg", true, ": string"),
        expected_hint(&crlf_src, 23, "code", true, ": number"),
    ] {
        assert!(
            hints.contains(&expected),
            "CRLF/UTF-16/tab/multi-line mismatch for {expected:?}\ngot: {hints:#?}"
        );
    }

    assert_eq!(client.shutdown(), 0);
}

#[test]
fn r15c_error_lines_suppress_inlay_hints() {
    let src = "\
className ErrLine
var good = {1, 2}
func Check(x: number)
    local ok = 1; local broken = x
end
";
    // Configure fake-luau-lsp to emit a Luau.TypeError on `broken` (line 4, 0-based line 3)!
    let (project, fake) = setup_fake_project("r15c-err-suppress", "", &[("ErrLine.mint", src)]);
    build(&project.0);
    let mut client = Client::start_with(&[("FAKE_LUAU_WORDS", "broken")]);
    client.initialize(
        zed_capabilities(),
        json!({
            "debounceMs": 20,
            "rojo": fake.display().to_string(),
            "luauDiagnostics": "live"
        }),
    );
    let file = project.path("ErrLine.mint");
    client.open(&file, src);
    client.settle();

    // Verify line 3 has an error diagnostic (`severity == 1`).
    let diags = client.shown(&file);
    assert!(
        diags
            .iter()
            .any(|d| d["severity"] == 1 && d["range"]["start"]["line"] == 3),
        "expected error diagnostic on line 3, got {diags:#?}"
    );

    let hints = all_hints(&mut client, &file);
    assert!(
        hints.contains(&expected_hint(src, 1, "good", true, ": {number}")),
        "healthy line 1 must keep its hint: {hints:#?}"
    );
    assert!(
        hints.contains(&expected_hint(src, 2, "(x: number)", true, ": ()")),
        "healthy line 2 must keep its hint: {hints:#?}"
    );
    assert!(
        !hints.iter().any(|h| h.0 == 3),
        "line 3 carries an error diagnostic so misleading hints on line 3 must be suppressed: {hints:#?}"
    );

    assert_eq!(client.shutdown(), 0);
}

#[test]
fn r15c_bughunt_component_requires_discard_field_and_dynamic_enable_roundtrip() {
    let bag_src = "\
className Bag
signal Emitted(item: string, count: number)
func _init(capacity: number)
end
";
    let comp_src = "\
extends Component
className BagListener
requires var bag: Bag
var tracked = {1, 2, 3, 4, 5}
on bag.Emitted(item, _)
    local s = item
end
";
    let host_src = "\
use BagListener
var _ = 1
var bag: Bag = Bag.new(4)
";
    let (project, fake) = setup_fake_project(
        "r15c-bughunt",
        "",
        &[
            ("shared/Bag.mint", bag_src),
            ("shared/BagListener.mint", comp_src),
            ("shared/Host.mint", host_src),
        ],
    );
    build(&project.0);

    let mut client = start_zed_client(&fake, json!({}));
    let comp_path = project.path("shared/BagListener.mint");
    let host_path = project.path("shared/Host.mint");
    client.open(&comp_path, comp_src);
    client.open(&host_path, host_src);
    client.settle();

    let hints = all_hints(&mut client, &comp_path);
    let host_hints = all_hints(&mut client, &host_path);
    // 1. `requires var bag: Bag` inside a Component resolves `on bag.Emitted(item, _)`!
    assert!(
        hints.contains(&expected_hint(comp_src, 4, "item", true, ": string")),
        "Component `requires var bag: Bag` must resolve `on bag.Emitted(item, _)`: {hints:#?}"
    );
    // 2. Discard `_` field (`var _ = 1`) and discard `on` parameter (`_`) get NO hints!
    assert!(
        !host_hints.iter().any(|h| h.0 == 1),
        "discard field `var _ = 1` must emit no hint: {host_hints:#?}"
    );
    assert_eq!(
        hints.iter().filter(|h| h.0 == 4 && h.3 == 1).count(),
        1,
        "discard parameter `_` in `on bag.Emitted(item, _)` must emit no hint: {hints:#?}"
    );

    // 3. `typeHintMaxLength: 4` -> truncate, then `typeHintMaxLength: null` -> restore default!
    client.notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"inlayHints": {"typeHintMaxLength": 4}}}),
    );
    client.settle();
    let truncated = all_hints(&mut client, &comp_path);
    assert!(
        truncated
            .iter()
            .any(|h| h.0 == 3 && h.2.ends_with("... *TRUNCATED*")),
        "expected truncated hint on `tracked`: {truncated:#?}"
    );

    client.notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"inlayHints": {"typeHintMaxLength": null}}}),
    );
    client.settle();
    let restored = all_hints(&mut client, &comp_path);
    assert!(
        restored.contains(&expected_hint(comp_src, 3, "tracked", true, ": {number}")),
        "resetting `typeHintMaxLength: null` must restore full label: {restored:#?}"
    );

    // 4. Dynamic `enabled: false` -> `[]` (clears hints), then `enabled: true` -> restores hints!
    client.notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"inlayHints": {"enabled": false}}}),
    );
    client.settle();
    let off = client.request(
        "textDocument/inlayHint",
        json!({
            "textDocument": {"uri": support::uri(&comp_path)},
            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 20, "character": 0}}
        }),
    );
    assert_eq!(
        off["result"],
        json!([]),
        "dynamic toggle-off must return `[]`: {off}"
    );

    client.notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"inlayHints": {"enabled": true}}}),
    );
    client.settle();
    let back_on = all_hints(&mut client, &comp_path);
    assert_eq!(back_on, hints, "dynamic toggle-on must restore exact hints");

    assert_eq!(client.shutdown(), 0);
}
