//! Round 8, M2: completion from Mint's own index, over the protocol.
//!
//! What fits where is decided in `mint_core::complete` and is tested there
//! against the compiler (`crates/mint-core/tests/complete_properties.rs`).
//! These sessions test what the server adds: the request and the shape of
//! the answer, the columns, where the project's text comes from (unsaved
//! buffers, the last check, the disk), and one case for each context.
//!
//! luau-lsp is switched off in every session: nothing here is its answer.
mod support;

use serde_json::{Value, json};
use std::path::PathBuf;
use support::{Client, TempProject, uri};

const PLAIN: &str = "className Plain\nvar hp: number = 1\nsignal Changed(value: number)\nfunc Act(times: number): boolean\n    hp += times\n    return true\nend\n";
const HEALTH: &str = "extends Component\nclassName Health\nfunc Heal()\nend\n";
const CONTRACT: &str = "interface Contract\nfunc Method(): boolean\nend\n";
const STATE: &str = "enum State\n    Idle\n    Running\nend\n";
const ENEMY: &str = "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 100\n";
const INV: &str = "className Inv\nfunc Add(item: string)\n    print(item)\nend\nfunc Remove(item: string)\n    print(item)\nend\nprivate func Hidden()\nend\nstatic func Make(): number\n    return 1\nend\n";
const GUARD: &str = "@server\nclassName Guard\nfunc Watch()\nend\n";

const FILES: [(&str, &str); 7] = [
    ("Guard.mint", GUARD),
    ("Plain.mint", PLAIN),
    ("Health.mint", HEALTH),
    ("Contract.mint", CONTRACT),
    ("State.mint", STATE),
    ("Enemy.mint", ENEMY),
    ("Inv.mint", INV),
];

struct Stage {
    project: TempProject,
    client: Client,
    /// Documents that are open, with the version last sent.
    open: Vec<(PathBuf, i64)>,
}

impl Stage {
    fn with(tag: &str, files: &[(&str, &str)], capabilities: Value) -> Self {
        let project = TempProject::new(tag, "plugins = replication\n", files);
        let mut client = Client::start();
        client.initialize(capabilities, json!({"debounceMs": 20, "luauLsp": false}));
        Self {
            project,
            client,
            open: vec![],
        }
    }

    fn new(tag: &str) -> Self {
        let mut stage = Self::with(tag, &FILES, json!({}));
        // One check, so the server has indexed the project.
        stage.set("Plain.mint", PLAIN);
        stage.client.settle();
        assert!(
            stage.client.all_codes().is_empty(),
            "{:?}",
            stage.client.all_codes()
        );
        stage
    }

    /// Make `text` the editor's buffer of `name`, without saving it.
    fn set(&mut self, name: &str, text: &str) {
        let path = self.project.path(name);
        match self.open.iter_mut().find(|(open, _)| *open == path) {
            Some((_, version)) => {
                *version += 1;
                self.client.change(&path, *version, text);
            }
            None => {
                self.client.open(&path, text);
                self.open.push((path, 1));
            }
        }
    }

    /// Type `text` into `name` and ask for completion where `|` stands. The
    /// answer is asked for at once: no check is waited for.
    fn ask(&mut self, name: &str, text: &str) -> Value {
        let at = text.find('|').expect("a cursor");
        let clean = format!("{}{}", &text[..at], &text[at + 1..]);
        self.set(name, &clean);
        let line = text[..at].matches('\n').count();
        let before = text[..at].rsplit('\n').next().unwrap();
        self.client.result(
            "textDocument/completion",
            json!({
                "textDocument": {"uri": uri(&self.project.path(name))},
                "position": {"line": line, "character": before.encode_utf16().count()},
            }),
        )
    }

    fn labels(&mut self, name: &str, text: &str) -> Vec<String> {
        labels(&self.ask(name, text))
    }
}

fn labels(answer: &Value) -> Vec<String> {
    assert_eq!(answer["isIncomplete"], false, "{answer}");
    answer["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no item list in {answer}"))
        .iter()
        .map(|item| item["label"].as_str().unwrap().to_owned())
        .collect()
}

fn item<'a>(answer: &'a Value, label: &str) -> &'a Value {
    answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == label)
        .unwrap_or_else(|| panic!("no item {label} in {answer}"))
}

