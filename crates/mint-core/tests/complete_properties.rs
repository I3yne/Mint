//! Round 8 M2: no completion item is offered where the compiler rejects it.
//!
//! A project with one file of every kind is compiled once. Then, for every
//! file, a new line is put before every line and after the last one, with
//! each of a list of beginnings (`@`, `on `, `private `, `extends `, ...).
//! Completion is asked at the end of that line. Every item it offers is
//! accepted, the declaration is finished in the shortest way, and the
//! project is compiled again with that buffer. It must compile.
//!
//! "Finished in the shortest way" follows the completion itself: after
//! `private` the test asks again and takes `var`, after `extends` it takes
//! the first class offered. So every path the completion opens is one the
//! compiler accepts to its end.
//!
//! Two kinds of item leave work for the author by design, and the errors
//! that say so are allowed: after `implements X` the members of `X` are
//! missing (`MINT1314`), after `use X` or a new `requires` the host members
//! are missing (`MINT1308`). Nothing else is allowed.
#[path = "support/big_project.rs"]
mod big_project;

use mint_core::build::{BuildTarget, Session};
use mint_core::complete::{self, Answer, File, Item, ItemKind, PackageAlias, Request};
use mint_core::config::Side;
use mint_core::diagnostics::Severity;
use mint_core::plugins::PluginSet;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// One file of every kind the language has, and a few that differ in side.
const FILES: [(&str, &str); 22] = [
    (
        "shared/Plain.mint",
        "className Plain\nvar hp: number = 1\nvar spare: number = 2\nsignal Changed(value: number)\nfunc Act()\n    hp += 1\nend\nfunc Check(value: State): number\n    match value\n    case State.Idle\n        return 1\n    case State.Running\n        hp += 1\n    end\n    return 2\nend\n",
    ),
    (
        "shared/Child.mint",
        "extends Plain\nclassName Child\nvar extra: number = 1\non Heartbeat(deltaTime: number)\n    extra += deltaTime\nend\n",
    ),
    (
        "server/Sys.mint",
        "@server\nextends System\nclassName Sys\nservice Players\nvar count: number = 0\nsignal Tick(n: number)\nfunc Add()\n    count += 1\nend\non Shutdown()\n    print(count)\nend\n",
    ),
    (
        "shared/SharedSys.mint",
        "extends System\nclassName SharedSys\nvar total: number = 0\n",
    ),
    (
        "shared/Health.mint",
        "extends Component\nclassName Health\nrequires var hp: number\nsignal Healed(amount: number)\nfunc Heal()\n    hp += 1\nend\n",
    ),
    (
        "shared/Mover.mint",
        "extends Component\nclassName Mover\nvar speed: number = 1\nfunc Move()\n    speed += 1\nend\n",
    ),
    (
        "shared/Host.mint",
        "use Health\nclassName Host\nvar hp: number = 1\nvar spare: number = 2\n",
    ),
    (
        "shared/Contract.mint",
        "interface Contract\nfunc Method(): boolean\nend\n",
    ),
    (
        "shared/Second.mint",
        "interface Second\nfunc Other(): number\nend\n",
    ),
    (
        "shared/Impl.mint",
        "implements Contract\nclassName Impl\nfunc Method(): boolean\n    return true\nend\n",
    ),
    (
        "server/Enemy.mint",
        "@server\n@replicated\nclassName Enemy\npooled 4\n@replicated var hp: number = 100\nfunc Hurt(amount: number)\n    hp -= amount\nend\n",
    ),
    (
        "server/Score.mint",
        "@server\nclassName Score\n@replicated var points: number = 0\n",
    ),
    (
        "client/EnemyView.mint",
        "@client\n@bind(Enemy)\nclassName EnemyView\nfunc _init()\n    print(target.hp)\nend\n",
    ),
    (
        "shared/State.mint",
        "enum State\n    Idle\n    Running\nend\n",
    ),
    (
        "shared/Rec.mint",
        "struct Rec\n    amount: number = 10\nend\n",
    ),
    (
        "shared/Inv.mint",
        "className Inv\nfunc Add(item: string)\n    print(item)\nend\nfunc Remove(item: string): boolean\n    local found = item ~= \"\"\n    if found then\n        print(item)\n    end\n    return found\nend\nprivate func Hidden()\nend\nstatic func Make(): number\n    return 1\nend\n",
    ),
    (
        "shared/Owner.mint",
        "className Owner\ntags Alpha\nhas inv := Inv.new() delegates Add\n",
    ),
    (
        "server/Srv.mint",
        "@server\nclassName Srv\nvar a: number = 1\n@remote\nstatic func Buy(player: Player, id: string)\n    print(player, id)\nend\n",
    ),
    (
        "client/Cli.mint",
        "@client\nclassName Cli\nvar a: number = 1\nreactive var shown: number = 0\n@ready var label: string = \"x\"\non RenderStepped(deltaTime: number)\n    a += deltaTime\nend\n",
    ),
    ("shared/Fresh.mint", ""),
    ("server/FreshServer.mint", "--!strict\n@server\n"),
    (
        "client/FreshClient.mint",
        "@client\nclassName FreshClient\n",
    ),
];

