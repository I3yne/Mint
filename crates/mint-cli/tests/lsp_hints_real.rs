//! Round 8, M4: inlay hints against the real luau-lsp. Ignored by default
//! (CI has no luau-lsp); `scripts/check-all.sh` runs it:
//!
//! ```sh
//! cargo test -p mint-cli --test lsp_hints_real -- --ignored --nocapture
//! ```
//!
//! It needs luau-lsp (`MINT_SNIPPET_LUAU_LSP`, else `tools/luau-lsp`, else
//! the one on `PATH`), the Roblox definitions (`MINT_SNIPPET_DEFINITIONS`,
//! default `spikes/analyze/globalTypes.d.luau`) and `rojo` (in `tools/` or
//! on `PATH`).
mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use support::{Client, TempProject, build, uri};

const HERO: &str = "className Hero\n\nvar position: Vector3 = Vector3.zero\nvar hp: number = 100\nvar names: {string} = {}\nsignal Died(reason: string)\n\nfunc Damage(amount: number, cause: string)\n    local left = hp - amount\n    local point = {across = 1, down = 2}\n    local other = Enemy.new()\n    local far = position.Magnitude\n    local unit = position:Dot(other.where)\n    Heal(left)\n    Heal(hp)\n    Heal(amount)\n    self:Heal(far)\n    other:Chase(position, 3)\n    Died:Fire(cause)\n    for index, name in names do\n        print(index, name)\n    end\n    for step = 1, 3 do\n        Heal(step)\n    end\n    local double = function(value)\n        return value * 2\n    end\n    local twice = double(left)\n    local clamped = math.clamp(\n        left,\n        0, 100)\n    if left <= 0 then\n        local reason = \"dead\"\n        Died:Fire(reason)\n    end\n    hp = left\nend\n\nfunc Heal(amount: number): number\n    hp += amount\n    return hp\nend\n\nstatic func Make(count: number)\n    local made = Hero.new()\n    local healed = made:Heal(count)\n    return made\nend\n\nlocal spare = math.clamp(1, 0, 2)\n";
const ENEMY: &str = "className Enemy\n\nvar speed: number = 1\nvar where: Vector3 = Vector3.zero\n\nfunc Chase(target: Vector3, times: number)\n    print(target, times)\nend\n\nstatic func Count(): number\n    return 0\nend\n";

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

/// A hint on line `line` (0-based) of `HERO`, before the first `needle` on
/// it or after it.
fn hint(line: u64, needle: &str, after: bool, label: &str) -> (u64, u64, String) {
    let content = HERO.split('\n').nth(line as usize).expect("the line");
    let at = content
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not on line {line}: {content}"));
    let end = if after { at + needle.len() } else { at };
    (
        line,
        content[..end].encode_utf16().count() as u64,
        label.to_owned(),
    )
}