fn nothing() -> Value {
    json!({"isIncomplete": false, "items": []})
}

fn has(labels: &[String], label: &str) -> bool {
    labels.iter().any(|found| found == label)
}

#[test]
fn the_server_announces_completion_with_the_at_sign_as_its_trigger() {
    let mut client = Client::start();
    let result = client.initialize(json!({}), json!({"luauLsp": false}));
    assert_eq!(
        result["capabilities"]["completionProvider"],
        json!({"triggerCharacters": ["@", ":", " "]})
    );
    assert_eq!(client.shutdown(), 0);
}

#[test]
fn the_start_of_a_line_offers_the_keywords_that_fit_there() {
    let mut stage = Stage::new("complete-keywords");
    // A new file that is not on disk and that no check has seen.
    let empty = stage.ask("Fresh.mint", "|");
    let found = labels(&empty);
    for expected in [
        "extends",
        "className",
        "use",
        "implements",
        "service",
        "tags",
        "enum",
        "struct",
        "interface",
        "var",
        "func",
        "signal",
        "on",
        "has",
    ] {
        assert!(
            has(&found, expected),
            "{expected} is missing from {found:?}"
        );
    }
    for unexpected in ["local", "override", "requires", "end", "return"] {
        assert!(!has(&found, unexpected), "{unexpected} is in {found:?}");
    }
    // One item, whole: plain text that replaces nothing, in the list's order.
    let position = json!({"line": 0, "character": 0});
    assert_eq!(
        *item(&empty, "className"),
        json!({
            "label": "className",
            "kind": 14,
            "detail": "the name of this class",
            "sortText": "0001",
            "filterText": "className",
            "insertTextFormat": 1,
            "textEdit": {"range": {"start": position, "end": position}, "newText": "className"},
        })
    );
    assert_eq!(found[0], "extends");
    assert_eq!(item(&empty, "extends")["sortText"], "0000");

    // Below a member the header is over; above a header line no member fits.
    let found = stage.labels("Fresh.mint", "className Fresh\nvar a: number = 1\n|\n");
    assert!(has(&found, "var") && has(&found, "func"), "{found:?}");
    assert!(!has(&found, "tags") && !has(&found, "extends"), "{found:?}");
    let found = stage.labels("Fresh.mint", "|\nclassName Fresh\nvar a: number = 1\n");
    assert!(has(&found, "tags") && has(&found, "extends"), "{found:?}");
    assert!(
        !has(&found, "var") && !has(&found, "className"),
        "{found:?}"
    );
    // A word that has been started is replaced from its first letter.
    let started = stage.ask("Fresh.mint", "className Fresh\n    sig|\n");
    assert_eq!(
        item(&started, "signal")["textEdit"],
        json!({
            "range": {"start": {"line": 1, "character": 4}, "end": {"line": 1, "character": 7}},
            "newText": "signal",
        })
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn annotations_follow_the_at_sign_and_depend_on_the_class() {
    let mut stage = Stage::new("complete-annotations");
    // A class without a side: either side, and `@ready` on a field.
    let answer = stage.ask("Fresh.mint", "@|\nclassName Fresh\n");
    assert_eq!(labels(&answer), ["server", "client"]);
    assert_eq!(item(&answer, "server")["kind"], 10);
    let found = stage.labels("Fresh.mint", "className Fresh\nvar a: number = 1\n@|\n");
    assert_eq!(found, ["ready"]);
    // A server class: `@replicated` for the class or a field, `@remote`.
    let found = stage.labels("Fresh.mint", "@server\n@|\nclassName Fresh\n");
    assert_eq!(found, ["replicated"]);
    let answer = stage.ask(
        "Fresh.mint",
        "@server\nclassName Fresh\nvar a: number = 1\n@re|\n",
    );
    assert_eq!(labels(&answer), ["ready", "replicated", "remote"]);
    assert_eq!(
        item(&answer, "replicated")["textEdit"],
        json!({
            "range": {"start": {"line": 3, "character": 1}, "end": {"line": 3, "character": 3}},
            "newText": "replicated",
        }),
        "the `@` stays; the letters after it are replaced"
    );
    // A client class: a remote runs on clients, and the class can be a view
    // of a replicated server class.
    let found = stage.labels("Fresh.mint", "@client\n@|\nclassName Fresh\n");
    assert_eq!(found, ["bind"]);
    assert_eq!(
        stage.labels("Fresh.mint", "@client\n@bind(|\nclassName Fresh\n"),
        ["Enemy"]
    );
    let found = stage.labels(
        "Fresh.mint",
        "@client\nclassName Fresh\nfunc F()\nend\n@|\n",
    );
    assert_eq!(found, ["ready", "remote(to = all)"]);
    // After an annotation, the declarations it can stand on.
    assert_eq!(
        stage.labels("Fresh.mint", "@server\nclassName Fresh\n@remote |\n"),
        ["static"]
    );
    assert_eq!(
        stage.labels(
            "Fresh.mint",
            "@server\nclassName Fresh\n@remote\nstatic |\n"
        ),
        ["func"]
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn reference_targets_are_the_names_of_the_kind_that_fits() {
    let mut stage = Stage::new("complete-targets");
    // Classes; not the component, the interface, the enum or a server class.
    let answer = stage.ask("Fresh.mint", "extends |\nclassName Fresh\n");
    assert_eq!(labels(&answer), ["Inv", "Plain", "System", "Component"]);
    assert_eq!(item(&answer, "Plain")["kind"], 7);
    let answer = stage.ask("Fresh.mint", "use |\nclassName Fresh\n");
    assert_eq!(labels(&answer), ["Health"]);
    assert_eq!(item(&answer, "Health")["kind"], 9);
    let answer = stage.ask("Fresh.mint", "implements |\nclassName Fresh\n");
    assert_eq!(labels(&answer), ["Contract"]);
    assert_eq!(item(&answer, "Contract")["kind"], 8);
    // The name of the file, once.
    assert_eq!(stage.labels("Fresh.mint", "className |\n"), ["Fresh"]);
    // A server class may also own a server class. A replicated class is
    // left out: the engine offers only what it has seen compile.
    assert_eq!(
        stage.labels("Fresh.mint", "@server\nclassName Fresh\nhas thing := |\n"),
        ["Guard", "Inv", "Plain"]
    );
    assert_eq!(
        stage.labels("Fresh.mint", "className Fresh\nhas thing := |\n"),
        ["Inv", "Plain"]
    );
    // Public instance methods of the owned class, each once.
    let answer = stage.ask(
        "Fresh.mint",
        "className Fresh\nhas inv := Inv.new() delegates |\n",
    );
    assert_eq!(labels(&answer), ["Add", "Remove"]);
    assert_eq!(item(&answer, "Add")["kind"], 2);
    assert_eq!(
        stage.labels(
            "Fresh.mint",
            "className Fresh\nhas inv := Inv.new() delegates Add, |\n"
        ),
        ["Remove"]
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn handlers_and_overrides_are_inserted_with_their_parameters() {
    let mut stage = Stage::new("complete-handlers");
    let answer = stage.ask("Fresh.mint", "extends Plain\nclassName Fresh\non |\n");
    let found = labels(&answer);
    assert_eq!(found[0], "Changed", "the parent's signal comes first");
    assert_eq!(
        item(&answer, "Changed")["textEdit"]["newText"],
        "Changed(value: number)"
    );
    assert_eq!(item(&answer, "Changed")["detail"], "signal of Plain");
    assert_eq!(item(&answer, "Changed")["kind"], 23);
    assert_eq!(
        item(&answer, "Heartbeat")["textEdit"]["newText"],
        "Heartbeat(deltaTime: number)"
    );
    assert!(has(&found, "Startup"), "{found:?}");
    for sided in ["Shutdown", "RenderStepped", "PreRender"] {
        assert!(
            !has(&found, sided),
            "a shared class has no {sided}: {found:?}"
        );
    }
    // The events of the side the class is on.
    let found = stage.labels("Fresh.mint", "@server\nclassName Fresh\non |\n");
    assert!(
        has(&found, "Shutdown") && !has(&found, "RenderStepped"),
        "{found:?}"
    );
    let found = stage.labels("Fresh.mint", "@client\nclassName Fresh\non |\n");
    assert!(
        has(&found, "RenderStepped") && !has(&found, "Shutdown"),
        "{found:?}"
    );
    // An event that has its handler is not offered a second time.
    let found = stage.labels(
        "Fresh.mint",
        "className Fresh\non Heartbeat(deltaTime: number)\nend\non |\n",
    );
    assert!(
        !has(&found, "Heartbeat") && has(&found, "Stepped"),
        "{found:?}"
    );

    let answer = stage.ask(
        "Fresh.mint",
        "extends Plain\nclassName Fresh\noverride func |\n",
    );
    assert_eq!(labels(&answer), ["Act"]);
    assert_eq!(
        item(&answer, "Act")["textEdit"]["newText"],
        "Act(times: number): boolean"
    );
    // Without a parent there is nothing to override, and `override` itself
    // is not offered.
    assert_eq!(
        stage.ask("Fresh.mint", "className Fresh\noverride func |\n"),
        nothing()
    );
    let found = stage.labels("Fresh.mint", "className Fresh\n|\n");
    assert!(!has(&found, "override"), "{found:?}");
    let found = stage.labels("Fresh.mint", "extends Plain\nclassName Fresh\n|\n");
    assert!(has(&found, "override"), "{found:?}");
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn modifiers_services_and_statements() {
    let mut stage = Stage::new("complete-modifiers");
    assert_eq!(
        stage.labels("Fresh.mint", "className Fresh\nprivate |\n"),
        ["var", "static", "reactive", "func"]
    );
    assert_eq!(
        stage.labels("Fresh.mint", "className Fresh\nprivate static |\n"),
        ["var"]
    );
    // Services of the side: a shared class runs on both.
    let answer = stage.ask("Fresh.mint", "service |\nclassName Fresh\n");
    let found = labels(&answer);
    assert!(
        has(&found, "RunService") && has(&found, "Players"),
        "{found:?}"
    );
    assert!(!has(&found, "ServerStorage"), "{found:?}");
    assert_eq!(item(&answer, "RunService")["detail"], "Roblox service");
    let found = stage.labels(
        "Fresh.mint",
        "@server\nservice RunService, |\nclassName Fresh\n",
    );
    assert!(
        has(&found, "ServerStorage") && !has(&found, "RunService"),
        "{found:?}"
    );

    // In a function body: the keywords a statement starts with, at the
    // start of a statement and nowhere else.
    let body = |line: &str| format!("className Fresh\nfunc F(a: number)\n{line}\nend\n");
    assert_eq!(
        stage.labels("Fresh.mint", &body("    |")),
        [
            "local", "if", "for", "while", "repeat", "F", "Fresh", "Contract", "Health", "Inv",
            "Plain", "State"
        ]
    );
    let started = stage.ask("Fresh.mint", &body("    wh|"));
    assert_eq!(
        item(&started, "while")["textEdit"],
        json!({
            "range": {"start": {"line": 2, "character": 4}, "end": {"line": 2, "character": 6}},
            "newText": "while",
        })
    );
    // Where a value is written: the names of the class and of the project
    // that the compiler accepts there (the classes of other sides are not
    // among them), and no statement keyword.
    let names = ["F", "Fresh", "Contract", "Health", "Inv", "Plain", "State"];
    for inside in ["    local b = |", "    local b = a + |", "    print(|"] {
        assert_eq!(
            stage.labels("Fresh.mint", &body(inside)),
            names,
            "{inside:?}"
        );
    }
    let class = "className Fresh\nvar hp: number = 1\nsignal Hit(by: number)\nfunc F(a: number)\n    local b = |\nend\nprivate func G()\nend\n";
    let answer = stage.ask("Fresh.mint", class);
    assert_eq!(
        labels(&answer),
        [
            "hp", "F", "G", "Hit", "Fresh", "Contract", "Health", "Inv", "Plain", "State"
        ]
    );
    assert_eq!(item(&answer, "hp")["kind"], 5);
    assert_eq!(item(&answer, "F")["kind"], 2);
    assert_eq!(item(&answer, "Hit")["kind"], 23);
    assert_eq!(item(&answer, "State")["kind"], 13);
    assert_eq!(item(&answer, "Plain")["detail"], "class (shared)");
    // Nothing: a line that continues the one before, after `return`, a
    // member (luau-lsp's, and this project has none), a name being declared.
    for inside in [
        "    local b = a +\n    |",
        "    return a\n    |",
        "    a.|",
        "    local |",
    ] {
        assert_eq!(
            stage.ask("Fresh.mint", &body(inside)),
            nothing(),
            "{inside:?}"
        );
    }
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn packages_and_declaration_blocks() {
    let mut stage = Stage::with("complete-packages", &FILES, json!({}));
    // The mapping file, next to mint.config: two shared aliases and one of
    // the server realm. Completion reads it per request, so no check has
    // to run first.
    std::fs::create_dir_all(stage.project.0.join("Packages")).unwrap();
    for alias in ["Promise", "Signal", "ServerOnly"] {
        std::fs::write(
            stage
                .project
                .0
                .join("Packages")
                .join(format!("{alias}.lua")),
            "return {}\n",
        )
        .unwrap();
    }
    std::fs::write(
        stage.project.0.join("mint-packages.json"),
        "{\n  \"Promise\": { \"$path\": \"Packages/Promise.lua\", \"realm\": \"shared\", \"source\": \"manual\" },\n  \"ServerOnly\": { \"$path\": \"Packages/ServerOnly.lua\", \"realm\": \"server\", \"source\": \"wally\", \"from\": \"ServerOnly\" },\n  \"Signal\": { \"$path\": \"Packages/Signal.lua\", \"realm\": \"shared\", \"source\": \"wally\", \"from\": \"Signal\" }\n}\n",
    )
    .unwrap();

    let shared = stage.ask("Fresh.mint", "className Fresh\npackage |\n");
    assert_eq!(labels(&shared), ["Promise", "Signal"]);
    assert_eq!(item(&shared, "Promise")["kind"], 9);
    assert_eq!(item(&shared, "Promise")["detail"], "package (shared)");
    assert_eq!(item(&shared, "Promise")["filterText"], "Promise");
    // A server class may name the server realm too.
    assert_eq!(
        stage.labels("Guard.mint", "@server\nclassName Guard\npackage |\n"),
        ["Promise", "ServerOnly", "Signal"]
    );
    // After a comma, the aliases not on the line.
    assert_eq!(
        stage.labels("Fresh.mint", "className Fresh\npackage Promise, |\n"),
        ["Signal"]
    );
    // A name the mapping does not hold ends the line.
    assert_eq!(
        stage.ask("Fresh.mint", "className Fresh\npackage Morpork, |\n"),
        nothing()
    );

    // Every line of a block is a name position: the first line, a blank
    // line, a line after a comma, the opening line with names on it.
    assert_eq!(
        stage.labels("Fresh.mint", "className Fresh\npackage {\n    |\n}\n"),
        ["Promise", "Signal"]
    );
    assert_eq!(
        stage.labels(
            "Fresh.mint",
            "className Fresh\npackage {\n    Promise,\n    |\n}\n"
        ),
        ["Signal"]
    );
    assert_eq!(
        stage.labels("Fresh.mint", "className Fresh\npackage { Promise, |\n}\n"),
        ["Signal"]
    );
    // A name declared in an earlier block is not offered again.
    assert_eq!(
        stage.labels(
            "Fresh.mint",
            "className Fresh\npackage {\n    Promise,\n}\npackage {\n    |\n}\n"
        ),
        ["Signal"]
    );

    // A block of a package never offers services, and never keywords.
    let found = stage.labels("Fresh.mint", "className Fresh\npackage {\n    |\n}\n");
    for unexpected in ["RunService", "Players", "className", "service", "var"] {
        assert!(!has(&found, unexpected), "{unexpected} in {found:?}");
    }
    // A block of a service offers services, not aliases.
    let found = stage.labels("Fresh.mint", "className Fresh\nservice {\n    |\n}\n");
    assert!(
        has(&found, "RunService") && has(&found, "Players") && !has(&found, "ServerStorage"),
        "{found:?}"
    );
    let found = stage.labels(
        "Fresh.mint",
        "className Fresh\nservice {\n    RunService,\n    |\n}\n",
    );
    assert!(
        !has(&found, "RunService") && has(&found, "Players"),
        "{found:?}"
    );
    for unexpected in ["Promise", "Signal"] {
        assert!(!has(&found, unexpected), "{unexpected} in {found:?}");
    }
    // A service declared on an earlier line is not offered again, and a
    // service block on a server class may name server-realm services.
    let found = stage.labels(
        "Guard.mint",
        "@server\nclassName Guard\nservice {\n    |\n}\n",
    );
    assert!(has(&found, "ServerStorage"), "{found:?}");
    let found = stage.labels(
        "Fresh.mint",
        "className Fresh\nservice Players\nservice {\n    |\n}\n",
    );
    assert!(!has(&found, "Players"), "{found:?}");
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn nothing_is_offered_where_the_context_is_not_known() {
    let mut stage = Stage::new("complete-nothing");
    // Round 15D: a field's initializer expression now offers visible project names.
    let field_val = stage.ask("Fresh.mint", "className Fresh\nvar a: number = |\n");
    assert!(
        field_val["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|it| it["label"] == "Plain")),
        "{field_val}"
    );
    for text in [
        // A comment, a string.
        "className Fresh\n-- on |\n",
        "className Fresh\nvar a: string = \"on |\n",
        // The middle of a line.
        "className Fresh\non | Heartbeat()\nend\n",
        "exten|ds Plain\nclassName Fresh\n",
        // Words that are not a declaration so far.
        "className Fresh\nreactive private |\n",
        "className Fresh\nextends Plain |\n",
        "className Fresh\nfrobnicate |\n",
        // An annotation that does not fit the class.
        "className Fresh\n@replicated |\n",
        // A header line below the first member.
        "className Fresh\nvar a: number = 1\nextends |\n",
        // Files that are not classes.
        "enum Fresh\n    |\nend\n",
        "struct Fresh\n    |\nend\n",
        "interface Fresh\n|\nend\n",
    ] {
        assert_eq!(stage.ask("Fresh.mint", text), nothing(), "{text:?}");
    }
    // Known contexts where nothing fits: an empty list as well.
    assert_eq!(
        stage.ask(
            "Fresh.mint",
            "extends Component\nclassName Fresh\nhas a := |\n"
        ),
        nothing(),
        "a component owns nothing"
    );
    // A position outside the text.
    let fresh = uri(&stage.project.path("Fresh.mint"));
    for position in [
        json!({"line": 99, "character": 0}),
        json!({"line": 0, "character": 99}),
    ] {
        let answer = stage.client.result(
            "textDocument/completion",
            json!({"textDocument": {"uri": fresh}, "position": position}),
        );
        assert_eq!(answer["isIncomplete"], false, "{position}: {answer}");
    }
    // A document that is not open, and a request without a position.
    let closed = uri(&stage.project.path("Health.mint"));
    for params in [
        json!({"textDocument": {"uri": closed}, "position": {"line": 0, "character": 0}}),
        json!({"textDocument": {"uri": fresh}}),
        json!({}),
    ] {
        assert_eq!(
            stage
                .client
                .result("textDocument/completion", params.clone()),
            nothing(),
            "{params}"
        );
    }
    // A file that belongs to no project.
    let lonely = TempProject::empty("complete-lonely");
    let path = lonely.0.join("Alone.mint");
    stage.client.open(&path, "");
    assert_eq!(
        stage.client.result(
            "textDocument/completion",
            json!({"textDocument": {"uri": uri(&path)}, "position": {"line": 0, "character": 0}}),
        ),
        nothing()
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn completion_works_while_the_project_has_errors() {
    let mut stage = Stage::new("complete-errors");
    // The file being typed in does not compile, in the line above and in a
    // function below, and another open file is broken too.
    stage.set("Inv.mint", &INV.replace("print(item)", "print(item"));
    let broken =
        "extends Plain\nclassName Fresh\nvar a: number = = 1\non |\nfunc F()\n    local = 3\nend\n";
    let answer = stage.ask("Fresh.mint", broken);
    assert_eq!(labels(&answer)[0], "Changed");
    stage.client.settle();
    assert!(
        !stage
            .client
            .codes(&stage.project.path("Fresh.mint"))
            .is_empty(),
        "the file has errors: {:?}",
        stage.client.all_codes()
    );
    // The same answer after the check that failed.
    assert_eq!(stage.ask("Fresh.mint", broken), answer);
    assert_eq!(
        stage.labels(
            "Fresh.mint",
            "className Fresh\nvar a: number = = 1\nhas inv := Inv.new() delegates |\n"
        ),
        ["Add", "Remove"],
        "Inv's members are read from its buffer although its body is broken"
    );
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn a_project_that_never_compiled_is_read_from_the_disk() {
    // `Wrong.mint` has a header no check can index, from the start: the
    // server never gets a list of the project's files from a check.
    let mut files = FILES.to_vec();
    files.push(("Wrong.mint", "className Wrong\nclassName Again\nextends\n"));
    let mut stage = Stage::with("complete-never", &files, json!({}));
    stage.set("Fresh.mint", "");
    stage.client.settle();
    assert!(
        !stage.client.all_codes().is_empty(),
        "the project does not compile"
    );
    assert_eq!(
        stage.labels("Fresh.mint", "use |\nclassName Fresh\n"),
        ["Health"]
    );
    let found = stage.labels("Fresh.mint", "extends |\nclassName Fresh\n");
    assert!(has(&found, "Plain") && has(&found, "Inv"), "{found:?}");
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn completion_reads_unsaved_buffers_of_other_files() {
    let mut stage = Stage::new("complete-unsaved");
    // Plain is renamed in its buffer and gets a second signal; not saved.
    stage.set(
        "Plain.mint",
        &PLAIN
            .replace("className Plain", "className Renamed")
            .replace("signal Changed", "signal Moved()\nsignal Changed"),
    );
    // A file that exists only in the editor.
    stage.set(
        "Novel.mint",
        "extends Component\nclassName Novel\nfunc Go()\nend\n",
    );
    // Asked at once: no check has seen either text.
    let found = stage.labels("Fresh.mint", "extends |\nclassName Fresh\n");
    assert_eq!(found, ["Inv", "Renamed", "System", "Component"]);
    assert_eq!(
        stage.labels("Fresh.mint", "use |\nclassName Fresh\n"),
        ["Health", "Novel"]
    );
    let found = stage.labels("Fresh.mint", "extends Renamed\nclassName Fresh\non |\n");
    assert_eq!(found[..2], ["Moved", "Changed"]);
    // The buffer is closed without saving: the file on disk counts again
    // once the project has been checked.
    let plain = stage.project.path("Plain.mint");
    stage.client.close(&plain);
    stage.client.settle();
    let found = stage.labels("Fresh.mint", "extends |\nclassName Fresh\n");
    assert_eq!(found, ["Inv", "Plain", "System", "Component"]);
    assert_eq!(stage.client.shutdown(), 0);
}

#[test]
fn columns_are_counted_in_the_encoding_of_the_session() {
    // UTF-16, the default: the emoji before the cursor is two units.
    let line = "has inv := Inv.new(\"\u{1F600}é\") delegates Ad";
    let text = format!("className Fresh\r\n{line}|\r\n");
    let mut stage = Stage::new("complete-utf16");
    let answer = stage.ask("Fresh.mint", &text);
    assert_eq!(labels(&answer), ["Add", "Remove"]);
    let end = line.encode_utf16().count();
    assert_eq!(
        item(&answer, "Add")["textEdit"]["range"],
        json!({"start": {"line": 1, "character": end - 2}, "end": {"line": 1, "character": end}})
    );
    assert_eq!(stage.client.shutdown(), 0);

    // UTF-8, when the editor offers it: bytes.
    let mut stage = Stage::with(
        "complete-utf8",
        &FILES,
        json!({"general": {"positionEncodings": ["utf-8"]}}),
    );
    stage.set("Fresh.mint", &text.replace('|', ""));
    let answer = stage.client.result(
        "textDocument/completion",
        json!({
            "textDocument": {"uri": uri(&stage.project.path("Fresh.mint"))},
            "position": {"line": 1, "character": line.len()},
        }),
    );
    assert_eq!(
        item(&answer, "Add")["textEdit"]["range"],
        json!({"start": {"line": 1, "character": line.len() - 2}, "end": {"line": 1, "character": line.len()}})
    );
    assert_eq!(stage.client.shutdown(), 0);
}