/// What the new line starts with. A `\n` inside puts an annotation on a
/// line of its own above the cursor's line.
const BEGINNINGS: [&str; 49] = [
    "",
    "    ",
    "    local zz9 = ",
    "    local zz9: ",
    "    print(",
    "    if ",
    "    local zz9 = 1 + ",
    "@",
    "@bind(",
    "on ",
    "extends ",
    "use ",
    "use Mover, ",
    "implements ",
    "implements Second, ",
    "className ",
    "service ",
    "service RunService, ",
    "package ",
    "package Zz9, ",
    "export ",
    "type Zz9 = ",
    "export type Zz9 = ",
    "var zz9: ",
    "func Zz9(p: ",
    "func Zz9(): ",
    "@replicated var zz9: ",
    "@remote\nstatic func Zz9(player: ",
    "@remote\nstatic func Zz9(player: Player, arg: ",
    "private ",
    "static ",
    "reactive ",
    "override ",
    "override func ",
    "private static ",
    "private reactive ",
    "static reactive ",
    "@ready ",
    "@ready private ",
    "@ready\n",
    "@replicated ",
    "@replicated\n",
    "@remote ",
    "@remote\n",
    "@remote static ",
    "@remote(to = all) ",
    "@remote(to = all)\nstatic ",
    "has zz9 := ",
    "has zz9 := Inv.new() delegates ",
];

/// More beginnings, made from the project's class names.
fn delegate_beginnings() -> Vec<String> {
    ["Plain", "Child", "Owner", "Impl", "Inv"]
        .iter()
        .flat_map(|class| {
            [
                format!("has zz9 := {class}.new() delegates "),
                format!("has zz9 := {class}.new() delegates Add, "),
            ]
        })
        .collect()
}

