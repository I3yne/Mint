//! Cost of a `Session` check, printed as a table. Not a pass/fail test: it is
//! ignored by default and run on demand, on an idle and on a loaded machine:
//!
//! ```text
//! cargo test --release -p mint-core --test session_cost -- --ignored --nocapture
//! ```
//!
//! `MINT_COST_CLASSES` sets the size of the generated project (default 1000).
//! `MINT_COST_PROJECT` measures an existing project instead; the edit is then
//! applied to `MINT_COST_FILE` (relative to the project).
#[path = "support/big_project.rs"]
mod big_project;

use mint_core::build::{BuildTarget, Session};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn resident_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn measure(session: &mut Session, label: &str) {
    let started = Instant::now();
    let check = session.check(None).ok().expect("not cancelled");
    let total = started.elapsed();
    let stages: Vec<String> = check
        .stages
        .iter()
        .filter(|(_, time)| time.as_micros() >= 500)
        .map(|(name, time)| format!("{name} {:.1}", time.as_secs_f64() * 1000.0))
        .collect();
    println!(
        "{label:<44} {:>8.1} ms  compiled {:>4} reused {:>4} diagnostics {:>3} rss {:>7} kB  [{}]",
        total.as_secs_f64() * 1000.0,
        check.compiled,
        check.reused,
        check.diagnostics.len(),
        resident_kb().unwrap_or(0),
        stages.join(", ")
    );
}

#[test]
#[ignore = "a measurement, run on demand"]
fn session_check_cost() {
    let (root, file, edited, broken): (PathBuf, PathBuf, String, String) =
        match std::env::var("MINT_COST_PROJECT") {
            Ok(project) => {
                let root = mint_core::paths::canonical(Path::new(&project)).unwrap();
                let file = root.join(std::env::var("MINT_COST_FILE").expect("MINT_COST_FILE"));
                let text = mint_core::paths::read_text(&file).unwrap();
                (
                    root,
                    file,
                    format!("{text}\n-- edited\n"),
                    format!("{text}\nfunc Broken(\n"),
                )
            }
            Err(_) => {
                let classes: usize = std::env::var("MINT_COST_CLASSES")
                    .ok()
                    .and_then(|text| text.parse().ok())
                    .unwrap_or(1000);
                let root = mint_core::paths::canonical(&std::env::temp_dir())
                    .unwrap()
                    .join(format!("mint-cost-{}-{classes}", std::process::id()));
                big_project::write(&root, classes);
                let at = classes / 2;
                (
                    root.clone(),
                    root.join(big_project::class_path(at)),
                    big_project::class_text(at, 7),
                    format!("{}\nfunc Broken(\n", big_project::class_text(at, 0)),
                )
            }
        };
    println!("project {}", root.display());
    println!("rss before {:?} kB", resident_kb());
    let mut session = Session::new(&root, BuildTarget::Roblox, None);
    measure(&mut session, "first check (nothing remembered)");
    measure(&mut session, "second check (nothing changed)");
    session.set_overlay(&file, &edited);
    measure(&mut session, "one body edited in an unsaved buffer");
    measure(&mut session, "same buffer again");
    session.set_overlay(&file, &broken);
    measure(&mut session, "the buffer has a syntax error");
    session.clear_overlay(&file);
    measure(&mut session, "buffer closed (back to the file on disk)");
    println!("memo (parses, classes, files) {:?}", session.memo_sizes());
    if std::env::var("MINT_COST_PROJECT").is_err() {
        let _ = std::fs::remove_dir_all(&root);
    }
}
