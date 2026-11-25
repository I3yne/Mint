//! Malformed projects must produce a diagnostic, never a panic (Round 5 M2.4).
//!
//! Every case runs the real `mint` binary, so a panic is visible exactly as a
//! user would see it: exit code 101 and "panicked" on stderr. A case states
//! what it expects (`Fails` with a code, `Builds`, or `NoPanic` when both
//! outcomes are acceptable) so a silent change of behaviour fails the test.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const CONFIG: &str =
    "src = src\nout = out\nproject = default.project.json\ncache = .mint\nplugins = replication\n";
const PROJECT: &str = r#"{
  "name": "Malformed",
  "tree": {
    "$className": "DataModel",
    "ReplicatedStorage": { "Shared": { "$path": "out/shared" } },
    "ServerScriptService": { "Server": { "$path": "out/server" } },
    "StarterPlayer": { "StarterPlayerScripts": { "Client": { "$path": "out/client" } } }
  }
}
"#;

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn project(files: &[(&str, &[u8])]) -> Project {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-malformed-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), CONFIG).unwrap();
    fs::write(root.join("default.project.json"), PROJECT).unwrap();
    for (relative, bytes) in files {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    Project(root)
}

fn mint(args: &[&str], cwd: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mint"))
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .output()
        .expect("run mint")
}

#[derive(Clone, Copy, Debug)]
enum Expect {
    /// Exit 1 and this code on stderr.
    Fails(&'static str),
    /// Exit 0.
    Builds,
    /// Either outcome; only "no panic" is asserted.
    NoPanic,
}

fn assert_no_panic(name: &str, what: &str, output: &Output) -> (i32, String) {
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let code = output.status.code().unwrap_or(-1);
    assert!(
        code != 101
            && code != 3
            && !stderr.contains("panicked")
            && !stderr.contains("internal compiler error")
            && output.status.code().is_some(),
        "{name}: `{what}` panicked (exit {code}):\n{stderr}"
    );
    assert!(
        (0..=2).contains(&code),
        "{name}: `{what}` exited {code}:\n{stderr}"
    );
    (code, stderr)
}

fn out_files(root: &Path) -> usize {
    fn count(dir: &Path) -> usize {
        fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| {
                        let path = entry.path();
                        if path.is_dir() { count(&path) } else { 1 }
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    count(&root.join("out"))
}

/// Build the project and run `mint schema` (strict and tolerant) on every
/// `.mint` file in it.
fn run_case(name: &str, dir: &Project, expect: Expect) {
    let output = mint(&["build", "."], &dir.0);
    let (code, stderr) = assert_no_panic(name, "mint build", &output);
    match expect {
        Expect::Fails(expected) => {
            assert_eq!(code, 1, "{name}: expected a diagnostic failure:\n{stderr}");
            assert!(
                stderr.contains(expected),
                "{name}: expected {expected} in:\n{stderr}"
            );
            assert_eq!(
                out_files(&dir.0),
                0,
                "{name}: a failed build wrote output files"
            );
        }
        Expect::Builds => assert_eq!(code, 0, "{name}: expected a clean build:\n{stderr}"),
        Expect::NoPanic => {}
    }
    let mut stack = vec![dir.0.join("src")];
    while let Some(folder) = stack.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && !path.is_symlink() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "mint") {
                let file = path.to_string_lossy().into_owned();
                for flags in [&[][..], &["--tolerant"][..]] {
                    let mut args = vec!["schema", file.as_str()];
                    args.extend_from_slice(flags);
                    let output = mint(&args, &dir.0);
                    let (code, stderr) = assert_no_panic(name, "mint schema", &output);
                    if !flags.is_empty() && path.is_file() && fs::read_to_string(&path).is_ok() {
                        assert_eq!(code, 0, "{name}: --tolerant must answer:\n{stderr}");
                    }
                }
            }
        }
    }
}

const OK_CLASS: &[u8] = b"@server\nclassName Enemy\nvar hp: number = 100\n";

