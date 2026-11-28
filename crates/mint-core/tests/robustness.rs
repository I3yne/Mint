//! Property tests over generated `.mint` inputs (Round 5 M7.2), and the
//! mutation fuzzer that feeds the panic audit (M2).
//!
//! There is no `proptest` here: the sandbox the project is developed in cannot
//! reach crates.io, so the generator is a small deterministic xorshift PRNG.
//! Every case is reproducible from the seed printed on failure, and the
//! iteration count is bounded (`MINT_FUZZ_ITERS`, default small enough for the
//! gate).
//!
//! Properties:
//! 1. **No panic.** A mutated project produces a build report or diagnostics,
//!    never a panic.
//! 2. **Output re-parses.** Every generated `.luau` of a successful build
//!    parses with the project's Luau parser (`full_moon`).
//! 3. **Line count preserved.** A compiled class has at least as many lines as
//!    its source, and its source map never names a line past the source's end.
//! 4. **Idempotent.** Building twice writes nothing the second time and leaves
//!    `out/` byte-identical.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*: deterministic, no dependency.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn iterations(default: usize) -> usize {
    std::env::var("MINT_FUZZ_ITERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// Every project the snapshot oracle builds, minus the one that fails on
/// purpose.
fn projects() -> Vec<PathBuf> {
    let root = repo();
    let mut found = Vec::new();
    for group in ["examples", "tests/fixtures"] {
        let Ok(entries) = fs::read_dir(root.join(group)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.join("mint.config").is_file() && !path.ends_with("r3-system-cycle") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let target = to.join(&name);
        if entry.file_type().unwrap().is_dir() {
            // Build products and caches are regenerated; never copy them.
            if matches!(name.to_str(), Some("out" | ".mint" | "golden" | "studio")) {
                continue;
            }
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(project: &Path) -> Scratch {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-robust-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&root);
    copy_tree(project, &root);
    Scratch(root)
}

fn mint_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            mint_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "mint") {
            out.push(path);
        }
    }
    out.sort();
}

fn all_files(dir: &Path, base: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            all_files(&path, base, out);
        } else {
            out.insert(
                path.strip_prefix(base).unwrap().to_path_buf(),
                fs::read(&path).unwrap(),
            );
        }
    }
}

const FRAGMENTS: &[&str] = &[
    "@server",
    "@client",
    "@shared",
    "@replicated",
    "@remote",
    "@bind(",
    "@ready",
    "extends ",
    "className ",
    "tags ",
    "use ",
    "has ",
    "implements ",
    "pooled ",
    "signal ",
    "var ",
    "func ",
    "static ",
    "private ",
    "reactive ",
    "on ",
    "end",
    "struct ",
    "enum ",
    "interface ",
    "match ",
    "case ",
    "is ",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "=",
    ":",
    ",",
    ".",
    "\"",
    "'",
    "--",
    "--[[",
    "]]",
    "`",
    "\\",
    "\t",
    "\r\n",
    "\n\n",
    "é",
    "日本",
    "\u{feff}",
    "0",
    "nil",
    "self",
    "System",
    "Component",
    "Player",
    "?",
    "|",
    "->",
    "...",
    "<",
    ">",
    "+=",
    "then",
    "do",
    "function",
    "local ",
    "return ",
    "if ",
    "for ",
    "while ",
    "repeat",
    "until ",
];

