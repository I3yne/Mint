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
#[ignore = "Round 15 M0 red test for Observation 2; un-ignored in M2"]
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

    let mut client = Client::ready();
    let syntax_path = project.path("BrokenSyntax.mint");
    client.open(&syntax_path, broken_syntax);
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
    assert_eq!(client.shutdown(), 0);
}

#[test]
#[ignore = "Round 15 M0 red test for Observation 3; un-ignored in M6"]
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