#[test]
fn degenerate_file_contents() {
    let huge_line = format!(
        "@server\nclassName Big\nfunc Run()\n    local text = \"{}\"\nend\n",
        "x".repeat(1_500_000)
    );
    let huge_expression = format!(
        "@server\nclassName Deep\nfunc Run(): number\n    return {}1{}\nend\n",
        "(".repeat(400),
        ")".repeat(400)
    );
    let deep_blocks = format!(
        "@server\nclassName Blocks\nfunc Run()\n{}{}end\n",
        "if true then\n".repeat(400),
        "end\n".repeat(400)
    );
    let deep_table = format!(
        "@server\nclassName Tables\nvar t: any = {}1{}\n",
        "{".repeat(5000),
        "}".repeat(5000)
    );
    let near_limit = format!(
        "@server\nclassName Near\nfunc Run(): number\n    return {}1{}\nend\n",
        "(".repeat(190),
        ")".repeat(190)
    );
    let long_chain = format!(
        "@server\nclassName Chain\nfunc Run(): number\n    return 1{}\nend\n",
        " + 1".repeat(20_000)
    );
    let unary_chain = format!(
        "@server\nclassName Unary\nfunc Run(): boolean\n    return {}true\nend\n",
        "not ".repeat(20_000)
    );
    let call_chain = format!(
        "@server\nclassName Calls\nfunc Run(f: any): any\n    return f{}\nend\n",
        "()".repeat(20_000)
    );
    let index_chain = format!(
        "@server\nclassName Index\nfunc Run(t: any): any\n    return t{}\nend\n",
        ".a".repeat(20_000)
    );
    let string_calls = format!(
        "@server\nclassName Strings\nfunc Run(f: any): any\n    return f{}\nend\n",
        "\"a\"".repeat(20_000)
    );
    let short_chain = format!(
        "@server\nclassName Short\nfunc Run(): number\n    return 1{}\nend\n",
        " + 1".repeat(300)
    );
    let short_unary = format!(
        "@server\nclassName ShortUnary\nfunc Run(): boolean\n    return {}true\nend\n",
        "not ".repeat(3900)
    );
    let many_statements = format!(
        "@server\nclassName Many\nfunc Run()\n{}end\n",
        "    print(1)\n".repeat(20_000)
    );
    let many_fields: String = std::iter::once("@server\nclassName Wide\n".to_owned())
        .chain((0..3000).map(|n| format!("var field{n}: number = {n}\n")))
        .collect();
    let cases: Vec<(&str, Vec<u8>, Expect)> = vec![
        ("empty file", Vec::new(), Expect::NoPanic),
        ("BOM only", b"\xEF\xBB\xBF".to_vec(), Expect::NoPanic),
        ("BOM then class", [b"\xEF\xBB\xBF".as_slice(), OK_CLASS].concat(), Expect::Builds),
        ("whitespace only", b"  \n\t\n   \n".to_vec(), Expect::NoPanic),
        ("comment only", b"-- nothing here\n".to_vec(), Expect::NoPanic),
        ("newlines only", b"\n\n\n\n".to_vec(), Expect::NoPanic),
        ("header only", b"@server\n".to_vec(), Expect::NoPanic),
        ("annotation only, no newline", b"@server".to_vec(), Expect::NoPanic),
        ("lone at sign", b"@".to_vec(), Expect::NoPanic),
        ("NUL bytes", b"@server\nclassName A\n\0\0\0\n".to_vec(), Expect::NoPanic),
        ("only NUL", b"\0".to_vec(), Expect::NoPanic),
        ("control characters", b"@server\nclassName A\n\x01\x02\x7f\n".to_vec(), Expect::NoPanic),
        (
            "CRLF mix",
            b"@server\r\nclassName Mixed\nvar a: number = 1\r\nfunc Get(): number\r\n    return a\nend\r\n".to_vec(),
            Expect::Builds,
        ),
        ("lone CR line endings", b"@server\rclassName Old\rvar a: number = 1\r".to_vec(), Expect::NoPanic),
        ("CR CR LF", b"@server\r\r\nclassName Odd\r\r\n".to_vec(), Expect::NoPanic),
        ("huge line", huge_line.into_bytes(), Expect::Builds),
        ("deep expression", huge_expression.into_bytes(), Expect::Fails("MINT0004")),
        ("deep blocks", deep_blocks.into_bytes(), Expect::Fails("MINT0004")),
        ("deep table", deep_table.into_bytes(), Expect::Fails("MINT0004")),
        ("nesting just under the limit", near_limit.into_bytes(), Expect::Builds),
        ("long operator chain", long_chain.into_bytes(), Expect::Fails("MINT0004")),
        ("long unary chain", unary_chain.into_bytes(), Expect::Fails("MINT0004")),
        ("long call chain", call_chain.into_bytes(), Expect::Fails("MINT0004")),
        ("long index chain", index_chain.into_bytes(), Expect::Fails("MINT0004")),
        ("long string-call chain", string_calls.into_bytes(), Expect::Fails("MINT0004")),
        ("operator chain under the limit", short_chain.into_bytes(), Expect::Builds),
        ("unary chain under the limit", short_unary.into_bytes(), Expect::Builds),
        ("many statements", many_statements.into_bytes(), Expect::Builds),
        ("three thousand fields", many_fields.into_bytes(), Expect::NoPanic),
        (
            "non-ASCII identifiers and strings",
            "@server\nclassName Caf\u{e9}\nvar na\u{ef}ve: string = \"\u{65e5}\u{672c}\u{8a9e} \u{1F600}\"\n"
                .as_bytes()
                .to_vec(),
            Expect::NoPanic,
        ),
        (
            "multi-byte text before an error",
            "@server\nclassName A\n-- \u{65e5}\u{672c}\u{8a9e}\nvar \u{1F600} = = 1\nfunc (\n".as_bytes().to_vec(),
            Expect::NoPanic,
        ),
        (
            "BOM in the middle",
            "@server\nclassName A\n\u{feff}var a: number = 1\n".as_bytes().to_vec(),
            Expect::NoPanic,
        ),
    ];
    for (name, bytes, expect) in cases {
        let dir = project(&[("src/Case.mint", &bytes)]);
        run_case(name, &dir, expect);
    }
}

