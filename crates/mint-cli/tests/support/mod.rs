//! A scripted LSP client: it starts the real `mint lsp` process and talks to
//! it over pipes, as an editor does. The framing here is written separately
//! from the server's, so a test passes only when both agree with the protocol.
#![allow(dead_code)]
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a test waits for the server before it fails. Generous: the
/// machines that run the tests are small and sometimes busy.
pub const PATIENCE: Duration = Duration::from_secs(120);

pub const CONFIG: &str = "src = src\nout = out\nproject = default.project.json\ncache = .mint\ndefaultSide = shared\nbootstrap = false\n";
pub const PROJECT: &str = r#"{"name":"L","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A project in a fresh temporary directory, removed when dropped.
pub struct TempProject(pub PathBuf);

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl TempProject {
    /// An empty directory.
    pub fn empty(tag: &str) -> Self {
        let root = mint_core::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!(
                "mint-lsp-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    /// A project with the given `src/` files (`name` without the folder).
    pub fn new(tag: &str, extra_config: &str, files: &[(&str, &str)]) -> Self {
        let project = Self::empty(tag);
        std::fs::create_dir_all(project.0.join("src")).unwrap();
        std::fs::write(
            project.0.join("mint.config"),
            format!("{CONFIG}{extra_config}"),
        )
        .unwrap();
        std::fs::write(project.0.join("default.project.json"), PROJECT).unwrap();
        for (name, text) in files {
            project.write(name, text);
        }
        project
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join("src").join(name)
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

/// `path` as a `file:` URI, the way an editor writes it.
pub fn uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !text.starts_with('/') {
        out.push('/');
    }
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// A URI reduced to a form two spellings of one file share: percent-decoded,
/// lower-case drive letter.
pub fn key(uri: &str) -> String {
    let mut bytes = Vec::new();
    let raw = uri.as_bytes();
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'%'
            && index + 2 < raw.len()
            && uri.is_char_boundary(index + 1)
            && uri.is_char_boundary(index + 3)
            && let Ok(value) = u8::from_str_radix(&uri[index + 1..index + 3], 16)
        {
            bytes.push(value);
            index += 3;
            continue;
        }
        bytes.push(raw[index]);
        index += 1;
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let rest = text.strip_prefix("file://").unwrap_or(&text);
    let mut chars: Vec<char> = rest.chars().collect();
    // `/C:/...` is a Windows drive path.
    if chars.len() > 2 && chars[0] == '/' && chars[2] == ':' {
        chars[1] = chars[1].to_ascii_lowercase();
    }
    chars.into_iter().collect()
}

pub struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    incoming: Receiver<Result<Value, String>>,
    next_id: i64,
    /// The latest diagnostics of each file, by `key(uri)`.
    pub diagnostics: HashMap<String, Vec<Value>>,
    /// Every `publishDiagnostics` params, in order.
    pub publishes: Vec<Value>,
    /// Every other notification, in order.
    pub notifications: Vec<Value>,
    /// Requests the server sent (answered with `null`).
    pub requests: Vec<Value>,
    /// Responses nobody was waiting for (to messages sent with `send`).
    pub responses: Vec<Value>,
    pub stderr: Arc<Mutex<String>>,
}

fn read_message(input: &mut impl BufRead) -> Option<Result<Value, String>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        if !line.ends_with("\r\n") {
            return Some(Err(format!("header line without CRLF: {line:?}")));
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        match line.split_once(": ") {
            Some(("Content-Length", value)) => length = value.parse::<usize>().ok(),
            Some(_) => {}
            None => return Some(Err(format!("not a header line: {line:?}"))),
        }
    }
    let Some(length) = length else {
        return Some(Err("frame without Content-Length".to_owned()));
    };
    let mut body = vec![0; length];
    if input.read_exact(&mut body).is_err() {
        return Some(Err("stdout ended inside a frame".to_owned()));
    }
    Some(serde_json::from_slice(&body).map_err(|error| format!("frame is not JSON: {error}")))
}

impl Client {
    /// Start `mint lsp` with test hooks on and extra environment variables.
    pub fn start_with(env: &[(&str, &str)]) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mint"));
        command
            .arg("lsp")
            .env("MINT_LSP_TEST_HOOKS", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in env {
            command.env(name, value);
        }
        let mut child = command.spawn().expect("start mint lsp");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let mut stderr_pipe = child.stderr.take().unwrap();
        let (sender, incoming) = channel();
        std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            while let Some(message) = read_message(&mut input) {
                let stop = message.is_err();
                if sender.send(message).is_err() || stop {
                    return;
                }
            }
        });
        let stderr = Arc::new(Mutex::new(String::new()));
        let sink = stderr.clone();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(read) = stderr_pipe.read(&mut buffer) {
                if read == 0 {
                    return;
                }
                sink.lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buffer[..read]));
            }
        });
        Self {
            child,
            stdin,
            incoming,
            next_id: 0,
            diagnostics: HashMap::new(),
            publishes: Vec::new(),
            notifications: Vec::new(),
            requests: Vec::new(),
            responses: Vec::new(),
            stderr,
        }
    }

    pub fn start() -> Self {
        Self::start_with(&[])
    }

    /// Start and complete the handshake with default client capabilities and
    /// luau-lsp switched off.
    pub fn ready() -> Self {
        let mut client = Self::start();
        client.initialize(json!({}), json!({"luauLsp": false, "debounceMs": 20}));
        client
    }

    /// What the server has written to stderr and this side has read so far.
    ///
    /// A separate thread reads stderr, so a line the server wrote before its
    /// last answer may not be here yet. Use this to assert that something is
    /// absent, or to print; to assert that a line is present use
    /// `log_with`.
    pub fn log(&self) -> String {
        self.stderr.lock().unwrap().clone()
    }

    /// The log once it contains `needle`, or the log as it stands after five
    /// seconds without it. The caller asserts on the result.
    ///
    /// An answer on stdout and a log line on stderr travel through two pipes
    /// read by two threads; nothing orders them. Reading the log right after
    /// an answer therefore missed, now and then, a line the server had
    /// already written.
    pub fn log_with(&self, needle: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let log = self.log();
            if log.contains(needle) || Instant::now() >= deadline {
                return log;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn send_raw(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        stdin.write_all(bytes).expect("write to the server");
        stdin.flush().expect("flush to the server");
    }

    pub fn send(&mut self, message: &Value) {
        let body = serde_json::to_vec(message).unwrap();
        let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        frame.extend(body);
        self.send_raw(&frame);
    }

    pub fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// File one incoming message. Returns it when it is a response.
    fn file(&mut self, message: Value) -> Option<Value> {
        assert_eq!(
            message["jsonrpc"], "2.0",
            "every message says jsonrpc 2.0: {message}"
        );
        if message.get("method").is_none() {
            return Some(message);
        }
        if let Some(id) = message.get("id") {
            let reply = json!({"jsonrpc": "2.0", "id": id, "result": null});
            self.requests.push(message);
            self.send(&reply);
            return None;
        }
        if message["method"] == "textDocument/publishDiagnostics" {
            let params = message["params"].clone();
            let uri = params["uri"]
                .as_str()
                .expect("publishDiagnostics has a uri");
            let list = params["diagnostics"]
                .as_array()
                .expect("publishDiagnostics has a list")
                .clone();
            self.diagnostics.insert(key(uri), list);
            self.publishes.push(params);
        } else {
            self.notifications.push(message);
        }
        None
    }

    /// The next message from the server, or `None` when it closed its output.
    fn next(&mut self, deadline: Instant) -> Option<Value> {
        match self
            .incoming
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            Ok(Ok(message)) => Some(message),
            Ok(Err(problem)) => panic!(
                "the server wrote something that is not a frame: {problem}\nstderr:\n{}",
                self.log()
            ),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => {
                panic!("the server did not answer in time\nstderr:\n{}", self.log())
            }
        }
    }

    /// Wait for the response with this id; everything else is filed.
    pub fn response(&mut self, id: &Value) -> Value {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let Some(message) = self.next(deadline) else {
                panic!(
                    "the server exited before answering {id}\nstderr:\n{}",
                    self.log()
                );
            };
            if let Some(response) = self.file(message) {
                if &response["id"] == id {
                    return response;
                }
                self.responses.push(response);
            }
        }
    }

    /// Send a request and return the whole response message.
    pub fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = json!(self.next_id);
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.response(&id)
    }

    /// Send a request and return its result; an error response fails the test.
    pub fn result(&mut self, method: &str, params: Value) -> Value {
        let response = self.request(method, params);
        assert!(
            response.get("error").is_none(),
            "{method} failed: {response}\nstderr:\n{}",
            self.log()
        );
        response["result"].clone()
    }

    pub fn initialize(&mut self, capabilities: Value, options: Value) -> Value {
        let result = self.result(
            "initialize",
            json!({"processId": null, "rootUri": null, "capabilities": capabilities, "initializationOptions": options}),
        );
        self.notify("initialized", json!({}));
        result
    }

    pub fn open(&mut self, path: &Path, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri(path), "languageId": "mint", "version": 1, "text": text}}),
        );
    }

    /// Replace the whole text.
    pub fn change(&mut self, path: &Path, version: i64, text: &str) {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri(path), "version": version}, "contentChanges": [{"text": text}]}),
        );
    }

    /// Replace a range: `(line, character)` pairs, zero-based.
    pub fn edit(
        &mut self,
        path: &Path,
        version: i64,
        start: (u64, u64),
        end: (u64, u64),
        text: &str,
    ) {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri(path), "version": version}, "contentChanges": [{
                "range": {"start": {"line": start.0, "character": start.1}, "end": {"line": end.0, "character": end.1}},
                "text": text,
            }]}),
        );
    }

    pub fn save(&mut self, path: &Path) {
        self.notify(
            "textDocument/didSave",
            json!({"textDocument": {"uri": uri(path)}}),
        );
    }

    pub fn close(&mut self, path: &Path) {
        self.notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri(path)}}),
        );
    }

    /// Wait until the server has no check waiting or running. Everything it
    /// published up to then has been filed when this returns.
    pub fn settle(&mut self) {
        self.result("mint/debug/settled", Value::Null);
    }

    /// The diagnostics the editor would show for `path` now.
    pub fn shown(&self, path: &Path) -> Vec<Value> {
        self.diagnostics
            .get(&key(&uri(path)))
            .cloned()
            .unwrap_or_default()
    }

    /// `code` of each diagnostic shown for `path`.
    pub fn codes(&self, path: &Path) -> Vec<String> {
        self.shown(path)
            .iter()
            .map(|diagnostic| diagnostic["code"].as_str().unwrap_or("?").to_owned())
            .collect()
    }

    /// Every file that shows at least one diagnostic, with its codes.
    pub fn all_codes(&self) -> Vec<(String, Vec<String>)> {
        let mut all: Vec<(String, Vec<String>)> = self
            .diagnostics
            .iter()
            .filter(|(_, list)| !list.is_empty())
            .map(|(file, list)| {
                (
                    file.clone(),
                    list.iter()
                        .map(|diagnostic| diagnostic["code"].as_str().unwrap_or("?").to_owned())
                        .collect(),
                )
            })
            .collect();
        all.sort();
        all
    }

    pub fn state(&mut self) -> Value {
        self.result("mint/debug/state", Value::Null)
    }

    /// Wait for the process to end and return its exit code. Messages still
    /// in the pipe are filed.
    pub fn wait(&mut self) -> i32 {
        let deadline = Instant::now() + PATIENCE;
        while let Some(message) = self.next(deadline) {
            if let Some(response) = self.file_after_exit(message) {
                self.responses.push(response);
            }
        }
        loop {
            match self.child.try_wait().expect("wait for the server") {
                Some(status) => return status.code().unwrap_or(-1),
                None if Instant::now() > deadline => {
                    panic!("the server did not exit\nstderr:\n{}", self.log())
                }
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    /// Like `file`, but without answering server requests: the pipe may be gone.
    fn file_after_exit(&mut self, message: Value) -> Option<Value> {
        if message.get("method").is_some() && message.get("id").is_some() {
            self.requests.push(message);
            return None;
        }
        self.file(message)
    }

    /// `shutdown`, `exit`, and the exit code.
    pub fn shutdown(&mut self) -> i32 {
        let result = self.result("shutdown", Value::Null);
        assert_eq!(result, Value::Null);
        self.notify("exit", Value::Null);
        self.wait()
    }

    /// Close the server's stdin, as an editor that died would.
    pub fn hang_up(&mut self) {
        self.stdin = None;
    }

    /// The server's process id.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The stand-in luau-lsp (`crates/fake-luau-lsp`). `cargo test --workspace`
/// builds it next to `mint`. When only this package's tests were asked for
/// it may be missing or older than its source; then it is built here.
pub fn fake_luau_lsp() -> PathBuf {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BUILT
        .get_or_init(|| {
            let folder = Path::new(env!("CARGO_BIN_EXE_mint")).parent().unwrap();
            let name = format!("fake-luau-lsp{}", std::env::consts::EXE_SUFFIX);
            let path = folder.join(name);
            let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fake-luau-lsp/src/main.rs");
            let modified = |path: &Path| {
                std::fs::metadata(path)
                    .and_then(|meta| meta.modified())
                    .ok()
            };
            let fresh = match (modified(&path), modified(&source)) {
                (Some(built), Some(written)) => built >= written,
                // No source to compare with: take the program as it is.
                (Some(_), None) => true,
                (None, _) => false,
            };
            if !fresh {
                let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
                let mut command = Command::new(cargo);
                command
                    .args(["build", "--quiet", "-p", "fake-luau-lsp"])
                    .current_dir(env!("CARGO_MANIFEST_DIR"));
                if folder.file_name().is_some_and(|name| name == "release") {
                    command.arg("--release");
                }
                let built = command.status().is_ok_and(|status| status.success());
                assert!(built, "building crates/fake-luau-lsp failed");
            }
            assert!(path.is_file(), "{} is missing", path.display());
            path
        })
        .clone()
}

/// Run `mint build` in a project, so that `out/` exists.
pub fn build(root: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_mint"))
        .arg("build")
        .current_dir(root)
        .output()
        .expect("mint runs");
    assert!(
        output.status.success(),
        "mint build failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The messages the stand-in luau-lsp recorded (`FAKE_LUAU_LOG`).
pub fn fake_log(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}
