//! End-to-end check of `luauEngine: "internal"` (Cargo feature `internal-luau`):
//! `mint lsp` type-checks generated Luau in-process and publishes diagnostics
//! that map back to the `.mint` source, without starting luau-lsp.
#![cfg(feature = "internal-luau")]

mod support;

use serde_json::json;
use support::{Client, TempProject};

#[test]
fn internal_engine_reports_luau_type_errors_without_luau_lsp() {
    const SOURCE: &str =
        "className Two\n\nvar hp: number = 1\n\nfunc Set()\n    hp = \"no\"\nend\n";
    let project = TempProject::new(
        "internal-engine",
        "definitions = defs.d.luau\n",
        &[("Two.mint", SOURCE)],
    );
    std::fs::write(
        project.0.join("defs.d.luau"),
        "declare game: any\ndeclare workspace: any\n",
    )
    .unwrap();
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({
            "luauEngine": "internal",
            "luauDiagnostics": "live",
            "debounceMs": 20,
        }),
    );
    let two = project.path("Two.mint");
    client.open(&two, SOURCE);
    client.settle();
    let shown = client.shown(&two);
    assert!(
        shown.iter().any(|diagnostic| {
            diagnostic["source"] == "luau-lsp"
                && diagnostic["code"]
                    .as_str()
                    .is_some_and(|code| code.starts_with("Luau."))
        }),
        "expected a Luau type diagnostic mapped to {two:?}: {shown:#?}\nlog:\n{}",
        client.log()
    );
    assert!(
        !client.log().contains("luau-lsp start"),
        "internal engine must not start luau-lsp:\n{}",
        client.log()
    );
    assert_eq!(client.shutdown(), 0);
}
