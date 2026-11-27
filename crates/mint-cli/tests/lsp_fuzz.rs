//! M6: fuzzing the server over its real pipes.
//!
//! Each run starts `mint lsp`, sends a random sequence of well-formed,
//! ill-formed and out-of-order messages, and then checks four things:
//! the process is still there, it still answers, everything it wrote was a
//! well-formed frame with one response per request, and it ends cleanly on
//! `exit`. Each run is timed.
//!
//! Runs are seeded: `MINT_FUZZ_SEED` picks the first seed, `MINT_FUZZ_RUNS`
//! the number of runs (40 by default, which the gate runs).
mod support;

use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use support::{Client, TempProject, uri};

/// A run that takes longer than this fails the test.
const RUN_BUDGET: Duration = Duration::from_secs(60);

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

const TEXTS: [&str; 9] = [
    "className Hero\n\nvar hp: number = 100\n\nfunc Damage(amount: number)\n    hp -= amount\nend\n",
    "className Hero\nvar label: string\nfunc Get(): string\n    return label\nend\n",
    "className Hero\nfunc (\n",
    "",
    "\r\n\r\r\n",
    "className Hero\nvar s: string = \"é𝄞\u{feff}\"\nfunc F()\n    local 𝄞 = 1\nend\n",
    "className Other\nextends Hero\nfunc Use()\n    Damage(1)\nend\n",
    "}}}}((((\"\"\"\n\tend end end\n",
    "className Hero\n-- only a comment",
];

fn random_text(rng: &mut Rng) -> String {
    match rng.below(12) {
        0 => "x".repeat(rng.below(200_000)),
        1 => "func A()\nend\n".repeat(rng.below(3_000)),
        2 => (0..rng.below(400))
            .map(|_| char::from_u32(rng.below(0x11_0000) as u32).unwrap_or('\u{fffd}'))
            .collect(),
        _ => (*rng.pick(&TEXTS)).to_owned(),
    }
}

fn random_position(rng: &mut Rng) -> Value {
    match rng.below(10) {
        0 => json!({"line": -1, "character": 0}),
        1 => json!({"line": u64::MAX, "character": u64::MAX}),
        2 => json!({"line": "one", "character": null}),
        3 => json!(null),
        4 => json!({"line": 1.5, "character": 2.5}),
        _ => json!({"line": rng.below(12), "character": rng.below(60)}),
    }
}

fn random_uri(rng: &mut Rng, project: &TempProject) -> Value {
    match rng.below(14) {
        0 => json!("untitled:Untitled-1"),
        1 => json!("file:///no/such/place/Thing.mint"),
        2 => json!(""),
        3 => json!(17),
        4 => json!("file://%zz%00%ff/..//\u{0}"),
        5 => json!(format!(
            "{}/../src/./Hero.mint",
            uri(&project.0.join("src"))
        )),
        6 => json!(uri(&project.0.join("mint.config"))),
        7 => json!("http://example.invalid/Hero.mint"),
        8 | 9 => json!(uri(&project.path("Other.mint"))),
        _ => json!(uri(&project.path("Hero.mint"))),
    }
}

/// A JSON value of any shape, for fields whose shape the server must not trust.
fn random_value(rng: &mut Rng, depth: usize) -> Value {
    match rng.below(if depth > 3 { 6 } else { 9 }) {
        0 => Value::Null,
        1 => json!(rng.chance(50)),
        2 => json!(rng.next() as i64),
        3 => json!(f64::from_bits(rng.next()).clamp(-1e300, 1e300)),
        4 => json!(random_text(rng).chars().take(40).collect::<String>()),
        5 => json!("textDocument/hover"),
        6 => Value::Array(
            (0..rng.below(4))
                .map(|_| random_value(rng, depth + 1))
                .collect(),
        ),
        _ => {
            let keys = [
                "uri",
                "textDocument",
                "position",
                "id",
                "method",
                "params",
                "text",
                "range",
                "version",
                "contentChanges",
            ];
            let mut map = serde_json::Map::new();
            for _ in 0..rng.below(5) {
                map.insert((*rng.pick(&keys)).to_owned(), random_value(rng, depth + 1));
            }
            Value::Object(map)
        }
    }
}

struct Run {
    client: Client,
    project: TempProject,
    next_id: i64,
    /// Requests sent with an id the server can answer, by the id's JSON text.
    asked: HashMap<String, String>,
    versions: i64,
    trace: Vec<String>,
}

impl Run {
    fn request(&mut self, method: &str, params: Value) {
        self.next_id += 1;
        let id = json!(format!("f{}", self.next_id));
        self.asked.insert(id.to_string(), method.to_owned());
        self.trace.push(format!("request {method} {id}"));
        self.client
            .send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.trace.push(format!("notify {method}"));
        self.client.notify(method, params);
    }