#[test]
fn invalid_utf8_is_a_diagnostic() {
    for (name, bytes) in [
        (
            "invalid UTF-8 start",
            b"\xff\xfe@server\nclassName A\n".to_vec(),
        ),
        (
            "invalid UTF-8 in a string",
            b"@server\nclassName A\nvar s: string = \"\xc3\x28\"\n".to_vec(),
        ),
        (
            "truncated multi-byte at end",
            b"@server\nclassName A\n-- \xe6\x97".to_vec(),
        ),
        ("UTF-16 LE", b"\xff\xfe@\0s\0e\0r\0v\0e\0r\0\n\0".to_vec()),
    ] {
        let dir = project(&[("src/Case.mint", &bytes)]);
        let output = mint(&["build", "."], &dir.0);
        let (code, stderr) = assert_no_panic(name, "mint build", &output);
        assert_eq!(
            code, 1,
            "{name}: invalid UTF-8 must fail the build:\n{stderr}"
        );
        assert!(
            stderr.contains("MINT0003"),
            "{name}: expected MINT0003:\n{stderr}"
        );
        assert!(
            stderr.contains("Case.mint"),
            "{name}: names the file:\n{stderr}"
        );
        assert_eq!(out_files(&dir.0), 0, "{name}: wrote output");
        let file = dir.0.join("src/Case.mint");
        // The editor's command reports the same diagnostic, not an I/O error.
        let output = mint(&["schema", &file.to_string_lossy()], &dir.0);
        let (code, stderr) = assert_no_panic(name, "mint schema", &output);
        assert_eq!(code, 1, "{name}: mint schema:\n{stderr}");
        assert!(
            stderr.contains("MINT0003"),
            "{name}: mint schema:\n{stderr}"
        );
        assert!(
            output.stdout.is_empty(),
            "{name}: mint schema printed a schema"
        );
    }
    // A pass-through `.luau` is copied as bytes; its encoding is not Mint's.
    let dir = project(&[
        ("src/Enemy.mint", OK_CLASS),
        ("src/raw.luau", b"return \"\xff\"\n"),
    ]);
    run_case("invalid UTF-8 in pass-through luau", &dir, Expect::Builds);
}