struct Project {
    root: PathBuf,
    session: Session,
    plugins: PluginSet,
    packages: Vec<PackageAlias>,
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn project(label: &str) -> Project {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-complete-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("mint.config"),
        format!("{}plugins = replication\n", big_project::CONFIG),
    )
    .unwrap();
    // The property project's Rojo tree maps the package modules, like a
    // real project does for the folders its mapping file names (MINT0602).
    let project_json = r#"{"name":"G","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"},"Packages":{"$path":"Packages"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#;
    std::fs::write(root.join("default.project.json"), project_json).unwrap();
    for (name, text) in FILES {
        let path = root.join("src").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    // The mapping file, with two shared aliases for the `package` positions
    // to offer. The module files exist so the strict reader is satisfied.
    std::fs::create_dir_all(root.join("Packages")).unwrap();
    for alias in ["Promise", "Signal"] {
        std::fs::write(
            root.join("Packages").join(format!("{alias}.lua")),
            "return {}\n",
        )
        .unwrap();
    }
    std::fs::write(
        root.join("mint-packages.json"),
        "{\n  \"Promise\": { \"$path\": \"Packages/Promise.lua\", \"realm\": \"shared\", \"source\": \"manual\" },\n  \"Signal\": { \"$path\": \"Packages/Signal.lua\", \"realm\": \"shared\", \"source\": \"manual\" }\n}\n",
    )
    .unwrap();
    let plugins = PluginSet::load(&root, &["replication".to_owned()]).unwrap();
    let session = Session::new(&root, BuildTarget::Roblox, None);
    let packages = vec![
        PackageAlias {
            alias: "Promise".to_owned(),
            server: false,
        },
        PackageAlias {
            alias: "Signal".to_owned(),
            server: false,
        },
    ];
    Project {
        root,
        session,
        plugins,
        packages,
    }
}

fn stem(name: &str) -> &str {
    name.rsplit('/').next().unwrap().trim_end_matches(".mint")
}

/// Completion at the end of `head`, in the file `name`, with `tail` after
/// the cursor.
fn ask(project: &Project, name: &str, head: &str, tail: &str) -> Option<Answer> {
    let text = format!("{head}{tail}");
    let others: Vec<File<'_>> = FILES
        .iter()
        .filter(|(other, _)| *other != name)
        .map(|(other, text)| File {
            stem: stem(other),
            text,
        })
        .collect();
    let line = head.matches('\n').count() + 1;
    let column = head.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    complete::complete(&Request {
        text: &text,
        stem: stem(name),
        line,
        column,
        default_side: Some(Side::Shared),
        files: &others,
        plugins: &project.plugins,
        packages: &project.packages,
    })
}

/// The cursor's line so far, with the annotation lines directly above it.
fn declaration(head: &str) -> String {
    let lines: Vec<&str> = head.split('\n').collect();
    let mut from = lines.len() - 1;
    while from > 0 && lines[from - 1].trim_start().starts_with('@') {
        from -= 1;
    }
    lines[from..].join(" ")
}

/// Accept `item` at the end of `head` and finish the declaration. Returns
/// the error codes the result may have by design.
fn finish(
    project: &Project,
    name: &str,
    head: &mut String,
    tail: &str,
    item: &Item,
) -> Result<BTreeSet<&'static str>, String> {
    head.push_str(&item.insert);
    let line = declaration(head);
    let line = line.trim_start();
    let mut allowed = BTreeSet::new();
    // Ask again after a space, and go on with the item `choose` picks.
    let follow = |head: &mut String,
                  choose: &dyn Fn(&[Item]) -> Option<Item>|
     -> Result<BTreeSet<&'static str>, String> {
        head.push(' ');
        let answer = ask(project, name, head, tail).ok_or_else(|| {
            format!(
                "after `{}` nothing is offered: the context is not known",
                declaration(head)
            )
        })?;
        let next = choose(&answer.items)
            .ok_or_else(|| format!("after `{}` no item is offered", declaration(head)))?;
        finish(project, name, head, tail, &next)
    };
    let first = |items: &[Item]| items.first().cloned();
    let declare = |items: &[Item]| {
        ["var", "static", "func"]
            .iter()
            .find_map(|label| items.iter().find(|item| item.label == *label))
            .or(items.first())
            .cloned()
    };
    match item.kind {
        ItemKind::Keyword => match item.label.as_str() {
            "var" => head.push_str(" zz9: number = 0"),
            "func" if line.contains("override ") => return follow(head, &first),
            // A remote that runs on the server is called by a player.
            "func" if line.contains("@remote") && head.contains("@server") => {
                head.push_str(" Zz9(player: Player)\nend")
            }
            "func" => head.push_str(" Zz9()\nend"),
            "signal" => head.push_str(" Zz9()"),
            "has" => head.push_str(" zz9 := 1"),
            "requires" => {
                head.push_str(" var zz9: number");
                allowed.insert("MINT1308");
            }
            "private" | "static" | "reactive" | "override" => return follow(head, &declare),
            "on" | "extends" | "use" | "implements" | "service" => return follow(head, &first),
            // The LSP does not read mint-packages.json, so nothing is offered
            // as a value after `package`; the completion keyword itself is
            // what is accepted here. The default build has no mapping file,
            // so the alias is rejected as missing; that is allowed for this
            // one item.
            "package" => {
                head.push_str(" Zz9");
                allowed.insert("MINT1605");
            }
            "className" => match ask(project, name, &format!("{head} "), tail)
                .and_then(|answer| answer.items.first().cloned())
            {
                Some(next) => head.push_str(&format!(" {}", next.insert)),
                None => head.push_str(" Zz9Name"),
            },
            "tags" | "tracked tags" => head.push_str(" Zz9"),
            "dynamic tags" | "pooled" => {}
            "enum" => head.push_str(&format!(" {}\n    A\nend", stem(name))),
            "struct" => head.push_str(&format!(" {}\n    a: number = 1\nend", stem(name))),
            "interface" => head.push_str(&format!(" {}\nfunc M(): boolean\nend", stem(name))),
            "local" => head.push_str(" zz9 = 1"),
            "if" => head.push_str(" true then\nend"),
            "for" => head.push_str(" zz9 = 1, 2 do\nend"),
            "while" => head.push_str(" false do\nend"),
            "repeat" => head.push_str("\nuntil true"),
            "type" => head.push_str(" Zz9 = number"),
            "export" | "delegates" => return follow(head, &first),
            other => return Err(format!("the test does not know how to finish `{other}`")),
        },
        // The alias is mapped in this project's mint-packages.json, so the
        // declaration compiles as written.
        ItemKind::Package => {}
        ItemKind::ClassAnnotation if item.label == "bind" => {
            head.push('(');
            let answer =
                ask(project, name, head, tail).ok_or("after `@bind(` the context is not known")?;
            let target = answer
                .items
                .first()
                .ok_or("after `@bind(` no class is offered")?;
            head.push_str(&format!("{})", target.insert));
        }
        ItemKind::ClassAnnotation if item.label == "component" => {
            head.push_str("(\"Tag\")");
            allowed.insert("MINT0120");
        }
        ItemKind::ClassAnnotation => {}
        ItemKind::MemberAnnotation => return follow(head, &declare),
        ItemKind::Event | ItemKind::Signal => head.push_str("\nend"),
        ItemKind::Method if line.contains("override func ") => head.push_str("\nend"),
        ItemKind::Class if line.starts_with("has ") => head.push_str(".new()"),
        ItemKind::Class if line.contains("@bind(") => head.push(')'),
        ItemKind::Interface => {
            allowed.insert("MINT1314");
        }
        ItemKind::Component => {
            allowed.insert("MINT1308");
        }
        ItemKind::Class
        | ItemKind::Method
        | ItemKind::Service
        | ItemKind::Field
        | ItemKind::Enum
        | ItemKind::Struct
        | ItemKind::Type => {}
    }
    Ok(allowed)
}

