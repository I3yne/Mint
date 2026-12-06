//! Round 15C real-tool (`luau-lsp 1.70.1` + `rojo 7.7.0`) inlay-hint suite,
//! including warm-vs-cold differential verification and example-project checks.
//!
//! Marked `#[ignore]` so CI without external tools skips it; `scripts/check-all.sh`
//! invokes it explicitly with `-- --ignored`.
mod support;

use serde_json::{Value, json};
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
    let joined = std::env::join_paths(path)
        .expect("join PATH")
        .to_string_lossy()
        .into_owned();
    let config = format!(
        "analyzer = {}\ndefinitions = {}\n{extra}",
        analyzer.display(),
        definitions.display()
    );
    (TempProject::new(tag, &config, files), rojo, joined)
}

fn start_real_client(rojo: &Path, joined_path: &str, extra_opts: Value) -> Client {
    let mut client = Client::start_with(&[("PATH", joined_path)]);
    let mut opts = json!({
        "debounceMs": 20,
        "rojo": rojo.display().to_string(),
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
                "end": { "line": 5000, "character": 0 }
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

fn expected_hint(
    text: &str,
    line0: u64,
    needle: &str,
    after: bool,
    label: &str,
) -> (u64, u64, String, u64) {
    let line_text = text.split('\n').nth(line0 as usize).expect("line exists");
    let clean = line_text.strip_suffix('\r').unwrap_or(line_text);
    let idx = clean
        .find(needle)
        .unwrap_or_else(|| panic!("needle `{needle}` not found in `{clean}`"));
    let byte_pos = if after { idx + needle.len() } else { idx };
    let kind = if label.ends_with(':') { 2 } else { 1 };
    (
        line0,
        clean[..byte_pos].encode_utf16().count() as u64,
        label.to_owned(),
        kind,
    )
}

#[test]
#[ignore = "needs real luau-lsp and rojo"]
fn r15c_real_luau_lsp_end_to_end_hints_and_switches() {
    let mode_src = "enum Mode\n    Idle\n    Fast\nend\n";
    let bag_src = "\
className Bag
var slots = 8
signal Emitted(item: string)
func _init(capacity: number, label: string)
    slots = capacity
end
func Put(item: string, qty: number): boolean
    return qty > 0
end
";
    let hero_src = "\
className Hero
local TOP_ARR = {1, 2, 3}
const TOP_DICT = {b = 2, a = 1}
var nums = {10, 20, 30}
var names = {\"alpha\", \"beta\"}
var scores = {bob = 20, alice = 10}
var lookup = {[\"x-y\"] = 5}
var grid = {{1, 2}, {3, 4}}
var mode = Mode.Fast
has bag := Bag.new(4, \"canvas\") delegates Put
signal Scored(points: number, bonus: boolean)

func Configure(count: number, label: string, items: {number})
    local copy = count
end

func Act()
    local localArr = {1, 2}
    local localStr = {\"a\", \"b\"}
    Configure(3, \"ok\", { 7, 8 })
    Configure(3, \"\", {})
    Scored:Connect(function(pts, bon)
        local doubled = pts * 2
    end)
    for idx, val in localArr do
        local nextVal = val + idx
    end
end

on Scored(points, bonus)
    local earned = points
end

on Heartbeat(dt)
    local step = dt * 2
end
";

    for strict in [false, true] {
        let extra = if strict { "typeStrict = true\n" } else { "" };
        let (project, rojo, joined) = real_project(
            &format!("r15c-real-e2e-{strict}"),
            extra,
            &[
                ("Mode.mint", mode_src),
                ("Bag.mint", bag_src),
                ("Hero.mint", hero_src),
            ],
        );
        build(&project.0);

        let mut client = start_real_client(&rojo, &joined, json!({}));
        let hero_path = project.path("Hero.mint");
        client.open(&hero_path, hero_src);
        client.settle();

        let hints = all_hints(&mut client, &hero_path);
        for expected in [
            expected_hint(hero_src, 1, "TOP_ARR", true, ": {number}"),
            expected_hint(hero_src, 2, "TOP_DICT", true, ": { a: number, b: number }"),
            expected_hint(hero_src, 3, "nums", true, ": {number}"),
            expected_hint(hero_src, 4, "names", true, ": {string}"),
            expected_hint(
                hero_src,
                5,
                "scores",
                true,
                ": { alice: number, bob: number }",
            ),
            expected_hint(hero_src, 6, "lookup", true, ": { [string]: number }"),
            expected_hint(hero_src, 7, "grid", true, ": {{number}}"),
            expected_hint(hero_src, 8, "mode", true, ": Mode"),
            expected_hint(hero_src, 9, "bag", true, ": Bag"),
            expected_hint(hero_src, 9, "4", false, "capacity:"),
            expected_hint(hero_src, 9, "\"canvas\"", false, "label:"),
            expected_hint(
                hero_src,
                12,
                "(count: number, label: string, items: {number})",
                true,
                ": ()",
            ),
            expected_hint(hero_src, 16, "()", true, ": ()"),
            expected_hint(hero_src, 17, "localArr", true, ": {number}"),
            expected_hint(hero_src, 18, "localStr", true, ": {string}"),
            expected_hint(hero_src, 19, "3", false, "count:"),
            expected_hint(hero_src, 19, "\"ok\"", false, "label:"),
            expected_hint(hero_src, 19, "{ 7, 8 }", false, "items:"),
            expected_hint(hero_src, 20, "\"\"", false, "label:"),
            expected_hint(hero_src, 20, "{}", false, "items:"),
            expected_hint(hero_src, 21, "pts", true, ": number"),
            expected_hint(hero_src, 21, "bon", true, ": boolean"),
            expected_hint(hero_src, 24, "idx", true, ": number"),
            expected_hint(hero_src, 24, "val", true, ": number"),
            expected_hint(hero_src, 29, "points", true, ": number"),
            expected_hint(hero_src, 29, "bonus", true, ": boolean"),
            expected_hint(hero_src, 33, "dt", true, ": number"),
        ] {
            assert!(
                hints.contains(&expected),
                "[strict={strict}] missing expected hint {expected:?}\ngot: {hints:#?}"
            );
        }

        // Toggle parameterNames = "none" and fieldTypes = false dynamically against real luau-lsp!
        client.notify(
            "workspace/didChangeConfiguration",
            json!({
                "settings": {
                    "inlayHints": {
                        "fieldTypes": false,
                        "parameterNames": "none"
                    }
                }
            }),
        );
        client.settle();
        let filtered = all_hints(&mut client, &hero_path);
        assert!(
            !filtered.iter().any(|h| h.3 == 2),
            "[strict={strict}] parameterNames='none' must eliminate all Parameter hints: {filtered:#?}"
        );
        assert!(
            !filtered.iter().any(|h| (3..=9).contains(&h.0) && h.3 == 1),
            "[strict={strict}] fieldTypes=false must hide `var`/`has` field type hints: {filtered:#?}"
        );
        assert!(
            filtered.contains(&expected_hint(hero_src, 17, "localArr", true, ": {number}")),
            "[strict={strict}] variableTypes=true must preserve body `localArr: {{number}}`: {filtered:#?}"
        );

        assert_eq!(client.shutdown(), 0);
    }
}

#[test]
#[ignore = "needs real luau-lsp and rojo"]
fn r15c_real_warm_vs_cold_inlay_hint_differential_and_examples() {
    // 1. Multi-step warm-vs-cold differential check: edit declarations, break compilation,
    //    recover compilation, add array/dict fields and `on` handlers, and prove the warm
    //    long-lived session returns byte-for-byte identical inlay hints to a fresh cold `mint lsp`!
    let bag_src = "\
className Bag
var count = 1
func _init(capacity: number)
    count = capacity
end
";
    let v1 = "\
className PlayerState
var scores = {alice = 10}
has bag := Bag.new(4)
signal Leveled(level: number)
func Step()
    local items = {1, 2, 3}
end
on Leveled(level)
    local nextLvl = level + 1
end
";
    let v2_broken = "\
className PlayerState
var scores = {1, \"mixed\"}
has bag := Bag.new(4)
";
    let v3_recovered = "\
className PlayerState
var scores = {alice = 10, bob = 20}
var badges = {\"first\", \"second\"}
has bag := Bag.new(8)
signal Leveled(level: number, title: string)
func Step(mult: number)
    local items = {10, 20}
    Step(mult + 1)
end
on Leveled(level, title)
    local label = title
end
";

    let (warm_proj, rojo, joined) = real_project(
        "r15c-warm-diff",
        "typeStrict = true\n",
        &[("Bag.mint", bag_src), ("PlayerState.mint", v1)],
    );
    build(&warm_proj.0);
    let warm_file = warm_proj.path("PlayerState.mint");
    let mut warm = start_real_client(&rojo, &joined, json!({}));
    warm.open(&warm_file, v1);
    warm.settle();
    assert!(!all_hints(&mut warm, &warm_file).is_empty());

    // Step 2: break with mixed array -> hints empty while broken.
    warm.change(&warm_file, 2, v2_broken);
    warm.settle();
    assert!(
        all_hints(&mut warm, &warm_file).is_empty(),
        "hints must clear when project fails MINT0401"
    );

    // Step 3: recover to v3_recovered and save.
    std::fs::write(&warm_file, v3_recovered).expect("write v3");
    warm.change(&warm_file, 3, v3_recovered);
    warm.save(&warm_file);
    warm.settle();
    let warm_hints = all_hints(&mut warm, &warm_file);
    assert!(!warm_hints.is_empty());
    assert_eq!(warm.shutdown(), 0);

    // Cold server on identical v3_recovered state:
    let (cold_proj, _, _) = real_project(
        "r15c-cold-diff",
        "typeStrict = true\n",
        &[("Bag.mint", bag_src), ("PlayerState.mint", v3_recovered)],
    );
    build(&cold_proj.0);
    let cold_file = cold_proj.path("PlayerState.mint");
    let mut cold = start_real_client(&rojo, &joined, json!({}));
    cold.open(&cold_file, v3_recovered);
    cold.settle();
    let cold_hints = all_hints(&mut cold, &cold_file);
    assert_eq!(cold.shutdown(), 0);

    assert_eq!(
        warm_hints, cold_hints,
        "warm vs cold inlay hints diverged!\nwarm={warm_hints:#?}\ncold={cold_hints:#?}"
    );

    // 2. Run real inlay hints across repository example projects (`examples/combat` and `examples/arena`).
    let analyzer = program("luau-lsp", "MINT_SNIPPET_LUAU_LSP");
    let definitions = repository().join("spikes/analyze/globalTypes.d.luau");
    for example in ["combat", "arena"] {
        let src_example = repository().join("examples").join(example);
        let dst = TempProject::new(&format!("r15c-ex-{example}"), "", &[]);
        copy_dir_all(&src_example, &dst.0);
        copy_dir_all(&repository().join("plugins"), &dst.0.join("plugins"));
        let cfg_path = dst.0.join("mint.config");
        let orig_cfg = std::fs::read_to_string(&cfg_path).expect("read example mint.config");
        let mut lines: Vec<String> = orig_cfg
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                !t.starts_with("analyzer") && !t.starts_with("definitions")
            })
            .map(str::to_owned)
            .collect();
        lines.push(format!("analyzer = {}", analyzer.display()));
        lines.push(format!("definitions = {}", definitions.display()));
        std::fs::write(&cfg_path, lines.join("\n") + "\n").expect("write example mint.config");
        build(&dst.0);

        let mint_files = collect_mint_files(&dst.0.join("src"));
        assert!(
            !mint_files.is_empty(),
            "no .mint files in examples/{example}"
        );

        let mut client = start_real_client(&rojo, &joined, json!({}));
        let mut total_hints = 0usize;
        for f in &mint_files {
            let text = std::fs::read_to_string(f).expect("read .mint");
            client.open(f, &text);
        }
        client.settle();
        for f in &mint_files {
            let h = all_hints(&mut client, f);
            total_hints += h.len();
        }
        assert!(
            total_hints > 0,
            "examples/{example} produced 0 inlay hints across {} files",
            mint_files.len()
        );
        assert_eq!(client.shutdown(), 0);
    }
}

fn copy_dir_all(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).expect("mkdir");
    for entry in std::fs::read_dir(src).expect("readdir") {
        let entry = entry.expect("entry");
        let ty = entry.file_type().expect("filetype");
        let dest = dst.join(entry.file_name());
        if entry.file_name() == "out" || entry.file_name() == ".mint" {
            continue;
        }
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dest);
        } else if ty.is_file() {
            std::fs::copy(entry.path(), dest).expect("copy file");
        }
    }
}

fn collect_mint_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                out.extend(collect_mint_files(&p));
            } else if p.extension().and_then(|s| s.to_str()) == Some("mint") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

#[test]
#[ignore = "needs real luau-lsp and rojo"]
fn r15c_real_bughunt_bind_has_component_requires_and_latency() {
    let enemy_src = "\
@server
className Enemy
@replicated var hp: number = 100
";
    let bag_src = "\
className Bag
signal Emitted(item: string, count: number)
func _init(capacity: number)
end
";
    let comp_src = "\
extends Component
className BagWatcher
requires var bag: Bag
on bag.Emitted(item, count)
    local msg = item
end
";
    // `@bind(Enemy)` injects synthetic `target` into `schema.fields[0]` BEFORE `bag`!
    let view_src = "\
@client
@bind(Enemy)
className EnemyView
has bag := Bag.new(4)
on target.HpChanged(newHp, oldHp)
    local delta = newHp - oldHp
end
";

    let (proj, rojo, joined) = real_project(
        "r15c-real-bughunt",
        "plugins = replication\ntypeStrict = true\n",
        &[
            ("server/Enemy.mint", enemy_src),
            ("shared/Bag.mint", bag_src),
            ("shared/BagWatcher.mint", comp_src),
            ("client/EnemyView.mint", view_src),
        ],
    );
    build(&proj.0);

    let mut client = start_real_client(&rojo, &joined, json!({}));
    let view_path = proj.path("client/EnemyView.mint");
    let comp_path = proj.path("shared/BagWatcher.mint");

    let t_cold_start = std::time::Instant::now();
    client.open(&view_path, view_src);
    client.open(&comp_path, comp_src);
    client.settle();
    let cold_hints = all_hints(&mut client, &view_path);
    let cold_ms = t_cold_start.elapsed().as_secs_f64() * 1000.0;

    let t_warm_start = std::time::Instant::now();
    let warm_hints = all_hints(&mut client, &view_path);
    let warm_ms = t_warm_start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "r15c latency: cold(open+settle+inlayHint)={cold_ms:.2}ms, warm(inlayHint)={warm_ms:.2}ms"
    );

    assert_eq!(cold_hints, warm_hints);
    // `@bind(Enemy)` with `has bag := Bag.new(4)` must NOT lose `: Bag` due to synthetic `target` field at index 0!
    assert!(
        warm_hints.contains(&expected_hint(view_src, 3, "bag", true, ": Bag")),
        "`@bind` class with `has bag := Bag.new(4)` must emit `: Bag`: {warm_hints:#?}"
    );
    assert!(
        warm_hints.contains(&expected_hint(view_src, 3, "4", false, "capacity:")),
        "`@bind` class with `has bag := Bag.new(4)` must emit `capacity:`: {warm_hints:#?}"
    );
    assert!(
        warm_hints.contains(&expected_hint(view_src, 4, "newHp", true, ": number")),
        "`@bind` `on target.HpChanged(newHp, oldHp)` must emit `: number`: {warm_hints:#?}"
    );

    let comp_hints = all_hints(&mut client, &comp_path);
    assert!(
        comp_hints.contains(&expected_hint(comp_src, 3, "item", true, ": string")),
        "Component `requires var bag: Bag` must emit `: string` on `item`: {comp_hints:#?}"
    );
    assert!(
        comp_hints.contains(&expected_hint(comp_src, 3, "count", true, ": number")),
        "Component `requires var bag: Bag` must emit `: number` on `count`: {comp_hints:#?}"
    );

    // Dynamic `enabled: false` -> `true` roundtrip against REAL luau-lsp!
    client.notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"inlayHints": {"enabled": false}}}),
    );
    client.settle();
    assert_eq!(all_hints(&mut client, &view_path), Vec::new());

    client.notify(
        "workspace/didChangeConfiguration",
        json!({"settings": {"inlayHints": {"enabled": true}}}),
    );
    client.settle();
    assert_eq!(all_hints(&mut client, &view_path), warm_hints);

    assert_eq!(client.shutdown(), 0);
}
