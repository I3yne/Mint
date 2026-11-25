//! `build::Session` (Round 6 M1): editor buffers instead of files, checks
//! that write nothing, and a memo that never changes an answer.
#[path = "support/big_project.rs"]
mod big_project;

use mint_core::build::{BuildTarget, Check, Session, build_report};
use mint_core::diagnostics::Diagnostic;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(label: &str) -> Scratch {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-session-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = std::fs::remove_dir_all(&root);
    Scratch(root)
}

fn project(label: &str, files: &[(&str, &str)]) -> Scratch {
    let dir = scratch(label);
    std::fs::create_dir_all(dir.0.join("src")).unwrap();
    std::fs::write(dir.0.join("mint.config"), big_project::CONFIG).unwrap();
    std::fs::write(dir.0.join("default.project.json"), big_project::PROJECT).unwrap();
    for (name, text) in files {
        let path = dir.0.join("src").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// Every file below `dir` with its bytes, by path relative to `dir`.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // An empty directory counts too: a check may not create one.
                out.insert(path.strip_prefix(base).unwrap().join(""), Vec::new());
                walk(&path, base, out);
            } else {
                out.insert(
                    path.strip_prefix(base).unwrap().to_owned(),
                    std::fs::read(&path).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// What identifies a diagnostic to the author.
type Finding = (String, String, usize, usize, String, String);

fn findings(diagnostics: &[Diagnostic]) -> Vec<Finding> {
    diagnostics
        .iter()
        .map(|d| {
            (
                d.code.to_string(),
                d.file.clone(),
                d.span.line,
                d.span.column,
                format!("{:?}", d.severity),
                d.message.clone(),
            )
        })
        .collect()
}

/// What `mint check` reports from Mint for the files on disk.
fn batch(root: &Path) -> (bool, Vec<Finding>) {
    match build_report(root, BuildTarget::Roblox) {
        Ok(report) => (false, findings(&report.warnings)),
        Err(errors) => (true, findings(&errors.0)),
    }
}

fn check(session: &mut Session) -> Check {
    session
        .check(None)
        .ok()
        .expect("nothing cancels this check")
}

const BASE: &str = "className Base\n\nvar hp: number = 10\n\nfunc Heal(amount: number): number\n    hp += amount\n    return hp\nend\n\nstatic func Twice(x: number): number\n    return x * 2\nend\n";
const USER: &str = "className Caller\n\nvar target: Base? = nil\n\nfunc Run(): number\n    return Base.Twice(3)\nend\n";

#[test]
fn a_check_writes_nothing_and_a_build_still_does() {
    let dir = project("nowrite", &[("Base.mint", BASE), ("Caller.mint", USER)]);
    let before = tree(&dir.0);
    let mut session = Session::new(&dir.0, BuildTarget::Roblox, None);
    let result = check(&mut session);
    assert!(!result.failed, "{:?}", result.diagnostics);
    assert!(!result.outputs.is_empty());
    assert_eq!(
        tree(&dir.0),
        before,
        "a check created or changed something on disk"
    );
    // Same after a failing check and after a check with a buffer.
    session.set_overlay(
        &dir.0.join("src/Base.mint"),
        "className Base\nfunc Broken(\n",
    );
    assert!(check(&mut session).failed);
    assert_eq!(tree(&dir.0), before);
    // Negative control: the same session does write when asked to build.
    session.build().unwrap();
    assert_ne!(tree(&dir.0), before);
    assert!(dir.0.join("out/shared/Base.luau").exists());
}

#[test]
fn a_check_produces_exactly_what_a_build_writes() {
    let dir = project("same", &[("Base.mint", BASE), ("Caller.mint", USER)]);
    let mut session = Session::new(&dir.0, BuildTarget::Roblox, None);
    let checked = check(&mut session);
    let report = build_report(&dir.0, BuildTarget::Roblox).unwrap();
    assert_eq!(findings(&checked.diagnostics), findings(&report.warnings));
    let written: Vec<&PathBuf> = report.files.iter().collect();
    let produced: Vec<&PathBuf> = checked.outputs.iter().map(|(path, _)| path).collect();
    assert_eq!(produced, written);
    for (path, bytes) in &checked.outputs {
        assert_eq!(
            &std::fs::read(path).unwrap(),
            bytes,
            "{} differs between check and build",
            path.display()
        );
    }
    // Every class has a map, and it is the map the build wrote.
    for source in &checked.sources {
        let relative = source.output.strip_prefix(&checked.out).unwrap();
        let mut on_disk = checked.cache.join("maps").join(relative);
        on_disk.set_extension("mintmap");
        assert_eq!(
            checked.maps.get(&source.output).map(Vec::as_slice),
            Some(std::fs::read(on_disk).unwrap().as_slice())
        );
        assert!(checked.map(&source.output).is_some());
    }
}

/// Buffers that are fine, that break one file, and that break another file.
const EDITS: &[(&str, &str)] = &[
    // A body edit.
    (
        "Base.mint",
        "className Base\n\nvar hp: number = 10\n\nfunc Heal(amount: number): number\n    hp += amount * 2\n    return hp\nend\n\nstatic func Twice(x: number): number\n    return x * 2\nend\n",
    ),
    // A syntax error in the skeleton.
    (
        "Base.mint",
        "className Base\n\nfunc Heal(amount: number\n    return 1\nend\n",
    ),
    // A syntax error in a body.
    (
        "Base.mint",
        "className Base\n\nfunc Heal(amount: number): number\n    return amount +\nend\n\nstatic func Twice(x: number): number\n    return x * 2\nend\n",
    ),
    // The class the other file names is gone.
    (
        "Base.mint",
        "className Renamed\n\nstatic func Twice(x: number): number\n    return x * 2\nend\n",
    ),
    // An unknown class in the caller.
    (
        "Caller.mint",
        "className Caller\n\nfunc Run(): number\n    return Missing.Twice(3)\nend\n",
    ),
    // Two errors in one file.
    (
        "Caller.mint",
        "className Caller\n\nfunc Run(): number\n    return (\nend\n\nfunc Other(): number\n    return )\nend\n",
    ),
    // A lint (yield in a constructor).
    (
        "Caller.mint",
        "className Caller\n\nfunc _init()\n    task.wait()\nend\n",
    ),
    // Not UTF-16 text or anything strange: an empty buffer.
    ("Caller.mint", ""),
];

#[test]
fn a_buffer_gives_the_diagnostics_of_saving_it_and_running_the_check() {
    for (index, (name, text)) in EDITS.iter().enumerate() {
        let buffered = project("buffer", &[("Base.mint", BASE), ("Caller.mint", USER)]);
        let saved = project("saved", &[("Base.mint", BASE), ("Caller.mint", USER)]);
        let mut session = Session::new(&buffered.0, BuildTarget::Roblox, None);
        // The session has seen the unedited project first, as an editor would.
        assert!(!check(&mut session).failed);
        session.set_overlay(&buffered.0.join("src").join(name), text);
        let with_buffer = check(&mut session);
        std::fs::write(saved.0.join("src").join(name), text).unwrap();
        let (failed, expected) = batch(&saved.0);
        // Paths differ between the two scratch projects; compare below `src`.
        let relative = |found: Vec<Finding>, root: &Path| -> Vec<Finding> {
            let prefix = mint_core::paths::display_path(root);
            found
                .into_iter()
                .map(|mut f| {
                    f.1 = f.1.replace(&prefix, "<root>");
                    f.5 = f.5.replace(&prefix, "<root>");
                    f
                })
                .collect()
        };
        assert_eq!(
            relative(findings(&with_buffer.diagnostics), &buffered.0),
            relative(expected, &saved.0),
            "edit {index} ({name})"
        );
        assert_eq!(with_buffer.failed, failed, "edit {index}");
        // And the file under the buffer was not touched.
        let on_disk = std::fs::read_to_string(buffered.0.join("src").join(name)).unwrap();
        assert_ne!(&on_disk, text);
    }
}

#[test]
fn the_comparison_notices_a_buffer_that_differs_from_the_disk() {
    // Negative control for the test above: with the buffer set and the file
    // not saved, the batch check on the *same* project must disagree.
    let dir = project("control", &[("Base.mint", BASE), ("Caller.mint", USER)]);
    let mut session = Session::new(&dir.0, BuildTarget::Roblox, None);
    session.set_overlay(&dir.0.join("src/Base.mint"), EDITS[1].1);
    let with_buffer = check(&mut session);
    let (failed, on_disk) = batch(&dir.0);
    assert!(with_buffer.failed && !failed);
    assert_ne!(findings(&with_buffer.diagnostics), on_disk);
}

#[test]
fn a_buffer_for_a_file_that_is_not_on_disk_is_part_of_the_project() {
    let buffered = project("newfile", &[("Base.mint", BASE)]);
    let saved = project(
        "newfile-saved",
        &[("Base.mint", BASE), ("Caller.mint", USER)],
    );
    let mut session = Session::new(&buffered.0, BuildTarget::Roblox, None);
    session.set_overlay(&buffered.0.join("src/Caller.mint"), USER);
    let checked = check(&mut session);
    assert!(!checked.failed, "{:?}", checked.diagnostics);
    let report = build_report(&saved.0, BuildTarget::Roblox).unwrap();
    let names = |paths: Vec<&PathBuf>, root: &Path| -> Vec<PathBuf> {
        paths
            .into_iter()
            .map(|path| path.strip_prefix(root).unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        names(
            checked.outputs.iter().map(|(p, _)| p).collect(),
            &buffered.0
        ),
        names(report.files.iter().collect(), &saved.0)
    );
    assert!(!buffered.0.join("src/Caller.mint").exists());
    // Closing the buffer removes the file from the project again.
    session.clear_overlay(&buffered.0.join("src/Caller.mint"));
    assert_eq!(check(&mut session).sources.len(), 1);
}

#[test]
fn a_change_to_one_class_is_seen_in_the_classes_that_use_it() {
    let dir = project(
        "dependents",
        &[
            ("Base.mint", BASE),
            ("Caller.mint", USER),
            ("Alone.mint", "className Alone\n"),
        ],
    );
    let base = dir.0.join("src/Base.mint");
    let caller = dir.0.join("src/Caller.mint");
    let mut session = Session::new(&dir.0, BuildTarget::Roblox, None);
    let first = check(&mut session);
    assert!(!first.failed);
    assert_eq!(first.compiled + first.reused, 3);
    assert_eq!(first.dependents(&base), vec![caller.as_path()]);
    assert!(first.dependents(&caller).is_empty());
    assert!(first.dependents(&dir.0.join("src/Alone.mint")).is_empty());

    // A body edit: one class is compiled again, the user of it is not.
    session.set_overlay(&base, &BASE.replace("return x * 2", "return x * 3"));
    let body = check(&mut session);
    assert!(!body.failed);
    assert_eq!((body.compiled, body.reused), (1, 2));

    // An interface edit: the class and its dependent, not the unrelated one.
    session.set_overlay(
        &base,
        &BASE.replace(
            "func Heal(amount: number)",
            "func Heal(amount: number, bonus: number?)",
        ),
    );
    let interface = check(&mut session);
    assert!(!interface.failed, "{:?}", interface.diagnostics);
    assert_eq!((interface.compiled, interface.reused), (2, 1));

    // Renaming the class the dependent names: the error is reported in the
    // dependent's file, which was not edited.
    session.set_overlay(&base, &BASE.replace("className Base", "className Renamed"));
    let broken = check(&mut session);
    assert!(broken.failed);
    assert!(
        broken
            .diagnostics
            .iter()
            .any(|d| Path::new(&d.file) == caller),
        "{:?}",
        broken.diagnostics
    );
    // And it goes away again when the buffer is put right.
    session.set_overlay(&base, BASE);
    let fixed = check(&mut session);
    assert!(!fixed.failed);
    assert!(fixed.diagnostics.is_empty());
}

#[test]
fn a_cancelled_check_stops_and_the_session_stays_usable() {
    let dir = scratch("cancel");
    big_project::write(&dir.0, 40);
    let mut session = Session::new(&dir.0, BuildTarget::Roblox, None);
    let cancel = Arc::new(AtomicBool::new(true));
    assert!(session.check(Some(cancel.clone())).is_err());
    // Negative control: the same flag, cleared, lets the check finish.
    cancel.store(false, Ordering::Relaxed);
    let finished = session.check(Some(cancel)).ok().expect("not cancelled");
    assert!(!finished.failed);
    assert_eq!(finished.sources.len(), 40);
    // Cancelling half way leaves a memo that still gives the right answer.
    let fresh = check(&mut Session::new(&dir.0, BuildTarget::Roblox, None));
    assert_eq!(finished.outputs, fresh.outputs);
}

/// A small deterministic generator: xorshift, no dependency.
struct Rng(u64);
impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

#[test]
fn a_long_lived_session_answers_like_a_new_one_after_every_edit() {
    // The memo must never change an answer. After each of a sequence of
    // random buffer edits, the session that has been alive all along has to
    // agree with a session that starts from nothing.
    let classes = 12;
    let dir = scratch("memo");
    big_project::write(&dir.0, classes);
    let mut session = Session::new(&dir.0, BuildTarget::Roblox, None);
    let seed = std::env::var("MINT_PROP_SEED")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(0x5e55_1011u64);
    let mut rng = Rng(seed);
    let mut overlays: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut failures = 0;
    for step in 0..30 {
        let at = rng.below(classes);
        let path = dir.0.join(big_project::class_path(at));
        match rng.below(12) {
            0..=4 => {
                overlays.remove(&path);
                session.clear_overlay(&path);
            }
            kind => {
                let good = big_project::class_text(at, step + 1);
                let text = match kind {
                    5..=7 => good,
                    // The interface other classes call changes.
                    8 => good.replace(
                        "static func Twice(x: number)",
                        "static func Twice(x: number, y: number?)",
                    ),
                    // The function other classes call is renamed.
                    9 => good.replace("static func Twice", "static func Thrice"),
                    // A syntax error.
                    10 => good.replace("return count\nend", "return count +\nend"),
                    // The class other files name is gone.
                    _ => good.replace("className C", "className Gone"),
                };
                session.set_overlay(&path, &text);
                overlays.insert(path, text);
            }
        }
        let kept = check(&mut session);
        let mut fresh = Session::new(&dir.0, BuildTarget::Roblox, None);
        for (path, text) in &overlays {
            fresh.set_overlay(path, text);
        }
        let new = check(&mut fresh);
        assert_eq!(
            findings(&kept.diagnostics),
            findings(&new.diagnostics),
            "seed {seed} step {step}"
        );
        assert_eq!(kept.failed, new.failed, "seed {seed} step {step}");
        assert_eq!(kept.outputs, new.outputs, "seed {seed} step {step}");
        assert_eq!(kept.maps, new.maps, "seed {seed} step {step}");
        failures += usize::from(kept.failed);
    }
    // The sequence has to exercise both outcomes to mean anything.
    assert!(
        (3..=27).contains(&failures),
        "{failures} failing steps of 30"
    );
}

#[test]
fn a_changed_configuration_is_picked_up_by_a_running_session() {
    let dir = project("config", &[("Base.mint", BASE)]);
    let mut session = Session::new(&dir.0, BuildTarget::Roblox, None);
    let first = check(&mut session);
    assert!(!first.failed);
    assert!(first.output(&dir.0.join("out/shared/Base.luau")).is_some());
    // `defaultSide` is part of what a remembered parse depends on: without
    // it a class that names no side is an error. A stale memo would keep
    // answering "shared".
    std::fs::write(
        dir.0.join("mint.config"),
        big_project::CONFIG.replace("defaultSide = shared", "defaultSide = none"),
    )
    .unwrap();
    let second = check(&mut session);
    assert!(second.failed);
    assert!(
        second
            .diagnostics
            .iter()
            .any(|d| d.file.ends_with("Base.mint")),
        "{:?}",
        second.diagnostics
    );
    // Back to the first configuration: the class is fine again.
    std::fs::write(dir.0.join("mint.config"), big_project::CONFIG).unwrap();
    let third = check(&mut session);
    assert!(!third.failed, "{:?}", third.diagnostics);
    assert_eq!(third.outputs, first.outputs);
}

#[test]
fn a_file_changed_on_disk_is_read_again() {
    let dir = project("disk", &[("Base.mint", BASE)]);
    let mut session = Session::new(&dir.0, BuildTarget::Roblox, None);
    assert!(!check(&mut session).failed);
    // Same length, so only the modification time can tell: write a body of
    // equal size and push the time forward explicitly.
    let changed = BASE.replace("return x * 2", "return x * 9");
    assert_eq!(changed.len(), BASE.len());
    let path = dir.0.join("src/Base.mint");
    std::fs::write(&path, &changed).unwrap();
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
        .unwrap();
    drop(file);
    let again = check(&mut session);
    let output = again.output(&dir.0.join("out/shared/Base.luau")).unwrap();
    assert!(String::from_utf8_lossy(output).contains("return x * 9"));
}