fn floor_boundary(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// One random edit, always producing valid UTF-8.
fn mutate(source: &str, rng: &mut Rng) -> String {
    let lines: Vec<&str> = source.split_inclusive('\n').collect();
    match rng.below(10) {
        9 if !lines.is_empty() => {
            // A lint directive, well-formed or not, before a random line.
            const DIRECTIVES: &[&str] = &[
                "-- mint:allow(lifecycle, \"fuzz\")\n",
                "-- mint:allow(uninitialized-field, \"fuzz\")\n",
                "-- mint:allow(MINT0711, \"fuzz\")\n",
                "-- mint:allow(yield-in-init)\n",
                "-- mint:allow(no-such-lint, \"fuzz\")\n",
                "-- mint:allow(\n",
                "-- mint:allow(type, \"é\")\r\n",
            ];
            let at = rng.below(lines.len());
            let mut out = String::new();
            for (index, line) in lines.iter().enumerate() {
                if index == at {
                    out.push_str(rng.pick(DIRECTIVES));
                }
                out.push_str(line);
            }
            out
        }
        0 => {
            // Truncate anywhere.
            let at = floor_boundary(source, rng.below(source.len() + 1));
            source[..at].to_owned()
        }
        1 if !lines.is_empty() => {
            // Delete a line.
            let skip = rng.below(lines.len());
            lines
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != skip)
                .map(|(_, line)| *line)
                .collect()
        }
        2 if !lines.is_empty() => {
            // Duplicate a line.
            let twice = rng.below(lines.len());
            let mut out = String::new();
            for (index, line) in lines.iter().enumerate() {
                out.push_str(line);
                if index == twice {
                    out.push_str(line);
                }
            }
            out
        }
        3 if lines.len() > 1 => {
            // Swap two lines.
            let mut swapped = lines.clone();
            let a = rng.below(swapped.len());
            let b = rng.below(swapped.len());
            swapped.swap(a, b);
            swapped.concat()
        }
        4 => {
            // Insert a fragment anywhere.
            let at = floor_boundary(source, rng.below(source.len() + 1));
            format!("{}{}{}", &source[..at], rng.pick(FRAGMENTS), &source[at..])
        }
        5 => {
            // Delete a short range.
            let start = floor_boundary(source, rng.below(source.len() + 1));
            let end = floor_boundary(source, (start + 1 + rng.below(12)).min(source.len()));
            format!("{}{}", &source[..start], &source[end.max(start)..])
        }
        6 => {
            // Replace one identifier-ish word with a fragment.
            let words: Vec<(usize, &str)> = source
                .match_indices(|c: char| !c.is_alphanumeric() && c != '_')
                .collect();
            if words.len() < 2 {
                return format!("{source}{}", rng.pick(FRAGMENTS));
            }
            let pick = rng.below(words.len() - 1);
            let start = words[pick].0 + words[pick].1.len();
            let end = words[pick + 1].0;
            format!(
                "{}{}{}",
                &source[..start],
                rng.pick(FRAGMENTS),
                &source[end.max(start)..]
            )
        }
        7 => {
            // Line endings: CRLF on some lines only.
            lines
                .iter()
                .map(|line| {
                    if rng.below(2) == 0 {
                        line.replace('\n', "\r\n")
                    } else {
                        (*line).to_owned()
                    }
                })
                .collect()
        }
        _ => {
            // Prepend a fragment (headers are the most position-sensitive part).
            format!("{}\n{source}", rng.pick(FRAGMENTS))
        }
    }
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap_or_else(|| "<non-string panic>".to_owned())
}

/// Every warning of a successful build is a registered lint at level `warn`
/// and says so; nothing reaches the author outside the level system.
fn unregistered_warning(warnings: &[mint_core::diagnostics::Diagnostic]) -> Option<String> {
    warnings.iter().find_map(|warning| {
        let registered = mint_core::lints::find(warning.code).is_some();
        let is_warning = warning.severity == mint_core::diagnostics::Severity::Warning;
        let noted = warning.notes.iter().any(|note| note.starts_with("lint `"));
        (!registered || !is_warning || !noted || !warning.obeys_honesty_rule()).then(|| {
            format!(
                "{} is reported as a warning but is not a well-formed lint: {warning:?}",
                warning.code
            )
        })
    })
}

type BuildOutcome = Result<mint_core::build::BuildReport, mint_core::diagnostics::Diagnostics>;

fn build(root: &Path) -> std::thread::Result<BuildOutcome> {
    let root = root.to_path_buf();
    std::panic::catch_unwind(move || {
        mint_core::build::build_report(&root, mint_core::build::BuildTarget::Roblox)
    })
}