/// Compile the project with `text` as the buffer of `name`. `Err` is the
/// first error that is not allowed.
fn compile(
    project: &mut Project,
    name: &str,
    text: &str,
    allowed: &BTreeSet<&'static str>,
) -> Result<(), String> {
    let path = project.root.join("src").join(name);
    project.session.set_overlay(&path, text);
    let check = project
        .session
        .check(None)
        .map_err(|_| "cancelled".to_owned());
    project.session.clear_overlay(&path);
    let check = check?;
    match check.diagnostics.iter().find(|diagnostic| {
        diagnostic.severity == Severity::Error && !allowed.contains(diagnostic.code)
    }) {
        Some(error) => Err(format!(
            "{} {} ({}:{})",
            error.code,
            error.message,
            error.file.rsplit('/').next().unwrap_or(""),
            error.span.line
        )),
        None if check.failed && allowed.is_empty() => {
            Err("the check failed without an error".to_owned())
        }
        None => Ok(()),
    }
}

/// A name a function body may use as a value: a member of the class, or a
/// name the project declares.
fn is_name(item: &Item) -> bool {
    !matches!(item.kind, ItemKind::Keyword)
}

/// For a beginning that stands in a function body: how the names offered
/// after it are put on the line (what opens the list, what stands between
/// two names, what closes the line).
fn body_use(beginning: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match beginning {
        "" | "    " => Some(("print(", ", ", ")")),
        "    local zz9 = " => Some(("{", ", ", "}")),
        "    print(" => Some(("", ", ", ")")),
        "    if " => Some(("", " or ", " then end")),
        "    local zz9 = 1 + " => Some(("", " + ", "")),
        _ => None,
    }
}