    fn raw(&mut self, what: &str, bytes: &[u8]) {
        self.trace
            .push(format!("raw {what} ({} bytes)", bytes.len()));
        self.client.send_raw(bytes);
    }

    fn framed(&mut self, what: &str, body: &[u8]) {
        let mut bytes = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        bytes.extend_from_slice(body);
        self.raw(what, &bytes);
    }

    fn step(&mut self, rng: &mut Rng) {
        let document = json!({"uri": random_uri(rng, &self.project)});
        match rng.below(30) {
            0 => self.request("initialize", json!({"capabilities": random_value(rng, 0), "initializationOptions": {"luauLsp": false, "debounceMs": rng.below(30)}})),
            1 => self.notify("initialized", json!({})),
            2..=5 => {
                self.versions += 1;
                let text = random_text(rng);
                self.notify(
                    "textDocument/didOpen",
                    json!({"textDocument": {"uri": document["uri"], "languageId": "mint", "version": self.versions, "text": text}}),
                );
            }
            6..=9 => {
                self.versions += 1;
                let change = if rng.chance(50) {
                    json!({"text": random_text(rng)})
                } else {
                    json!({"range": {"start": random_position(rng), "end": random_position(rng)}, "text": random_text(rng).chars().take(30).collect::<String>()})
                };
                self.notify(
                    "textDocument/didChange",
                    json!({"textDocument": {"uri": document["uri"], "version": self.versions}, "contentChanges": [change]}),
                );
            }
            10 => self.notify("textDocument/didSave", json!({"textDocument": document})),
            11 => self.notify("textDocument/didClose", json!({"textDocument": document})),
            12 | 13 => self.request("textDocument/hover", json!({"textDocument": document, "position": random_position(rng)})),
            14 | 15 => self.request("textDocument/definition", json!({"textDocument": document, "position": random_position(rng)})),
            16 if rng.chance(50) => {
                let method = *rng.pick(&["textDocument/completion", "textDocument/signatureHelp", "textDocument/inlayHint"]);
                // The first two read `position`, the third reads `range`.
                self.request(method, json!({"textDocument": document, "position": random_position(rng), "range": {"start": random_position(rng), "end": random_position(rng)}}));
            }
            16 => self.request("textDocument/documentSymbol", json!({"textDocument": document})),
            17 => {
                let method = *rng.pick(&["textDocument/completion", "textDocument/signatureHelp", "textDocument/inlayHint", "workspace/symbol", "", "$/unknown", "mint/debug/panic", "mint/debug/state", "shutdown\u{0}"]);
                let params = random_value(rng, 0);
                self.request(method, params);
            }
            18 => self.notify(
                rng.pick(&["$/cancelRequest", "$/setTrace", "workspace/didChangeConfiguration", "nonsense", "$/progress"]),
                random_value(rng, 0),
            ),
            19 => {
                // A file changed behind the editor's back.
                if rng.chance(50) {
                    let _ = std::fs::write(self.project.path("Other.mint"), random_text(rng));
                }
                self.notify(
                    "workspace/didChangeWatchedFiles",
                    json!({"changes": [{"uri": document["uri"], "type": rng.below(5)}, random_value(rng, 0)]}),
                );
            }
            // Framed correctly, but not a message.
            20 => {
                let body: Vec<u8> = (0..rng.below(300)).map(|_| rng.next() as u8).collect();
                self.framed("random bytes", &body);
            }
            21 => {
                let whole = json!({"jsonrpc": "2.0", "id": 1, "method": "textDocument/hover", "params": {}}).to_string();
                let cut = rng.below(whole.len());
                self.framed("cut JSON", &whole.as_bytes()[..cut]);
            }
            22 => {
                let value = random_value(rng, 0);
                self.framed("any JSON value", value.to_string().as_bytes());
            }
            23 => {
                let depth = 1 + rng.below(20_000);
                self.framed("deep nesting", "[".repeat(depth).as_bytes());
            }
            24 => {
                // The shape of a message with fields of the wrong type.
                let message = json!({
                    "jsonrpc": rng.pick(&[json!("2.0"), json!("1.0"), json!(2), Value::Null]),
                    "id": random_value(rng, 2),
                    "method": random_value(rng, 2),
                    "params": random_value(rng, 0),
                });
                self.framed("mistyped message", message.to_string().as_bytes());
            }
            25 => {
                // A response to a request the server never made.
                let message = json!({"jsonrpc": "2.0", "id": random_value(rng, 3), "result": random_value(rng, 0)});
                self.framed("stray response", message.to_string().as_bytes());
            }
            26 => self.framed("empty body", b""),
            // Header blocks that are wrong but end, so the stream stays in step.
            27 => {
                let header = *rng.pick(&[
                    "Content-Length: abc\r\n\r\n",
                    "Content-Length: -5\r\n\r\n",
                    "Content-Length: 99999999999999999999999999\r\n\r\n",
                    "\r\n",
                    "\n\n\n",
                    "no colon here\r\n\r\n",
                    "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n",
                    "Content-Length: 0\r\nContent-Length: 0\r\n\r\n",
                    "\u{feff}\r\n",
                ]);
                self.raw("bad header", header.as_bytes());
            }
            28 => {
                // Headers the protocol allows, in an unusual spelling.
                let body = json!({"jsonrpc": "2.0", "method": "$/setTrace", "params": {"value": "off"}}).to_string();
                let frame = format!("content-length:{}\nX-Other: 1\r\n\r\n{body}", body.len());
                self.raw("odd but valid header", frame.as_bytes());
            }
            _ => {
                if rng.chance(15) {
                    self.request("shutdown", Value::Null);
                } else {
                    let params = json!({"textDocument": document, "position": random_position(rng)});
                    self.request("textDocument/hover", params);
                }
            }
        }
    }
}

