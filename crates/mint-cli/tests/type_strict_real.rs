//! Round 9, M1: `typeStrict = true` against the real luau-lsp. Ignored by
//! default (CI has no luau-lsp); `scripts/check-all.sh` runs it:
//!
//! ```sh
//! cargo test -p mint-cli --test type_strict_real -- --ignored --nocapture
//! ```
//!
//! It needs luau-lsp (`MINT_SNIPPET_LUAU_LSP`, else `tools/luau-lsp`, else
//! the one on `PATH`), the Roblox definitions (`MINT_SNIPPET_DEFINITIONS`,
//! default `spikes/analyze/globalTypes.d.luau`) and `rojo` (in `tools/` or
//! on `PATH`).
mod support;

use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Client, TempProject, build};

/// No mode comment: the file is nonstrict unless something says otherwise.
/// `Enemy.cast` returns `Enemy?`; line 4 uses the result unchecked.
const READER: &str = "className Reader\nfunc Read(value: any): number\n    local enemy = Enemy.cast(value)\n    return enemy.hp\nend\n";
const ENEMY: &str = "className Enemy\nvar hp: number = 1\n";
/// The same mistake in a file that says `--!nonstrict` itself.
const LOOSE: &str = "--!nonstrict\nclassName Loose\nfunc Read(value: any): number\n    local enemy = Enemy.cast(value)\n    return enemy.hp\nend\n";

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

/// A replicated server class and a strict client class that reads a replica
/// by id: unchecked on line 6, checked in `Safe`.
const REPLICATED: &str = "@server\n@replicated\nclassName Mob\n@replicated var hp: number = 100\n";
const VIEWER: &str = "--!strict\n@client\nclassName Viewer\nfunc Read(id: number): number\n    local replica = Mob.getById(id)\n    return replica.hp\nend\nfunc Safe(id: number): number\n    local replica = Mob.getById(id)\n    if replica then return replica.hp end\n    return 0\nend\n";

fn project(tag: &str, extra: &str) -> (TempProject, PathBuf) {
    project_with(
        tag,
        extra,
        &[
            ("Reader.mint", READER),
            ("Enemy.mint", ENEMY),
            ("Loose.mint", LOOSE),
        ],
    )
}

fn project_with(tag: &str, extra: &str, files: &[(&str, &str)]) -> (TempProject, PathBuf) {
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
            "analyzer = {}\ndefinitions = {}\n{extra}",
            analyzer.display(),
            definitions.display()
        ),
        files,
    );
    (project, rojo)
}

/// The `file:line:column` of every luau-lsp type error `mint check` printed.
fn check(root: &Path, rojo: &Path) -> (Option<i32>, Vec<String>) {
    let (code, list) = diagnostics(root, rojo);
    let mut found: Vec<String> = list
        .iter()
        .filter(|diagnostic| {
            // The vendored SignalPlus has known type errors that `mint check`
            // lowers to warnings (D018, D021); they are not the subject here.
            diagnostic["code"] == "Luau.TypeError" && diagnostic["severity"] == "error"
        })
        .map(place)
        .collect();
    found.sort();
    (code, found)
}

/// `File.mint:line:column message` of one diagnostic.
fn place(diagnostic: &serde_json::Value) -> String {
    format!(
        "{}:{}:{} {}",
        Path::new(diagnostic["file"].as_str().unwrap_or(""))
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        diagnostic["line"],
        diagnostic["column"],
        diagnostic["message"].as_str().unwrap_or("")
    )
}