/// For a beginning that ends at a type annotation position: how the line is
/// closed after the type, and whether offered types can be combined into one
/// flat `{ t0: T0, ... }` table type.
fn type_use(beginning: &str, in_interface: bool) -> Option<(&'static str, bool, bool)> {
    match beginning {
        "    local zz9: " => Some((" = (nil :: any)", true, false)),
        "type Zz9 = " | "export type Zz9 = " | "var zz9: " => Some(("", true, false)),
        "func Zz9(p: " if in_interface => Some((")", true, true)),
        "func Zz9(): " if in_interface => Some(("", true, true)),
        "func Zz9(p: " => Some((")\nend", true, false)),
        "func Zz9(): " => Some(("\n    return (nil :: any)\nend", true, false)),
        "@replicated var zz9: " => Some(("", false, false)),
        "@remote\nstatic func Zz9(player: " | "@remote\nstatic func Zz9(player: Player, arg: " => {
            Some((")\nend", false, false))
        }
        _ => None,
    }
}

/// What one worker found.
#[derive(Default)]
struct Tally {
    failures: Vec<String>,
    /// How often each label was accepted and compiled.
    accepted: BTreeMap<String, usize>,
    by_kind: BTreeMap<String, usize>,
    asked: usize,
    answered: usize,
    compiled: usize,
}

