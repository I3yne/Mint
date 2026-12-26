//! Round 15 real-tool regression tests (`luau-lsp` 1.70.1 + `rojo` 7.7.0).
//!
//! Added in M0 to capture real-tool behaviour for Observations 1, 4, 5, 6 and
//! Caution 8 before any fix lands; wired into `scripts/check-all.sh` as the
//! fixes land in M1..M5.
mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Client, TempProject, build};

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

fn real_project(tag: &str, extra: &str, files: &[(&str, &str)]) -> (TempProject, PathBuf) {
    let analyzer = program("luau-lsp", "MINT_SNIPPET_LUAU_LSP");
    let rojo = program("rojo", "MINT_SNIPPET_ROJO");
    let definitions = std::env::var_os("MINT_SNIPPET_DEFINITIONS").map_or_else(
        || repository().join("spikes/analyze/globalTypes.d.luau"),
        PathBuf::from,
    );
    assert!(
        definitions.is_file(),
        "FAIL: no definitions at {definitions:?}"
    );
    let project = TempProject::new(
        tag,
        &format!(
            "analyzer = {}\ndefinitions = {}\ntypeStrict = true\n{extra}",
            analyzer.display(),
            definitions.display()
        ),
        files,
    );
    (project, rojo)
}

fn check_json(root: &Path, rojo: &Path) -> (Option<i32>, Vec<Value>) {
    let mut path = vec![rojo.parent().expect("rojo parent").to_owned()];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["check", "--message-format", "json"])
        .current_dir(root)
        .env("PATH", std::env::join_paths(path).expect("join PATH"))
        .output()
        .expect("mint check runs");
    let parsed: Value = serde_json::from_slice(&output.stdout).expect("JSON output");
    let list = parsed["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .clone();
    (output.status.code(), list)
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo (red in M0 until M1)"]
fn obs1_owner_numebr_typo_reports_only_luau_typo_not_mint0102() {
    let hello = "\
className Hello

var Position: {
    x: numebr,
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
    let (project, rojo) = real_project("r15-real-obs1", "", &[("Hello.mint", hello)]);
    build(&project.0);
    let (code, diags) = check_json(&project.0, &rojo);
    assert_eq!(code, Some(1), "typo `numebr` should fail strict check");
    assert!(
        !diags.iter().any(|d| d["code"] == "MINT0102"),
        "must not emit MINT0102 on multi-line table type/literal: {diags:?}"
    );
    assert_eq!(
        diags.len(),
        1,
        "only the `numebr` typo diagnostic should be reported: {diags:?}"
    );
    assert_eq!(diags[0]["code"], "Luau.TypeError");
    assert_eq!(diags[0]["line"], 4);
    assert!(
        diags[0]["message"]
            .as_str()
            .is_some_and(|m| m.contains("numebr")),
        "diagnostic should name the `numebr` typo: {:?}",
        diags[0]
    );
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn obs4_system_with_distinct_class_name_has_no_unused_warning_while_real_unused_local_warns() {
    let combat = "\
className CombatSystem
extends System
var score: number = 0
func Add(n: number)
    local realUnused = 1
    score += n
end
";
    let near_miss = "\
className OtherSystem
extends System
func Check()
    local CombatSystem = 1
end
";
    let (project, rojo) = real_project(
        "r15-real-obs4",
        "",
        &[("CombatFile.mint", combat), ("OtherFile.mint", near_miss)],
    );
    build(&project.0);
    let (_, diags) = check_json(&project.0, &rojo);
    assert!(
        !diags.iter().any(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("CombatFile.mint"))
                && d["code"] == "Luau.LocalUnused"
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("CombatSystem"))
        }),
        "System className alias must not emit Luau.LocalUnused on CombatFile.mint line 1: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("CombatFile.mint"))
                && d["code"] == "Luau.LocalUnused"
                && d["line"] == 5
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("realUnused"))
        }),
        "a genuine unused local inside CombatFile.mint must still warn: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| {
            d["file"]
                .as_str()
                .is_some_and(|f| f.ends_with("OtherFile.mint"))
                && d["code"] == "Luau.LocalUnused"
                && d["line"] == 4
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("CombatSystem"))
        }),
        "near-miss user-written `local CombatSystem = 1` in OtherFile.mint must still warn: {diags:?}"
    );
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn obs5_cross_class_reference_with_distinct_class_name_and_subfolder_resolves_strict_types_and_hover()
 {
    let n_class = "\
className NClass
var v: number = 1
func Ping(): number
    return v
end
";
    let hero_file = "\
className Hero
var stamina: number = 100
func Sprint()
    stamina -= 10
end
";
    let caller = "\
className Caller
var ref: NClass? = nil
var leader: Hero? = nil
func Test(arg: NClass)
    local a = NClass.new()
    local ok: number = a:Ping()
    a:MisspelledPing()
    arg:BogusParamMethod()
    local h = Hero.new()
    h:Sprint()
    h:MisspelledSprint()
    print(ok)
end
";
    let (project, rojo) = real_project(
        "r15-real-obs5",
        "",
        &[
            ("x/n.mint", n_class),
            ("HeroFile.mint", hero_file),
            ("Caller.mint", caller),
        ],
    );
    build(&project.0);
    let (code, diags) = check_json(&project.0, &rojo);
    assert_eq!(code, Some(1));
    assert!(
        !diags.iter().any(|d| {
            d["message"].as_str().is_some_and(|m| {
                m.contains("Unknown global 'script'") || m.contains("Unknown type")
            })
        }),
        "cross-class references must not emit Unknown global 'script' or Unknown type: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| {
            d["line"] == 7
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("MisspelledPing"))
        }),
        "misspelled member on NClass must be caught under strict mode: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| {
            d["line"] == 8
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("BogusParamMethod"))
        }),
        "misspelled member on parameter typed as NClass must be caught under strict mode (Caution 8): {diags:?}"
    );
    assert!(
        diags.iter().any(|d| {
            d["line"] == 11
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("MisspelledSprint"))
        }),
        "misspelled member on Hero must be caught under strict mode: {diags:?}"
    );

    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "rojo": rojo.to_string_lossy(),
            "debounceMs": 20,
        }),
    );
    let caller_path = project.path("Caller.mint");
    client.open(&caller_path, caller);
    client.settle();
    let hover = client.result(
        "textDocument/hover",
        json!({
            "textDocument": {"uri": support::uri(&caller_path)},
            "position": {"line": 4, "character": 10},
        }),
    );
    let hover_text = hover["contents"]["value"].as_str().unwrap_or("");
    assert!(
        hover_text.contains("Ping") && !hover_text.contains("local a: any"),
        "hover on `local a = NClass.new()` must show real class type, got: {hover:?}"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn obs6_mint_lsp_never_emits_sourcemap_popup_on_mint_test_workspace() {
    let main_src = "className Hello\nvar x: number = 1\n";
    let (project, rojo) = real_project("Mint-Test", "", &[("Hello.mint", main_src)]);
    build(&project.0);

    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "rojo": rojo.to_string_lossy(),
            "debounceMs": 20,
        }),
    );
    let hello_path = project.path("Hello.mint");
    client.open(&hello_path, main_src);
    client.settle();

    let show_messages: Vec<String> = client
        .notifications
        .iter()
        .filter(|n| n["method"] == "window/showMessage")
        .filter_map(|n| n["params"]["message"].as_str().map(str::to_owned))
        .collect();
    assert!(
        !show_messages
            .iter()
            .any(|m| m.contains("Failed to load") || m.contains("Studio Plugin")),
        "mint lsp must never emit the external Luau extension sourcemap popup: {show_messages:?}"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn m1_real_multiline_strict_across_class_system_component_struct_interface() {
    let hit_struct = "\
struct Hit
    meta: {
        crit: boolean,
        tags: { string },
    } = {
        crit = false,
        tags = {
            \"slash\",
        },
    }
    amount: number = 10
end
";
    let damageable = "\
interface Damageable
    signal Damaged(
        info: {
            amount: number,
            crit: boolean,
        }
    )
    func Apply(
        amount: number,
        meta: {
            crit: boolean,
            tags: { string },
        }
    ): (
        boolean,
        number
    )
end
";
    let health_comp = "\
extends Component
className HealthComp

requires var maxHp: {
    base: number,
    bonus: number,
}
requires func ClampHp(
    raw: number
): number

var shield: {
    current: number,
    cap: number,
} = {
    current = 25,
    cap = 50,
}

func Absorb(
    incoming: number,
    opts: {
        pierce: boolean,
    } = {
        pierce = false,
    }
): (
    number,
    boolean
)
    if opts.pierce then
        return ClampHp(incoming), false
    end
    return ClampHp(math.max(0, incoming - shield.current)), true
end
";
    let combat_sys = "\
extends System

signal WaveChanged(
    state: {
        wave: number,
        boss: boolean,
    }
)

var state: {
    wave: number,
    boss: boolean,
} = {
    wave = 1,
    boss = false,
}

func Advance(
    step: number = 1,
    overrideBoss: boolean = false
): (
    number,
    boolean
)
    state = {
        wave = state.wave + step,
        boss = overrideBoss,
    }
    WaveChanged:Fire(state)
    return state.wave, state.boss
end
";
    let actor = "\
use HealthComp
implements Damageable

signal Damaged(
    info: {
        amount: number,
        crit: boolean,
    }
)

var maxHp: {
    base: number,
    bonus: number,
} = {
    base = 100,
    bonus = 20,
}

var hp: number = 120

func _init(
    initial: {
        hp: number,
    } = {
        hp = 120,
    }
)
    hp = initial.hp
end

func ClampHp(
    raw: number
): number
    return math.clamp(raw, 0, maxHp.base + maxHp.bonus)
end

func Apply(
    amount: number,
    meta: {
        crit: boolean,
        tags: { string },
    }
): (
    boolean,
    number
)
    local left, _ = Absorb(amount, {
        pierce = meta.crit,
    })
    hp = ClampHp(hp - left)
    local pkt = Hit.new({
        crit = meta.crit,
        tags = meta.tags,
    }, left)
    Damaged:Fire({
        amount = pkt.amount,
        crit = pkt.meta.crit,
    })
    return hp > 0, hp
end
";
    let (project, rojo) = real_project(
        "r15-m1-real-all",
        "plugins = component\n",
        &[
            ("Hit.mint", hit_struct),
            ("Damageable.mint", damageable),
            ("HealthComp.mint", health_comp),
            ("CombatSys.mint", combat_sys),
            ("Actor.mint", actor),
        ],
    );
    build(&project.0);
    let (code, diags) = check_json(&project.0, &rojo);
    assert_eq!(
        code,
        Some(0),
        "all valid multi-line constructs across struct/interface/component/System/Class must pass strict luau-lsp: {diags:?}"
    );
    assert!(
        diags.is_empty(),
        "expected zero diagnostics, got: {diags:?}"
    );
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn m1_real_misspelled_types_report_exact_line_without_generated_duplicates() {
    // Check that a misspelled type inside a multi-line struct, System, Component,
    // and Class reports ONCE on the exact .mint line (not duplicated on line 1 as `generated: true`).
    let bad_struct = "\
struct BadStruct
    cfg: {
        ok: boolean,
        broken: numebrStruct,
    } = {
        ok = true,
        broken = 1,
    }
end
";
    let (project, rojo) = real_project("r15-m1-bad-struct", "", &[("BadStruct.mint", bad_struct)]);
    build(&project.0);
    let (code, diags) = check_json(&project.0, &rojo);
    assert_eq!(code, Some(1));
    let typo_diags: Vec<&Value> = diags
        .iter()
        .filter(|d| {
            d["message"]
                .as_str()
                .is_some_and(|m| m.contains("numebrStruct"))
        })
        .collect();
    assert_eq!(
        typo_diags.len(),
        1,
        "struct multi-line typo must be reported once with zero generated epilogue duplicates: {diags:?}"
    );
    assert_eq!(typo_diags[0]["line"], 4);
    assert_eq!(typo_diags[0]["generated"], json!(false));

    let bad_sys = "\
extends System
func Check(
    opts: {
        badParam: numebrParam,
    }
): (
    boolean,
    numebrRet
)
    return true, opts.badParam
end
";
    let (project2, rojo2) = real_project("r15-m1-bad-sys", "", &[("BadSys.mint", bad_sys)]);
    build(&project2.0);
    let (code2, diags2) = check_json(&project2.0, &rojo2);
    assert_eq!(code2, Some(1));
    let param_diags: Vec<&Value> = diags2
        .iter()
        .filter(|d| {
            d["message"]
                .as_str()
                .is_some_and(|m| m.contains("numebrParam"))
        })
        .collect();
    let ret_diags: Vec<&Value> = diags2
        .iter()
        .filter(|d| {
            d["message"]
                .as_str()
                .is_some_and(|m| m.contains("numebrRet"))
        })
        .collect();
    assert_eq!(param_diags.len(), 1, "param typo reported once: {diags2:?}");
    assert_eq!(param_diags[0]["line"], 4);
    assert_eq!(param_diags[0]["generated"], json!(false));
    assert_eq!(
        ret_diags.len(),
        1,
        "type-pack return typo reported once: {diags2:?}"
    );
    assert_eq!(ret_diags[0]["line"], 8);
    assert_eq!(ret_diags[0]["generated"], json!(false));
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn m3_real_luau_diagnostics_routing_and_native_unsaved_checks() {
    let state_src = "enum State\n    Idle\n    Walk\nend\n";
    let hero_clean = "\
className Hero
var hp: number = 100
func Act()
    print(hp, State.Idle)
end
";
    let (project, rojo) = real_project(
        "r15-real-m3",
        "",
        &[("State.mint", state_src), ("Hero.mint", hero_clean)],
    );
    build(&project.0);

    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({"debounceMs": 20, "rojo": rojo.to_string_lossy()}),
    );
    let hero_path = project.path("Hero.mint");
    client.open(&hero_path, hero_clean);
    client.settle();

    // Unsaved edit with BOTH a Mint-native error (State.Sprint + self.hpp) AND a Luau type error:
    // default on-save shows Mint-native live and withholds luau-lsp until save.
    let unsaved_luau_only = "\
className Hero
var hp: number = 100
func Act()
    local bad: number = \"not-a-number\"
    print(hp, bad)
end
";
    let unsaved_mint_and_luau = "\
className Hero
var hp: number = 100
func Act()
    local bad: number = \"not-a-number\"
    print(self.hpp, State.Sprint, bad)
end
";
    client.change(&hero_path, 2, unsaved_mint_and_luau);
    client.settle();
    let dirty = client.shown(&hero_path);
    assert!(
        dirty.iter().filter(|d| d["code"] == "MINT0320").count() >= 2,
        "expected live Mint-native MINT0320 for self.hpp and State.Sprint: {dirty:#?}"
    );
    assert!(
        !dirty.iter().any(|d| d["source"] == "luau-lsp"),
        "default on-save must withhold luau-lsp diagnostics while unsaved: {dirty:#?}"
    );

    client.change(&hero_path, 3, unsaved_luau_only);
    std::thread::sleep(std::time::Duration::from_millis(250));
    client.settle();
    assert!(
        !client
            .shown(&hero_path)
            .iter()
            .any(|d| d["source"] == "luau-lsp"),
        "default on-save must keep withholding luau-lsp diagnostics before didSave: {:?}",
        client.shown(&hero_path)
    );

    std::fs::write(&hero_path, unsaved_luau_only).unwrap();
    client.save(&hero_path);
    for _ in 0..60 {
        client.settle();
        if client
            .shown(&hero_path)
            .iter()
            .any(|d| d["source"] == "luau-lsp" && d["code"] == "Luau.TypeError")
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let after_save = client.shown(&hero_path);
    assert!(
        after_save
            .iter()
            .any(|d| d["source"] == "luau-lsp" && d["code"] == "Luau.TypeError"),
        "didSave must deliver real Luau.TypeError labeled source='luau-lsp': {after_save:#?}"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn m4_real_init_mint_inheritance_components_and_self_type_strict_and_lune() {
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
    local casted = Hero.cast(v)
    if casted then
        return Hero.is(v) and casted:BasePing() == 1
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
var compRef: HealthComp? = nil
func VerifyTypes(h: Hero, c: HealthComp): boolean
    local r = RootGame.new()
    local s = SubHub.new()
    c:Heal(5)
    return h:BasePing() == 1 and r:RootOk() and s:Ready()
end
";
    let root_init = "\
className RootGame
var heroRef: Hero? = nil
func RootOk(): boolean
    local h = Hero.new()
    local r = h:SpawnRival()
    local s = SubHub.new()
    return h:CheckIs(r) and s:Ready()
end
";

    let (project, rojo) = real_project(
        "r15-real-m4-clean",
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
    build(&project.0);
    let (code, diags) = check_json(&project.0, &rojo);
    assert_eq!(
        code,
        Some(0),
        "strict check on init.mint + distinct className + inheritance + component must be clean: {diags:#?}"
    );
    assert!(
        diags.is_empty(),
        "expected zero diagnostics, got: {diags:#?}"
    );

    // Verify strict negative check: misspelled members on `Hero`, `HealthComp`, `RootGame`, and `SubHub` are caught!
    let broken_child = "\
className SubChild
func Broken(h: Hero, c: HealthComp)
    local r = RootGame.new()
    local s = SubHub.new()
    h:MisspelledHeroMethod()
    c:MisspelledCompMethod()
    r:MisspelledRootMethod()
    s:MisspelledSubMethod()
end
";
    std::fs::write(project.path("sub/child.mint"), broken_child).unwrap();
    build(&project.0);
    let (bad_code, bad_diags) = check_json(&project.0, &rojo);
    assert_eq!(bad_code, Some(1));
    for (line, needle) in [
        (5u64, "MisspelledHeroMethod"),
        (6, "MisspelledCompMethod"),
        (7, "MisspelledRootMethod"),
        (8, "MisspelledSubMethod"),
    ] {
        assert!(
            bad_diags.iter().any(|d| {
                d["line"] == line
                    && d["code"] == "Luau.TypeError"
                    && d["message"].as_str().is_some_and(|m| m.contains(needle))
            }),
            "expected strict Luau.TypeError for {needle} on line {line}, got: {bad_diags:#?}"
        );
    }

    // Restore clean `sub/child.mint` and verify Lune runtime execution if `lune` is available.
    std::fs::write(project.path("sub/child.mint"), sub_child).unwrap();
    let lune_build = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["build", "--target", "lune"])
        .current_dir(&project.0)
        .output()
        .expect("mint build --target lune");
    assert!(
        lune_build.status.success(),
        "Lune build failed: {}",
        String::from_utf8_lossy(&lune_build.stderr)
    );
    let lune = program("lune", "MINT_LUNE");
    {
        let runner = project.0.join("run_m4.luau");
        std::fs::write(
            &runner,
            "(getfenv(0) :: any).script = { GetAttribute = function() return false end }\n\
             (getfenv(0) :: any).task = require(\"@lune/task\")\n\
             local RootGame = require(\"./out/shared\")\n\
             local SubChild = require(\"./out/shared/sub/child\")\n\
             local Hero = require(\"./out/shared/x/HeroFile\")\n\
             local root = RootGame.new()\n\
             assert(root:RootOk() == true, \"root:RootOk\")\n\
             local child = SubChild.new()\n\
             local hero = Hero.new()\n\
             assert(child:VerifyTypes(hero, hero :: any) == true, \"child:VerifyTypes\")\n\
             assert(hero.hp == 105, \"component Heal\")\n\
             print(\"M4_LUNE_OK\")\n",
        )
        .unwrap();
        let run = Command::new(lune)
            .args(["run", runner.to_str().unwrap()])
            .current_dir(&project.0)
            .output()
            .expect("run lune");
        assert!(
            run.status.success() && String::from_utf8_lossy(&run.stdout).contains("M4_LUNE_OK"),
            "Lune runtime failed: stdout={}\nstderr={}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

fn run_standalone_luau_lsp(
    analyzer: &Path,
    definitions: &Path,
    workspace_dir: &Path,
    workspace_name: &str,
    config_reply: Value,
) -> Vec<String> {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let mut child = Command::new(analyzer)
        .args([
            "lsp",
            &format!("--definitions=@roblox={}", definitions.display()),
        ])
        .current_dir(workspace_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn standalone luau-lsp");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut len = None;
            loop {
                let mut line = String::new();
                if reader
                    .read_line(&mut line)
                    .ok()
                    .filter(|&n| n > 0)
                    .is_none()
                {
                    return;
                }
                let trimmed = line.trim_end();
                if trimmed.is_empty() {
                    break;
                }
                if let Some(("Content-Length", v)) = trimmed.split_once(": ") {
                    len = v.parse::<usize>().ok();
                }
            }
            let Some(n) = len else { return };
            let mut buf = vec![0u8; n];
            if reader.read_exact(&mut buf).is_err() {
                return;
            }
            if let Ok(val) = serde_json::from_slice::<Value>(&buf)
                && tx.send(val).is_err()
            {
                return;
            }
        }
    });
    let write_frame = |stdin: &mut std::process::ChildStdin, msg: &Value| {
        let s = msg.to_string();
        let _ = write!(stdin, "Content-Length: {}\r\n\r\n{s}", s.len());
        let _ = stdin.flush();
    };
    let root_uri = support::uri(workspace_dir);
    write_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": root_uri,
                "workspaceFolders": [{"uri": root_uri, "name": workspace_name}],
                "capabilities": {
                    "workspace": {"configuration": true, "workspaceFolders": true},
                    "textDocument": {"publishDiagnostics": {}}
                }
            }
        }),
    );
    let mut shown = Vec::new();
    let mut initialized_sent = false;
    let mut config_answered = false;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        // Keep waiting: luau-lsp can take several seconds to load the
        // definitions before it reports the sourcemap or diagnostics.
        let Ok(msg) = rx.recv_timeout(Duration::from_millis(1000)) else {
            continue;
        };
        if msg.get("id") == Some(&json!(1)) && !initialized_sent {
            initialized_sent = true;
            write_frame(
                &mut stdin,
                &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            );
        } else if msg.get("method") == Some(&json!("workspace/configuration")) {
            let items = msg["params"]["items"]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(1);
            let result: Vec<Value> = (0..items).map(|_| config_reply.clone()).collect();
            write_frame(
                &mut stdin,
                &json!({"jsonrpc": "2.0", "id": msg["id"], "result": result}),
            );
            let luau_file = workspace_dir.join("out/shared/Hello.luau");
            let text = std::fs::read_to_string(&luau_file).unwrap_or_default();
            write_frame(
                &mut stdin,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didOpen",
                    "params": {
                        "textDocument": {
                            "uri": support::uri(&luau_file),
                            "languageId": "luau",
                            "version": 1,
                            "text": text
                        }
                    }
                }),
            );
            config_answered = true;
        } else if msg.get("method") == Some(&json!("window/showMessage"))
            && let Some(text) = msg["params"]["message"].as_str()
        {
            shown.push(text.to_owned());
            if config_answered {
                break;
            }
        } else if msg.get("method") == Some(&json!("textDocument/publishDiagnostics"))
            && config_answered
            && msg["params"]["uri"]
                .as_str()
                .is_some_and(|u| u.ends_with("/Hello.luau"))
        {
            break;
        } else if msg.get("id").is_some() && msg.get("method").is_some() {
            write_frame(
                &mut stdin,
                &json!({"jsonrpc": "2.0", "id": msg["id"], "result": null}),
            );
        }
    }
    write_frame(
        &mut stdin,
        &json!({"jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null}),
    );
    write_frame(
        &mut stdin,
        &json!({"jsonrpc": "2.0", "method": "exit", "params": null}),
    );
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    shown
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn m5_real_mint_lsp_lifecycle_and_standalone_luau_lsp_popup_reproduction() {
    let analyzer = program("luau-lsp", "MINT_ANALYZER");
    let rojo = program("rojo", "MINT_ROJO");
    let definitions = std::env::var_os("MINT_SNIPPET_DEFINITIONS").map_or_else(
        || repository().join("spikes/analyze/globalTypes.d.luau"),
        PathBuf::from,
    );
    let parent = TempProject::empty("m5-holder");
    let mint_test_dir = parent.0.join("Mint-Test");
    std::fs::create_dir_all(mint_test_dir.join("src")).unwrap();
    std::fs::write(
        mint_test_dir.join("mint.config"),
        format!(
            "{}analyzer = {}\ndefinitions = {}\ntypeStrict = true\n",
            support::CONFIG,
            analyzer.display(),
            definitions.display()
        ),
    )
    .unwrap();
    std::fs::write(mint_test_dir.join("default.project.json"), support::PROJECT).unwrap();
    let hello_src =
        "className Hello\nvar pos: Vector3 = Vector3.zero\nfunc Act()\n    print(pos.X)\nend\n";
    let hello_path = mint_test_dir.join("src/Hello.mint");
    std::fs::write(&hello_path, hello_src).unwrap();

    // 1. Before `mint build`: `out/` does not exist yet.
    let mut client = Client::start();
    client.initialize(
        json!({"textDocument": {"completion": {"completionItem": {"snippetSupport": true}}}}),
        json!({
            "rojo": rojo.to_string_lossy(),
            "debounceMs": 20,
            "bodyCompletion": true,
        }),
    );
    client.open(&hello_path, hello_src);
    client.settle();

    // 2. Run `mint build`, then edit + save + hover + body-completion (starts BOTH luau-lsp children).
    build(&mint_test_dir);
    let edited_body = "className Hello\nvar pos: Vector3 = Vector3.zero\nfunc Act()\n    local m = pos.\n    print(pos.X)\nend\n";
    client.change(&hello_path, 2, edited_body);
    let comp = client.result(
        "textDocument/completion",
        json!({
            "textDocument": {"uri": support::uri(&hello_path)},
            "position": {"line": 3, "character": 18},
            "context": {"triggerKind": 2, "triggerCharacter": "."}
        }),
    );
    let comp_items = comp["items"]
        .as_array()
        .or_else(|| comp.as_array())
        .expect("completion items");
    assert!(
        comp_items.iter().any(|i| i["label"] == "Magnitude"),
        "expected Vector3.Magnitude from second luau-lsp child: {comp:?}"
    );

    client.change(&hello_path, 3, hello_src);
    client.save(&hello_path);
    client.settle();
    let hover = client.result(
        "textDocument/hover",
        json!({
            "textDocument": {"uri": support::uri(&hello_path)},
            "position": {"line": 3, "character": 10}
        }),
    );
    assert!(
        hover["contents"]["value"]
            .as_str()
            .unwrap_or("")
            .contains("Vector3"),
        "expected Vector3 hover from primary luau-lsp child: {hover:?}"
    );

    assert!(
        mint_test_dir.join(".mint/lsp/sourcemap.json").is_file(),
        "mint lsp must write .mint/lsp/sourcemap.json"
    );
    assert!(
        !mint_test_dir.join("sourcemap.json").exists(),
        "mint lsp must never write root sourcemap.json"
    );
    let lsp_files: Vec<String> = std::fs::read_dir(mint_test_dir.join(".mint/lsp"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !lsp_files.iter().any(|n| n.contains(".tmp.")),
        "no temp sourcemap file may remain in .mint/lsp/: {lsp_files:?}"
    );

    let mint_shown: Vec<String> = client
        .notifications
        .iter()
        .filter(|n| n["method"] == "window/showMessage")
        .filter_map(|n| n["params"]["message"].as_str().map(str::to_owned))
        .collect();
    assert!(
        !mint_shown
            .iter()
            .any(|m| m.contains("Failed to load") || m.contains("Studio Plugin")),
        "mint lsp must never emit Failed to load sourcemap popup: {mint_shown:?}"
    );
    let stderr = client.log();
    assert_eq!(client.shutdown(), 0);
    assert!(
        !stderr.contains("Failed to load") && !stderr.contains("Studio Plugin"),
        "mint lsp stderr must not report any child sourcemap load failure: {stderr}"
    );

    // 3. Positive reproduction: standalone luau-lsp started directly on `Mint-Test` with default
    // settings (what Zed's Luau extension does when a `.luau` file is opened) DOES emit the exact
    // owner-observed popup.
    let standalone_default = run_standalone_luau_lsp(
        &analyzer,
        &definitions,
        &mint_test_dir,
        "Mint-Test",
        json!({}),
    );
    assert!(
        standalone_default.iter().any(|m| {
            m == "Failed to load sourcemap.json for workspace 'Mint-Test'. You can use the Studio Plugin for DataModel info instead"
        }),
        "expected standalone luau-lsp to reproduce exact popup on Mint-Test, got: {standalone_default:?}"
    );

    // 4. Documented workaround verification: pointing standalone luau-lsp at `.mint/lsp/sourcemap.json`
    // (or disabling its sourcemap) suppresses the popup cleanly.
    let standalone_pointed = run_standalone_luau_lsp(
        &analyzer,
        &definitions,
        &mint_test_dir,
        "Mint-Test",
        json!({
            "sourcemap": {
                "enabled": true,
                "autogenerate": false,
                "sourcemapFile": ".mint/lsp/sourcemap.json"
            }
        }),
    );
    assert!(
        !standalone_pointed
            .iter()
            .any(|m| m.contains("Failed to load") || m.contains("Studio Plugin")),
        "pointing standalone luau-lsp at .mint/lsp/sourcemap.json must eliminate the popup: {standalone_pointed:?}"
    );
}