/// Everything `mint check` reported, with its exit code.
fn diagnostics(root: &Path, rojo: &Path) -> (Option<i32>, Vec<serde_json::Value>) {
    let mut path = vec![rojo.parent().expect("a folder").to_owned()];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["check", ".", "--message-format", "json"])
        .current_dir(root)
        .env("PATH", std::env::join_paths(path).unwrap())
        .output()
        .expect("mint runs");
    let text = String::from_utf8_lossy(&output.stdout);
    let document: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|error| {
        panic!(
            "JSON ({error}): {text}\n{}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let list = document["diagnostics"]
        .as_array()
        .or_else(|| document.as_array())
        .unwrap_or_else(|| panic!("a list of diagnostics: {document}"));
    (output.status.code(), list.clone())
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn mint_check_reports_the_unchecked_cast_only_under_type_strict() {
    // Off: the file has no mode comment, luau-lsp checks it nonstrict, and
    // the unchecked use of `Enemy.cast` is not reported.
    let (off, rojo) = project("strict-real-off", "");
    let (code, found) = check(&off.0, &rojo);
    assert_eq!((code, found.len()), (Some(0), 0), "{found:#?}");
    // On: reported, at the `.mint` line and column, with luau-lsp's words.
    let (on, rojo) = project("strict-real-on", "typeStrict = true\n");
    let (code, found) = check(&on.0, &rojo);
    assert_eq!(code, Some(1), "{found:#?}");
    assert_eq!(
        found,
        vec!["Reader.mint:4:12 Value of type 'Enemy?' could be nil".to_owned()],
        "the file that says --!nonstrict keeps its own mode"
    );
}

#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn mint_lsp_reports_the_unchecked_cast_only_under_type_strict() {
    let shown = |tag: &str, extra: &str| {
        let (project, rojo) = project(tag, extra);
        build(&project.0);
        let mut client = Client::start();
        client.initialize(
            json!({}),
            json!({"debounceMs": 20, "rojo": rojo.display().to_string()}),
        );
        let reader = project.path("Reader.mint");
        client.open(&reader, READER);
        let loose = project.path("Loose.mint");
        client.open(&loose, LOOSE);
        client.settle();
        let pick = |path: &Path| -> Vec<(u64, String)> {
            client
                .shown(path)
                .iter()
                .filter(|diagnostic| diagnostic["source"] == "luau-lsp")
                .map(|diagnostic| {
                    (
                        diagnostic["range"]["start"]["line"].as_u64().unwrap(),
                        diagnostic["message"].as_str().unwrap_or("").to_owned(),
                    )
                })
                .collect()
        };
        let result = (pick(&reader), pick(&loose));
        assert_eq!(client.shutdown(), 0);
        result
    };
    let (reader, loose) = shown("strict-real-lsp-off", "");
    assert!(
        reader.is_empty() && loose.is_empty(),
        "{reader:?} {loose:?}"
    );
    let (reader, loose) = shown("strict-real-lsp-on", "typeStrict = true\n");
    assert_eq!(reader.len(), 1, "{reader:?}");
    assert_eq!(reader[0].0, 3, "line 4 of Reader.mint: {reader:?}");
    assert!(reader[0].1.contains("could be nil"), "{reader:?}");
    assert!(loose.is_empty(), "--!nonstrict in the file wins: {loose:?}");
}

/// Round 9 M0.4, row 4a: on a client `Mob.getById(id)` is `MobReplica?`, so
/// luau-lsp reports the unchecked use. Before the facade had a type the
/// result was `any` and nothing was reported.
#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn a_replica_looked_up_by_id_is_optional_on_a_client() {
    let (project, rojo) = project_with(
        "strict-real-replica",
        "plugins = replication\n",
        &[("Mob.mint", REPLICATED), ("Viewer.mint", VIEWER)],
    );
    let (code, found) = check(&project.0, &rojo);
    assert_eq!(code, Some(1), "{found:#?}");
    assert_eq!(
        found,
        vec!["Viewer.mint:6:12 Value of type 'MobReplica?' could be nil".to_owned()],
        "the checked use in `Safe` is not reported"
    );
}

/// Row 4b of the M0.4 table, on the fixture of `MINT1216`: under strict mode
/// luau-lsp reports nothing for a replicated System field read before
/// readiness (the facade types it non-optional), and Mint reports the three
/// unguarded reads.
#[test]
#[ignore = "needs luau-lsp, the Roblox definitions and rojo"]
fn luau_lsp_is_silent_on_an_early_read_and_the_mint_lint_is_not() {
    let fixture = repository().join("tests/fixtures/r9-early-read");
    let sources = std::fs::read_dir(fixture.join("src"))
        .expect("the fixture")
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read_to_string(entry.path()).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    let files = sources
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect::<Vec<_>>();
    let (project, rojo) = project_with(
        "strict-real-early",
        "plugins = replication\ntypeStrict = true\n",
        &files,
    );
    let (code, list) = diagnostics(&project.0, &rojo);
    let luau = list
        .iter()
        .filter(|d| d["code"] == "Luau.TypeError" && d["severity"] == "error")
        .map(place)
        .collect::<Vec<_>>();
    assert_eq!(luau, Vec::<String>::new());
    let mut mint = list
        .iter()
        .filter(|d| d["code"] == "MINT1216")
        .map(|d| {
            assert_eq!(d["severity"], "warning");
            assert_eq!(d["certainty"], "possible");
            assert!(d["fix"].is_null(), "{d}");
            place(d)
        })
        .collect::<Vec<_>>();
    mint.sort();
    assert_eq!(
        mint,
        [
            "Hud.mint:20:13 'ScoreBoard.names' is nil on a client until ScoreBoard is ready, although its type is '{ string }'",
            "Hud.mint:8:11 'ScoreBoard.startedAt' is nil on a client until ScoreBoard is ready, although its type is 'number'",
            "Summary.mint:3:35 'ScoreBoard.startedAt' is nil on a client until ScoreBoard is ready, although its type is 'number'",
        ]
    );
    // Warnings only: the check passes.
    assert_eq!(code, Some(0));
}
