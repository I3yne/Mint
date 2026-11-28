//! Round 8, M3: completion and signature help inside function bodies
//! against the real luau-lsp. Ignored by default (CI has no luau-lsp); `scripts/check-all.sh`
//! runs it:
//!
//! ```sh
//! cargo test -p mint-cli --test lsp_body_real -- --ignored --nocapture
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

const HERO: &str = "className Hero\n\nvar position: Vector3 = Vector3.zero\nvar hp: number = 100\nsignal Died(reason: string)\n\nfunc Damage(amount: number)\n    local left = hp - amount\n    local point = {across = 1, down = 2}\n    hp = left\nend\n\nfunc Heal(amount: number)\n    hp += amount\nend\n";
const ENEMY: &str = "className Enemy\n\nvar speed: number = 1\n\nfunc Chase(target: Vector3)\n    print(target)\nend\n\nstatic func Count(): number\n    return 0\nend\n";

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

struct Stage {
    _project: TempProject,
    client: Client,
    hero: PathBuf,
    version: i64,
}

impl Stage {
    fn new(tag: &str) -> Self {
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
                "analyzer = {}\ndefinitions = {}\n",
                analyzer.display(),
                definitions.display()
            ),
            &[("Hero.mint", HERO), ("Enemy.mint", ENEMY)],
        );
        build(&project.0);
        let mut client = Client::start();
        client.initialize(
            json!({"textDocument": {"completion": {"completionItem": {"snippetSupport": true}}}}),
            json!({"debounceMs": 20, "rojo": rojo.display().to_string()}),
        );
        let hero = project.path("Hero.mint");
        client.open(&hero, HERO);
        client.settle();
        Self {
            _project: project,
            client,
            hero,
            version: 1,
        }
    }

    /// Put `line` before `hp = left` in `Damage` and ask at its end.
    fn ask(&mut self, line: &str) -> Value {
        let text = HERO.replace("    hp = left\n", &format!("{line}\n    hp = left\n"));
        self.version += 1;
        self.client.change(&self.hero, self.version, &text);
        self.client.result(
            "textDocument/completion",
            json!({
                "textDocument": {"uri": uri(&self.hero)},
                "position": {"line": 9, "character": line.encode_utf16().count()},
            }),
        )
    }
}

impl Stage {
    /// Put `line` before `hp = left` in `Damage` and ask for signature help
    /// where the `|` in it stands. Returns the label of the signature and
    /// the parameter the cursor is at, or `None` when nothing is shown.
    fn signature(&mut self, line: &str) -> Option<(String, String)> {
        let (before, after) = line.split_once('|').expect("a `|` marks the cursor");
        let text = HERO.replace(
            "    hp = left\n",
            &format!("{before}{after}\n    hp = left\n"),
        );
        self.version += 1;
        self.client.change(&self.hero, self.version, &text);
        let result = self.client.result(
            "textDocument/signatureHelp",
            json!({
                "textDocument": {"uri": uri(&self.hero)},
                "position": {"line": 9, "character": before.encode_utf16().count()},
            }),
        );
        if result.is_null() {
            return None;
        }
        let active = result["activeSignature"].as_u64().unwrap_or(0) as usize;
        let signature = &result["signatures"][active];
        let label = signature["label"].as_str().expect("a label").to_owned();
        let index = signature["activeParameter"]
            .as_u64()
            .or_else(|| result["activeParameter"].as_u64())
            .unwrap_or(0) as usize;
        // A parameter's label is a part of the signature's, by offsets in
        // UTF-16 units; these labels are ASCII.
        let parameter = match &signature["parameters"][index]["label"] {
            Value::Array(range) => {
                let from = range[0].as_u64().unwrap() as usize;
                let to = range[1].as_u64().unwrap() as usize;
                label[from..to].to_owned()
            }
            Value::String(text) => text.clone(),
            _ => String::new(),
        };
        Some((label, parameter))
    }
}