fn one_run(seed: u64) {
    let started = Instant::now();
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let project = TempProject::new(
        "fuzz",
        "",
        &[("Hero.mint", TEXTS[0]), ("Other.mint", TEXTS[6])],
    );
    let mut run = Run {
        client: Client::start(),
        project,
        next_id: 0,
        asked: HashMap::new(),
        versions: 0,
        trace: Vec::new(),
    };
    // Most sessions start the way an editor starts them; some do not.
    if rng.chance(85) {
        run.request("initialize", json!({"capabilities": {}, "initializationOptions": {"luauLsp": false, "debounceMs": rng.below(20)}}));
        run.notify("initialized", json!({}));
    }
    for _ in 0..(10 + rng.below(50)) {
        run.step(&mut rng);
    }

    // Still there, and still answering: the last request gets its answer,
    // and so does every request before it.
    run.request("mint/debug/settled", Value::Null);
    let last = json!(format!("f{}", run.next_id));
    let context = |run: &Run| {
        format!(
            "seed {seed}\ntrace:\n  {}\nstderr:\n{}",
            run.trace.join("\n  "),
            run.client.log()
        )
    };
    assert!(
        run.client.is_running(),
        "the server died\n{}",
        context(&run)
    );
    let reply = run.client.response(&last);
    assert!(
        reply.get("result").is_some() || reply["error"]["code"].is_i64(),
        "{reply}"
    );
    let mut answers: HashMap<String, usize> = HashMap::new();
    *answers.entry(last.to_string()).or_default() += 1;
    for response in &run.client.responses {
        assert!(
            response.get("result").is_some() != response.get("error").is_some(),
            "a response has a result or an error, not both: {response}\n{}",
            context(&run)
        );
        if let Some(error) = response.get("error") {
            assert!(
                error["code"].is_i64() && error["message"].is_string(),
                "{response}"
            );
        }
        *answers.entry(response["id"].to_string()).or_default() += 1;
    }
    for (id, method) in &run.asked {
        assert_eq!(
            answers.get(id).copied().unwrap_or(0),
            1,
            "{method} with id {id} got the wrong number of answers\n{}",
            context(&run)
        );
    }
    // Nothing that is not a protocol message was reported as a crash.
    assert!(
        !run.client.log().contains("panicked at")
            || run
                .trace
                .iter()
                .any(|step| step.contains("mint/debug/panic")),
        "a panic outside the test hook\n{}",
        context(&run)
    );

    run.notify("exit", Value::Null);
    let code = run.client.wait();
    assert!(
        code == 0 || code == 1,
        "exit code {code}\n{}",
        context(&run)
    );
    assert!(
        started.elapsed() < RUN_BUDGET,
        "the run took {:?}\n{}",
        started.elapsed(),
        context(&run)
    );
}

#[test]
fn random_message_sequences_never_crash_or_hang_the_server() {
    let first: u64 = std::env::var("MINT_FUZZ_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(1);
    let runs: u64 = std::env::var("MINT_FUZZ_RUNS")
        .ok()
        .and_then(|runs| runs.parse().ok())
        .unwrap_or(40);
    for seed in first..first + runs {
        one_run(seed);
    }
}

#[test]
fn input_that_ends_inside_a_message_ends_the_server_instead_of_hanging_it() {
    for cut in [
        "Content-Len",
        "Content-Length: 50\r\n",
        "Content-Length: 50\r\n\r\n{\"jsonrpc\"",
        "Content-Length: 99999999999\r\n\r\nabc",
    ] {
        let mut client = Client::start();
        client.initialize(json!({}), json!({"luauLsp": false}));
        client.send_raw(cut.as_bytes());
        client.hang_up();
        assert_eq!(client.wait(), 1, "after {cut:?}");
    }
}