#[test]
fn unterminated_constructs() {
    let cases: &[(&str, &str)] = &[
        (
            "unterminated string",
            "@server\nclassName A\nvar s: string = \"never closed\n",
        ),
        (
            "unterminated single-quoted string",
            "@server\nclassName A\nvar s: string = 'never\n",
        ),
        (
            "unterminated long string",
            "@server\nclassName A\nvar s: string = [[never closed\n",
        ),
        (
            "unterminated interpolated string",
            "@server\nclassName A\nfunc F()\n    print(`a {b`)\nend\n",
        ),
        (
            "unterminated block comment",
            "@server\nclassName A\n--[[ never closed\nvar a: number = 1\n",
        ),
        (
            "unterminated leveled comment",
            "@server\nclassName A\n--[==[ never ]] closed\n",
        ),
        (
            "func without end",
            "@server\nclassName A\nfunc Run()\n    print(1)\n",
        ),
        (
            "func with extra end",
            "@server\nclassName A\nfunc Run()\nend\nend\n",
        ),
        (
            "on without end",
            "@server\nclassName A\non Init()\n    print(1)\n",
        ),
        (
            "nested blocks without end",
            "@server\nclassName A\nfunc Run()\n    if true then\n        for i = 1, 2 do\n",
        ),
        ("struct without end", "struct Hit\n    dmg: number = 5\n"),
        ("enum without end", "enum State\n    Idle\n    Run\n"),
        (
            "interface without end",
            "interface Damageable\n    func Damage(amount: number)\n",
        ),
        (
            "match without end",
            "@server\nclassName A\nfunc F(x: number)\n    match x\n    case 1\n        return\n",
        ),
        (
            "unclosed annotation paren",
            "@server\n@replicated(rate = 5\nclassName A\n",
        ),
        (
            "unclosed remote options",
            "@server\nclassName A\n@remote(rate = 5, window\nstatic func F(player: Player)\nend\n",
        ),
        ("unclosed bind", "@client\n@bind(Enemy\nclassName View\n"),
        (
            "unclosed parameter list",
            "@server\nclassName A\nfunc Run(a: number, b\n",
        ),
        (
            "unclosed table type",
            "@server\nclassName A\nvar items: { number = {}\n",
        ),
        (
            "unclosed generic",
            "@server\nclassName A\nvar items: Map<string, number = {}\n",
        ),
        (
            "unclosed field initializer",
            "@server\nclassName A\nvar items: {number} = { 1, 2,\n",
        ),
        (
            "unclosed paren in initializer",
            "@server\nclassName A\nvar v: Vector3 = Vector3.new(1, 2\n",
        ),
        (
            "dangling operator",
            "@server\nclassName A\nvar a: number = 1 +\n",
        ),
        (
            "dangling dot",
            "@server\nclassName A\nfunc F()\n    self.\nend\n",
        ),
        ("dangling colon", "@server\nclassName A\nvar a:\n"),
        ("dangling equals", "@server\nclassName A\nvar a: number =\n"),
        ("className without a name", "@server\nclassName\n"),
        ("extends without a name", "@server\nextends\nclassName A\n"),
        ("func without a name", "@server\nclassName A\nfunc\n"),
        ("func name only", "@server\nclassName A\nfunc Run\n"),
        ("signal without a name", "@server\nclassName A\nsignal\n"),
        ("tags without a name", "@server\nclassName A\ntags\n"),
        ("use without a name", "@server\nclassName A\nuse\n"),
        ("has without a type", "@server\nclassName A\nhas weapon\n"),
        ("pooled without a number", "@server\nclassName A\npooled\n"),
        (
            "pooled with a huge number",
            "@server\nclassName A\npooled 99999999999999999999999999\n",
        ),
        ("struct member without a type", "struct Hit\n    dmg\nend\n"),
        (
            "struct member with only a default",
            "struct Hit\n    dmg = 5\nend\n",
        ),
        ("struct without a name", "struct\n    dmg: number\nend\n"),
        ("enum without a name", "enum\n    Idle\nend\n"),
        ("empty enum", "enum State\nend\n"),
        ("empty struct", "struct Hit\nend\n"),
        ("empty interface", "interface Damageable\nend\n"),
        (
            "enum with duplicate members",
            "enum State\n    Idle\n    Idle\nend\n",
        ),
        (
            "struct with duplicate members",
            "struct Hit\n    dmg: number\n    dmg: number\nend\n",
        ),
        ("stray end", "end\n"),
        ("stray closing brackets", "@server\nclassName A\n)))]]}}\n"),
        (
            "annotation soup",
            "@@@@\n@(\n@)\n@server @client @shared\nclassName A\n",
        ),
        (
            "replicated field on unreplicated class",
            "@server\nclassName A\n@replicated var hp: number = 1\n",
        ),
        (
            "remote on an instance method",
            "@server\nclassName A\n@remote\nfunc F(player: Player)\nend\n",
        ),
        ("remote with no function", "@server\nclassName A\n@remote\n"),
        ("remote at end of file", "@server\nclassName A\n@remote"),
        (
            "replicated with no field",
            "@server\n@replicated\nclassName A\n@replicated\n",
        ),
        ("ready with no field", "@server\nclassName A\n@ready\n"),
        ("reactive without var", "@server\nclassName A\nreactive\n"),
        ("static without member", "@server\nclassName A\nstatic\n"),
        ("private without member", "@server\nclassName A\nprivate\n"),
        (
            "System with new",
            "@server\nextends System\nclassName S\nfunc Run()\n    S.new()\nend\n",
        ),
        ("extends itself", "@server\nextends A\nclassName A\n"),
        ("extends unknown", "@server\nextends Nowhere\nclassName A\n"),
        (
            "implements unknown",
            "@server\nclassName A\nimplements Nothing\n",
        ),
        ("use unknown", "@server\nclassName A\nuse Nothing\n"),
        (
            "on unknown event",
            "@server\nclassName A\non Nonsense()\nend\n",
        ),
        (
            "on with before unknown",
            "@server\nextends System\nclassName A\non Startup() before Nothing\nend\n",
        ),
        ("keyword as a class name", "@server\nclassName end\n"),
        ("number as a class name", "@server\nclassName 123\n"),
        ("string as a class name", "@server\nclassName \"A\"\n"),
        ("two class names", "@server\nclassName A\nclassName B\n"),
        ("two sides", "@server\n@client\nclassName A\n"),
        (
            "body before header",
            "var a: number = 1\n@server\nclassName A\n",
        ),
        (
            "Luau type soup",
            "@server\nclassName A\nvar a: ((number) -> (string, ...any))? | { [string]: <T>(T) -> T } = nil\n",
        ),
        (
            "return type without a type",
            "@server\nclassName A\nfunc F():\nend\n",
        ),
        (
            "default parameter mess",
            "@server\nclassName A\nfunc F(a: number = , b = )\nend\n",
        ),
        (
            "varargs only",
            "@server\nclassName A\nfunc F(...)\n    return ...\nend\n",
        ),
        (
            "is without a class",
            "@server\nclassName A\nfunc F(x: any)\n    if x is then end\nend\n",
        ),
        (
            "match with no cases",
            "@server\nclassName A\nfunc F(x: number)\n    match x\n    end\nend\n",
        ),
        (
            "case outside match",
            "@server\nclassName A\nfunc F()\n    case 1\nend\n",
        ),
        (
            "compound assignment to nothing",
            "@server\nclassName A\nvar a: number = 0\nfunc F()\n    a +=\nend\n",
        ),
    ];
    for (name, source) in cases {
        let dir = project(&[("src/Case.mint", source.as_bytes())]);
        run_case(name, &dir, Expect::NoPanic);
    }
}

