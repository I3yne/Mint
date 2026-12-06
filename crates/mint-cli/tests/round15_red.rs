//! Round 15 M0 red-first regression tests (protocol / compiler level, no external tools needed).
//!
//! Added in M0 before any fix; un-ignored milestone by milestone (M1, M2, M6)
//! so CI runs every test on every push once its milestone lands.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;
use support::{Client, TempProject};

fn mint_check_json(root: &Path) -> (Option<i32>, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["check", "--message-format", "json"])
        .current_dir(root)
        .output()
        .expect("mint check runs");
    let parsed: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "mint check stdout was not JSON ({error}):\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status.code(), parsed)
}

#[test]
fn obs1_owner_multiline_var_and_func_table_types_and_literal() {
    let source = "\
className Hello

var Position: {
    x: number,
    y: number
} = {
    x = 2,
    y = 6
}

func move(position: {
    x: number,
    y: number
})
    Position = position
end
";
    let project = TempProject::new("r15-obs1", "", &[("Hello.mint", source)]);
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .current_dir(&project.0)
        .output()
        .expect("mint build runs");
    assert!(
        output.status.success(),
        "valid multi-line var/func constructs should build without MINT0102:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mut client = Client::ready();
    let hello = project.path("Hello.mint");
    client.open(&hello, source);
    client.settle();
    assert_eq!(
        client.codes(&hello),
        Vec::<String>::new(),
        "mint lsp should report zero Mint errors on valid multi-line constructs: {:?}",
        client.shown(&hello)
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn obs2_multiple_independent_declaration_and_semantic_errors_reported_together() {
    let broken_syntax = "\
className BrokenSyntax
var first =
var second =
func Bad(x:)
    return
end
";
    let broken_semantic = "\
className BrokenSemantic
var uninferredOne
var uninferredTwo
";
    let project = TempProject::new(
        "r15-obs2",
        "analyzer = none\n",
        &[
            ("BrokenSyntax.mint", broken_syntax),
            ("BrokenSemantic.mint", broken_semantic),
        ],
    );

    let (code, report) = mint_check_json(&project.0);
    assert_eq!(code, Some(1));
    let diags = report["diagnostics"].as_array().expect("diagnostics array");
    let syntax_lines: Vec<u64> = diags
        .iter()
        .filter(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("BrokenSyntax.mint"))
        })
        .filter_map(|d| d["line"].as_u64())
        .collect();
    assert!(
        syntax_lines.contains(&2) && syntax_lines.contains(&3) && syntax_lines.contains(&4),
        "all three independent declaration syntax errors in BrokenSyntax.mint must be reported at once, got lines {syntax_lines:?}: {diags:?}"
    );
    let semantic_lines: Vec<u64> = diags
        .iter()
        .filter(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("BrokenSemantic.mint"))
        })
        .filter_map(|d| d["line"].as_u64())
        .collect();
    assert!(
        semantic_lines.contains(&2) && semantic_lines.contains(&3),
        "both independent semantic errors in BrokenSemantic.mint must be reported alongside BrokenSyntax.mint, got lines {semantic_lines:?}: {diags:?}"
    );

    let mut client = Client::ready();
    let syntax_path = project.path("BrokenSyntax.mint");
    let semantic_path = project.path("BrokenSemantic.mint");
    client.open(&syntax_path, broken_syntax);
    client.open(&semantic_path, broken_semantic);
    client.settle();
    let lsp_lines: Vec<u64> = client
        .shown(&syntax_path)
        .iter()
        .filter(|d| d["code"] != "type-checking-paused")
        .filter_map(|d| d["range"]["start"]["line"].as_u64().map(|l| l + 1))
        .collect();
    assert!(
        lsp_lines.contains(&2) && lsp_lines.contains(&3) && lsp_lines.contains(&4),
        "mint lsp must publish all three declaration errors in BrokenSyntax.mint at once, got lines {lsp_lines:?}: {:?}",
        client.shown(&syntax_path)
    );
    let lsp_semantic_lines: Vec<u64> = client
        .shown(&semantic_path)
        .iter()
        .filter(|d| d["code"] != "type-checking-paused")
        .filter_map(|d| d["range"]["start"]["line"].as_u64().map(|l| l + 1))
        .collect();
    assert!(
        lsp_semantic_lines.contains(&2) && lsp_semantic_lines.contains(&3),
        "mint lsp must publish both semantic errors in BrokenSemantic.mint at once, got lines {lsp_semantic_lines:?}: {:?}",
        client.shown(&semantic_path)
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn obs3_completion_offers_types_and_top_level_luau_constructs() {
    let enemy = "className Enemy\nvar hp: number = 50\n";
    let fighter = "\
className Fighter
var pos: 
func Move(target: ): 
    return
end
type Pos = 
";
    let project = TempProject::new(
        "r15-obs3",
        "",
        &[("Enemy.mint", enemy), ("Fighter.mint", fighter)],
    );
    let mut client = Client::ready();
    let path = project.path("Fighter.mint");
    client.open(&path, fighter);
    client.settle();

    let ask = |client: &mut Client, line0: u64, char0: u64| -> Vec<String> {
        let result = client.result(
            "textDocument/completion",
            json!({
                "textDocument": {"uri": support::uri(&path)},
                "position": {"line": line0, "character": char0},
                "context": {"triggerKind": 1},
            }),
        );
        result["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item["label"].as_str().map(str::to_owned))
            .collect()
    };

    let field_types = ask(&mut client, 1, 9);
    assert!(
        field_types.iter().any(|l| l == "number")
            && field_types.iter().any(|l| l == "Enemy")
            && field_types.iter().any(|l| l == "Vector3"),
        "expected Luau built-ins, Mint classes, and Roblox types after `var pos: `, got {field_types:?}"
    );

    let param_types = ask(&mut client, 2, 18);
    assert!(
        param_types.iter().any(|l| l == "Enemy") && param_types.iter().any(|l| l == "number"),
        "expected types in func parameter type position, got {param_types:?}"
    );

    let return_types = ask(&mut client, 2, 21);
    assert!(
        return_types.iter().any(|l| l == "Enemy") && return_types.iter().any(|l| l == "boolean"),
        "expected types in func return type position, got {return_types:?}"
    );

    let alias_types = ask(&mut client, 5, 11);
    assert!(
        alias_types.iter().any(|l| l == "Enemy") && alias_types.iter().any(|l| l == "Vector3"),
        "expected types after `type Pos = `, got {alias_types:?}"
    );

    assert_eq!(client.shutdown(), 0);
}

fn assert_builds_preserving_lines(tag: &str, config: &str, files: &[(&str, &str)]) -> TempProject {
    let project = TempProject::new(tag, config, files);
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .current_dir(&project.0)
        .output()
        .expect("mint build runs");
    assert!(
        output.status.success(),
        "mint build failed for {tag}:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, src) in files {
        let stem = Path::new(rel).file_stem().unwrap().to_str().unwrap();
        let emitted = ["shared", "server", "client"]
            .into_iter()
            .map(|side| {
                project
                    .0
                    .join("out")
                    .join(side)
                    .join(format!("{stem}.luau"))
            })
            .find(|p| p.is_file())
            .unwrap_or_else(|| panic!("no emitted .luau found for {rel}"));
        let map_path = ["shared", "server", "client"]
            .into_iter()
            .map(|side| {
                project
                    .0
                    .join(".mint/maps")
                    .join(side)
                    .join(format!("{stem}.mintmap"))
            })
            .find(|p| p.is_file())
            .unwrap_or_else(|| panic!("no emitted .mintmap found for {rel}"));
        let luau = std::fs::read_to_string(&emitted).expect("read emitted luau");
        let map: Value =
            serde_json::from_str(&std::fs::read_to_string(&map_path).expect("read .mintmap"))
                .expect("parse .mintmap");
        let src_lines = src.lines().count();
        assert_eq!(
            map["lineCount"].as_u64(),
            Some(src_lines as u64),
            "sourcemap lineCount mismatch for {rel}: {map:?}"
        );
        let drifted: Vec<&Value> = map["remap"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|entry| entry.get(0).and_then(Value::as_u64) != Some(1))
            .collect();
        assert!(
            drifted.is_empty(),
            "emitted Luau for {rel} drifted lines (non-prologue sourcemap remap {drifted:?}):\n{luau}"
        );
    }
    project
}

#[test]
fn m1_s01_s02_var_annotations_and_initializers_across_kinds() {
    let comp = "\
extends Component
className Comp
requires var stats: {
    hp: number,
    nested: {
        mp: number,
    },
}
var compCfg: {
    scale: number,
} = {
    scale = 2,
}
";
    let sys = "\
extends System
var sysCfg: {
    wave: number,
    flags: {
        active: boolean,
    },
} = {
    wave = 1,
    flags = {
        active = true,
    },
}
";
    let host = "\
use Comp
var stats: {
    hp: number,
    nested: {
        mp: number,
    },
} = {
    hp = 100,
    nested = {
        mp = 50,
    },
}
static var sharedTable: {
    id: string,
} = {
    id = \"ok\",
}
@ready var readySum: number = (
    stats.hp
    + stats.nested.mp
)
";
    assert_builds_preserving_lines(
        "r15-m1-s01-s02",
        "",
        &[("Comp.mint", comp), ("Sys.mint", sys), ("Host.mint", host)],
    );
}

#[test]
fn m1_s03_s04_s05_func_params_defaults_returns_and_type_packs() {
    let hero = "\
var baseSpeed: number = 16
func _init(
    cfg: {
        speed: number,
    } = {
        speed = 16,
    }
)
    baseSpeed = cfg.speed
end
func Move(
    delta: {
        x: number,
        y: number,
    } = {
        x = 0,
        y = 0,
    },
    scale: number = baseSpeed
): {
    x: number,
    y: number,
}
    return {
        x = delta.x * scale,
        y = delta.y * scale,
    }
end
func Split(
    label: string
): (
    boolean,
    string
)
    return #label > 0, label
end
static func Pair(
    a: number,
    b: string
): (
    number,
    string
)
    return a, b
end
private func Helper(
    n: number = 1
): number
    return n + baseSpeed
end
";
    assert_builds_preserving_lines("r15-m1-s03-s05", "", &[("Hero.mint", hero)]);
}

#[test]
fn m1_s06_multiline_signal_and_on_handler_across_kinds() {
    let emitter = "\
signal Hit(
    info: {
        dmg: number,
        crit: boolean,
    },
    sourceName: string
)
var total: number = 0
on Hit(
    info: {
        dmg: number,
        crit: boolean,
    },
    sourceName: string
)
    if info.crit then
        total += info.dmg * 2
    else
        total += info.dmg
    end
    print(sourceName)
end
";
    let sys = "\
extends System
signal Alert(
    payload: {
        code: number,
    }
)
var lastCode: number = 0
on Alert(
    payload: {
        code: number,
    }
)
    lastCode = payload.code
end
";
    assert_builds_preserving_lines(
        "r15-m1-s06",
        "",
        &[("Emitter.mint", emitter), ("AlertSys.mint", sys)],
    );
}

#[test]
fn m1_s07_s08_s09_s10_s11_toplevel_types_generics_fn_types_unions_intersections() {
    let shapes = "\
type Point = {
    x: number,
    y: number,
}
export type Payload = {
    id: string,
    point: Point,
}
type Box<
    T,
    U = string
> = {
    value: T,
    nested: {
        tag: U,
    },
}
type Both = {
    a: number,
}
    & {
        b: string,
    }
var mode:
    | \"idle\"
    | \"walk\"
    | \"run\"
    = \"idle\"
var filter: (
    value: number,
    tag: string
) -> (
    boolean,
    string
) = function(value: number, tag: string): (boolean, string)
    return value > 0, tag
end
var boxed: Box<
    number,
    string
> = {
    value = 1,
    nested = {
        tag = \"ok\",
    },
}
";
    assert_builds_preserving_lines("r15-m1-s07-s11", "", &[("Shapes.mint", shapes)]);
}

