//! What `mint lsp` reports (Round 6 M3): the LSP form of each kind of Mint
//! diagnostic, when a lint appears, that fixed problems go away, that an edit
//! re-diagnoses the classes that use the edited one, and that after any
//! sequence of edits the editor shows what a fresh check of the same text
//! reports.
#[path = "../../mint-core/tests/support/big_project.rs"]
mod big_project;
mod support;

use mint_core::build::{BuildTarget, Session};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::{Client, TempProject, key, uri};

fn data(diagnostic: &Value) -> &Value {
    &diagnostic["data"]
}

fn range(line: u64, start: u64, end: u64) -> Value {
    json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}})
}

/// Round 7.1 M3: every function's unknown names are shown, not only those
/// of the first function that has one.
#[test]
fn a_file_shows_the_unknown_names_of_all_its_functions() {
    const TWO: &str = "className Two\n\nvar hp: number = 1\n\nfunc First()\n    Missing(hp)\nend\n\nfunc Fine()\n    print(hp)\nend\n\nfunc Second()\n    Undeclared(hp)\nend\n";
    let project = TempProject::new("two-names", "", &[("Two.mint", TWO)]);
    let mut client = Client::ready();
    let two = project.path("Two.mint");
    client.open(&two, TWO);
    client.settle();
    let shown: Vec<(String, u64, String)> = client
        .shown(&two)
        .iter()
        .filter(|diagnostic| diagnostic["severity"] == 1)
        .map(|diagnostic| {
            (
                diagnostic["code"].as_str().unwrap().to_owned(),
                diagnostic["range"]["start"]["line"].as_u64().unwrap(),
                diagnostic["message"]
                    .as_str()
                    .unwrap()
                    .lines()
                    .next()
                    .unwrap()
                    .to_owned(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                "MINT0320".to_owned(),
                5,
                "unknown name 'Missing'".to_owned()
            ),
            (
                "MINT0320".to_owned(),
                13,
                "unknown name 'Undeclared'".to_owned()
            ),
        ]
    );
    // Mending one leaves exactly the other.
    client.change(&two, 2, &TWO.replace("Missing(hp)", "print(hp)"));
    client.settle();
    let left: Vec<u64> = client
        .shown(&two)
        .iter()
        .filter(|diagnostic| diagnostic["severity"] == 1)
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(left, [13]);
    // Mending both leaves none.
    client.change(
        &two,
        3,
        &TWO.replace("Missing(hp)", "print(hp)")
            .replace("Undeclared(hp)", "print(hp)"),
    );
    client.settle();
    assert!(
        client
            .shown(&two)
            .iter()
            .all(|diagnostic| diagnostic["severity"] != 1),
        "{:#?}",
        client.shown(&two)
    );
    assert_eq!(client.shutdown(), 0);
}

/// One fixture per severity and per certainty.
#[test]
fn each_severity_and_certainty_has_its_lsp_form() {
    let project = TempProject::new(
        "forms",
        "lint.yield-in-init = deny\n",
        &[
            // Error, definite: the fix is part of the message.
            ("User.mint", "className User\n"),
            // Error, probable: no fix is offered, the possible causes are listed.
            (
                "Caller.mint",
                "className Caller\nfunc Go(): number\n    return Missing.Twice(3)\nend\n",
            ),
            // Warning, possible (a lint at its default level).
            ("Field.mint", "className Field\nvar name: string\n"),
            // A lint raised to `deny`: an error, still a lint.
            (
                "Init.mint",
                "className Init\nfunc _init()\n    task.wait()\nend\n",
            ),
        ],
    );
    let mut client = Client::ready();
    client.open(&project.path("User.mint"), "className User\n");
    client.settle();

    let user = client.shown(&project.path("User.mint"));
    assert_eq!(user.len(), 1, "{user:#?}");
    assert_eq!(user[0]["code"], "MINT0111");
    assert_eq!(user[0]["severity"], 1);
    assert_eq!(user[0]["source"], "mint");
    assert_eq!(
        user[0]["range"],
        range(0, 10, 14),
        "the name, not just where it starts"
    );
    assert_eq!(
        user[0]["message"],
        "class name 'User' collides with a Luau or Roblox global\nhelp: choose a different className"
    );
    assert_eq!(data(&user[0])["certainty"], "definite");
    assert_eq!(data(&user[0])["fix"], "choose a different className");
    assert_eq!(data(&user[0])["causes"], json!([]));
    assert!(data(&user[0]).get("lint").is_none());

    // MINT0111 stops the build before the other files are compiled; rename
    // the class and the rest is reported.
    client.change(&project.path("User.mint"), 2, "className Account\n");
    std::fs::write(project.path("User.mint"), "className Account\n").unwrap();
    client.save(&project.path("User.mint"));
    client.settle();
    assert_eq!(client.codes(&project.path("User.mint")), [] as [&str; 0]);

    let caller = client.shown(&project.path("Caller.mint"));
    assert_eq!(caller.len(), 1, "{caller:#?}");
    assert_eq!(caller[0]["code"], "MINT0320");
    assert_eq!(caller[0]["severity"], 1);
    assert_eq!(caller[0]["range"], range(2, 11, 18));
    assert_eq!(data(&caller[0])["certainty"], "probable");
    let causes = data(&caller[0])["causes"].as_array().unwrap();
    assert!(causes.len() >= 2, "{caller:#?}");
    let message = caller[0]["message"].as_str().unwrap();
    assert!(message.starts_with("unknown name 'Missing'"), "{message}");
    assert!(
        message.contains("\npossible causes (Mint cannot tell which applies; check each):\n- "),
        "{message}"
    );
    for cause in causes {
        assert!(message.contains(cause.as_str().unwrap()), "{message}");
    }
    assert!(
        !message.contains("help:"),
        "an unsure diagnostic offers no fix: {message}"
    );
    assert!(data(&caller[0]).get("fix").is_none(), "{caller:#?}");

    // A lint raised to `deny` is an error that still says which lint it is.
    let init = client.shown(&project.path("Init.mint"));
    assert_eq!(init.len(), 1, "{init:#?}");
    assert_eq!(init[0]["code"], "MINT0420");
    assert_eq!(init[0]["severity"], 1);
    assert_eq!(init[0]["range"], range(2, 4, 8));
    assert_eq!(
        data(&init[0])["lint"],
        json!({"name": "yield-in-init", "category": "lifecycle", "stage": "compile"})
    );
    assert!(
        init[0]["message"].as_str().unwrap().ends_with(
            "\nnote: lint `lifecycle::yield-in-init` is `deny` (`lint.yield-in-init` in mint.config)"
        ),
        "{init:#?}"
    );
    assert_eq!(client.shutdown(), 0);

    // Warnings: a lint at its default level, certainty `possible`; and the
    // same project with the lint allowed.
    let files = [
        ("Field.mint", "className Field\nvar name: string\n"),
        (
            "Init.mint",
            "className Init\nfunc _init()\n    task.wait()\nend\n",
        ),
    ];
    let project = TempProject::new("warnings", "", &files);
    let mut client = Client::ready();
    client.open(&project.path("Field.mint"), files[0].1);
    client.settle();
    let field = client.shown(&project.path("Field.mint"));
    assert_eq!(field.len(), 1, "{field:#?}");
    assert_eq!(field[0]["code"], "MINT0410");
    assert_eq!(field[0]["severity"], 2);
    assert_eq!(field[0]["range"], range(1, 0, 16), "the whole declaration");
    assert_eq!(data(&field[0])["certainty"], "possible");
    assert_eq!(data(&field[0])["applicability"], "none");
    assert_eq!(data(&field[0])["lint"]["name"], "uninitialized-field");
    let message = field[0]["message"].as_str().unwrap();
    assert!(
        message.contains("\npossible causes (Mint cannot tell which applies; check each):\n- "),
        "{message}"
    );
    assert!(
        message.contains("\nnote: lint `type::uninitialized-field` is `warn` (the default)"),
        "{message}"
    );
    let init = client.shown(&project.path("Init.mint"));
    assert_eq!(init[0]["severity"], 2, "{init:#?}");
    assert_eq!(data(&init[0])["certainty"], "probable");
    assert_eq!(client.shutdown(), 0);

    let project = TempProject::new("allowed", "lint.uninitialized-field = allow\n", &files);
    let mut client = Client::ready();
    client.open(&project.path("Field.mint"), files[0].1);
    client.settle();
    assert_eq!(
        client.all_codes(),
        [(
            key(&uri(&project.path("Init.mint"))),
            vec!["MINT0420".to_owned()]
        )],
        "an allowed lint is not reported"
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn related_locations_are_related_information_when_the_client_shows_it() {
    let files = [
        ("Host.mint", "use Health\nvar hp: number = 1\n"),
        (
            "Health.mint",
            "extends Component\nclassName Health\nvar hp: number = 1\n",
        ),
    ];
    let project = TempProject::new("related", "", &files);
    let host = project.path("Host.mint");

    let mut client = Client::start();
    client.initialize(
        json!({"textDocument": {"publishDiagnostics": {"relatedInformation": true}}}),
        json!({"luauLsp": false}),
    );
    client.open(&host, files[0].1);
    client.settle();
    let shown = client.shown(&host);
    assert_eq!(client.codes(&host), ["MINT1307"], "{shown:#?}");
    let related = shown[0]["relatedInformation"]
        .as_array()
        .expect("related information");
    let places: Vec<(String, u64)> = related
        .iter()
        .map(|entry| {
            (
                key(entry["location"]["uri"].as_str().unwrap()),
                entry["location"]["range"]["start"]["line"]
                    .as_u64()
                    .unwrap(),
            )
        })
        .collect();
    assert_eq!(
        places,
        [
            (key(&uri(&host)), 1),
            (key(&uri(&project.path("Health.mint"))), 2)
        ],
        "{shown:#?}"
    );
    assert!(
        !shown[0]["message"].as_str().unwrap().contains("related:"),
        "{shown:#?}"
    );
    assert_eq!(client.shutdown(), 0);

    // A client that does not show related information gets it as text.
    let mut client = Client::ready();
    client.open(&host, files[0].1);
    client.settle();
    let shown = client.shown(&host);
    assert!(shown[0].get("relatedInformation").is_none(), "{shown:#?}");
    let message = shown[0]["message"].as_str().unwrap();
    assert!(
        message.contains("\nrelated: ") && message.contains("Health.mint:3"),
        "{message}"
    );
    assert_eq!(client.shutdown(), 0);
}

const YIELDS: &str = "className Init\nfunc _init()\n    task.wait()\nend\n";
const CLEAN: &str = "className Other\nfunc Go(): number\n    return 1\nend\n";

/// D137: a lint's stage decides when it appears. Every lint today has stage
/// `compile`, so lints are reported for saved text and wait while the text
/// is being typed.
#[test]
fn a_compile_stage_lint_appears_on_save_and_waits_while_typing() {
    for (config, severity) in [("", 2), ("lint.yield-in-init = deny\n", 1)] {
        let project = TempProject::new(
            "stage",
            config,
            &[("Init.mint", YIELDS), ("Other.mint", CLEAN)],
        );
        let init = project.path("Init.mint");
        let other = project.path("Other.mint");
        let mut client = Client::ready();

        // Opening a file shows the saved text: the lint is there.
        client.open(&other, CLEAN);
        client.settle();
        assert_eq!(client.codes(&init), ["MINT0420"]);
        assert_eq!(client.shown(&init)[0]["severity"], severity);

        // Typing in another file: the lint stays where the last save put it.
        client.change(&other, 2, &CLEAN.replace("return 1", "return 2"));
        client.settle();
        assert_eq!(
            client.codes(&init),
            ["MINT0420"],
            "untouched file keeps its lint"
        );

        // Typing in the file itself: its lint waits for the save, because the
        // position it was reported at may no longer be where the code is.
        client.open(&init, YIELDS);
        client.change(&init, 2, &format!("\n\n{YIELDS}"));
        client.settle();
        assert_eq!(
            client.codes(&init),
            [] as [&str; 0],
            "the edited file's lint waits"
        );

        // An error in unsaved text is reported at once.
        client.change(
            &init,
            3,
            &format!("\n\n{}", YIELDS.replace("task.wait()", "Nope.wait()")),
        );
        client.settle();
        assert_eq!(client.codes(&init), ["MINT0320"]);
        client.change(&init, 4, &format!("\n\n{YIELDS}"));
        client.settle();
        assert_eq!(client.codes(&init), [] as [&str; 0]);

        // Saved: the lint is back, at its new line.
        std::fs::write(&init, format!("\n\n{YIELDS}")).unwrap();
        client.save(&init);
        client.settle();
        assert_eq!(client.codes(&init), ["MINT0420"]);
        assert_eq!(client.shown(&init)[0]["range"]["start"]["line"], 4);

        // Fixed and saved: gone.
        let fixed = YIELDS.replace("    task.wait()\n", "");
        client.change(&init, 5, &fixed);
        std::fs::write(&init, &fixed).unwrap();
        client.save(&init);
        client.settle();
        assert_eq!(client.all_codes(), []);
        assert_eq!(client.shutdown(), 0);
    }

    // `onChange: "all"` reports every lint for unsaved text too.
    let project = TempProject::new("stage-all", "", &[("Init.mint", CLEAN)]);
    let init = project.path("Init.mint");
    let mut client = Client::start();
    client.initialize(
        json!({}),
        json!({"luauLsp": false, "onChange": "all", "debounceMs": 0}),
    );
    client.open(&init, CLEAN);
    client.change(&init, 2, YIELDS);
    client.settle();
    assert_eq!(client.codes(&init), ["MINT0420"]);
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn an_edit_re_diagnoses_the_classes_that_use_the_edited_one() {
    let base = "className Base\nstatic func Twice(x: number): number\n    return x * 2\nend\n";
    let user = "className Caller\nfunc Go(): number\n    return Base.Twice(3)\nend\n";
    let far = "className Far\nfunc Go(): number\n    return 1\nend\n";
    let project = TempProject::new(
        "dependents",
        "",
        &[
            ("Base.mint", base),
            ("Caller.mint", user),
            ("Far.mint", far),
        ],
    );
    let base_path = project.path("Base.mint");
    let caller = project.path("Caller.mint");
    let mut client = Client::ready();
    client.open(&base_path, base);
    client.settle();
    assert_eq!(client.all_codes(), []);

    // Renaming the class breaks its user, which is not open in the editor.
    client.edit(&base_path, 2, (0, 10), (0, 14), "Renamed");
    client.settle();
    assert_eq!(
        client.all_codes(),
        [(key(&uri(&caller)), vec!["MINT0320".to_owned()])],
        "only the user of the renamed class is affected"
    );
    let publish = client.publishes.last().unwrap();
    assert_eq!(key(publish["uri"].as_str().unwrap()), key(&uri(&caller)));
    assert!(
        publish.get("version").is_none(),
        "a file that is not open has no version"
    );
    let before = client.publishes.len();

    // An edit that changes nothing for anyone publishes nothing again.
    client.edit(&base_path, 3, (2, 15), (2, 16), "3");
    client.settle();
    assert_eq!(
        client.publishes.len(),
        before,
        "{:?}",
        &client.publishes[before..]
    );

    // Renaming it back clears the user's diagnostic: nothing stale is left.
    client.edit(&base_path, 4, (0, 10), (0, 17), "Base");
    client.settle();
    assert_eq!(client.all_codes(), []);
    assert_eq!(client.publishes.len(), before + 1);
    assert_eq!(client.publishes.last().unwrap()["diagnostics"], json!([]));

    // The same through the file system: the class file is deleted.
    std::fs::remove_file(&base_path).unwrap();
    client.close(&base_path);
    client.open(&caller, user);
    client.settle();
    assert_eq!(client.codes(&caller), ["MINT0320"]);
    project.write("Base.mint", base);
    client.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": uri(&base_path), "type": 1}]}),
    );
    client.settle();
    assert_eq!(client.all_codes(), []);
    assert_eq!(client.shutdown(), 0);
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }
}

type Shown = BTreeMap<String, Vec<(String, u64, u64, u64, String)>>;

/// What a fresh check of the project reports, with `overlays` as the unsaved
/// buffers: file, then `(code, severity, line, character, first message line)`.
fn oracle(root: &Path, overlays: &BTreeMap<PathBuf, String>) -> Shown {
    let mut session = Session::new(root, BuildTarget::Roblox, None);
    for (path, text) in overlays {
        session.set_overlay(path, text);
    }
    let Ok(check) = session.check(None) else {
        panic!("nothing cancels the oracle");
    };
    let mut all = Shown::new();
    for diagnostic in &check.diagnostics {
        let path = PathBuf::from(&diagnostic.file);
        let path = if path.is_absolute() {
            path
        } else {
            root.join(path)
        };
        let source = overlays
            .get(&path)
            .map(|text| mint_core::paths::normalise_text(text))
            .or_else(|| mint_core::paths::read_text(&path).ok());
        let view = diagnostic.view(source.as_deref());
        all.entry(key(&uri(&path))).or_default().push((
            diagnostic.code.to_owned(),
            match diagnostic.severity {
                mint_core::diagnostics::Severity::Error => 1,
                mint_core::diagnostics::Severity::Warning => 2,
            },
            view.line as u64 - 1,
            view.column as u64 - 1,
            diagnostic.message.clone(),
        ));
    }
    for list in all.values_mut() {
        list.sort();
    }
    all
}

fn shown(client: &Client) -> Shown {
    let mut all = Shown::new();
    for (file, list) in &client.diagnostics {
        if list.is_empty() {
            continue;
        }
        let mut entries: Vec<_> = list
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic["code"].as_str().unwrap().to_owned(),
                    diagnostic["severity"].as_u64().unwrap(),
                    diagnostic["range"]["start"]["line"].as_u64().unwrap(),
                    diagnostic["range"]["start"]["character"].as_u64().unwrap(),
                    diagnostic["message"]
                        .as_str()
                        .unwrap()
                        .lines()
                        .next()
                        .unwrap_or("")
                        .to_owned(),
                )
            })
            .collect();
        entries.sort();
        all.insert(file.clone(), entries);
    }
    all
}

