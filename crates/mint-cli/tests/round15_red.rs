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
#[ignore = "Round 15 M0 red test for Observation 1; un-ignored in M1"]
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
