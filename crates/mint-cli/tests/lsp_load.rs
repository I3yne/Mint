//! M6: smoke tests under size. One very large file, and many open files.
//! They assert behaviour and a generous time bound; the measured figures are
//! in `tests/lsp_cost.rs` and `docs/PROGRESS.md`.
#[path = "../../mint-core/tests/support/big_project.rs"]
mod big_project;
mod support;

use serde_json::json;
use std::time::{Duration, Instant};
use support::{Client, TempProject, uri};

/// Far above what these take on a slow machine; a hang fails, a slow run does not.
const BUDGET: Duration = Duration::from_secs(90);

#[test]
fn a_very_large_file_is_checked_edited_and_outlined() {
    // 200 funcs of 30 lines: about 6,600 lines. (A class with thousands of
    // funcs is a different matter: the compiler's cost grows with the square
    // of the member count. See docs/PROGRESS.md, Round 6 M6.)
    const FUNCS: usize = 200;
    const BODY: usize = 30;
    let mut text = String::from("className Big\n\nvar total: number = 0\n\n");
    for index in 0..FUNCS {
        text.push_str(&format!("func Step{index}(amount: number): number\n"));
        for line in 0..BODY {
            text.push_str(&format!("    total += amount + {}\n", index + line));
        }
        text.push_str("    return total\nend\n\n");
    }
    let lines = text.lines().count();
    assert!(lines > 6_000 && text.len() > 150_000);
    let project = TempProject::new("load-large", "", &[("Big.mint", &text)]);
    let big = project.path("Big.mint");
    let started = Instant::now();
    let mut client = Client::start();
    client.initialize(json!({}), json!({"luauLsp": false, "debounceMs": 10}));
    client.open(&big, &text);
    client.settle();
    assert!(client.all_codes().is_empty(), "{:?}", client.all_codes());

    let symbols = client.result(
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri(&big)}}),
    );
    let children = symbols[0]["children"].as_array().unwrap();
    assert_eq!(children.len(), FUNCS + 1);
    assert_eq!(children[FUNCS]["name"], format!("Step{}", FUNCS - 1));
    let last_func = lines - (BODY + 4);
    assert_eq!(children[FUNCS]["range"]["start"]["line"], last_func);

    // An incremental edit on the last body line breaks it; the diagnostic is
    // on that line, not somewhere near the top.
    let last_body = lines as u64 - 4;
    client.edit(&big, 2, (last_body, 4), (last_body, 4), "local = ");
    client.settle();
    let shown = client.shown(&big);
    assert!(!shown.is_empty(), "the broken line is reported");
    assert!(
        shown
            .iter()
            .all(|diagnostic| diagnostic["range"]["start"]["line"] == last_body),
        "{shown:#?}"
    );
    // Typed back: clean again.
    client.edit(&big, 3, (last_body, 4), (last_body, 12), "");
    client.settle();
    assert!(client.shown(&big).is_empty(), "{:#?}", client.shown(&big));

    // Definition of a member declared 6,000 lines up.
    let found = client.result(
        "textDocument/definition",
        json!({"textDocument": {"uri": uri(&big)}, "position": {"line": last_body, "character": 6}}),
    );
    assert_eq!(found["range"]["start"], json!({"line": 2, "character": 4}));
    assert_eq!(client.shutdown(), 0);
    assert!(started.elapsed() < BUDGET, "took {:?}", started.elapsed());
}

#[test]
fn many_open_files_are_held_edited_and_let_go() {
    const CLASSES: usize = 120;
    let project = TempProject::empty("load-many");
    big_project::write(&project.0, CLASSES);
    let started = Instant::now();
    let mut client = Client::start();
    client.initialize(json!({}), json!({"luauLsp": false, "debounceMs": 10}));
    let path = |index: usize| project.0.join(big_project::class_path(index));
    for index in 0..CLASSES {
        client.open(&path(index), &big_project::class_text(index, 0));
    }
    client.settle();
    assert!(client.all_codes().is_empty(), "{:?}", client.all_codes());
    let state = client.state();
    assert_eq!(state["documents"], CLASSES);
    assert_eq!(state["projects"].as_array().unwrap().len(), 1);

    // Class 3 is renamed. Classes 4 and 30 to 39 name it; every one of
    // them is open, and every one is told.
    let broken = big_project::class_text(3, 0).replace("className C0003", "className Renamed");
    client.change(&path(3), 2, &broken);
    client.settle();
    let mut reported: Vec<usize> = (0..CLASSES)
        .filter(|index| !client.shown(&path(*index)).is_empty())
        .collect();
    reported.sort();
    let mut expected = vec![4];
    expected.extend(30..40);
    assert_eq!(reported, expected);
    // Mended: all eleven lists are withdrawn.
    client.change(&path(3), 3, &big_project::class_text(3, 1));
    client.settle();
    assert!(client.all_codes().is_empty(), "{:?}", client.all_codes());

    // Edits to many documents in one burst are one piece of work, not 120.
    let before = client.state()["projects"][0]["checksStarted"]
        .as_u64()
        .unwrap();
    for index in 0..CLASSES {
        client.change(&path(index), 10, &big_project::class_text(index, 5));
    }
    client.settle();
    let after = client.state()["projects"][0]["checksStarted"]
        .as_u64()
        .unwrap();
    assert!(
        after - before < CLASSES as u64 / 2,
        "{} checks for one burst",
        after - before
    );
    assert!(client.all_codes().is_empty());

    for index in 0..CLASSES {
        client.close(&path(index));
    }
    client.settle();
    let state = client.state();
    assert_eq!(state["documents"], 0);
    assert_eq!(
        state["projects"].as_array().unwrap().len(),
        1,
        "the project stays loaded (D152)"
    );
    assert_eq!(state["projects"][0]["published"], 0);
    assert_eq!(client.shutdown(), 0);
    assert!(started.elapsed() < BUDGET, "took {:?}", started.elapsed());
}