fn listed(hints: &Value) -> Vec<(u64, u64, String)> {
    let mut list: Vec<(u64, u64, String)> = hints
        .as_array()
        .unwrap_or_else(|| panic!("a list of hints: {hints}"))
        .iter()
        .map(|hint| {
            (
                hint["position"]["line"].as_u64().expect("a line"),
                hint["position"]["character"].as_u64().expect("a character"),
                hint["label"].as_str().expect("a string").to_owned(),
            )
        })
        .collect();
    list.sort();
    list
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn the_real_luau_lsp_gives_hints_that_stand_in_the_source() {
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
        "hints-real",
        &format!(
            "analyzer = {}\ndefinitions = {}\n",
            analyzer.display(),
            definitions.display()
        ),
        &[("Hero.mint", HERO), ("Enemy.mint", ENEMY)],
    );
    build(&project.0);
    let mut client = Client::start();
    let hello = client.initialize(
        json!({"workspace": {"inlayHint": {"refreshSupport": true}}}),
        json!({"debounceMs": 20, "rojo": rojo.display().to_string()}),
    );
    assert_eq!(hello["capabilities"]["inlayHintProvider"], true, "{hello}");
    let hero = project.path("Hero.mint");
    client.open(&hero, HERO);
    client.settle();
    // The file type checks; its locals exist to carry hints and are unused.
    let codes = client.codes(&hero);
    assert!(
        codes.iter().all(|code| code == "Luau.LocalUnused"),
        "{:#?}",
        client.shown(&hero)
    );

    let started = std::time::Instant::now();
    let hints = client.result(
        "textDocument/inlayHint",
        json!({"textDocument": {"uri": uri(&hero)}, "range": {
            "start": {"line": 0, "character": 0}, "end": {"line": 200, "character": 0}}}),
    );
    println!(
        "{} hint(s) in {:?}",
        hints.as_array().map_or(0, Vec::len),
        started.elapsed()
    );
    for hint in hints.as_array().expect("a list") {
        println!("  {hint}");
        for key in ["textEdits", "data"] {
            assert!(hint.get(key).is_none(), "{key} is not passed on: {hint}");
        }
    }
    let mut found = listed(&hints);
    // The type luau-lsp names for the untyped parameter of a function
    // value is a generic whose letter differs from run to run.
    let value = hint(25, "(value", true, "");
    let generic = found
        .iter()
        .position(|hint| (hint.0, hint.1) == (value.0, value.1) && hint.2.len() == 3)
        .expect("a hint after `value`");
    assert!(found[generic].2.starts_with(": "), "{:?}", found[generic]);
    found.remove(generic);
    let mut wanted = vec![
        hint(7, "(amount: number, cause: string)", true, ": ()"),
        hint(8, "left", true, ": number"),
        hint(9, "point", true, ": {| across: number, down: number |}"),
        hint(10, "other", true, ": Enemy"),
        hint(11, "far", true, ": number"),
        hint(12, "unit", true, ": number"),
        hint(12, "other.where", false, "other:"),
        // `Heal(left)` is `self:Heal(left)`; `Heal(hp)` is
        // `self:Heal(self.hp)`. `Heal(amount)` has the parameter's name.
        hint(13, "left", false, "amount:"),
        hint(14, "hp", false, "amount:"),
        hint(16, "far", false, "amount:"),
        hint(17, "position", false, "target:"),
        hint(17, "3", false, "times:"),
        hint(19, "index", true, ": number"),
        hint(19, "name", true, ": string"),
        hint(23, "step", false, "amount:"),
        hint(25, "(value)", true, ": any"),
        hint(28, "twice", true, ": any"),
        hint(28, "left", false, "value:"),
        hint(29, "clamped", true, ": number"),
        // The call goes over three lines.
        hint(30, "left", false, "n:"),
        hint(31, "0", false, "min:"),
        hint(31, "100", false, "max:"),
        hint(33, "reason", true, ": string"),
        hint(45, "made", true, ": any"),
        hint(46, "healed", true, ": any"),
        // A `local` at the top level is Luau that Mint copies.
        hint(50, "spare", true, ": number"),
        hint(50, "1", false, "n:"),
        hint(50, "0", false, "min:"),
        hint(50, "2", false, "max:"),
    ];
    wanted.sort();
    assert_eq!(found, wanted);

    // A range: the rows 13 to 17 only.
    let part = client.result(
        "textDocument/inlayHint",
        json!({"textDocument": {"uri": uri(&hero)}, "range": {
            "start": {"line": 13, "character": 0}, "end": {"line": 18, "character": 0}}}),
    );
    let wanted_part: Vec<(u64, u64, String)> = wanted
        .iter()
        .filter(|hint| (13..=17).contains(&hint.0))
        .cloned()
        .collect();
    assert_eq!(listed(&part), wanted_part);
    assert_eq!(wanted_part.len(), 5);

    // An unsaved change: a new local, its hint, and the rest one line down.
    let text = HERO.replace(
        "    local left = hp - amount\n",
        "    local half = hp / 2\n    local left = hp - amount\n",
    );
    client.change(&hero, 2, &text);
    client.settle();
    let changed = client.result(
        "textDocument/inlayHint",
        json!({"textDocument": {"uri": uri(&hero)}, "range": {
            "start": {"line": 8, "character": 0}, "end": {"line": 10, "character": 0}}}),
    );
    assert_eq!(
        listed(&changed),
        vec![
            (8, 14, ": number".to_owned()),
            (9, 14, ": number".to_owned()),
        ]
    );
    let state = client.state()["projects"][0]["hints"].clone();
    println!("hints: {state}");
    assert_eq!(state["asked"], 3, "{state}");
    assert_eq!(client.shutdown(), 0, "{}", client.log());
}
