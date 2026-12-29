//! M6: what the language server costs. Not a pass/fail test: it prints a
//! table and is run on demand, in a release build:
//!
//! ```text
//! cargo test --release -p mint-cli --test lsp_cost -- --ignored --nocapture
//! ```
//!
//! Every figure is measured twice: on an idle machine, and with every CPU
//! kept busy by spinning threads. The luau-lsp rows need the real program
//! (`MINT_COST_LUAU_LSP`, default `tools/luau-lsp`), its Roblox definitions
//! (`MINT_COST_DEFINITIONS`, default `spikes/analyze/globalTypes.d.luau`) and
//! Rojo (`MINT_COST_ROJO`, default `tools/rojo`); without them those rows say
//! "not run". `MINT_COST_CLASSES` sets the size of the generated project
//! (default 1000).
#[path = "../../mint-core/tests/support/big_project.rs"]
mod big_project;
mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use support::{Client, TempProject, build, uri};

/// (resident, peak resident) of a process in kB. Linux only.
fn memory_kb(pid: u32) -> Option<(u64, u64)> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let field = |name: &str| -> Option<u64> {
        status
            .lines()
            .find(|line| line.starts_with(name))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    Some((field("VmRSS:")?, field("VmHWM:")?))
}

/// The processes whose parent is `pid`. Linux only.
fn children(pid: u32) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|child| {
            std::fs::read_to_string(format!("/proc/{child}/stat"))
                .ok()
                .and_then(|stat| {
                    // `pid (name) state ppid ...`; the name may hold spaces.
                    let rest = stat.rsplit_once(')')?.1.to_owned();
                    rest.split_whitespace().nth(1)?.parse::<u32>().ok()
                })
                == Some(pid)
        })
        .collect()
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// Median and largest of a set of timings, in ms.
fn summary(mut times: Vec<Duration>) -> String {
    times.sort();
    format!(
        "median {:>7.1} ms, max {:>7.1} ms (n={})",
        ms(times[times.len() / 2]),
        ms(*times.last().unwrap()),
        times.len()
    )
}

/// Keep every CPU busy until dropped.
struct Load(Arc<AtomicBool>, Vec<std::thread::JoinHandle<()>>);

impl Load {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
        let handles = (0..threads)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    let mut x = 1u64;
                    while !stop.load(Ordering::Relaxed) {
                        for _ in 0..10_000 {
                            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                        }
                        std::hint::black_box(x);
                    }
                })
            })
            .collect();
        Self(stop, handles)
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
        for handle in self.1.drain(..) {
            let _ = handle.join();
        }
    }
}

struct Tools {
    luau: PathBuf,
    definitions: PathBuf,
    rojo: PathBuf,
}

fn tools() -> Option<Tools> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let at = |name: &str, default: &str| {
        let path = std::env::var(name).map_or_else(|_| repo.join(default), PathBuf::from);
        mint_core::paths::canonical(&path).ok()
    };
    Some(Tools {
        luau: at("MINT_COST_LUAU_LSP", "tools/luau-lsp")?,
        definitions: at("MINT_COST_DEFINITIONS", "spikes/analyze/globalTypes.d.luau")?,
        rojo: at("MINT_COST_ROJO", "tools/rojo")?,
    })
}