#[test]
fn duplicate_and_conflicting_classes() {
    let dir = project(&[
        ("src/A.mint", b"@server\nclassName Same\n"),
        ("src/B.mint", b"@server\nclassName Same\n"),
    ]);
    run_case("duplicate class name", &dir, Expect::Fails("MINT0"));

    let dir = project(&[
        ("src/a/Enemy.mint", b"@server\n"),
        ("src/b/Enemy.mint", b"@server\n"),
    ]);
    run_case("same file stem in two folders", &dir, Expect::NoPanic);

    let dir = project(&[
        ("src/Enemy.mint", b"@server\nclassName Enemy\n"),
        ("src/enemy.mint", b"@server\nclassName EnemyTwo\n"),
    ]);
    run_case("case-only file name collision", &dir, Expect::NoPanic);

    let dir = project(&[
        ("src/Enemy.mint", b"@server\nclassName Enemy\n"),
        ("src/Enemy.luau", b"return {}\n"),
    ]);
    run_case("source and pass-through collide", &dir, Expect::NoPanic);

    let dir = project(&[
        ("src/A.mint", b"@server\nextends B\nclassName A\n"),
        ("src/B.mint", b"@server\nextends A\nclassName B\n"),
    ]);
    run_case("inheritance cycle", &dir, Expect::Fails("MINT0"));

    let dir = project(&[
        ("src/Hit.mint", b"struct Hit\n    dmg: number\nend\n"),
        ("src/Other.mint", b"enum Hit\n    A\nend\n"),
    ]);
    run_case("struct and enum share a name", &dir, Expect::Fails("MINT0"));

    let dir = project(&[
        ("src/Classes.mint", b"@server\nclassName Classes\n"),
        ("src/MintRemotes.mint", b"@server\nclassName MintRemotes\n"),
        ("src/MintBuildInfo.mint", b"className MintBuildInfo\n"),
        ("src/Mint.mint", b"className Mint\n"),
    ]);
    run_case(
        "classes named like generated modules",
        &dir,
        Expect::NoPanic,
    );
}