/// Byte offset of a zero-based `(line, character)` in ASCII text.
fn offset(text: &str, line: usize, character: usize) -> usize {
    let mut start = 0;
    for _ in 0..line {
        start += text[start..]
            .find('\n')
            .map_or(text.len() - start, |at| at + 1);
    }
    let length = text[start..].find('\n').unwrap_or(text.len() - start);
    start + character.min(length)
}

const SNIPPETS: &[&str] = &[
    "",
    "x",
    "\n",
    "Nope.Go()\n",
    "end\n",
    "(",
    "className Zed\n",
    " + 1",
    "    return C0003.Twice(2)\n",
    "var loose: string\n",
    "func _init()\n    task.wait()\nend\n",
    "\r\n",
];

/// M3.4: after any sequence of edits, opens, closes, saves and changes on
/// disk, the editor shows exactly what a fresh check of the same text
/// reports. `MINT_PROP_SEED` picks the first seed, `MINT_PROP_RUNS` how many.
#[test]
fn after_random_edits_the_editor_shows_what_a_fresh_check_reports() {
    let first: u64 = std::env::var("MINT_PROP_SEED")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(1);
    let runs: u64 = std::env::var("MINT_PROP_RUNS")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(4);
    const CLASSES: usize = 10;
    const STEPS: usize = 60;
    // How many comparisons saw at least one diagnostic, and how many none:
    // the test means little if the edits never break or never mend anything.
    let (mut with, mut without) = (0, 0);
    for seed in first..first + runs {
        // Even seeds report every lint for unsaved text, so the editor can be
        // compared with the oracle after every few steps; odd seeds use the
        // default (lints wait for the save) and are compared once everything
        // is saved.
        let live = seed % 2 == 0;
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let project = TempProject::empty("property");
        big_project::write(&project.0, CLASSES);
        let paths: Vec<PathBuf> = (0..CLASSES)
            .map(|index| project.0.join(big_project::class_path(index)))
            .collect();
        let mut client = Client::start();
        client.initialize(
            json!({}),
            json!({"luauLsp": false, "debounceMs": 0, "onChange": if live { "all" } else { "saved" }}),
        );
        // The editor's side: text and version of each open document.
        let mut open: BTreeMap<PathBuf, (String, i64)> = BTreeMap::new();
        let mut trace = Vec::new();
        // A project is loaded while one of its documents is open, so one
        // document is open throughout.
        let text = std::fs::read_to_string(&paths[0]).unwrap();
        client.open(&paths[0], &text);
        open.insert(paths[0].clone(), (text, 1));
        for step in 0..STEPS {
            let index = rng.below(CLASSES);
            let path = paths[index].clone();
            match rng.below(10) {
                0 | 1 if !open.contains_key(&path) => {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    client.open(&path, &text);
                    open.insert(path, (text, 1));
                    trace.push(format!("open {index}"));
                }
                2 if open.len() > 1 && open.contains_key(&path) => {
                    client.close(&path);
                    open.remove(&path);
                    trace.push(format!("close {index}"));
                }
                3 | 6 => {
                    if let Some((text, version)) = open.get_mut(&path) {
                        *text = big_project::class_text(index, step);
                        *version += 1;
                        client.change(&path, *version, text);
                        trace.push(format!("restore {index}"));
                    }
                }
                4 => {
                    if let Some((text, _)) = open.get(&path) {
                        std::fs::write(&path, text).unwrap();
                        client.save(&path);
                        trace.push(format!("save {index}"));
                    }
                }
                5 if !open.contains_key(&path) => {
                    // Another program changes a file the editor has not open.
                    let text = if rng.below(2) == 0 {
                        big_project::class_text(index, step)
                            .replace("return label", "return Gone.label")
                    } else {
                        big_project::class_text(index, step)
                    };
                    std::fs::write(&path, text).unwrap();
                    client.notify(
                        "workspace/didChangeWatchedFiles",
                        json!({"changes": [{"uri": uri(&path), "type": 2}]}),
                    );
                    trace.push(format!("disk {index}"));
                }
                _ => {
                    if let Some((text, version)) = open.get_mut(&path) {
                        let lines = text.matches('\n').count() + 1;
                        let from = (rng.below(lines), rng.below(40));
                        let to = if rng.below(3) == 0 {
                            (from.0 + rng.below(3), rng.below(40))
                        } else {
                            (from.0, from.1 + rng.below(6))
                        };
                        let snippet = SNIPPETS[rng.below(SNIPPETS.len())];
                        let (a, b) = (offset(text, from.0, from.1), offset(text, to.0, to.1));
                        text.replace_range(a..b.max(a), snippet);
                        *version += 1;
                        client.edit(
                            &path,
                            *version,
                            (from.0 as u64, from.1 as u64),
                            (to.0 as u64, to.1 as u64),
                            snippet,
                        );
                        trace.push(format!("edit {index} {from:?}..{to:?} {snippet:?}"));
                    }
                }
            }
            if live && step % 7 == 6 {
                client.settle();
                let overlays: BTreeMap<PathBuf, String> = open
                    .iter()
                    .map(|(path, (text, _))| (path.clone(), text.clone()))
                    .collect();
                let expected = oracle(&project.0, &overlays);
                if expected.is_empty() {
                    without += 1
                } else {
                    with += 1
                }
                assert_eq!(
                    shown(&client),
                    expected,
                    "seed {seed}, after step {step}\n{}",
                    trace.join("\n")
                );
            }
        }
        // Every third seed mends the whole project first and leaves one lint
        // in it, so the final comparison is about warnings, not errors.
        if seed % 3 == 0 {
            for (index, path) in paths.iter().enumerate() {
                let mut text = big_project::class_text(index, STEPS);
                if index == 0 {
                    text.push_str("func _init()\n    task.wait()\nend\n");
                }
                match open.get_mut(path) {
                    Some((held, version)) => {
                        *held = text;
                        *version += 1;
                        client.change(path, *version, held);
                    }
                    None => {
                        std::fs::write(path, text).unwrap();
                        client.notify(
                            "workspace/didChangeWatchedFiles",
                            json!({"changes": [{"uri": uri(path), "type": 2}]}),
                        );
                    }
                }
            }
        }
        // Save everything; the editor then shows the saved project.
        for (path, (text, _)) in &open {
            std::fs::write(path, text).unwrap();
            client.save(path);
        }
        client.settle();
        let expected = oracle(&project.0, &BTreeMap::new());
        if seed % 3 == 0 {
            let codes: Vec<&str> = expected
                .values()
                .flatten()
                .map(|entry| entry.0.as_str())
                .collect();
            assert_eq!(
                codes,
                ["MINT0420"],
                "seed {seed}: the mended project has one lint"
            );
        }
        if expected.is_empty() {
            without += 1
        } else {
            with += 1
        }
        assert_eq!(
            shown(&client),
            expected,
            "seed {seed}, after saving everything\n{}",
            trace.join("\n")
        );
        // What an open document shows is stamped with its current version.
        for (path, (_, version)) in &open {
            if client.shown(path).is_empty() {
                continue;
            }
            let last = client
                .publishes
                .iter()
                .rev()
                .find(|publish| key(publish["uri"].as_str().unwrap()) == key(&uri(path)))
                .unwrap();
            assert_eq!(last["version"], *version, "seed {seed}: {last}");
        }
        assert_eq!(client.shutdown(), 0, "seed {seed}");
        assert!(
            !client.log().contains("internal"),
            "seed {seed}: {}",
            client.log()
        );
    }
    println!("comparisons with diagnostics: {with}, without: {without}");
    if runs >= 4 {
        assert!(with > 0 && without > 0, "with {with}, without {without}");
    }
}