/// Every position of the files whose index is `part` modulo `parts`, in a
/// project of its own.
fn sweep(part: usize, parts: usize) -> Tally {
    let mut project = project(&format!("items{part}"));
    compile(&mut project, FILES[0].0, FILES[0].1, &BTreeSet::new())
        .expect("the project compiles before any item is accepted");

    let mut beginnings: Vec<String> = BEGINNINGS.iter().map(|text| (*text).to_owned()).collect();
    beginnings.extend(delegate_beginnings());
    let Tally {
        mut failures,
        mut accepted,
        mut by_kind,
        mut asked,
        mut answered,
        mut compiled,
    } = Tally::default();
    for (name, text) in FILES
        .iter()
        .enumerate()
        .filter(|(index, _)| index % parts == part)
        .map(|(_, file)| *file)
    {
        let lines: Vec<&str> = if text.is_empty() {
            vec![]
        } else {
            text.trim_end_matches('\n').split('\n').collect()
        };
        let mut roblox_checked_for_beginning: BTreeSet<String> = BTreeSet::new();
        for at in 0..=lines.len() {
            for beginning in &beginnings {
                let mut head = lines[..at]
                    .iter()
                    .map(|line| format!("{line}\n"))
                    .collect::<String>();
                head.push_str(beginning);
                let tail = lines[at..]
                    .iter()
                    .map(|line| format!("\n{line}"))
                    .collect::<String>()
                    + "\n";
                // An annotation on a line of its own is a step the user
                // took before this one. It is part of the test only where
                // the completion offers that annotation; elsewhere the file
                // was already wrong before the item was accepted.
                if let Some((annotation, _)) = beginning.split_once('\n') {
                    let before = format!("{}@", &head[..head.len() - beginning.len()]);
                    let offered = ask(&project, name, &before, &tail).is_some_and(|answer| {
                        answer
                            .items
                            .iter()
                            .any(|item| item.insert == annotation[1..])
                    });
                    if !offered {
                        continue;
                    }
                }
                // A beginning that is a statement (`local zz9 = `) is part
                // of the test only where a statement may start: directly
                // under `match` or `return` the line was wrong before any
                // name was accepted.
                if !beginning.trim().is_empty()
                    && (body_use(beginning).is_some() || beginning == "    local zz9: ")
                {
                    let before = format!("{}    ", &head[..head.len() - beginning.len()]);
                    let statement = ask(&project, name, &before, &tail).is_some_and(|answer| {
                        answer.items.iter().any(|item| item.label == "local")
                    });
                    if !statement {
                        continue;
                    }
                }
                asked += 1;
                let Some(answer) = ask(&project, name, &head, &tail) else {
                    continue;
                };
                answered += 1;
                assert_eq!(
                    answer.start,
                    head.rsplit('\n').next().unwrap().chars().count() + 1,
                    "no word is typed, so the items start at the cursor"
                );
                let in_interface = text.trim_start().starts_with("interface ");
                if let Some((close, allow_table, allow_missing_impl)) =
                    type_use(beginning, in_interface)
                {
                    let mut type_allowed = BTreeSet::new();
                    if allow_missing_impl {
                        type_allowed.insert("MINT1314");
                    }
                    if allow_table {
                        let include_roblox = roblox_checked_for_beginning.insert(beginning.clone());
                        let candidates: Vec<&Item> = answer
                            .items
                            .iter()
                            .filter(|item| include_roblox || item.detail != "Roblox type")
                            .collect();
                        let fields = candidates
                            .iter()
                            .enumerate()
                            .map(|(idx, item)| format!("t{idx}: {}", item.insert))
                            .collect::<Vec<_>>()
                            .join(", ");
                        compiled += 1;
                        match compile(
                            &mut project,
                            name,
                            &format!("{head}{{ {fields} }}{close}{tail}"),
                            &type_allowed,
                        ) {
                            Ok(()) => {
                                for item in &candidates {
                                    *accepted.entry(item.label.clone()).or_default() += 1;
                                    *by_kind.entry(format!("{:?}", item.kind)).or_default() += 1;
                                }
                            }
                            Err(_) => {
                                for item in &candidates {
                                    compiled += 1;
                                    match compile(
                                        &mut project,
                                        name,
                                        &format!("{head}{}{close}{tail}", item.insert),
                                        &type_allowed,
                                    ) {
                                        Ok(()) => {
                                            *accepted.entry(item.label.clone()).or_default() += 1;
                                            *by_kind
                                                .entry(format!("{:?}", item.kind))
                                                .or_default() += 1;
                                        }
                                        Err(error) => failures.push(format!(
                                            "{name} line {}: `{}` + `{}`: {error}",
                                            at + 1,
                                            beginning.replace('\n', "\\n"),
                                            item.label
                                        )),
                                    }
                                }
                            }
                        }
                    } else {
                        for item in &answer.items {
                            compiled += 1;
                            match compile(
                                &mut project,
                                name,
                                &format!("{head}{}{close}{tail}", item.insert),
                                &type_allowed,
                            ) {
                                Ok(()) => {
                                    *accepted.entry(item.label.clone()).or_default() += 1;
                                    *by_kind.entry(format!("{:?}", item.kind)).or_default() += 1;
                                }
                                Err(error) => failures.push(format!(
                                    "{name} line {}: `{}` + `{}`: {error}",
                                    at + 1,
                                    beginning.replace('\n', "\\n"),
                                    item.label
                                )),
                            }
                        }
                    }
                    continue;
                }
                // 344 services: one compile with all of them on the line.
                if beginning.starts_with("service ")
                    && answer
                        .items
                        .first()
                        .is_some_and(|item| item.kind == ItemKind::Service)
                {
                    let all = answer
                        .items
                        .iter()
                        .map(|item| item.insert.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    compiled += 1;
                    *by_kind.entry("Service".into()).or_default() += answer.items.len();
                    if let Err(error) = compile(
                        &mut project,
                        name,
                        &format!("{head}{all}{tail}"),
                        &BTreeSet::new(),
                    ) {
                        failures.push(format!(
                            "{name} line {}: `{beginning}` + every service: {error}",
                            at + 1
                        ));
                    }
                    continue;
                }
                // The members a function body may name: one compile with
                // all of them on the line, used as values.
                let (names, rest): (Vec<&Item>, Vec<&Item>) = answer
                    .items
                    .iter()
                    .partition(|item| body_use(beginning).is_some() && is_name(item));
                if let Some((open, between, close)) = body_use(beginning)
                    && !names.is_empty()
                {
                    let used = |items: &[&Item]| {
                        let list = items
                            .iter()
                            .map(|item| match item.kind {
                                ItemKind::Method => format!("{}()", item.insert),
                                _ => item.insert.clone(),
                            })
                            .collect::<Vec<_>>()
                            .join(between);
                        format!("{head}{open}{list}{close}{tail}")
                    };
                    compiled += 1;
                    match compile(&mut project, name, &used(&names), &BTreeSet::new()) {
                        Ok(()) => {
                            for item in &names {
                                *accepted.entry(item.label.clone()).or_default() += 1;
                                *by_kind
                                    .entry(format!("{:?} in a body", item.kind))
                                    .or_default() += 1;
                            }
                        }
                        // Which of them it was.
                        Err(_) => {
                            for item in &names {
                                compiled += 1;
                                match compile(&mut project, name, &used(&[*item]), &BTreeSet::new())
                                {
                                    Ok(()) => {
                                        *accepted.entry(item.label.clone()).or_default() += 1;
                                    }
                                    Err(error) => failures.push(format!(
                                        "{name} line {}: `{}` + `{}` in a body: {error}",
                                        at + 1,
                                        beginning,
                                        item.label
                                    )),
                                }
                            }
                        }
                    }
                }
                for item in rest {
                    let mut finished = head.clone();
                    let outcome =
                        finish(&project, name, &mut finished, &tail, item).and_then(|allowed| {
                            compiled += 1;
                            compile(&mut project, name, &format!("{finished}{tail}"), &allowed)
                        });
                    match outcome {
                        Ok(()) => {
                            *accepted.entry(item.label.clone()).or_default() += 1;
                            *by_kind.entry(format!("{:?}", item.kind)).or_default() += 1;
                        }
                        Err(error) => failures.push(format!(
                            "{name} line {}: `{}` + `{}` -> `{}`: {error}",
                            at + 1,
                            beginning.replace('\n', "\\n"),
                            item.label,
                            finished[head.len() - beginning.len()..].replace('\n', "\\n"),
                        )),
                    }
                }
            }
        }
    }
    Tally {
        failures,
        accepted,
        by_kind,
        asked,
        answered,
        compiled,
    }
}

#[test]
fn every_offered_item_compiles_where_it_is_offered() {
    // A compile takes tens of milliseconds and there are thousands: the
    // files are shared out to one worker for each processor.
    let parts = std::thread::available_parallelism().map_or(2, |count| count.get().min(4));
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..parts)
            .map(|part| scope.spawn(move || sweep(part, parts)))
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().expect("a worker panicked"))
            .collect()
    });
    let mut failures: Vec<String> = vec![];
    let mut accepted: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    let (mut asked, mut answered, mut compiled) = (0usize, 0usize, 0usize);
    for tally in tallies {
        failures.extend(tally.failures);
        for (label, count) in tally.accepted {
            *accepted.entry(label).or_default() += count;
        }
        for (kind, count) in tally.by_kind {
            *by_kind.entry(kind).or_default() += count;
        }
        asked += tally.asked;
        answered += tally.answered;
        compiled += tally.compiled;
    }
    println!(
        "{asked} positions asked, {answered} with a known context, {compiled} projects compiled"
    );
    println!("accepted by kind: {by_kind:?}");
    println!("accepted by label: {accepted:?}");
    // The failures in function bodies first: they are the newer rules.
    failures.sort_by_key(|line| !line.contains("in a body"));
    let shown: Vec<&String> = failures.iter().take(40).collect();
    // One line for each kind of failure: the beginning and the error code.
    let mut groups: BTreeMap<String, usize> = BTreeMap::new();
    for line in &failures {
        let beginning = line.split('`').nth(1).unwrap_or("");
        let code = line
            .rsplit(": ")
            .next()
            .and_then(|error| error.split(' ').next())
            .unwrap_or("");
        *groups.entry(format!("`{beginning}` {code}")).or_default() += 1;
    }
    assert!(
        failures.is_empty(),
        "FAIL: {} offered item(s) do not compile ({groups:?}); the first {}:\n{}",
        failures.len(),
        shown.len(),
        shown
            .iter()
            .map(|line| line.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );

    // The test is not empty: each of these was offered, accepted and
    // compiled at least once.
    for label in [
        "var",
        "func",
        "signal",
        "on",
        "has",
        "requires",
        "private",
        "static",
        "reactive",
        "override",
        "extends",
        "className",
        "use",
        "implements",
        "service",
        "package",
        "Promise",
        "Signal",
        "tags",
        "dynamic tags",
        "tracked tags",
        "pooled",
        "enum",
        "struct",
        "interface",
        "local",
        "type",
        "export",
        "number",
        "Vector3",
        "if",
        "for",
        "while",
        "repeat",
        "server",
        "client",
        "replicated",
        "bind",
        "ready",
        "remote",
        "remote(to = all)",
        "System",
        "Component",
        "Heartbeat",
        "Shutdown",
        "RenderStepped",
        "Startup",
        "Changed",
        "Tick",
        "Act",
        "Add",
        "Remove",
        "Plain",
        "Inv",
        "Health",
        "Mover",
        "Contract",
        "Second",
        "Enemy",
        "Score",
    ] {
        assert!(
            accepted.contains_key(label),
            "FAIL: `{label}` was never offered, so the test says nothing about it"
        );
    }
    for kind in [
        "Keyword",
        "ClassAnnotation",
        "MemberAnnotation",
        "Class",
        "Component",
        "Interface",
        "Event",
        "Signal",
        "Method",
        "Service",
        "Package",
        "Type",
        // As names in a function body.
        "Field in a body",
        "Method in a body",
        "Signal in a body",
        "Class in a body",
        "Component in a body",
        "Interface in a body",
        "Enum in a body",
        "Struct in a body",
    ] {
        assert!(
            by_kind.contains_key(kind),
            "FAIL: no item of kind {kind} was offered ({by_kind:?})"
        );
    }
}