#[test]
fn odd_project_layouts() {
    // No sources at all.
    let dir = project(&[]);
    run_case("empty src", &dir, Expect::NoPanic);

    // Files with the right extension in odd places.
    let dir = project(&[
        ("src/.mint", OK_CLASS),
        ("src/..mint", OK_CLASS),
        ("src/a b/Sp ace.mint", b"@server\nclassName Spaced\n"),
        (
            "src/d\u{e9}j\u{e0}/\u{65e5}\u{672c}.mint",
            b"@server\nclassName Unicode\n",
        ),
        ("src/x.mint.mint", b"@server\nclassName Double\n"),
        ("src/-dash.mint", b"@server\nclassName Dash\n"),
        ("src/1number.mint", b"@server\n"),
        ("src/with.dots.in.name.mint", b"@server\n"),
    ]);
    run_case("odd file names", &dir, Expect::NoPanic);

    // A directory whose name looks like a source file.
    let dir = project(&[("src/Folder.mint/Inner.mint", OK_CLASS)]);
    run_case("directory named like a source", &dir, Expect::NoPanic);

    // A deep tree.
    let deep = format!("src/{}Deep.mint", "d/".repeat(60));
    let dir = project(&[(deep.as_str(), b"@server\nclassName Deep\n")]);
    run_case("deep directories", &dir, Expect::Builds);

    // Missing pieces of the project itself.
    let dir = project(&[("src/Enemy.mint", OK_CLASS)]);
    fs::remove_file(dir.0.join("default.project.json")).unwrap();
    run_case("missing rojo project", &dir, Expect::NoPanic);

    for (name, contents) in [
        ("empty rojo project", &b""[..]),
        ("rojo project is not JSON", b"{ this is not json"),
        ("rojo project is an array", b"[]"),
        ("rojo project without a tree", b"{\"name\": \"x\"}"),
        ("rojo tree is a string", b"{\"name\": \"x\", \"tree\": \"oops\"}"),
        ("rojo paths are numbers", b"{\"name\":\"x\",\"tree\":{\"$className\":\"DataModel\",\"ReplicatedStorage\":{\"S\":{\"$path\":5}}}}"),
        ("rojo project is invalid UTF-8", b"{\"name\": \"\xff\"}"),
    ] {
        let dir = project(&[
            ("src/Enemy.mint", OK_CLASS),
            (
                "src/Shop.mint",
                b"@server\nclassName Shop\n@remote\nstatic func Buy(player: Player, item: number)\nend\n",
            ),
        ]);
        fs::write(dir.0.join("default.project.json"), contents).unwrap();
        run_case(name, &dir, Expect::NoPanic);
    }

    for (name, contents) in [
        ("empty config", &b""[..]),
        ("config is binary", b"\xff\xfe\x00\x01"),
        ("config with only equals signs", b"=\n==\n = = \n"),
        ("config with unknown keys", b"nonsense = 1\nsrc = src\n"),
        (
            "config with duplicate keys",
            b"src = src\nsrc = other\nout = out\n",
        ),
        ("config pointing outside", b"src = ../..\nout = out\n"),
        ("config with absolute paths", b"src = /\nout = /tmp\n"),
        (
            "config with empty values",
            b"src =\nout =\ncache =\nproject =\n",
        ),
        ("config with same src and out", b"src = src\nout = src\n"),
        (
            "config with unknown plugin",
            b"src = src\nout = out\nplugins = nonexistent\n",
        ),
        (
            "config with bad numbers",
            b"src = src\nout = out\nstartupWarnSeconds = banana\nreplicationRate = -1\n",
        ),
        (
            "config with a huge number",
            b"src = src\nout = out\nstartupWarnSeconds = 1e999\n",
        ),
        (
            "config with CRLF and BOM",
            b"\xEF\xBB\xBFsrc = src\r\nout = out\r\n",
        ),
    ] {
        let dir = project(&[("src/Enemy.mint", OK_CLASS)]);
        fs::write(dir.0.join("mint.config"), contents).unwrap();
        run_case(name, &dir, Expect::NoPanic);
    }

    // No config at all: a usage/diagnostic error, not a panic.
    let dir = project(&[("src/Enemy.mint", OK_CLASS)]);
    fs::remove_file(dir.0.join("mint.config")).unwrap();
    let output = mint(&["build", "."], &dir.0);
    let (code, _) = assert_no_panic("missing config", "mint build", &output);
    assert_ne!(code, 0, "missing config must not build");

    // The project directory itself is missing or is a file.
    let dir = project(&[]);
    let output = mint(&["build", "does-not-exist"], &dir.0);
    let (code, _) = assert_no_panic("missing project directory", "mint build", &output);
    assert_ne!(code, 0);
    let output = mint(&["build", "mint.config"], &dir.0);
    let (code, _) = assert_no_panic("project path is a file", "mint build", &output);
    assert_ne!(code, 0);
}

