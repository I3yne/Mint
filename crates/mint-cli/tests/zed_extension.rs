//! The Zed extension (Round 7), as far as it can be tested without Zed.
//!
//! `zed/src/logic.rs` decides which command Zed runs for the language server
//! and what it says when `mint` is missing. That file has no dependencies, so
//! it is compiled into this test: its own unit tests run here on every
//! platform CI covers, and the tests below hold it to the rest of the
//! repository (the server's option keys, the manifest, the documentation,
//! and the real `mint` binary).
#[path = "../../../zed/src/logic.rs"]
mod logic;

use logic::{BinarySettings, INITIALIZATION_OPTION_KEYS, INSTALL_COMMAND, SERVER_ID};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    let full = repository().join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|error| panic!("{}: {error}", full.display()))
}

/// The keys `Options::from_json` reads, taken from the server's source.
fn keys_the_server_reads() -> Vec<String> {
    let source = include_str!("../src/lsp/server.rs");
    let start = source.find("fn from_json(").expect("Options::from_json");
    let body = &source[start..];
    let body = &body[..body.find("\n    }\n").expect("end of from_json")];
    let mut keys = Vec::new();
    let mut rest = body;
    while let Some(at) = rest.find(".get(\"") {
        rest = &rest[at + 6..];
        let end = rest.find('"').expect("closing quote");
        keys.push(rest[..end].to_owned());
    }
    keys.sort();
    keys
}

#[test]
fn the_documented_option_keys_are_the_ones_the_server_reads() {
    let mut documented: Vec<String> = INITIALIZATION_OPTION_KEYS
        .iter()
        .map(|key| (*key).to_owned())
        .collect();
    documented.sort();
    assert_eq!(keys_the_server_reads(), documented);
    let guide = read("docs/ZED.md");
    for key in INITIALIZATION_OPTION_KEYS {
        assert!(
            guide.contains(&format!("`{key}`")),
            "docs/ZED.md does not describe `{key}`"
        );
    }
}

#[test]
fn the_manifest_and_the_documentation_use_the_same_names() {
    let manifest = read("zed/extension.toml");
    assert!(
        manifest.contains(&format!("[language_servers.{SERVER_ID}]")),
        "zed/extension.toml registers a different language server id"
    );
    let guide = read("docs/ZED.md");
    assert!(
        guide.contains(INSTALL_COMMAND),
        "docs/ZED.md gives a different install command"
    );
    assert!(
        guide.contains(&format!("\"{SERVER_ID}\"")),
        "docs/ZED.md names a different settings key"
    );
    assert!(
        read("docs/LSP.md").contains(INSTALL_COMMAND)
            || read("README.md").contains(INSTALL_COMMAND)
    );
}

/// One LSP message with its header.
fn frame(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

fn next_message(input: &mut impl BufRead) -> Value {
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        assert!(
            input.read_line(&mut line).expect("read header") > 0,
            "server closed its output"
        );
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse().expect("content length");
        }
    }
    let mut body = vec![0u8; length];
    input.read_exact(&mut body).expect("read body");
    serde_json::from_slice(&body).expect("JSON body")
}

/// The command the extension builds, run against the real binary: the server
/// answers `initialize` with every documented option set, and ends cleanly.
#[test]
fn the_command_the_extension_builds_starts_the_server() {
    let built = logic::server_command(
        &BinarySettings::default(),
        Some(env!("CARGO_BIN_EXE_mint").to_owned()),
        Vec::new(),
    )
    .expect("a path was given");
    assert_eq!(built.args, vec!["lsp".to_owned()]);

    let mut child = Command::new(&built.command)
        .args(&built.args)
        .envs(built.env.iter().cloned())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the server");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));

    let options = json!({
        "debounceMs": 300, "onChange": "all", "buildOnSave": false, "luauLsp": false,
        "luauDiagnostics": "on-save", "bodyCompletion": false, "luauEngine": "internal",
        "inlayHints": false, "rojo": "rojo",
        // The server's stderr is not read here, so the trace goes nowhere.
        "trace": "stderr",
    });
    for key in INITIALIZATION_OPTION_KEYS {
        assert!(options.get(key).is_some(), "the test does not send `{key}`");
    }
    let initialize = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "processId": null, "rootUri": null, "capabilities": {}, "initializationOptions": options },
    });
    stdin
        .write_all(&frame(&initialize))
        .expect("send initialize");
    let response = loop {
        let message = next_message(&mut stdout);
        if message["id"] == 1 {
            break message;
        }
    };
    assert_eq!(
        response["result"]["serverInfo"]["name"], "mint",
        "{response}"
    );
    assert_eq!(
        response["result"]["capabilities"]["hoverProvider"], true,
        "{response}"
    );
    assert_eq!(
        response["result"]["capabilities"]["documentSymbolProvider"], true,
        "{response}"
    );

    stdin
        .write_all(&frame(
            &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        ))
        .expect("send initialized");
    stdin
        .write_all(&frame(
            &json!({"jsonrpc": "2.0", "id": 2, "method": "shutdown"}),
        ))
        .expect("send shutdown");
    loop {
        if next_message(&mut stdout)["id"] == 2 {
            break;
        }
    }
    stdin
        .write_all(&frame(&json!({"jsonrpc": "2.0", "method": "exit"})))
        .expect("send exit");
    drop(stdin);
    let status = child.wait().expect("wait for the server");
    assert_eq!(status.code(), Some(0));
}
