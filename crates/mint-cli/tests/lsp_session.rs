//! Scripted sessions against the real `mint lsp` process (Round 6 M2): the
//! handshake, document sync, malformed input, panics, debounce and
//! cancellation. What the diagnostics say is tested in `lsp_diagnostics.rs`.
#[path = "../../mint-core/tests/support/big_project.rs"]
mod big_project;
mod support;

use serde_json::{Value, json};
use std::time::Duration;
use support::{Client, TempProject, uri};

const GOOD: &str = "className Hero\nvar hp: number = 1\nfunc Heal(amount: number): number\n    hp += amount\n    return hp\nend\n";
/// `Missing` is not a class: MINT0320 on line 3.
const BROKEN: &str = "className Hero\nvar hp: number = 1\nfunc Heal(amount: number): number\n    hp += Missing.Twice(amount)\n    return hp\nend\n";

fn code(response: &Value) -> i64 {
    response["error"]["code"].as_i64().unwrap_or(0)
}

#[test]
fn the_handshake_and_the_ways_a_session_ends() {
    let project = TempProject::new("handshake", "", &[("Hero.mint", BROKEN)]);
    let hero = project.path("Hero.mint");

    let mut client = Client::start();
    // Before `initialize`: requests are refused, notifications dropped.
    assert_eq!(
        code(&client.request("textDocument/hover", json!({}))),
        -32002
    );
    client.open(&hero, BROKEN);
    let result = client.initialize(json!({}), json!({"luauLsp": false}));
    assert_eq!(result["capabilities"]["positionEncoding"], "utf-16");
    assert_eq!(
        result["capabilities"]["textDocumentSync"]["openClose"],
        true
    );
    assert_eq!(result["capabilities"]["textDocumentSync"]["change"], 2);
    assert_eq!(result["serverInfo"]["name"], "mint");
    assert_eq!(code(&client.request("initialize", json!({}))), -32600);
    client.settle();
    assert!(
        client.publishes.is_empty(),
        "the didOpen before initialize was dropped"
    );
    // Methods the server does not know.
    assert_eq!(
        code(&client.request("textDocument/documentColor", json!({}))),
        -32601
    );
    client.notify("$/setTrace", json!({"value": "verbose"}));
    client.notify("workspace/somethingNew", json!({}));
    client.notify("$/cancelRequest", json!({"id": 99}));
    // After `shutdown`: requests are refused, `exit` ends with code 0.
    assert_eq!(client.result("shutdown", Value::Null), Value::Null);
    assert_eq!(
        code(&client.request("textDocument/hover", json!({}))),
        -32600
    );
    client.notify("exit", Value::Null);
    assert_eq!(client.wait(), 0);

    // `exit` without `shutdown` is an error exit.
    let mut client = Client::ready();
    client.notify("exit", Value::Null);
    assert_eq!(client.wait(), 1);

    // An editor that goes away without a word: the server exits by itself.
    let mut client = Client::ready();
    client.open(&hero, BROKEN);
    client.settle();
    client.hang_up();
    assert_eq!(client.wait(), 1);

    // After `shutdown`, closing the pipe is a clean end.
    let mut client = Client::ready();
    assert_eq!(client.result("shutdown", Value::Null), Value::Null);
    client.hang_up();
    assert_eq!(client.wait(), 0);

    // The client's first known encoding wins.
    let mut client = Client::start();
    let result = client.initialize(
        json!({"general": {"positionEncodings": ["utf-7", "utf-8", "utf-16"]}}),
        json!({"luauLsp": false}),
    );
    assert_eq!(result["capabilities"]["positionEncoding"], "utf-8");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn open_edit_save_close() {
    let project = TempProject::new(
        "sync",
        "",
        &[("Hero.mint", GOOD), ("Other.mint", "className Other\n")],
    );
    let hero = project.path("Hero.mint");
    let other = project.path("Other.mint");
    let mut client = Client::ready();

    // A clean file: nothing is published.
    client.open(&hero, GOOD);
    client.settle();
    assert!(client.publishes.is_empty(), "{:?}", client.publishes);

    // An incremental edit that breaks it: `hp += amount` becomes
    // `hp += Missing.Twice(amount)`. Nothing is saved.
    client.edit(&hero, 2, (3, 10), (3, 16), "Missing.Twice(amount)");
    client.settle();
    let shown = client.shown(&hero);
    assert_eq!(client.codes(&hero), ["MINT0320"], "{shown:?}");
    assert_eq!(shown[0]["severity"], 1);
    assert_eq!(shown[0]["source"], "mint");
    assert_eq!(
        shown[0]["range"],
        json!({"start": {"line": 3, "character": 10}, "end": {"line": 3, "character": 17}})
    );
    let publish = client.publishes.last().unwrap();
    assert_eq!(publish["uri"], uri(&hero), "the editor's own URI is echoed");
    assert_eq!(
        publish["version"], 2,
        "the diagnostics name the version they are for"
    );
    assert_eq!(
        std::fs::read_to_string(&hero).unwrap(),
        GOOD,
        "the file on disk is untouched"
    );

    // Two changes in one message; the second is relative to the first.
    client.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri(&hero), "version": 3}, "contentChanges": [
            {"range": {"start": {"line": 3, "character": 10}, "end": {"line": 3, "character": 17}}, "text": "Other"},
            {"range": {"start": {"line": 3, "character": 15}, "end": {"line": 3, "character": 31}}, "text": ""},
        ]}),
    );
    client.settle();
    assert_eq!(client.all_codes(), [], "fixed: the diagnostic is withdrawn");
    assert_eq!(client.publishes.last().unwrap()["diagnostics"], json!([]));
    assert_eq!(client.publishes.last().unwrap()["version"], 3);

    // A whole-text change, then a save of that text.
    client.change(&hero, 4, BROKEN);
    client.settle();
    assert_eq!(client.codes(&hero), ["MINT0320"]);
    std::fs::write(&hero, BROKEN).unwrap();
    client.save(&hero);
    client.settle();
    assert_eq!(client.codes(&hero), ["MINT0320"]);

    // The buffer of one file and the disk text of the other: open the second
    // file, break it, and close it without saving. Its disk text is fine, so
    // its diagnostic goes away while the first file's stays.
    client.open(&other, "className Other\n");
    client.change(
        &other,
        2,
        "className Other\nfunc Go()\n    Nowhere.Go()\nend\n",
    );
    client.settle();
    assert_eq!(client.codes(&other), ["MINT0320"]);
    client.close(&other);
    client.settle();
    assert_eq!(client.codes(&other), [] as [&str; 0]);
    assert_eq!(client.codes(&hero), ["MINT0320"]);

    // Closing the last document of the project clears what it showed. The
    // project stays loaded (D152) and shows nothing.
    client.close(&hero);
    client.settle();
    assert_eq!(client.all_codes(), []);
    let state = client.state();
    assert_eq!(state["documents"], 0);
    assert_eq!(state["projects"].as_array().unwrap().len(), 1);
    assert_eq!(state["projects"][0]["documents"], 0);
    assert_eq!(state["projects"][0]["published"], 0);

    // The server never wrote into the project: no `out`, no cache.
    let mut entries: Vec<String> = std::fs::read_dir(&project.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    assert_eq!(entries, ["default.project.json", "mint.config", "src"]);
    assert_eq!(client.shutdown(), 0);
    assert_eq!(client.log(), "", "a clean session logs nothing");
}