#[test]
fn m1_s12_s13_s14_s15_calls_chains_if_expr_and_closures() {
    let chains = "\
local makeAdder = function(
    step: number
): (number) -> number
    return function(x: number): number
        return x + step
    end
end
var origin := Vector3.new(
    1,
    2,
    3
)
static var computed: number = 10
    + 20
    * 2
static var label: string = if computed > 20 then
    \"high\"
else
    \"low\"
var unitMag: number = Vector3.new(3, 4, 0)
    .Unit
    .Magnitude
func Eval(): number
    local add = makeAdder(5)
    return add(computed) + origin.X + unitMag + #label
end
";
    assert_builds_preserving_lines("r15-m1-s12-s15", "", &[("Chains.mint", chains)]);
}

#[test]
fn m1_s16_s17_multiline_strings_and_comments_with_unbalanced_brackets() {
    let tricky = "\
var rawText: string = [[
    unbalanced { ( [ end func var
]]
var interpText: string = `header {
    1 + 2
} unbalanced \\{ ( [ end`
var cfg: {
    -- line comment with unbalanced { ( [ end
    --[[
        block comment with unbalanced { ( [ ) } ] end
    ]]
    count: number,
} = {
    -- another comment { ( [
    count = 42,
}
func Read(): string
    return rawText .. interpText .. tostring(cfg.count)
end
";
    assert_builds_preserving_lines("r15-m1-s16-s17", "", &[("Tricky.mint", tricky)]);
}

#[test]
fn m1_s18_s19_toplevel_local_and_const_multiline() {
    let defs = "\
local DEFAULTS = {
    retries = 3,
    timeout = 5,
}
local function clampPositive(
    n: number,
    fallback: number
): number
    return if n > 0 then
        n
    else
        fallback
end
const LIMITS = {
    min = 0,
    max = 100,
}
var current: number = 10
func Check(): number
    return clampPositive(current + DEFAULTS.retries, LIMITS.max)
end
";
    assert_builds_preserving_lines("r15-m1-s18-s19", "", &[("Defs.mint", defs)]);
}

#[test]
fn m1_s20_s21_multiline_annotations_and_header_blocks() {
    let server_cls = "\
@server
@replicated(
    rate = 20,
    chunk = 5
)
service {
    Players,
    RunService,
}
@replicated
var score: number = 0
@remote(
    reliable = true,
    rate = 5
)
static func Submit(
    player: Player,
    delta: number
)
    print(player, delta, Players, RunService)
end
";
    assert_builds_preserving_lines(
        "r15-m1-s20-s21",
        "plugins = replication\n",
        &[("ScoreServer.mint", server_cls)],
    );
}

#[test]
fn m1_s22_s23_s24_s25_struct_interface_owned_and_body() {
    let slot = "\
className Slot
var count: number = 0
func _init(a: number, b: number)
    count = a + b
end
func Clear()
    count = 0
end
";
    let packet = "\
struct Packet
    meta: {
        ok: boolean,
    } = {
        ok = true,
    }
    code: number = 200
end
";
    let resettable = "\
interface Resettable
    func Reset(
        reason: string,
        opts: {
            hard: boolean,
        }
    ): (
        boolean,
        number
    )
end
";
    let holder = "\
className Holder
implements Resettable
has slot := Slot.new(
    1,
    2
) delegates Clear
func Reset(
    reason: string,
    opts: {
        hard: boolean,
    }
): (
    boolean,
    number
)
    local pkt = Packet.new({
        ok = not opts.hard,
    }, #reason)
    if opts.hard then
        slot:Clear()
    end
    return pkt.meta.ok, pkt.code
end
";
    assert_builds_preserving_lines(
        "r15-m1-s22-s25",
        "",
        &[
            ("Slot.mint", slot),
            ("Packet.mint", packet),
            ("Resettable.mint", resettable),
            ("Holder.mint", holder),
        ],
    );
}

#[test]
fn m1_n01_n04_luau_rejected_constructs_are_rejected_cleanly() {
    let cases = [
        ("n01", "func F(\n    a: number,\n)\nend\n", "MINT0101"),
        (
            "n02",
            "var v := Vector3.new(\n    1,\n    2,\n    3,\n)\n",
            "MINT0101",
        ),
        ("n03", "var f: (\n    a: number,\n) -> ()\n", "MINT0101"),
        (
            "n04",
            "type Pair = (\n    boolean,\n    string\n)\n",
            "MINT0101",
        ),
    ];
    for (tag, src, expected_code) in cases {
        let project = TempProject::new(
            &format!("r15-m1-{tag}"),
            "analyzer = none\n",
            &[("Bad.mint", src)],
        );
        let (code, report) = mint_check_json(&project.0);
        assert_eq!(code, Some(1), "{tag} must fail check");
        let diags = report["diagnostics"].as_array().expect("diagnostics");
        assert!(
            diags.iter().any(|d| d["code"] == expected_code),
            "{tag} expected {expected_code}, got {diags:?}"
        );
    }
}

#[test]
fn m1_e01_e04_unclosed_delimiters_report_single_error_at_opener() {
    let cases = [
        (
            "e01",
            "var broken: {\n    x: number,\nfunc Next()\nend\n",
            "MINT0101",
            1u64,
        ),
        (
            "e02",
            "func Broken(\n    a: number\nend\nfunc Next()\nend\n",
            "MINT0101",
            1u64,
        ),
        (
            "e03",
            "struct Broken\n    meta: {\n        x: number\nend\n",
            "MINT0101",
            2u64,
        ),
        (
            "e04",
            "local cfg = {\n    x = 1,\nfunc Next()\nend\n",
            "MINT0101",
            1u64,
        ),
    ];
    for (tag, src, expected_code, expected_line) in cases {
        let project = TempProject::new(
            &format!("r15-m1-{tag}"),
            "analyzer = none\n",
            &[("Broken.mint", src)],
        );
        let (code, report) = mint_check_json(&project.0);
        assert_eq!(code, Some(1), "{tag} must fail check");
        let diags = report["diagnostics"].as_array().expect("diagnostics");
        assert_eq!(
            diags.len(),
            1,
            "{tag} must emit a single error with zero cascade, got: {diags:?}"
        );
        assert_eq!(diags[0]["code"], expected_code, "{tag}: {diags:?}");
        assert_eq!(diags[0]["line"], expected_line, "{tag}: {diags:?}");
    }
}

#[test]
fn m1_trailing_multiline_long_comments_preserve_lines_and_build() {
    let src = "\
--[[ one ]]
var a = 1 --[==[ two
]] still ]==]
var b = 2
func Run() --[[ header
comment ]]
    return self.a + self.b
end
";
    assert_builds_preserving_lines(
        "r15-m1-long-comments",
        "analyzer = none\n",
        &[("Comments.mint", src)],
    );
}

#[test]
fn m2_single_file_mixed_header_declaration_semantic_and_body_errors() {
    let mixed = "\
pooled 0
className MixedBroken
var first =
var second:
var uninferredOne
var uninferredTwo
func BadSig(x:)
    return
end
func BodyOne()
    local a = = 1
end
func BodyTwo()
    local b = (
end
";
    let project = TempProject::new(
        "r15-m2-mixed",
        "analyzer = none\n",
        &[("Mixed.mint", mixed)],
    );
    let (code, report) = mint_check_json(&project.0);
    assert_eq!(code, Some(1));
    let diags = report["diagnostics"].as_array().expect("diagnostics");
    let lines: Vec<(u64, &str)> = diags
        .iter()
        .filter_map(|d| Some((d["line"].as_u64()?, d["code"].as_str()?)))
        .collect();
    for expected in [
        (1u64, "MINT0101"),
        (3, "MINT0101"),
        (4, "MINT0101"),
        (5, "MINT0401"),
        (6, "MINT0401"),
        (7, "MINT0101"),
        (11, "MINT0301"),
        (14, "MINT0301"),
    ] {
        assert!(
            lines.contains(&expected),
            "expected {expected:?} in single-pass report, got {lines:?}"
        );
    }
    assert_eq!(
        lines.len(),
        8,
        "must emit exactly the 8 independent errors with zero cascades, got {lines:?}"
    );

    let mut client = Client::ready();
    let path = project.path("Mixed.mint");
    client.open(&path, mixed);
    client.settle();
    let lsp_lines: Vec<u64> = client
        .shown(&path)
        .iter()
        .filter(|d| d["code"] != "type-checking-paused")
        .filter_map(|d| d["range"]["start"]["line"].as_u64().map(|l| l + 1))
        .collect();
    for line in [1u64, 3, 4, 5, 6, 7, 11, 14] {
        assert!(
            lsp_lines.contains(&line),
            "mint lsp must show error on line {line}, got {lsp_lines:?}: {:?}",
            client.shown(&path)
        );
    }
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn m2_semantic_only_file_reports_all_field_and_body_errors_at_once() {
    let class_src = "\
className SemanticAll
var first
var second
reactive var badReactive: { x: number } = { x = 1 }
static var badInit: number = MissingValue
func One()
    FirstMissing()
end
func Two()
    SecondMissing()
end
";
    let sys_src = "\
extends System
className SysAll
var sysOne
var sysTwo
";
    let project = TempProject::new(
        "r15-m2-semantic",
        "analyzer = none\n",
        &[("SemanticAll.mint", class_src), ("SysAll.mint", sys_src)],
    );
    let (code, report) = mint_check_json(&project.0);
    assert_eq!(code, Some(1));
    let diags = report["diagnostics"].as_array().expect("diagnostics");
    let class_lines: Vec<(u64, &str)> = diags
        .iter()
        .filter(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("SemanticAll.mint"))
        })
        .filter_map(|d| Some((d["line"].as_u64()?, d["code"].as_str()?)))
        .collect();
    for expected in [
        (2u64, "MINT0401"),
        (3, "MINT0401"),
        (4, "MINT0721"),
        (5, "MINT0320"),
        (7, "MINT0320"),
        (10, "MINT0320"),
    ] {
        assert!(
            class_lines.contains(&expected),
            "SemanticAll.mint missing {expected:?}, got {class_lines:?}"
        );
    }
    let sys_lines: Vec<(u64, &str)> = diags
        .iter()
        .filter(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("SysAll.mint"))
        })
        .filter_map(|d| Some((d["line"].as_u64()?, d["code"].as_str()?)))
        .collect();
    assert_eq!(sys_lines, vec![(3, "MINT0401"), (4, "MINT0401")]);
}

#[test]
fn m2_struct_and_interface_report_multiple_member_errors_at_once() {
    let bad_struct = "\
struct BadData
    first: = 1
    second = 1
end
";
    let bad_iface = "\
interface BadContract
    func One(a:)
    func Two(b)
end
";
    let project = TempProject::new(
        "r15-m2-data-iface",
        "analyzer = none\n",
        &[
            ("BadData.mint", bad_struct),
            ("BadContract.mint", bad_iface),
        ],
    );
    let (code, report) = mint_check_json(&project.0);
    assert_eq!(code, Some(1));
    let diags = report["diagnostics"].as_array().expect("diagnostics");
    let struct_lines: Vec<u64> = diags
        .iter()
        .filter(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("BadData.mint"))
        })
        .filter_map(|d| d["line"].as_u64())
        .collect();
    assert_eq!(struct_lines, vec![2, 3], "{diags:?}");
    let iface_lines: Vec<u64> = diags
        .iter()
        .filter(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("BadContract.mint"))
        })
        .filter_map(|d| d["line"].as_u64())
        .collect();
    assert_eq!(iface_lines, vec![2, 3], "{diags:?}");
}