fn labels(result: &Value) -> Vec<String> {
    result["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| item["label"].as_str().unwrap_or("?").to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn has(found: &[String], wanted: &[&str], line: &str) {
    for label in wanted {
        assert!(
            found.iter().any(|known| known == label),
            "FAIL: after `{line}` the item `{label}` is missing: {found:?}"
        );
    }
}

fn lacks(found: &[String], unwanted: &[&str], line: &str) {
    for label in unwanted {
        assert!(
            !found.iter().any(|known| known == label),
            "FAIL: after `{line}` the item `{label}` is offered: {found:?}"
        );
    }
}

#[test]
#[ignore = "needs the real luau-lsp and rojo; scripts/check-all.sh runs it"]
fn the_real_luau_lsp_completes_members_and_names_in_a_function_body() {
    let mut stage = Stage::new("body-real");
    let started = std::time::Instant::now();
    // The first request starts luau-lsp and waits for its answer.
    let first = stage.ask("    position.");
    println!("the first answer came after {:?}", started.elapsed());
    assert_eq!(first["isIncomplete"], false, "{first:#}");
    let vector = ["X", "Y", "Z", "Magnitude", "Unit", "Dot", "Cross", "Lerp"];
    has(&labels(&first), &vector, "    position.");

    // (the line typed, what must be offered, what must not be)
    let cases: [(&str, &[&str], &[&str]); 13] = [
        // A field of the class: a Roblox type.
        ("    position.", &vector, &["hp", "Damage", "new"]),
        ("    local size = position.Mag", &vector, &[]),
        ("    if position.", &vector, &[]),
        ("    print(position.X, position.", &vector, &[]),
        // A local whose type is inferred.
        ("    point.", &["across", "down"], &["X"]),
        // A class of the project that this file does not mention anywhere
        // else: the statics, and the members of an instance.
        ("    Enemy.", &["new", "is", "cast", "Count"], &["speed"]),
        (
            "    Enemy.new():",
            &["Chase", "Destroy", "HasTag"],
            &["Count", "new"],
        ),
        (
            "    local other = Enemy.new(); other.",
            &["speed", "Chase"],
            &["Count"],
        ),
        // `self`: the class's own members, and nothing Mint generated.
        (
            "    self.",
            &["position", "hp", "Died", "Damage", "Heal"],
            &["__signals", "__creationTrace"],
        ),
        (
            "    self:",
            &["Damage", "Heal", "Destroy"],
            &["position", "hp"],
        ),
        // A global.
        ("    print(math.", &["floor", "pi", "clamp"], &[]),
        // A free name at the start of a statement: Mint's keywords and
        // members, the function's locals and parameters, globals.
        (
            "    le",
            &[
                "local", "if", "position", "hp", "Damage", "Died", "Hero", "Enemy", "left",
                "amount", "point", "print", "math", "task", "Vector3", "self",
            ],
            &[
                "__mint_Object",
                "__mint_Signal",
                "HeroInternal",
                "do",
                "end",
                "then",
                "_G",
            ],
        ),
        // A free name in a value: no statement keywords.
        (
            "    print(",
            &[
                "position", "hp", "left", "amount", "print", "math", "true", "nil", "not",
                "function",
            ],
            &["local", "if", "while", "__mint_Object"],
        ),
    ];
    for (line, wanted, unwanted) in cases {
        let asked = std::time::Instant::now();
        let result = stage.ask(line);
        let found = labels(&result);
        println!("`{line}`: {} item(s) in {:?}", found.len(), asked.elapsed());
        assert_eq!(result["isIncomplete"], false, "`{line}`");
        has(&found, wanted, line);
        lacks(&found, unwanted, line);
        for item in result["items"].as_array().unwrap() {
            // Nothing that edits another place, nothing an editor cannot run.
            assert!(
                item.get("additionalTextEdits")
                    .and_then(Value::as_array)
                    .is_none_or(Vec::is_empty),
                "`{line}`: {item}"
            );
            assert!(item.get("command").is_none(), "`{line}`: {item}");
            assert!(item.get("data").is_none(), "`{line}`: {item}");
            assert!(
                !item["label"].as_str().unwrap_or("").starts_with("__"),
                "`{line}`: {item}"
            );
            if let Some(edit) = item.get("textEdit") {
                assert_eq!(edit["range"]["start"]["line"], 9, "`{line}`: {item}");
                assert_eq!(edit["range"]["end"]["line"], 9, "`{line}`: {item}");
            }
        }
    }
    // A call is offered as a snippet when the editor takes snippets.
    let result = stage.ask("    Enemy.");
    let count = result["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == "Count")
        .unwrap();
    assert_eq!(count["insertTextFormat"], 2, "{count}");
    assert_eq!(count["insertText"], "Count()$0", "{count}");

    // Signature help, from the same process.
    // (the line with `|` for the cursor, part of the signature, the parameter)
    let calls: [(&str, &str, &str); 12] = [
        // A method of the class, called as Mint writes it.
        ("    Heal(|", "Heal(", "amount: number"),
        // With the bracket the editor closes by itself.
        ("    Heal(|)", "Heal(", "amount: number"),
        ("    self:Heal(|)", "Heal(", "amount: number"),
        // While a name, a number or a string is typed.
        ("    Heal(amo|)", "Heal(", "amount: number"),
        ("    Heal(12|)", "Heal(", "amount: number"),
        ("    Heal(1.5|)", "Heal(", "amount: number"),
        ("    Died:Fire(\"fel|\")", "Signal:Fire(", "string"),
        ("    Died:Fire(\"fel|", "Signal:Fire(", "string"),
        // The second argument.
        (
            "    local low = math.clamp(hp, |)",
            "math.clamp(",
            "min: number",
        ),
        (
            "    local low = math.clamp(hp, 0, 10|",
            "math.clamp(",
            "max: number",
        ),
        // A class of the project that this file does not mention elsewhere.
        ("    Enemy.new():Chase(|)", "Chase(", "target: Vector3"),
        // A method of a Roblox type, inside another call.
        (
            "    print(position:Dot(|))",
            "Vector3:Dot(",
            "other: Vector3",
        ),
    ];
    for (line, wanted, parameter) in calls {
        let asked = std::time::Instant::now();
        let found = stage.signature(line);
        println!("`{line}`: {found:?} in {:?}", asked.elapsed());
        let (label, active) = found.unwrap_or_else(|| panic!("FAIL: no signature for `{line}`"));
        assert!(label.contains(wanted), "`{line}`: {label}");
        assert_eq!(active, parameter, "`{line}`: {label}");
    }
    // Nothing where no call is open, and no error either.
    for line in ["    Heal(1)|", "    local low = |hp", "    hp = le|"] {
        assert_eq!(stage.signature(line), None, "`{line}`");
    }

    // One process answered all of it; the diagnostics come from the other,
    // and none of them is about text typed for completion.
    stage.client.settle();
    let body = stage.client.state()["projects"][0]["body"].clone();
    assert_eq!(body["state"], "Ready", "{body}");
    assert_eq!(body["started"], 1, "{body}");
    println!("the second luau-lsp: {body}");
    assert_eq!(stage.client.shutdown(), 0);
}