/// One session: open `file`, edit it `EDITS` times, hover, and report.
fn session(
    label: &str,
    file: &Path,
    edit: &dyn Fn(usize) -> String,
    broken: &str,
    hover_at: Option<Value>,
    options: Value,
    loaded: bool,
) {
    const EDITS: usize = 12;
    let _load = loaded.then(Load::start);
    let state = if loaded { "loaded" } else { "idle" };
    let started = Instant::now();
    let mut client = Client::start();
    client.initialize(json!({}), options.clone());
    let initialized = started.elapsed();
    let pid = client.pid();

    let text = std::fs::read_to_string(file).unwrap();
    let opened = Instant::now();
    client.open(file, &text);
    client.settle();
    let first = opened.elapsed();

    let mut edits = Vec::new();
    for round in 0..EDITS {
        let text = edit(round + 1);
        let sent = Instant::now();
        client.change(file, round as i64 + 2, &text);
        client.settle();
        edits.push(sent.elapsed());
    }
    // With luau-lsp: a type error is typed and then taken back. The times
    // are from the keystroke to the moment the editor shows the change.
    let mut type_error = None;
    if hover_at.is_some() {
        let sent = Instant::now();
        client.change(file, EDITS as i64 + 2, broken);
        client.settle();
        let appeared = sent.elapsed();
        assert!(
            client
                .codes(file)
                .iter()
                .any(|code| code == "Luau.TypeError"),
            "luau-lsp did not report the type error: {:?}",
            client.codes(file)
        );
        let sent = Instant::now();
        client.change(file, EDITS as i64 + 3, &edit(EDITS));
        client.settle();
        assert!(client.codes(file).is_empty(), "{:?}", client.codes(file));
        type_error = Some((appeared, sent.elapsed()));
    }
    let mut hovers = Vec::new();
    let mut unanswered = 0usize;
    if let Some(position) = &hover_at {
        // The last edit is the text luau-lsp holds. A hover that waits past
        // the server's patience (10 s) is answered with nothing; on a busy
        // machine that can be the first hover after an edit, so it is
        // counted here and the rest of the table is still measured.
        for _ in 0..EDITS {
            let sent = Instant::now();
            let hover = client.result(
                "textDocument/hover",
                json!({"textDocument": {"uri": uri(file)}, "position": position}),
            );
            let waited = sent.elapsed();
            if hover.is_null() {
                unanswered += 1;
            } else {
                hovers.push(waited);
            }
        }
        assert!(
            !hovers.is_empty(),
            "hover answered nothing {unanswered} times; no round trip was measured"
        );
    }
    let symbols = Instant::now();
    client.result(
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri(file)}}),
    );
    let symbols = symbols.elapsed();

    let own = memory_kb(pid);
    let luau: Vec<(u64, u64)> = children(pid).into_iter().filter_map(memory_kb).collect();
    println!("{label}, {state}");
    println!(
        "  start to initialize answered     {:>8.1} ms",
        ms(initialized)
    );
    println!("  open to settled (first results)  {:>8.1} ms", ms(first));
    println!("  didChange to settled             {}", summary(edits));
    if let Some((appeared, cleared)) = type_error {
        println!(
            "  type error typed to shown        {:>8.1} ms; taken back to cleared {:.1} ms",
            ms(appeared),
            ms(cleared)
        );
    }
    if !hovers.is_empty() {
        println!("  hover round trip                 {}", summary(hovers));
    }
    if unanswered > 0 {
        println!(
            "  hover answered nothing           {unanswered} of {EDITS} (no answer before the server stopped waiting)"
        );
    }
    println!("  documentSymbol                   {:>8.1} ms", ms(symbols));
    match own {
        Some((now, peak)) => println!(
            "  mint lsp memory                  {:>6.1} MB resident, {:.1} MB peak",
            now as f64 / 1024.0,
            peak as f64 / 1024.0
        ),
        None => println!("  mint lsp memory                  not measured (no /proc)"),
    }
    for (now, peak) in luau {
        println!(
            "  luau-lsp memory                  {:>6.1} MB resident, {:.1} MB peak",
            now as f64 / 1024.0,
            peak as f64 / 1024.0
        );
    }
    let diagnostics: usize = client.diagnostics.values().map(Vec::len).sum();
    println!("  diagnostics on screen            {diagnostics}");
    assert_eq!(client.shutdown(), 0);
}