#[test]
fn m2_lsp_paused_notice_is_visible_on_blank_line_one_and_explains_what_and_why() {
    let fake = support::fake_luau_lsp();
    let initial = "\nclassName PausedDemo\nvar hp: number = 100\nfunc Check()\n    local TypeErrorHere = self.hp\nend\n";
    let broken =
        "\nclassName PausedDemo\nvar hp:\nfunc Check()\n    local TypeErrorHere = self.hp\nend\n";
    let project = TempProject::new(
        "r15-m2-paused",
        &format!("analyzer = {}\n", fake.display()),
        &[("PausedDemo.mint", initial)],
    );
    support::build(&project.0);
    let mut client = Client::start();
    client.initialize(
        json!({"textDocument": {"publishDiagnostics": {"relatedInformation": true}}}),
        json!({"debounceMs": 20, "rojo": fake.display().to_string()}),
    );
    let path = project.path("PausedDemo.mint");
    client.open(&path, initial);
    client.settle();
    assert!(
        client
            .shown(&path)
            .iter()
            .any(|d| d["source"] == "luau-lsp"),
        "fake luau-lsp type error should show before break: {:?}",
        client.shown(&path)
    );

    client.change(&path, 2, broken);
    client.settle();
    let shown = client.shown(&path);
    let paused = shown
        .iter()
        .find(|d| d["code"] == "type-checking-paused")
        .unwrap_or_else(|| panic!("expected type-checking-paused diagnostic, got {shown:?}"));
    let start_char = paused["range"]["start"]["character"].as_u64().unwrap();
    let end_char = paused["range"]["end"]["character"].as_u64().unwrap();
    assert!(
        end_char > start_char,
        "paused notice must span non-empty text even when line 1 is blank, got {paused:#}"
    );
    let msg = paused["message"].as_str().unwrap();
    assert!(
        msg.contains("type checking is paused")
            && msg.contains("luau-lsp")
            && msg.contains("MINT0101"),
        "paused notice must state what is paused and why (including blocking code): {msg}"
    );
    let related = paused["relatedInformation"]
        .as_array()
        .expect("relatedInformation linking to blocking Mint errors");
    assert!(
        !related.is_empty(),
        "expected relatedInformation on {paused:#}"
    );

    client.change(&path, 3, initial);
    client.settle();
    assert!(
        !client
            .shown(&path)
            .iter()
            .any(|d| d["code"] == "type-checking-paused"),
        "paused notice clears once compile error is fixed"
    );
    assert!(
        client
            .shown(&path)
            .iter()
            .any(|d| d["source"] == "luau-lsp"),
        "luau-lsp type error returns once compile error is fixed"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn m3_mint_native_checks_fire_live_on_unsaved_text_without_build_or_luau_lsp() {
    let state_src = "\
enum State
    Idle
    Walk
end
";
    let sys_src = "\
extends System
className CombatSys
var wave: number = 1
func Advance()
    wave += 1
end
";
    let item_src = "\
struct Item
    id: number
end
";
    let enemy_src = "\
className Enemy
static var cap: number = 5
var hp: number = 10
";
    let clean_hero = "\
className Hero
var hp: number = 100
func Act()
    print(hp, State.Idle, CombatSys.wave, Item.new({ id = 1 }), Enemy.cap)
end
func Shadowed(self: any)
    local State = { Sprint = 1 }
    local CombatSys = { missingWave = 2 }
    local game = { GetService = function(_, s) return s end }
    print(self.anything, State.Sprint, CombatSys.missingWave, game:GetService(\"Playres\"))
end
";
    let project = TempProject::new(
        "r15-m3-native",
        "analyzer = none\n",
        &[
            ("State.mint", state_src),
            ("CombatSys.mint", sys_src),
            ("Item.mint", item_src),
            ("Enemy.mint", enemy_src),
            ("Hero.mint", clean_hero),
        ],
    );
    assert!(
        !project.0.join("out").exists(),
        "project must remain unbuilt to prove Mint-native unsaved checking"
    );

    let mut client = Client::start();
    client.initialize(json!({}), json!({"debounceMs": 20, "luauLsp": false}));
    let hero_path = project.path("Hero.mint");
    client.open(&hero_path, clean_hero);
    client.settle();
    assert!(
        client.shown(&hero_path).is_empty(),
        "clean + shadowed code must have zero false positives, got {:?}",
        client.shown(&hero_path)
    );

    let broken_unsaved = "\
className Hero
var hp: number = 100
func Act()
    print(State.Sprint)
    print(CombatSys.missingWave)
    print(Item.missingHelper)
    print(Enemy.missingStatic)
    print(self.hpp)
    self:MissingMethod()
    local svc = game:GetService(\"Playres\")
    print(svc)
end
";
    client.change(&hero_path, 2, broken_unsaved);
    client.settle();
    let shown = client.shown(&hero_path);
    let mint_lines: Vec<u64> = shown
        .iter()
        .filter(|d| d["source"] == "mint" && d["code"] == "MINT0320")
        .filter_map(|d| d["range"]["start"]["line"].as_u64().map(|l| l + 1))
        .collect();
    for expected_line in [4u64, 5, 6, 7, 8, 9, 10] {
        assert!(
            mint_lines.contains(&expected_line),
            "expected live Mint-native MINT0320 on line {expected_line} without a build, got lines {mint_lines:?}: {shown:#?}"
        );
    }
    for diag in &shown {
        assert_eq!(diag["source"], "mint");
        assert_eq!(diag["data"]["certainty"], "probable");
        assert!(
            diag["data"].get("fix").is_none(),
            "probable Mint-native diagnostic must not invent a fix: {diag:#}"
        );
    }
    assert!(
        !project.0.join("out").exists(),
        "unsaved Mint-native check must not write out/"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn m3_luau_diagnostics_setting_default_on_save_live_build_only_and_invalid_value() {
    let fake = support::fake_luau_lsp();
    let saved_src = "\
className Demo
func Work()
    local x = \"TypeErrorHere\"
    print(x)
end
";
    let unsaved_src = "\
className Demo
func Work()
    local x = \"TypeErrorHere\"
    local y = \"TypeErrorHere\"
    print(x, y, unknownMintName)
end
";
    let unsaved_valid_mint = "\
className Demo
func Work()
    local x = \"TypeErrorHere\"
    local y = \"TypeErrorHere\"
    print(x, y)
end
";

    // 1. Default (omitted luauDiagnostics) == "on-save"
    let project = TempProject::new(
        "r15-m3-default-onsave",
        &format!("analyzer = {}\n", fake.display()),
        &[("Demo.mint", saved_src)],
    );
    support::build(&project.0);
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({"debounceMs": 20, "rojo": fake.display().to_string()}),
    );
    let path = project.path("Demo.mint");
    client.open(&path, saved_src);
    client.settle();
    let open_luau: Vec<_> = client
        .shown(&path)
        .into_iter()
        .filter(|d| d["source"] == "luau-lsp")
        .collect();
    assert_eq!(
        open_luau.len(),
        1,
        "default on-save shows luau-lsp diagnostics on opened/saved file"
    );

    // Editing without saving hides luau-lsp diagnostics on the dirty file while Mint-native fires live!
    client.change(&path, 2, unsaved_src);
    client.settle();
    let dirty_shown = client.shown(&path);
    assert!(
        dirty_shown
            .iter()
            .any(|d| d["source"] == "mint" && d["code"] == "MINT0320"),
        "Mint-native error must appear live on unsaved edit: {dirty_shown:#?}"
    );
    assert!(
        !dirty_shown.iter().any(|d| d["source"] == "luau-lsp"),
        "default on-save must withhold luau-lsp diagnostics on dirty unsaved text: {dirty_shown:#?}"
    );

    // Valid Mint edit (2 TypeErrorHere) still withholds luau-lsp until save, then delivers on save!
    client.change(&path, 3, unsaved_valid_mint);
    client.settle();
    assert!(
        !client
            .shown(&path)
            .iter()
            .any(|d| d["source"] == "luau-lsp"),
        "default on-save must withhold luau-lsp diagnostics before didSave, got {:?}",
        client.shown(&path)
    );
    std::fs::write(&path, unsaved_valid_mint).unwrap();
    client.save(&path);
    client.settle();
    let saved_luau: Vec<_> = client
        .shown(&path)
        .into_iter()
        .filter(|d| d["source"] == "luau-lsp")
        .collect();
    assert_eq!(
        saved_luau.len(),
        2,
        "didSave must deliver both luau-lsp diagnostics labeled source='luau-lsp': {saved_luau:#?}"
    );
    assert_eq!(client.shutdown(), 0);

    // 2. Explicit "live" delivers luau-lsp diagnostics on unsaved didChange immediately
    let mut live_client = Client::start();
    live_client.initialize(
        json!({}),
        json!({"debounceMs": 20, "luauDiagnostics": "live", "rojo": fake.display().to_string()}),
    );
    live_client.open(&path, unsaved_valid_mint);
    live_client.settle();
    let one_err = "\
className Demo
func Work()
    local z = \"TypeErrorHere\"
    print(z)
end
";
    live_client.change(&path, 2, one_err);
    live_client.settle();
    assert_eq!(
        live_client
            .shown(&path)
            .iter()
            .filter(|d| d["source"] == "luau-lsp")
            .count(),
        1,
        "luauDiagnostics='live' must publish luau-lsp diagnostics on unsaved didChange"
    );
    assert_eq!(live_client.shutdown(), 0);

    // 3. Explicit "build-only" suppresses luau-lsp diagnostics in LSP even on open/save
    let mut build_only = Client::start();
    build_only.initialize(
        json!({}),
        json!({"debounceMs": 20, "luauDiagnostics": "build-only", "rojo": fake.display().to_string()}),
    );
    build_only.open(&path, unsaved_valid_mint);
    build_only.settle();
    assert!(
        build_only.shown(&path).is_empty(),
        "luauDiagnostics='build-only' must not publish luau-lsp diagnostics in LSP, got {:?}",
        build_only.shown(&path)
    );
    build_only.change(&path, 2, unsaved_src);
    build_only.settle();
    assert!(
        build_only
            .shown(&path)
            .iter()
            .all(|d| d["source"] == "mint" && d["code"] != "type-checking-paused"),
        "build-only still shows Mint-native errors without luau-lsp or paused notes: {:?}",
        build_only.shown(&path)
    );
    assert_eq!(build_only.shutdown(), 0);

    // 4. Invalid luauDiagnostics value reports a warning without crashing and falls back to on-save
    let mut invalid_client = Client::start();
    invalid_client.initialize(
        json!({}),
        json!({"debounceMs": 20, "luauDiagnostics": "invalid-mode", "rojo": fake.display().to_string()}),
    );
    let warned = invalid_client.notifications.iter().any(|n| {
        (n["method"] == "window/showMessage" || n["method"] == "window/logMessage")
            && n["params"]["message"].as_str().is_some_and(|m| {
                m.contains("luauDiagnostics") && m.contains("invalid-mode") && m.contains("on-save")
            })
    });
    assert!(
        warned,
        "invalid luauDiagnostics must emit a clear warning naming valid modes, got {:?}",
        invalid_client.notifications
    );
    invalid_client.open(&path, unsaved_valid_mint);
    invalid_client.settle();
    assert_eq!(
        invalid_client
            .shown(&path)
            .iter()
            .filter(|d| d["source"] == "luau-lsp")
            .count(),
        2,
        "invalid luauDiagnostics falls back to on-save on opened file"
    );
    invalid_client.change(&path, 2, one_err);
    invalid_client.settle();
    assert!(
        !invalid_client
            .shown(&path)
            .iter()
            .any(|d| d["source"] == "luau-lsp"),
        "invalid luauDiagnostics fallback on-save withholds dirty unsaved luau-lsp diagnostics"
    );
    assert_eq!(invalid_client.shutdown(), 0);
}

#[test]
fn m3_false_positive_filter_drops_system_alias_logs_trace_and_keeps_near_misses() {
    let fake = support::fake_luau_lsp();
    let sys_file = "\
extends System
className CombatSystem
func Run()
    local UnusedHere = 1
end
";
    let near_miss_file = "\
extends System
className OtherSystem
func Run()
    local CombatSystem = 1
end
";
    let project = TempProject::new(
        "r15-m3-filter",
        &format!("analyzer = {}\n", fake.display()),
        &[
            ("CombatFile.mint", sys_file),
            ("OtherFile.mint", near_miss_file),
        ],
    );
    support::build(&project.0);
    let trace_path = project.0.join("lsp.trace");
    let mut client = Client::start_with(&[("FAKE_LUAU_UNUSED_WORDS", "CombatSystem")]);
    client.initialize(
        json!({}),
        json!({
            "debounceMs": 20,
            "rojo": fake.display().to_string(),
            "trace": trace_path.display().to_string(),
        }),
    );
    let combat_path = project.path("CombatFile.mint");
    let other_path = project.path("OtherFile.mint");
    client.open(&combat_path, sys_file);
    client.open(&other_path, near_miss_file);
    client.settle();

    let combat_diags = client.shown(&combat_path);
    assert!(
        !combat_diags.iter().any(|d| {
            d["message"]
                .as_str()
                .is_some_and(|m| m.contains("Variable 'CombatSystem' is never used"))
        }),
        "generated System className alias warning must be filtered: {combat_diags:#?}"
    );
    assert!(
        combat_diags.iter().any(|d| {
            d["code"] == "Luau.LocalUnused"
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("Variable 'UnusedHere' is never used"))
        }),
        "real unused local inside CombatFile.mint must still warn: {combat_diags:#?}"
    );

    let other_diags = client.shown(&other_path);
    assert!(
        other_diags.iter().any(|d| {
            d["code"] == "Luau.LocalUnused"
                && d["range"]["start"]["line"] == 3
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("Variable 'CombatSystem' is never used"))
        }),
        "near-miss user-written `local CombatSystem = 1` on line 4 must NOT be filtered: {other_diags:#?}"
    );

    let trace_text = std::fs::read_to_string(&trace_path).expect("trace file written");
    assert!(
        trace_text.contains("CombatSystem") && trace_text.contains("filtered"),
        "trace file must record when the false-positive filter fires, got:\n{trace_text}"
    );
    assert_eq!(client.shutdown(), 0);
}

// ============================================================================
// M4 — Types for classes, self-references, and Rojo/Lune `init.mint` paths
// ============================================================================

#[test]
fn m4_distinct_class_name_exports_type_and_init_mint_resolves_rojo_and_lune_paths() {
    let comp_file = "\
extends Component
className HealthComp
var hp: number = 100
func Heal(n: number)
    hp += n
end
";
    let base_file = "\
className BaseActor
var id: number = 1
func BasePing(): number
    return id
end
";
    let hero_file = "\
className Hero
extends BaseActor
use HealthComp
var rival: Hero? = nil
func SpawnRival(): Hero
    return Hero.new()
end
func CheckIs(v: any): boolean
    if v is Hero then
        return v:BasePing() == 1
    end
    return false
end
";
    let sub_init = "\
className SubHub
var ok: boolean = true
func Ready(): boolean
    return ok
end
";
    let sub_child = "\
className SubChild
var rootRef: RootGame? = nil
var hubRef: SubHub? = nil
func PingAll(): boolean
    local r = RootGame.new()
    local s = SubHub.new()
    return r:RootOk() and s:Ready()
end
";
    let root_init = "\
className RootGame
var heroRef: Hero? = nil
var compRef: HealthComp? = nil
func RootOk(): boolean
    local h = Hero.new()
    local s = SubHub.new()
    return h:BasePing() == 1 and s:Ready()
end
";

    let project = TempProject::new(
        "r15-m4-paths",
        "",
        &[
            ("CompFile.mint", comp_file),
            ("BaseFile.mint", base_file),
            ("x/HeroFile.mint", hero_file),
            ("sub/init.mint", sub_init),
            ("sub/child.mint", sub_child),
            ("init.mint", root_init),
        ],
    );

    let out = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["build"])
        .current_dir(&project.0)
        .output()
        .expect("run mint build");
    assert!(
        out.status.success(),
        "Roblox build must succeed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let comp_luau = std::fs::read_to_string(project.0.join("out/shared/CompFile.luau")).unwrap();
    assert!(
        comp_luau.contains("export type HealthComp ="),
        "CompFile.luau must export `HealthComp`, got:\n{comp_luau}"
    );
    let hero_luau = std::fs::read_to_string(project.0.join("out/shared/x/HeroFile.luau")).unwrap();
    assert!(
        hero_luau.contains("export type Hero ="),
        "HeroFile.luau must export `Hero`, got:\n{hero_luau}"
    );
    let hero_map: Value = serde_json::from_str(
        &std::fs::read_to_string(project.0.join(".mint/maps/shared/x/HeroFile.mintmap")).unwrap(),
    )
    .unwrap();
    assert!(
        hero_map.get("remap").is_none(),
        "HeroFile.mintmap must stay strictly line-preserving: {hero_map}"
    );
    assert_eq!(hero_map["lineCount"], hero_file.lines().count());

    let root_luau = std::fs::read_to_string(project.0.join("out/shared/init.luau")).unwrap();
    assert!(
        root_luau.contains("require(script.x.HeroFile)"),
        "init.luau must require child subfolder via `script.x.HeroFile`, got:\n{root_luau}"
    );
    assert!(
        root_luau.contains("require(script.sub)"),
        "init.luau must require `sub/init.luau` via `script.sub`, got:\n{root_luau}"
    );

    let child_luau = std::fs::read_to_string(project.0.join("out/shared/sub/child.luau")).unwrap();
    assert!(
        child_luau.contains("local SubHub = require(script.Parent);"),
        "sub/child.luau must require `sub/init.luau` via `script.Parent`, got:\n{child_luau}"
    );
    assert!(
        child_luau.contains("local RootGame = require(script.Parent.Parent);"),
        "sub/child.luau must require `init.luau` via `script.Parent.Parent`, got:\n{child_luau}"
    );

    let lune_out = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["build", "--target", "lune"])
        .current_dir(&project.0)
        .output()
        .expect("run mint build --target lune");
    assert!(
        lune_out.status.success(),
        "Lune build must succeed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&lune_out.stdout),
        String::from_utf8_lossy(&lune_out.stderr)
    );
    let root_lune = std::fs::read_to_string(project.0.join("out/shared/init.luau")).unwrap();
    assert!(
        root_lune.contains("require(\"@self/x/HeroFile\")")
            && root_lune.contains("require(\"@self/sub\")"),
        "Lune init.luau must use `@self/...` for children and collapse `/init`, got:\n{root_lune}"
    );
    let child_lune = std::fs::read_to_string(project.0.join("out/shared/sub/child.luau")).unwrap();
    assert!(
        child_lune.contains("require(\"../sub\")")
            && child_lune.contains("require(\"../../shared\")"),
        "Lune sub/child.luau must require parent init modules by directory name, got:\n{child_lune}"
    );

    // Colliding `sub.mint` + `sub/init.mint` must fail cleanly with MINT0101.
    let colliding = TempProject::new(
        "r15-m4-collide",
        "",
        &[
            ("sub.mint", "className SubFile\nvar a: number = 1\n"),
            ("sub/init.mint", "className SubInit\nvar b: number = 2\n"),
        ],
    );
    let (code, report) = mint_check_json(&colliding.0);
    let diags = report["diagnostics"].as_array().expect("diagnostics array");
    assert_eq!(code, Some(1));
    assert!(
        diags.iter().any(|d| d["code"] == "MINT0101"),
        "expected MINT0101 on colliding sub.mint + sub/init.mint, got: {diags:?}"
    );
}

#[test]
fn m5_atomic_sourcemap_write_preserves_valid_sourcemap_and_never_emits_popup() {
    let fake = support::fake_luau_lsp();
    let src = "className Hero\nvar hp: number = 100\nfunc Act()\n    print(hp)\nend\n";
    let project = TempProject::new(
        "Mint-Test",
        &format!("analyzer = {}\n", fake.display()),
        &[("Hero.mint", src)],
    );
    support::build(&project.0);
    let fail_marker = project.0.join("fail-rojo");
    let fail_marker_str = fail_marker.display().to_string();
    let log = project.0.join("fake.log");
    let log_str = log.display().to_string();

    let mut client = Client::start_with(&[
        ("FAKE_LUAU_LOG", log_str.as_str()),
        ("FAKE_ROJO_FAILS_FILE", fail_marker_str.as_str()),
    ]);
    client.initialize(
        json!({}),
        json!({
            "debounceMs": 20,
            "rojo": fake.display().to_string(),
        }),
    );
    let hero = project.path("Hero.mint");
    client.open(&hero, src);
    client.settle();

    let sourcemap_path = project.0.join(".mint/lsp/sourcemap.json");
    let valid = std::fs::read_to_string(&sourcemap_path).expect("sourcemap.json written");
    assert!(
        serde_json::from_str::<Value>(&valid).is_ok(),
        "initial sourcemap.json must be valid JSON: {valid}"
    );

    // Verify `mint lsp` configures child luau-lsp with workspace name "mint" and
    // ".mint/lsp/sourcemap.json", never workspace "Mint-Test" or root "sourcemap.json".
    let entries = support::fake_log(&log);
    let init_msg = entries
        .iter()
        .find(|e| e["method"] == "initialize")
        .expect("child luau-lsp received initialize");
    assert_eq!(
        init_msg["params"]["workspaceFolders"][0]["name"],
        json!("mint"),
        "mint lsp must name its internal luau-lsp workspace 'mint', not the folder basename"
    );

    // Now force `rojo sourcemap` to fail mid-write after writing partial bytes to `--output`.
    std::fs::write(&fail_marker, "1").unwrap();
    let rojo_json = project.0.join("default.project.json");
    let current_proj = std::fs::read_to_string(&rojo_json).unwrap();
    std::fs::write(&rojo_json, format!("{current_proj}\n")).unwrap();
    let edited = src.replace("100", "120");
    client.change(&hero, 2, &edited);
    client.settle();

    // The valid `.mint/lsp/sourcemap.json` must NOT have been truncated or overwritten,
    // and no `.tmp.` file may remain in `.mint/lsp/`.
    let after = std::fs::read_to_string(&sourcemap_path).expect("sourcemap.json still present");
    assert_eq!(
        after, valid,
        "failed `rojo sourcemap` must not clobber an existing valid .mint/lsp/sourcemap.json"
    );
    let lsp_dir_files: Vec<String> = std::fs::read_dir(project.0.join(".mint/lsp"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !lsp_dir_files.iter().any(|n| n.contains(".tmp.")),
        "no temporary sourcemap file may remain in .mint/lsp/: {lsp_dir_files:?}"
    );
    assert!(
        !project.0.join("sourcemap.json").exists(),
        "mint lsp must never write root sourcemap.json"
    );

    let shown: Vec<String> = client
        .notifications
        .iter()
        .filter(|n| n["method"] == "window/showMessage")
        .filter_map(|n| n["params"]["message"].as_str().map(str::to_owned))
        .collect();
    assert!(
        shown
            .iter()
            .any(|m| m.contains("`rojo sourcemap` failed: fake rojo: failed mid-write")),
        "expected Mint's own rojo failure message, got: {shown:?}"
    );
    assert!(
        !shown
            .iter()
            .any(|m| m.contains("Failed to load") || m.contains("Studio Plugin")),
        "mint lsp must never emit the external Luau extension popup: {shown:?}"
    );
    let stderr = client.log();
    assert_eq!(client.shutdown(), 0);
    assert!(
        !stderr.contains("Failed to load") && !stderr.contains("Studio Plugin"),
        "mint lsp stderr must not contain child sourcemap failure either: {stderr}"
    );
}

#[test]
fn m6_top_level_luau_keywords_and_type_aliases_offer_valid_items_without_duplicates() {
    let fake = support::fake_luau_lsp();
    let enemy = "className Enemy\nvar hp: number = 50\n";
    let state = "enum State\n    Idle\n    Active\nend\n";
    let secret = "@server\nclassName SecretServer\nvar key: string = \"k\"\n";
    let hero = "className Hero\ntype Earlier = Vector3\nvar hp: number = 100\n";
    let project = TempProject::new(
        "r15-m6-top",
        &format!("plugins = replication\nanalyzer = {}\n", fake.display()),
        &[
            ("shared/Enemy.mint", enemy),
            ("shared/State.mint", state),
            ("server/SecretServer.mint", secret),
            ("shared/Hero.mint", hero),
        ],
    );
    support::build(&project.0);
    let log = project.0.join("fake.log");
    let log_str = log.display().to_string();

    let mut client = Client::start_with(&[("FAKE_LUAU_LOG", log_str.as_str())]);
    let init = client.initialize(
        json!({}),
        json!({
            "debounceMs": 20,
            "rojo": fake.display().to_string(),
        }),
    );
    assert_eq!(
        init["capabilities"]["completionProvider"]["triggerCharacters"],
        json!(["@", ".", ":", " "])
    );

    let hero_path = project.path("shared/Hero.mint");
    client.open(&hero_path, hero);
    client.settle();

    let mut version = 1i64;
    let mut ask_at = |text_with_bar: &str| -> Value {
        let at = text_with_bar.find('|').expect("cursor marker");
        let clean = format!("{}{}", &text_with_bar[..at], &text_with_bar[at + 1..]);
        let line0 = text_with_bar[..at].matches('\n').count() as u64;
        let char0 = text_with_bar[..at]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .chars()
            .count() as u64;
        version += 1;
        client.change(&hero_path, version, &clean);
        client.result(
            "textDocument/completion",
            json!({
                "textDocument": {"uri": support::uri(&hero_path)},
                "position": {"line": line0, "character": char0},
                "context": {"triggerKind": 1},
            }),
        )
    };
    let labels_of = |res: &Value| -> Vec<String> {
        res["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i["label"].as_str().map(str::to_owned))
            .collect()
    };

    // 1. Top-level member position offers `type` and `export`, inserting only the word.
    let top = ask_at("className Hero\ntype Earlier = Vector3\n|\n");
    let top_labels = labels_of(&top);
    assert!(
        top_labels.contains(&"type".to_owned()) && top_labels.contains(&"export".to_owned()),
        "top-level member line must offer `type` and `export`, got {top_labels:?}"
    );
    for kw in ["type", "export"] {
        let item = top["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["label"] == kw)
            .unwrap();
        assert_eq!(item["textEdit"]["newText"], kw);
    }

    // 2. After `export `, only `type` is offered; under `@ready\n`, neither `type` nor `export` fits.
    let after_export = labels_of(&ask_at("className Hero\nexport |\n"));
    assert_eq!(after_export, vec!["type".to_owned()]);
    let under_ready = labels_of(&ask_at("className Hero\n@ready\n|\n"));
    assert!(
        !under_ready.contains(&"type".to_owned()) && !under_ready.contains(&"export".to_owned()),
        "annotations cannot precede `type` or `export`: {under_ready:?}"
    );

    // 3. `type Grid = |` and `export type Entry = |`: Mint types, Luau built-ins,
    //    verified Roblox types, and file-local aliases, with no duplicates and no self-alias.
    for text in [
        "className Hero\ntype Earlier = Vector3\ntype Grid = |\n",
        "className Hero\ntype Earlier = Vector3\nexport type Grid = |\n",
    ] {
        let res = ask_at(text);
        let items = res["items"].as_array().expect("items array");
        let found = labels_of(&res);
        let unique: std::collections::BTreeSet<&str> = found.iter().map(String::as_str).collect();
        assert_eq!(
            found.len(),
            unique.len(),
            "completion list must contain no duplicate labels"
        );
        for expected in [
            "number",
            "string",
            "boolean",
            "buffer",
            "vector",
            "Enemy",
            "State",
            "Hero",
            "Earlier",
            "Vector3",
            "CFrame",
            "Instance",
            "Part",
            "Player",
            "RBXScriptSignal",
        ] {
            assert!(
                found.iter().any(|l| l == expected),
                "expected `{expected}` in `{text}`, got {} items",
                found.len()
            );
        }
        for forbidden in ["Grid", "SecretServer", "table", "UIBlur", "Color3?"] {
            assert!(
                !found.iter().any(|l| l == forbidden),
                "`{forbidden}` must not be offered in `{text}`"
            );
        }
        for item in items {
            assert_eq!(
                item["textEdit"]["newText"], item["label"],
                "inserted text must be only the bare name: {item}"
            );
        }
    }

    // 4. Duplicate type alias name (`Earlier` is already declared) offers nothing.
    let dup_alias = labels_of(&ask_at(
        "className Hero\ntype Earlier = Vector3\ntype Earlier = |\n",
    ));
    assert!(
        dup_alias.is_empty(),
        "redeclaring an existing type alias must offer nothing, got {dup_alias:?}"
    );

    // Top-level completion must never spawn a second (body) luau-lsp process.
    let entries = support::fake_log(&log);
    let init_count = entries
        .iter()
        .filter(|e| e["method"] == "initialize")
        .count();
    assert_eq!(
        init_count, 1,
        "top-level and type completion must not start the second body luau-lsp process"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn m6_type_annotations_across_fields_params_returns_wires_and_locals() {
    let fake = support::fake_luau_lsp();
    let state = "enum State\n    Idle\n    Active\nend\n";
    let base = "className Base\nfunc Act(count: number): boolean\n    return count > 0\nend\n";
    let comp = "extends Component\nclassName Armor\nrequires var hp: number\n";
    let srv = "\
@server
@replicated
className Boss
extends Base
var hp: number = 100
signal Hit(amount: number)
func Fight()
    local cur = hp
end
";
    let project = TempProject::new(
        "r15-m6-types",
        &format!("plugins = replication\nanalyzer = {}\n", fake.display()),
        &[
            ("shared/State.mint", state),
            ("shared/Base.mint", base),
            ("shared/Armor.mint", comp),
            ("server/Boss.mint", srv),
        ],
    );
    support::build(&project.0);

    let mut client = Client::start_with(&[]);
    client.initialize(
        json!({}),
        json!({
            "debounceMs": 20,
            "rojo": fake.display().to_string(),
        }),
    );
    let boss_path = project.path("server/Boss.mint");
    let comp_path = project.path("shared/Armor.mint");
    client.open(&boss_path, srv);
    client.open(&comp_path, comp);
    client.settle();

    let mut version = 1i64;
    let ask_in = |client: &mut Client,
                  path: &std::path::Path,
                  ver: &mut i64,
                  text_with_bar: &str|
     -> Vec<String> {
        let at = text_with_bar.rfind('|').expect("cursor marker");
        let clean = format!("{}{}", &text_with_bar[..at], &text_with_bar[at + 1..]);
        let line0 = text_with_bar[..at].matches('\n').count() as u64;
        let char0 = text_with_bar[..at]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .chars()
            .count() as u64;
        *ver += 1;
        client.change(path, *ver, &clean);
        let res = client.result(
            "textDocument/completion",
            json!({
                "textDocument": {"uri": support::uri(path)},
                "position": {"line": line0, "character": char0},
                "context": {"triggerKind": 1},
            }),
        );
        res["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i["label"].as_str().map(str::to_owned))
            .collect()
    };

    // Field, mid-line field before `=`, parameter before `)`, parameter before `,`,
    // second parameter, return type, signal parameter, handler parameter, local type.
    for probe in [
        "@server\nclassName Boss\nvar target: |\n",
        "@server\nclassName Boss\nprivate static var target: |\n",
        "@server\nclassName Boss\nvar target: | = nil\n",
        "@server\nclassName Boss\nfunc Aim(target: |)\nend\n",
        "@server\nclassName Boss\nfunc Aim(target: |, speed: number)\nend\n",
        "@server\nclassName Boss\nfunc Aim(target: Vector3, speed: |)\nend\n",
        "@server\nclassName Boss\nfunc Aim(target: Vector3): |\nend\n",
        "@server\nclassName Boss\nextends Base\noverride func Act(count: number): |\nend\n",
        "@server\nclassName Boss\nsignal Damaged(source: |)\n",
        "@server\nclassName Boss\nsignal Hit(amount: number)\non Hit(amount: |)\nend\n",
        "@server\nclassName Boss\nlocal cache: |\n",
        "@server\nclassName Boss\nfunc Fight()\n    local cache: |\nend\n",
    ] {
        let found = ask_in(&mut client, &boss_path, &mut version, probe);
        assert!(
            found.contains(&"number".to_owned())
                && found.contains(&"Base".to_owned())
                && found.contains(&"Vector3".to_owned()),
            "expected types for `{probe}`, got {found:?}"
        );
    }

    // Union continuation excludes already-listed union members so duplicates are not offered.
    let union_types = ask_in(
        &mut client,
        &boss_path,
        &mut version,
        "@server\nclassName Boss\nvar target: Base | |\n",
    );
    assert!(
        union_types.contains(&"Vector3".to_owned()) && !union_types.contains(&"Base".to_owned()),
        "union continuation must offer types without repeating `Base`, got {union_types:?}"
    );

    // Duplicate field name or duplicate parameter name offers nothing.
    assert!(
        ask_in(
            &mut client,
            &boss_path,
            &mut version,
            "@server\nclassName Boss\nvar hp: number = 100\nvar hp: |\n",
        )
        .is_empty(),
        "duplicate field name must offer nothing"
    );
    assert!(
        ask_in(
            &mut client,
            &boss_path,
            &mut version,
            "@server\nclassName Boss\nfunc Aim(x: number, x: |)\nend\n",
        )
        .is_empty(),
        "duplicate parameter name must offer nothing"
    );

    // `@replicated var` and `@remote static func` offer only wire-valid types (and `Player` first on server).
    let rep_types = ask_in(
        &mut client,
        &boss_path,
        &mut version,
        "@server\n@replicated\nclassName Boss\n@replicated var shield: |\n",
    );
    assert!(
        rep_types.contains(&"number".to_owned())
            && rep_types.contains(&"Vector3".to_owned())
            && rep_types.contains(&"State".to_owned())
            && !rep_types.contains(&"Base".to_owned())
            && !rep_types.contains(&"Part".to_owned()),
        "`@replicated var` must offer only wire-serializable types, got {rep_types:?}"
    );
    let remote_first = ask_in(
        &mut client,
        &boss_path,
        &mut version,
        "@server\nclassName Boss\n@remote\nstatic func Attack(player: |)\nend\n",
    );
    assert_eq!(remote_first, vec!["Player".to_owned()]);
    let remote_second = ask_in(
        &mut client,
        &boss_path,
        &mut version,
        "@server\nclassName Boss\n@remote\nstatic func Attack(player: Player, kind: |)\nend\n",
    );
    assert!(
        remote_second.contains(&"State".to_owned())
            && remote_second.contains(&"string".to_owned())
            && !remote_second.contains(&"Part".to_owned()),
        "`@remote` payload parameter must offer only wire-serializable types, got {remote_second:?}"
    );

    // Component `requires var` and `requires func` offer types too.
    for comp_probe in [
        "extends Component\nclassName Armor\nrequires var shield: |\n",
        "extends Component\nclassName Armor\nrequires func Block(power: |): boolean\n",
        "extends Component\nclassName Armor\nrequires func Block(power: number): |\n",
    ] {
        let found = ask_in(&mut client, &comp_path, &mut version, comp_probe);
        assert!(
            found.contains(&"number".to_owned()) && found.contains(&"Base".to_owned()),
            "expected types in Component `{comp_probe}`, got {found:?}"
        );
    }

    // Ordinary completion inside function bodies still works unchanged.
    let body_items = ask_in(
        &mut client,
        &boss_path,
        &mut version,
        "@server\nclassName Boss\nvar hp: number = 100\nfunc Fight()\n    |\nend\n",
    );
    assert!(
        body_items.contains(&"local".to_owned()) && body_items.contains(&"hp".to_owned()),
        "ordinary completion inside function bodies must remain intact, got {body_items:?}"
    );

    assert_eq!(client.shutdown(), 0);
}