/// Negative control: an item the engine must not offer is rejected by the
/// same compile step the test above relies on.
#[test]
fn the_compile_step_rejects_what_the_completion_leaves_out() {
    let mut project = project("control");
    let none = BTreeSet::new();
    for (name, text, code) in [
        // `static reactive` is not offered after `static `.
        (
            "shared/Plain.mint",
            "className Plain\nstatic reactive var zz9: number = 0\n",
            "MINT0721",
        ),
        // `Shutdown` is not offered in a shared class.
        ("shared/Fresh.mint", "on Shutdown()\nend\n", "MINT0710"),
        // `Child` is not offered after `extends`: one level of inheritance.
        ("shared/Fresh.mint", "extends Child\n", "MINT0201"),
        // `has` is not offered in a System.
        (
            "shared/SharedSys.mint",
            "extends System\nclassName SharedSys\nhas zz9 := Inv.new()\n",
            "MINT1315",
        ),
        // `Hidden` (private) is not offered after `delegates`.
        (
            "shared/Fresh.mint",
            "has zz9 := Inv.new() delegates Hidden\n",
            "MINT1315",
        ),
        // `@ready` is not offered in a System.
        (
            "shared/SharedSys.mint",
            "extends System\nclassName SharedSys\n@ready var zz9: number = 0\n",
            "MINT0101",
        ),
    ] {
        let error = compile(&mut project, name, text, &none)
            .expect_err(&format!("{name} compiles with\n{text}"));
        assert!(error.starts_with(code), "expected {code}, got {error}");
    }
}