#[test]
fn malformed_messages_are_answered_and_survived() {
    let project = TempProject::new("malformed", "", &[("Hero.mint", BROKEN)]);
    let hero = project.path("Hero.mint");
    let mut client = Client::ready();

    let frame = |body: &str| format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes();
    // Not JSON.
    client.send_raw(&frame("{\"jsonrpc\": \"2.0\", "));
    // JSON, but not a message: a batch, a scalar, an object with neither a
    // method nor an id, a method that is not a string, an id that is an object.
    client.send_raw(&frame("[1, 2, 3]"));
    client.send_raw(&frame("42"));
    client.send_raw(&frame("{\"jsonrpc\": \"2.0\"}"));
    client.send_raw(&frame("{\"jsonrpc\": \"2.0\", \"id\": 7, \"method\": 12}"));
    client.send_raw(&frame(
        "{\"jsonrpc\": \"2.0\", \"id\": {}, \"method\": \"shutdown\"}",
    ));
    // No Content-Length; a Content-Length that is not a number; a header line
    // without a colon.
    client.send_raw(b"Content-Type: application/vscode-jsonrpc\r\n\r\n");
    client.send_raw(b"Content-Length: many\r\n\r\n");
    client.send_raw(b"hello\r\n\r\n");
    // A body larger than the server accepts is skipped, not stored.
    let huge = 65 * 1024 * 1024;
    client.send_raw(format!("Content-Length: {huge}\r\n\r\n").as_bytes());
    let chunk = vec![b' '; 1024 * 1024];
    for _ in 0..65 {
        client.send_raw(&chunk);
    }
    // Well-formed messages with the wrong shape inside.
    client.notify("textDocument/didOpen", json!({"textDocument": 5}));
    client.notify("textDocument/didOpen", json!([1, 2]));
    client.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": "file:///nowhere.mint"}}),
    );
    client.notify("textDocument/didChange", Value::Null);
    client.notify("textDocument/didSave", json!("x"));
    client.notify("textDocument/didClose", json!({}));
    client.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": "untitled:Untitled-1", "text": "x", "version": 1}}),
    );
    client.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": "file://%zz/%", "text": "x", "version": 1}}),
    );

    // The server is still there and still correct.
    client.open(&hero, BROKEN);
    // A change the server cannot apply (no `text`) is reported, not guessed.
    client.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri(&hero), "version": 2}, "contentChanges": [{"range": {}}]}),
    );
    // Positions far outside the text are clamped.
    client.edit(&hero, 3, (900, 900), (901, 0), "");
    client.settle();
    assert_eq!(client.codes(&hero), ["MINT0320"]);

    let errors: Vec<(Value, i64)> = client
        .responses
        .iter()
        .map(|response| (response["id"].clone(), code(response)))
        .collect();
    assert_eq!(
        errors,
        [
            (Value::Null, -32700),
            (Value::Null, -32600),
            (Value::Null, -32600),
            (Value::Null, -32600),
            (json!(7), -32600),
            (Value::Null, -32600),
            (Value::Null, -32700),
            (Value::Null, -32700),
            (Value::Null, -32700),
            (Value::Null, -32700),
        ],
        "{:#?}",
        client.responses
    );
    let log = client.log_with("larger than");
    assert!(log.contains("larger than"), "{log}");
    let log = client.log_with("cannot apply");
    assert!(log.contains("cannot apply"), "{log}");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn a_panic_in_a_handler_or_in_a_check_does_not_end_the_session() {
    let project = TempProject::new("panic", "", &[("Hero.mint", BROKEN)]);
    let hero = project.path("Hero.mint");
    let mut client = Client::ready();
    client.open(&hero, BROKEN);
    client.settle();
    assert_eq!(client.codes(&hero), ["MINT0320"]);

    // A request handler panics: the request gets an internal error.
    let response = client.request("mint/debug/panic", Value::Null);
    assert_eq!(code(&response), -32603);
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap()
            .contains("requested by mint/debug/panic"),
        "{response}"
    );
    let logged = client
        .notifications
        .iter()
        .any(|message| message["method"] == "window/logMessage" && message["params"]["type"] == 1);
    assert!(
        logged,
        "the editor's log is told: {:?}",
        client.notifications
    );

    // The compiler panics inside a check: the user is told once, what is on
    // screen stays, and the next edit is checked as usual.
    client.result("mint/debug/panicInCheck", Value::Null);
    client.settle();
    let shown: Vec<&Value> = client
        .notifications
        .iter()
        .filter(|message| message["method"] == "window/showMessage")
        .collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0]["params"]["type"], 1);
    let text = shown[0]["params"]["message"].as_str().unwrap();
    assert!(
        text.contains("internal compiler error") && text.contains("bug in Mint"),
        "{text}"
    );
    assert_eq!(
        client.codes(&hero),
        ["MINT0320"],
        "the last good answer stays"
    );

    client.result("mint/debug/panicInCheck", Value::Null);
    client.settle();
    let count = client
        .notifications
        .iter()
        .filter(|message| message["method"] == "window/showMessage")
        .count();
    assert_eq!(
        count, 1,
        "the same failure is shown once, not on every check"
    );

    client.change(&hero, 2, GOOD);
    client.settle();
    assert_eq!(client.all_codes(), []);
    let log = client.log_with("internal compiler error");
    assert!(log.contains("internal compiler error"), "{log}");
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn the_command_line_and_the_test_hooks() {
    // Anything but `--stdio` is a usage error (exit 2), on stderr.
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["lsp", "--bogus"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage: mint lsp"));

    // Without the test variable the debug methods do not exist.
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(["lsp", "--stdio"])
        .env_remove("MINT_LSP_TEST_HOOKS")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for body in [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"mint/debug/panic"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#,
        r#"{"jsonrpc":"2.0","method":"exit"}"#,
    ] {
        use std::io::Write;
        write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(r#""id":2"#) && stdout.contains("-32601"),
        "{stdout}"
    );
}

#[test]
fn rapid_edits_are_debounced_and_a_stale_check_is_cancelled() {
    let project = TempProject::empty("debounce");
    big_project::write(&project.0, 120);
    let path = project.0.join(big_project::class_path(7));
    let good = big_project::class_text(7, 1);
    let broken = good.replace("return label", "return Nope.label");

    // With a debounce, a burst of edits costs far fewer checks than edits.
    let mut client = Client::start();
    client.initialize(json!({}), json!({"luauLsp": false, "debounceMs": 60}));
    client.open(&path, &good);
    client.settle();
    let before = client.state()["projects"][0]["checksStarted"]
        .as_u64()
        .unwrap();
    for version in 0..40 {
        let text = if version % 2 == 0 { &broken } else { &good };
        client.change(&path, version + 2, text);
    }
    client.change(&path, 100, &broken);
    client.settle();
    let state = client.state();
    let started = state["projects"][0]["checksStarted"].as_u64().unwrap() - before;
    assert!(started < 41, "41 edits started {started} checks");
    assert_eq!(
        client.codes(&path),
        ["MINT0320"],
        "the answer is for the last text"
    );
    assert_eq!(client.publishes.last().unwrap()["version"], 100);
    assert_eq!(client.shutdown(), 0);

    // Without a debounce every edit starts a check at once; an edit that
    // arrives while a check runs cancels it, and its result is never shown.
    let mut client = Client::start();
    client.initialize(json!({}), json!({"luauLsp": false, "debounceMs": 0}));
    client.open(&path, &good);
    client.settle();
    for version in 0..12 {
        let text = if version % 2 == 0 { &broken } else { &good };
        client.change(&path, version + 2, text);
        std::thread::sleep(Duration::from_millis(15));
    }
    client.settle();
    let state = client.state();
    let dropped = state["projects"][0]["resultsDropped"].as_u64().unwrap();
    assert!(dropped >= 1, "no check was overtaken: {state}");
    assert_eq!(
        client.all_codes(),
        [],
        "the last text (version 13) is clean"
    );
    for publish in &client.publishes {
        let version = publish["version"].as_i64().unwrap();
        let has_error = !publish["diagnostics"].as_array().unwrap().is_empty();
        // Even versions (2, 4, …) are the broken text. A publish must agree
        // with the version it names.
        assert_eq!(has_error, version % 2 == 0 && version > 1, "{publish}");
    }
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn positions_are_in_the_negotiated_encoding() {
    // `é` is 2 bytes, 1 UTF-16 unit; `😀` is 4 bytes, 2 UTF-16 units.
    let text = "className Hero\nfunc Go(): string\n    return \"é😀\" .. Missing.Name\nend\n";
    let fixed = "className Hero\nfunc Go(): string\n    return \"é😀\" .. \"x\"\nend\n";
    for (encoding, start) in [("utf-8", 23u64), ("utf-16", 20), ("utf-32", 19)] {
        let project = TempProject::new("encoding", "", &[("Hero.mint", text)]);
        let hero = project.path("Hero.mint");
        let mut client = Client::start();
        let result = client.initialize(
            json!({"general": {"positionEncodings": [encoding]}}),
            json!({"luauLsp": false, "debounceMs": 0}),
        );
        assert_eq!(result["capabilities"]["positionEncoding"], encoding);
        client.open(&hero, text);
        client.settle();
        assert_eq!(
            client.shown(&hero)[0]["range"],
            json!({"start": {"line": 2, "character": start}, "end": {"line": 2, "character": start + 7}}),
            "{encoding}"
        );
        // An edit addressed in the same unit lands on the same text.
        client.edit(&hero, 2, (2, start), (2, start + 12), "\"x\"");
        client.settle();
        assert_eq!(client.all_codes(), [], "{encoding}");
        // And the document the server holds is the fixed text: one more
        // edit at the very end keeps it clean.
        let end = fixed.lines().count() as u64;
        client.edit(&hero, 3, (end, 0), (end, 0), "\n");
        client.settle();
        assert_eq!(client.all_codes(), [], "{encoding}");
        assert_eq!(client.shutdown(), 0);
    }
}

#[test]
fn files_outside_a_project_and_files_that_are_not_mint() {
    let loose = TempProject::empty("loose");
    let stray = loose.0.join("Stray.mint");
    std::fs::write(&stray, BROKEN).unwrap();
    let project = TempProject::new("config", "", &[("Hero.mint", GOOD)]);
    let hero = project.path("Hero.mint");
    let config = project.0.join("mint.config");
    let mut client = Client::ready();

    // A `.mint` file with no `mint.config` above it is not checked.
    client.open(&stray, BROKEN);
    client.change(&stray, 2, GOOD);
    client.save(&stray);
    client.settle();
    assert!(client.publishes.is_empty());
    let log = client.log_with("not inside a Mint project");
    assert!(log.contains("not inside a Mint project"), "{log}");
    client.close(&stray);

    // `mint.config` open in the editor: saving it re-checks the project, and
    // a problem in it is shown on it.
    client.open(&hero, GOOD);
    let original = std::fs::read_to_string(&config).unwrap();
    client.open(&config, &original);
    client.settle();
    assert_eq!(client.all_codes(), []);
    let broken = original.replace("defaultSide = shared", "defaultSide = sideways");
    client.change(&config, 2, &broken);
    client.settle();
    assert_eq!(
        client.all_codes(),
        [],
        "the configuration is read from disk, so an unsaved change does nothing"
    );
    std::fs::write(&config, &broken).unwrap();
    client.save(&config);
    client.settle();
    assert_eq!(
        client.codes(&config),
        ["MINT0001"],
        "{:?}",
        client.all_codes()
    );
    std::fs::write(&config, &original).unwrap();
    client.save(&config);
    client.settle();
    assert_eq!(client.all_codes(), []);

    // A change on disk that the editor reports (a `git checkout`, another
    // tool): the project is checked again.
    project.write(
        "Other.mint",
        "className Other\nfunc Go()\n    Nowhere.Go()\nend\n",
    );
    client.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": uri(&project.path("Other.mint")), "type": 1}]}),
    );
    client.settle();
    assert_eq!(client.codes(&project.path("Other.mint")), ["MINT0320"]);
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn two_projects_in_one_session_do_not_mix() {
    let first = TempProject::new("first", "", &[("Hero.mint", BROKEN)]);
    let second = TempProject::new(
        "second",
        "",
        &[("Hero.mint", GOOD), ("Mage.mint", "className Mage\n")],
    );
    let mut client = Client::ready();
    client.open(&first.path("Hero.mint"), BROKEN);
    client.open(&second.path("Hero.mint"), GOOD);
    client.settle();
    assert_eq!(client.codes(&first.path("Hero.mint")), ["MINT0320"]);
    assert_eq!(client.codes(&second.path("Hero.mint")), [] as [&str; 0]);
    assert_eq!(client.state()["projects"].as_array().unwrap().len(), 2);
    // Closing one project's last document leaves the other alone. The
    // closed one stays loaded and shows nothing (D152).
    client.close(&second.path("Hero.mint"));
    client.settle();
    assert_eq!(client.state()["projects"].as_array().unwrap().len(), 2);
    assert_eq!(client.codes(&first.path("Hero.mint")), ["MINT0320"]);
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn the_client_is_asked_to_watch_files_when_it_can() {
    let mut client = Client::start();
    client.initialize(
        json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": true}}}),
        json!({"luauLsp": false}),
    );
    client.state();
    assert_eq!(client.requests.len(), 1, "{:?}", client.requests);
    assert_eq!(client.requests[0]["method"], "client/registerCapability");
    assert_eq!(
        client.requests[0]["params"]["registrations"][0]["method"],
        "workspace/didChangeWatchedFiles"
    );
    assert_eq!(client.shutdown(), 0);

    let mut client = Client::ready();
    client.state();
    assert!(
        client.requests.is_empty(),
        "a client that cannot register is not asked"
    );
    assert_eq!(client.shutdown(), 0);
}