/// Property 1: a mutated project never panics the compiler.
#[test]
fn mutated_projects_never_panic() {
    let projects = projects();
    assert!(projects.len() >= 20, "found {} projects", projects.len());
    let seed = std::env::var("MINT_FUZZ_SEED")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0x5EED_0005_u64);
    let mut rng = Rng(seed | 1);
    let mut failures = Vec::new();
    let rounds = iterations(60);
    // Silence the default hook: a caught panic is reported below with its
    // reproducer, and hundreds of backtraces would bury it.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for round in 0..rounds {
        let project = rng.pick(&projects).clone();
        let dir = scratch(&project);
        let mut files = Vec::new();
        mint_files(&dir.0.join("src"), &mut files);
        if files.is_empty() {
            continue;
        }
        // One to three files are mutated per round: the build keeps going after
        // an error in one file (M3), so the passes that run on the remaining
        // files must hold up whatever state the broken ones left behind.
        let mut touched: Vec<(PathBuf, String)> = Vec::new();
        for _ in 0..1 + rng.below(3) {
            let file = rng.pick(&files).clone();
            let mut mutated = fs::read_to_string(&file).unwrap();
            for _ in 0..1 + rng.below(3) {
                mutated = mutate(&mutated, &mut rng);
            }
            fs::write(&file, &mutated).unwrap();
            touched.push((file, mutated));
        }
        let names = || {
            touched
                .iter()
                .map(|(file, _)| file.strip_prefix(&dir.0).unwrap().display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let keep_reproducer = || {
            let keep = mint_core::paths::canonical(&std::env::temp_dir())
                .unwrap()
                .join(format!("mint-fuzz-repro-{round}"));
            let _ = fs::create_dir_all(&keep);
            for (index, (_, mutated)) in touched.iter().enumerate() {
                let _ = fs::write(keep.join(format!("{index}.mint")), mutated);
            }
            keep
        };
        match build(&dir.0) {
            Err(payload) => failures.push(format!(
                "round {round} seed {seed}: {} in {} -> {} (reproducer {})",
                panic_text(payload),
                project.display(),
                names(),
                keep_reproducer().display()
            )),
            // A failed build reports its errors in order, without repeats.
            Ok(Err(errors)) => {
                let keys: Vec<_> = errors
                    .0
                    .iter()
                    .map(|d| (d.file.clone(), d.span.line, d.span.column, d.code))
                    .collect();
                let mut sorted = keys.clone();
                sorted.sort();
                let mut unique: Vec<_> = errors
                    .0
                    .iter()
                    .map(|d| (&d.file, d.span.start, d.span.end, d.code, &d.message))
                    .collect();
                unique.sort();
                unique.dedup();
                if let Some(liar) = errors.0.iter().find(|d| !d.obeys_honesty_rule()) {
                    failures.push(format!(
                        "round {round} seed {seed}: {} breaks the fix/causes rule (D124): {liar:?}",
                        liar.code
                    ));
                }
                if errors.0.is_empty() || keys != sorted || unique.len() != errors.0.len() {
                    failures.push(format!(
                        "round {round} seed {seed}: unordered, repeated or empty error list in {} -> {} (reproducer {}): {keys:?}",
                        project.display(),
                        names(),
                        keep_reproducer().display()
                    ));
                }
            }
            Ok(Ok(report)) => {
                if let Some(problem) = unregistered_warning(&report.warnings) {
                    failures.push(format!("round {round} seed {seed}: {problem}"));
                }
            }
        }
    }
    std::panic::set_hook(hook);
    assert!(
        failures.is_empty(),
        "{} of {rounds} mutated builds panicked:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Properties 2-4 over every real project: output re-parses, line counts and
/// source maps stay inside the source, and a second build is a no-op.
/// The reproducer of round 38 of the property above, as it was when the
/// project list gained `r9-lints` in Round 9 and the fixed seed picked other
/// mutations: a method header repeated inside a client class that reads a
/// `@replicated` System. The search for writes to the replica parsed the body
/// before anything had checked that it is Luau, and panicked.
#[test]
fn a_broken_body_in_a_class_that_reads_a_replicated_system_is_an_error_not_a_panic() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/r9-early-read");
    let dir = scratch(&fixture);
    let hud = dir.0.join("src/Hud.mint");
    let source = fs::read_to_string(&hud).unwrap();
    assert_eq!(source.matches("func Refresh()\n").count(), 1);
    fs::write(
        &hud,
        source.replace("func Refresh()\n", "func Refresh()\nfunc Refresh()\n"),
    )
    .unwrap();
    let outcome = match build(&dir.0) {
        Ok(outcome) => outcome,
        Err(payload) => panic!("the build panicked: {}", panic_text(payload)),
    };
    let Err(errors) = outcome else {
        panic!("the build must fail");
    };
    let errors = errors.0;
    assert!(
        errors.iter().any(|error| error.file.ends_with("Hud.mint")),
        "{:?}",
        errors
            .iter()
            .map(|error| (&error.file, error.code))
            .collect::<Vec<_>>()
    );
    // Negative control: the fixture as it is builds.
    let clean = scratch(&fixture);
    assert!(matches!(build(&clean.0), Ok(Ok(_))));
}

#[test]
fn real_projects_reparse_keep_lines_and_rebuild_idempotently() {
    for project in projects() {
        let dir = scratch(&project);
        let first = mint_core::build::build_report(&dir.0, mint_core::build::BuildTarget::Roblox)
            .unwrap_or_else(|error| panic!("{} failed: {error:?}", project.display()));
        let mut before = BTreeMap::new();
        all_files(&dir.0.join("out"), &dir.0, &mut before);
        assert!(!before.is_empty(), "{} wrote nothing", project.display());
        assert_eq!(
            unregistered_warning(&first.warnings),
            None,
            "{}",
            project.display()
        );

        // 2. Every generated Luau file re-parses.
        for (path, bytes) in &before {
            if path.extension().is_some_and(|e| e == "luau") {
                let text = String::from_utf8(bytes.clone()).expect("generated Luau is UTF-8");
                if let Err(errors) = full_moon::parse(&text) {
                    panic!(
                        "{}: {} does not re-parse: {errors:?}",
                        project.display(),
                        path.display()
                    );
                }
            }
        }

        // 3. Line preservation and source-map round trip. Every map names a
        // real source file, covers every generated line, and never points past
        // the end of that source. A compiled `.mint` file keeps its line count:
        // source line N is generated line N unless the map says otherwise.
        let mut maps = BTreeMap::new();
        all_files(
            &dir.0.join(".mint/maps"),
            &dir.0.join(".mint/maps"),
            &mut maps,
        );
        assert!(!maps.is_empty(), "{}: no source maps", project.display());
        for (relative, bytes) in &maps {
            let map: mint_core::sourcemap::SourceMap = serde_json::from_slice(bytes)
                .unwrap_or_else(|error| panic!("{}: {error}", relative.display()));
            let source_path = dir.0.join(&map.source);
            let source = fs::read_to_string(&source_path)
                .unwrap_or_else(|error| panic!("{}: {error}", source_path.display()));
            let source_lines = source.lines().count().max(1);
            let mut out_path = dir.0.join("out").join(relative);
            out_path.set_extension("luau");
            let output = fs::read_to_string(&out_path)
                .unwrap_or_else(|error| panic!("{}: {error}", out_path.display()));
            let output_lines = output.lines().count();
            for generated in 1..=output_lines {
                let (line, column) = map.lookup(generated, 1).unwrap_or_else(|| {
                    panic!(
                        "{}: generated line {generated} of {} has no source position",
                        project.display(),
                        out_path.display()
                    )
                });
                assert!(
                    (1..=source_lines).contains(&line) && column >= 1,
                    "{}: {}:{generated} maps to {}:{line}:{column}, outside the source ({source_lines} lines)",
                    project.display(),
                    out_path.display(),
                    map.source
                );
            }
            assert!(
                map.lookup(output_lines + 1000, 1).is_none()
                    || map
                        .lookup(output_lines + 1000, 1)
                        .is_some_and(|(line, _)| line <= source_lines),
                "{}: a line far past the output maps outside the source",
                project.display()
            );
            if map.line_count == source_lines {
                assert!(
                    output_lines >= source_lines,
                    "{}: {} lost lines ({output_lines} < {source_lines})",
                    project.display(),
                    out_path.display()
                );
            }
        }

        // 4. Idempotence.
        let second = mint_core::build::build_report(&dir.0, mint_core::build::BuildTarget::Roblox)
            .unwrap_or_else(|error| panic!("{} second build failed: {error:?}", project.display()));
        assert_eq!(
            second.written,
            0,
            "{}: second build rewrote files",
            project.display()
        );
        assert_eq!(first.files, second.files);
        let mut after = BTreeMap::new();
        all_files(&dir.0.join("out"), &dir.0, &mut after);
        assert!(
            before == after,
            "{}: out/ changed on rebuild",
            project.display()
        );
    }
}