fn project(
    label: &str,
    file: &Path,
    edit: &dyn Fn(usize) -> String,
    broken: &str,
    hover_at: Value,
    tools: Option<&Tools>,
) {
    for loaded in [false, true] {
        session(
            &format!("{label}: Mint only, debounce 0"),
            file,
            edit,
            broken,
            None,
            json!({"luauLsp": false, "debounceMs": 0}),
            loaded,
        );
    }
    session(
        &format!("{label}: Mint only, default debounce (150 ms)"),
        file,
        edit,
        broken,
        None,
        json!({"luauLsp": false}),
        false,
    );
    match tools {
        Some(tools) => {
            for loaded in [false, true] {
                session(
                    &format!("{label}: with luau-lsp, debounce 0"),
                    file,
                    edit,
                    broken,
                    Some(hover_at.clone()),
                    json!({
                        "debounceMs": 0,
                        "luauDiagnostics": "live",
                        "rojo": tools.rojo.display().to_string()
                    }),
                    loaded,
                );
            }
        }
        None => println!(
            "{label}: with luau-lsp: not run (luau-lsp, its definitions or Rojo not found)"
        ),
    }
    println!();
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let name = entry.file_name();
        if matches!(name.to_str(), Some("out" | ".mint")) {
            continue;
        }
        let target = to.join(&name);
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Point a project's `mint.config` at the tools by absolute path.
fn configure(root: &Path, tools: Option<&Tools>) {
    let config = std::fs::read_to_string(root.join("mint.config")).unwrap();
    let mut kept: Vec<&str> = config
        .lines()
        .filter(|line| !line.starts_with("analyzer") && !line.starts_with("definitions"))
        .collect();
    let extra = tools.map(|tools| {
        format!(
            "analyzer = {}\ndefinitions = {}",
            tools.luau.display(),
            tools.definitions.display()
        )
    });
    if let Some(extra) = &extra {
        kept.push(extra);
    }
    std::fs::write(root.join("mint.config"), kept.join("\n") + "\n").unwrap();
}

#[test]
#[ignore = "a measurement, run on demand"]
fn language_server_cost() {
    let tools = tools();
    println!(
        "CPUs: {}; luau-lsp: {}",
        std::thread::available_parallelism().map_or(0, |n| n.get()),
        tools.as_ref().map_or("not found".to_owned(), |tools| tools
            .luau
            .display()
            .to_string())
    );

    // examples/arena, copied so that nothing is written into the repository.
    let arena = TempProject::empty("cost-arena");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/arena"),
        &arena.0,
    );
    configure(&arena.0, tools.as_ref());
    build(&arena.0);
    let enemy = arena.0.join("src/Enemy.mint");
    let text = std::fs::read_to_string(&enemy).unwrap();
    let line = text
        .lines()
        .position(|line| line.contains("hp = value"))
        .expect("Enemy.SetHp");
    let edit = |round: usize| {
        text.replace(
            "    hp = value\n",
            &format!("    hp = value + {round} - {round}\n"),
        )
    };
    project(
        "examples/arena (30 classes)",
        &enemy,
        &edit,
        &text.replace("    hp = value\n", "    hp = value .. \"\"\n"),
        json!({"line": line, "character": 9}),
        tools.as_ref(),
    );

    let classes: usize = std::env::var("MINT_COST_CLASSES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1000);
    let big = TempProject::empty("cost-big");
    big_project::write(&big.0, classes);
    configure(&big.0, tools.as_ref());
    build(&big.0);
    let index = classes / 2;
    let file = big.0.join(big_project::class_path(index));
    let edit = |round: usize| big_project::class_text(index, round);
    let text = big_project::class_text(index, 0);
    let line = text
        .lines()
        .position(|line| line.contains("sum += value"))
        .expect("Total");
    project(
        &format!("generated ({classes} classes)"),
        &file,
        &edit,
        &text.replace("    return sum\n", "    return label\n"),
        json!({"line": line, "character": 9}),
        tools.as_ref(),
    );

    // Many documents open at once: the cost of holding them, and of an edit.
    let many = classes.min(200);
    let mut client = Client::start();
    client.initialize(json!({}), json!({"luauLsp": false, "debounceMs": 0}));
    let opened = Instant::now();
    for index in 0..many {
        let path = big.0.join(big_project::class_path(index));
        client.open(&path, &big_project::class_text(index, 0));
    }
    client.settle();
    let opened = opened.elapsed();
    let sent = Instant::now();
    client.change(
        &big.0.join(big_project::class_path(0)),
        2,
        &big_project::class_text(0, 7),
    );
    client.settle();
    let edited = sent.elapsed();
    let memory = memory_kb(client.pid());
    println!("generated ({classes} classes), {many} documents open, Mint only, idle");
    println!("  open all to settled              {:>8.1} ms", ms(opened));
    println!("  didChange to settled             {:>8.1} ms", ms(edited));
    if let Some((now, peak)) = memory {
        println!(
            "  mint lsp memory                  {:>6.1} MB resident, {:.1} MB peak",
            now as f64 / 1024.0,
            peak as f64 / 1024.0
        );
    }
    assert_eq!(client.shutdown(), 0);
}