#[cfg(unix)]
#[test]
fn symlink_cases() {
    use std::os::unix::fs::symlink;

    // A symlinked file inside src.
    let dir = project(&[("elsewhere/Real.mint", b"@server\nclassName Real\n")]);
    symlink(
        dir.0.join("elsewhere/Real.mint"),
        dir.0.join("src/Link.mint"),
    )
    .unwrap();
    run_case("symlinked source file", &dir, Expect::NoPanic);

    // A dangling symlink.
    let dir = project(&[("src/Enemy.mint", OK_CLASS)]);
    symlink(dir.0.join("nowhere.mint"), dir.0.join("src/Gone.mint")).unwrap();
    run_case("dangling symlink", &dir, Expect::NoPanic);

    // A directory that links back to its parent must not recurse forever.
    let dir = project(&[("src/Enemy.mint", OK_CLASS)]);
    symlink(dir.0.join("src"), dir.0.join("src/loop")).unwrap();
    run_case("symlink loop", &dir, Expect::NoPanic);

    // src itself is a symlink to a directory outside the project.
    let outside = project(&[("src/Enemy.mint", OK_CLASS)]);
    let dir = project(&[]);
    fs::remove_dir_all(dir.0.join("src")).unwrap();
    symlink(outside.0.join("src"), dir.0.join("src")).unwrap();
    run_case("src links outside the project", &dir, Expect::Fails("MINT"));

    // out is a symlink: refused, and nothing is written through it.
    let target = project(&[]);
    let dir = project(&[("src/Enemy.mint", OK_CLASS)]);
    symlink(&target.0, dir.0.join("out")).unwrap();
    let output = mint(&["build", "."], &dir.0);
    let (code, stderr) = assert_no_panic("out is a symlink", "mint build", &output);
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("symbolic link"), "{stderr}");
    assert!(!target.0.join("server").exists(), "wrote through the link");

    // The cache is a symlink to a file.
    let dir = project(&[("src/Enemy.mint", OK_CLASS)]);
    fs::write(dir.0.join("cachefile"), b"x").unwrap();
    symlink(dir.0.join("cachefile"), dir.0.join(".mint")).unwrap();
    run_case("cache is a symlink to a file", &dir, Expect::NoPanic);

    // An unreadable source file.
    use std::os::unix::fs::PermissionsExt;
    let dir = project(&[("src/Enemy.mint", OK_CLASS), ("src/Locked.mint", OK_CLASS)]);
    let locked = dir.0.join("src/Locked.mint");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let output = mint(&["build", "."], &dir.0);
    assert_no_panic("unreadable source", "mint build", &output);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn other_commands_survive_bad_arguments() {
    let dir = project(&[("src/Enemy.mint", OK_CLASS)]);
    for args in [
        &["schema", "missing.mint"][..],
        &["schema", "."],
        &["schema", "mint.config"],
        &["schema", "src/Enemy.mint", "--nonsense"],
        &["map", "nope"],
        &["map", "out/server/Enemy.luau:0"],
        &["map", "out/server/Enemy.luau:999999999999999999999999"],
        &["map", "out/server/Enemy.luau:1:0"],
        &["map", ":::"],
        &["map", "mint.config:1"],
        &["explain", "MINT0000"],
        &["explain", ""],
        &["explain", "\u{1F600}"],
        &["build", ".", "--mode"],
        &["build", ".", "--mode", "fast"],
        &["build", ".", "--target", "moon"],
        &["build", ".", "extra"],
        &["check", ".", "--message-format"],
        &["check", ".", "--message-format", "xml"],
        &["doctor", "does-not-exist"],
        &["nonsense"],
        &[],
    ] {
        let output = mint(args, &dir.0);
        assert_no_panic(&format!("{args:?}"), "mint", &output);
    }
    // After a real build, `map` on real output with odd positions.
    let output = mint(&["build", "."], &dir.0);
    assert_eq!(output.status.code(), Some(0));
    for location in [
        "out/server/Enemy.luau:1",
        "out/server/Enemy.luau:1:1",
        "out/server/Enemy.luau:100000",
        "out/server/Enemy.luau:1:100000",
    ] {
        let output = mint(&["map", location], &dir.0);
        assert_no_panic(location, "mint map", &output);
    }
    // Corrupted maps and artifacts are caches: `map` reports, the build redoes.
    for entry in walk(&dir.0.join(".mint")) {
        if !entry.ends_with("manifest.json") {
            fs::write(&entry, b"{ not json").unwrap();
        }
    }
    let output = mint(&["map", "out/server/Enemy.luau:1"], &dir.0);
    assert_no_panic("corrupt map", "mint map", &output);
    let output = mint(&["build", "."], &dir.0);
    let (code, stderr) = assert_no_panic("corrupt cache", "mint build", &output);
    assert_eq!(
        code, 0,
        "corrupt artifacts are rebuilt, not fatal:\n{stderr}"
    );
    // The manifest is different: it is the record of which files in `out/`
    // Mint owns, so a corrupt one is refused (with a diagnostic) rather than
    // guessed at.
    fs::write(dir.0.join(".mint/manifest.json"), b"{ not json").unwrap();
    let output = mint(&["build", "."], &dir.0);
    let (code, stderr) = assert_no_panic("corrupt manifest", "mint build", &output);
    assert_eq!(code, 1, "{stderr}");
    assert!(
        stderr.contains("MINT0002") && stderr.contains("manifest"),
        "{stderr}"
    );
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else {
            found.push(path);
        }
    }
    found
}
