// Coverage is recorded only after a real diagnostic matches its expected code and
// position. A single driver executes every fixture before comparing with the
// catalog; a bare code string cannot satisfy the check.
use std::{cell::RefCell, collections::BTreeSet};
thread_local! { static EXERCISED: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) }; }
trait DiagnosticTuple {
    fn code(&self) -> &'static str;
}
impl DiagnosticTuple for (&'static str, usize, usize) {
    fn code(&self) -> &'static str {
        self.0
    }
}
impl DiagnosticTuple for (&'static str, &str, usize, usize) {
    fn code(&self) -> &'static str {
        self.0
    }
}
macro_rules! assert_diagnostic {
    ($actual:expr, $expected:expr $(,)?) => {{
        let actual = $actual;
        std::assert_eq!(actual, $expected);
        EXERCISED.with(|seen| {
            seen.borrow_mut().insert(DiagnosticTuple::code(&actual));
        });
    }};
}

use mint_core::{config::Side, diagnostics::Diagnostic, plugins::PluginSet, project_loader};
use std::path::{Path, PathBuf};

fn composition_and_system_diagnostics_have_precise_locations() {
    type Case = (
        &'static str,
        &'static str,
        usize,
        usize,
        &'static [(&'static str, &'static str)],
    );
    let cases: &[Case] = &[
        (
            "MINT1301",
            "Bad.mint",
            1,
            11,
            &[("Bad.mint", "className Component\n")],
        ),
        (
            "MINT1302",
            "Bad.mint",
            1,
            1,
            &[("Bad.mint", "@component(\"Enemy\")\nextends Component\n")],
        ),
        (
            "MINT1303",
            "Bad.mint",
            2,
            1,
            &[(
                "Bad.mint",
                "extends Component\n@replicated var hp: number = 100\n",
            )],
        ),
        (
            "MINT1304",
            "Host.mint",
            1,
            5,
            &[("Host.mint", "use Missing\n")],
        ),
        (
            "MINT1305",
            "Host.mint",
            1,
            14,
            &[("Host.mint", "requires var x: number\n")],
        ),
        (
            "MINT1306",
            "B.mint",
            3,
            5,
            &[
                ("A.mint", "extends Component\nclassName A\nuse B\n"),
                ("B.mint", "extends Component\nclassName B\nuse A\n"),
            ],
        ),
        (
            "MINT1307",
            "Host.mint",
            1,
            5,
            &[
                ("Host.mint", "use Health\nvar hp: number = 1\n"),
                (
                    "Health.mint",
                    "extends Component\nclassName Health\nvar hp: number = 1\n",
                ),
            ],
        ),
        (
            "MINT1308",
            "Host.mint",
            1,
            5,
            &[
                ("Host.mint", "use Health\n"),
                (
                    "Health.mint",
                    "extends Component\nclassName Health\nrequires var owner: Instance\n",
                ),
            ],
        ),
        (
            "MINT1309",
            "Host.mint",
            1,
            5,
            &[
                ("Host.mint", "use Health\n@replicated var hp: number = 1\n"),
                (
                    "Health.mint",
                    "extends Component\nclassName Health\nrequires var hp: number\nfunc Hit()\n hp -= 1\nend\n",
                ),
            ],
        ),
        (
            "MINT1312",
            "Host.mint",
            1,
            9,
            &[
                ("Host.mint", "extends Health\n"),
                ("Health.mint", "extends Component\nclassName Health\n"),
            ],
        ),
        (
            "MINT1313",
            "Host.mint",
            1,
            12,
            &[("Host.mint", "implements Missing\n")],
        ),
        (
            "MINT1314",
            "Host.mint",
            1,
            12,
            &[
                ("Host.mint", "implements Contract\n"),
                (
                    "Contract.mint",
                    "interface Contract\nfunc Hit(): number\nend\n",
                ),
            ],
        ),
        (
            "MINT1315",
            "Host.mint",
            1,
            5,
            &[(
                "Host.mint",
                "has inventory := Missing.new() delegates Add\n",
            )],
        ),
        (
            "MINT1401",
            "Score.mint",
            2,
            1,
            &[("Score.mint", "extends System\npooled 5\n")],
        ),
        (
            "MINT1402",
            "Score.mint",
            2,
            1,
            &[("Score.mint", "extends System\ntags Enemy\n")],
        ),
        (
            "MINT1403",
            "Score.mint",
            3,
            1,
            &[(
                "Score.mint",
                "@client\nextends System\non Shutdown()\nend\n",
            )],
        ),
        (
            "MINT1404",
            "Score.mint",
            3,
            8,
            &[(
                "Score.mint",
                "extends System\nfunc Run()\n print(self)\nend\n",
            )],
        ),
        (
            "MINT1405",
            "Child.mint",
            1,
            9,
            &[
                ("Score.mint", "extends System\nclassName Score\n"),
                ("Child.mint", "extends Score\n"),
            ],
        ),
        (
            "MINT1406",
            "Bad.mint",
            1,
            11,
            &[("Bad.mint", "className System\n")],
        ),
        (
            "MINT1407",
            "Wave.mint",
            3,
            2,
            &[
                (
                    "Score.mint",
                    "extends System\nclassName Score\nfunc Ping()\nend\n",
                ),
                (
                    "Wave.mint",
                    "extends System\nfunc _init()\n Score.Ping()\nend\n",
                ),
            ],
        ),
        (
            "MINT1408",
            "Score.mint",
            2,
            1,
            &[("Score.mint", "extends System\noverride func Run()\nend\n")],
        ),
        (
            "MINT1409",
            "Score.mint",
            2,
            6,
            &[("Score.mint", "extends System\nfunc Destroy()\nend\n")],
        ),
    ];
    let plugins =
        PluginSet::load(Path::new("."), &["component".into(), "replication".into()]).unwrap();
    for (expected, file, line, column, files) in cases {
        let inputs = files
            .iter()
            .map(|(name, source)| (PathBuf::from(name), (*source).to_owned()))
            .collect::<Vec<_>>();
        let result =
            project_loader::index_sources_with_plugins(&inputs, Some(Side::Shared), &plugins);
        let diagnostics = result.unwrap_err();
        let diagnostic: &Diagnostic = diagnostics
            .0
            .iter()
            .find(|d| d.code == *expected)
            .unwrap_or_else(|| panic!("wanted {expected}: {diagnostics:?}"));
        assert_diagnostic!(
            (
                diagnostic.code,
                diagnostic.file.as_str(),
                diagnostic.span.line,
                diagnostic.span.column
            ),
            (*expected, *file, *line, *column)
        );
    }
}

fn project_graph_diagnostic_locations() {
    type Case = (
        &'static str,
        &'static str,
        usize,
        usize,
        &'static [(&'static str, &'static str)],
    );
    let cases: &[Case] = &[
        (
            "MINT0110",
            "B.mint",
            1,
            11,
            &[
                ("A.mint", "className Duplicate\n"),
                ("B.mint", "className Duplicate\n"),
            ],
        ),
        (
            "MINT0111",
            "A.mint",
            1,
            11,
            &[("A.mint", "className workspace\n")],
        ),
        (
            "MINT0201",
            "C.mint",
            1,
            1,
            &[
                ("A.mint", "className Alpha\n"),
                ("B.mint", "className Beta\nextends Alpha\n"),
                ("C.mint", "className Gamma\nextends Beta\n"),
            ],
        ),
        (
            "MINT0202",
            "A.mint",
            1,
            1,
            &[("A.mint", "extends Missing\n")],
        ),
        (
            "MINT0210",
            "B.mint",
            2,
            1,
            &[
                ("A.mint", "className Base\nfunc Move()\nend\n"),
                ("B.mint", "extends Base\nfunc Move()\nend\n"),
            ],
        ),
        (
            "MINT0211",
            "B.mint",
            2,
            1,
            &[
                ("A.mint", "className Base\nfunc Move()\nend\n"),
                ("B.mint", "extends Base\noverride func Mov()\nend\n"),
            ],
        ),
        (
            "MINT0212",
            "B.mint",
            3,
            8,
            &[
                ("A.mint", "className Base\nprivate var secret := 1\n"),
                ("B.mint", "extends Base\nfunc Bad()\n print(secret)\nend\n"),
            ],
        ),
        (
            "MINT0601",
            "B.mint",
            1,
            11,
            &[
                ("A.mint", "className Alpha\nvar other: Beta?\n"),
                ("B.mint", "className Beta\nfunc Take(value: Alpha)\nend\n"),
            ],
        ),
        (
            "MINT0710",
            "A.mint",
            2,
            1,
            &[("A.mint", "@server\non RenderStepped(dt: number)\nend\n")],
        ),
        (
            "MINT0901",
            "A.mint",
            2,
            2,
            &[(
                "A.mint",
                "func Save()\n DataStoreService:GetDataStore('x')\nend\n",
            )],
        ),
        (
            "MINT0902",
            "A.mint",
            2,
            9,
            &[("A.mint", "@server\nservice UserInputService\n")],
        ),
        (
            "MINT0903",
            "B.mint",
            2,
            18,
            &[
                ("A.mint", "@server\nclassName Alpha\n"),
                ("B.mint", "className Beta\nfunc Take(value: Alpha)\nend\n"),
            ],
        ),
        (
            "MINT0904",
            "A.mint",
            2,
            1,
            &[("A.mint", "@server\n@client\n")],
        ),
    ];
    for (expected, file, line, column, files) in cases {
        let inputs = files
            .iter()
            .map(|(name, source)| (PathBuf::from(name), (*source).to_owned()))
            .collect::<Vec<_>>();
        let diagnostics = project_loader::index_sources(&inputs, Some(Side::Shared)).unwrap_err();
        let d = diagnostics
            .0
            .iter()
            .find(|d| d.code == *expected)
            .unwrap_or_else(|| panic!("wanted {expected}: {diagnostics:?}"));
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (*expected, *file, *line, *column)
        );
    }
}

fn parser_and_body_diagnostic_locations() {
    let cases = [
        ("MINT0101", 1, 1, "var 123 = 1\n"),
        ("MINT0102", 1, 1, "print(\"outside\")\n"),
        ("MINT0120", 1, 2, "@unknown\nvar x: number = 1\n"),
        ("MINT0121", 1, 2, "@replicated var hp: number = 1\n"),
        ("MINT0301", 2, 10, "func Damage()\n local x = +\nend\n"),
        (
            "MINT0310",
            2,
            9,
            "local function helper()\n return hp\nend\nvar hp := 1\n",
        ),
        ("MINT0311", 2, 8, "var hp := 1\nfunc F(hp: number)\nend\n"),
        (
            "MINT0312",
            4,
            13,
            "func Foo()\nend\nfunc Bar()\n local cb = Foo\nend\n",
        ),
        (
            "MINT0313",
            3,
            8,
            "var hp := 1\nstatic func Bad()\n print(hp)\nend\n",
        ),
        ("MINT0314", 2, 1, "func Bad()\n super:Move()\nend\n"),
        (
            "MINT0320",
            3,
            8,
            "var hp := 1\nfunc Damage()\n print(hpp)\nend\n",
        ),
        (
            "MINT0330",
            2,
            13,
            "func F()\n local x = f(1) is Enemy\nend\n",
        ),
        ("MINT0401", 1, 1, "var value := someComplexCall()\n"),
        (
            "MINT0501",
            3,
            8,
            "@ready var x: number = 1\nfunc _init()\n print(x)\nend\n",
        ),
        ("MINT0502", 1, 1, "@ready local x = 1\n"),
        ("MINT0811", 3, 2, "func F(x: any)\n match x\n end\nend\n"),
    ];
    // MINT0004: the 201st nested bracket, and the 4001st token of one
    // expression. Both are reported before any recursive parser runs.
    let too_deep = format!("var x: any = {}1{}\n", "(".repeat(201), ")".repeat(201));
    let too_long = format!("func F(): number\n return 1{}\nend\n", " + 1".repeat(2000));
    let cases = cases
        .into_iter()
        .chain([
            ("MINT0004", 1, 14 + 200, too_deep.as_str()),
            // `return` starts the run, so the 4001st token is the last `1`.
            (
                "MINT0004",
                2,
                " return 1".len() + 4 * 2000,
                too_long.as_str(),
            ),
        ])
        .collect::<Vec<_>>();
    for (expected, line, column, source) in cases {
        let errors = mint_core::codegen::compile(Path::new("A.mint"), source, Some(Side::Shared))
            .unwrap_err();
        let d = errors
            .0
            .iter()
            .find(|d| d.code == expected)
            .unwrap_or_else(|| panic!("wanted {expected}: {errors:?}"));
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (expected, "A.mint", line, column)
        );
    }
}

fn replication_spec_diagnostic_locations() {
    let cases = [
        (
            "MINT1201",
            3,
            1,
            "@server\nclassName Enemy\n@replicated private var hp: number = 1\n".to_owned(),
        ),
        (
            "MINT1202",
            2,
            1,
            "@client\nclassName Enemy\n@replicated var hp: number = 1\n".to_owned(),
        ),
        (
            "MINT1203",
            3,
            1,
            "@server\nclassName Enemy\n@replicated var target: Instance = nil\n".to_owned(),
        ),
        (
            "MINT1204",
            35,
            1,
            format!(
                "@server\nclassName Enemy\n{}",
                (0..33)
                    .map(|n| format!("@replicated var f{n}: number = 0\n"))
                    .collect::<String>()
            ),
        ),
        (
            "MINT1205",
            3,
            1,
            "@server\nclassName Enemy\n@replicated @ready var hp: number = 1\n".to_owned(),
        ),
        (
            "MINT1210",
            3,
            1,
            "@server\nclassName Enemy\n@replicated var Id: number = 1\n".to_owned(),
        ),
        (
            "MINT1211",
            3,
            1,
            "@server\n@replicated(rate = 0)\nclassName Enemy\n@replicated var hp: number = 1\n"
                .to_owned(),
        ),
        (
            "MINT1212",
            3,
            1,
            "@server\nclassName Enemy\n@replicated var __rshadow: number = 1\n".to_owned(),
        ),
    ];
    let plugins = PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
    for (expected, line, column, source) in cases {
        let inputs = [(PathBuf::from("Enemy.mint"), source)];
        let (index, _) =
            project_loader::index_sources_with_plugins(&inputs, Some(Side::Shared), &plugins)
                .unwrap();
        let config =
            mint_core::remote::RemoteConfig::from_config(&mint_core::config::Config::default());
        let errors =
            mint_core::replication::collect(&index, &config, &[], true, (20.0, 50)).unwrap_err();
        let d = errors
            .0
            .iter()
            .find(|d| d.code == expected)
            .unwrap_or_else(|| panic!("wanted {expected}: {errors:?}"));
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (expected, "Enemy.mint", line, column)
        );
    }
}

fn replicated_class_key_collision_has_location() {
    let plugins = PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
    let names = ["CbwdZ1SwoZ", "C6CASoW4A3"];
    let inputs = names
        .iter()
        .map(|name| {
            (
                PathBuf::from(format!("{name}.mint")),
                format!(
                    "@server\nextends System\nclassName {name}\n@replicated var value: number = 0\n"
                ),
            )
        })
        .collect::<Vec<_>>();
    let (index, _) =
        project_loader::index_sources_with_plugins(&inputs, Some(Side::Shared), &plugins).unwrap();
    let config =
        mint_core::remote::RemoteConfig::from_config(&mint_core::config::Config::default());
    let errors =
        mint_core::replication::collect(&index, &config, &[], true, (20.0, 50)).unwrap_err();
    let d = &errors.0[0];
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        ("MINT1213", "C6CASoW4A3.mint", 3, 1)
    );
}

fn scheduler_diagnostics_have_exact_locations() {
    type Case = (
        &'static str,
        usize,
        usize,
        &'static [(&'static str, &'static str)],
    );
    let cases: &[Case] = &[
        (
            "MINT0701",
            3,
            1,
            &[("A.mint", "on Heartbeat(dt)\nend\non Heartbeat(dt)\nend\n")],
        ),
        (
            "MINT0702",
            1,
            1,
            &[("A.mint", "on Heartbeat(dt) before B\nend\n")],
        ),
        (
            "MINT0703",
            1,
            1,
            &[
                ("A.mint", "on Startup() after B\nend\n"),
                ("B.mint", "on Startup() after A\nend\n"),
            ],
        ),
    ];
    for (code, line, column, rows) in cases {
        let inputs = rows
            .iter()
            .map(|(p, s)| (PathBuf::from(p), (*s).to_owned()))
            .collect::<Vec<_>>();
        let classes = inputs
            .iter()
            .map(|(p, s)| mint_core::skeleton::parse_class(p, s, Some(Side::Shared)).unwrap())
            .collect::<Vec<_>>();
        let e = mint_core::schedule::build(Side::Server, &inputs, &classes).unwrap_err();
        let d = &e.0[0];
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (*code, "A.mint", *line, *column)
        );
    }
}

fn compiler_warnings_have_exact_locations() {
    let cases = [
        ("MINT0410", 1, 1, "var absent: number\n"),
        ("MINT0420", 2, 2, "func _init()\n task.wait()\nend\n"),
        ("MINT0711", 2, 2, "on Heartbeat(dt)\n task.wait()\nend\n"),
    ];
    let path = Path::new("Warn.mint");
    for (code, line, column, source) in cases {
        let class = mint_core::skeleton::parse_class(path, source, Some(Side::Shared)).unwrap();
        let warnings = mint_core::codegen::initialization_warnings(path, source, &class);
        let d = warnings
            .iter()
            .find(|d| d.code == code)
            .unwrap_or_else(|| panic!("{code}: {warnings:?}"));
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (code, "Warn.mint", line, column)
        );
    }
}

fn build_only_diagnostics_have_exact_locations() {
    use mint_core::build::{BuildTarget, build_report};
    use std::fs;
    let cases = [
        ("MINT0712", 1, 1, "signal Heartbeat()\n", ""),
        ("MINT0721", 1, 1, "reactive var data: {number} = {}\n", ""),
        (
            "MINT0720",
            4,
            2,
            "reactive var hp: number = 1\nvar other: number = 0\nfunc F()\n hp, other = 1, 2\nend\n",
            "",
        ),
        (
            "MINT0722",
            3,
            2,
            "reactive var hp: number = 1\nfunc F(key: string)\n self[key] = 1\nend\n",
            "",
        ),
        (
            "MINT0730",
            2,
            2,
            "func F()\n self:AddTag(\"Enemy\")\nend\n",
            "",
        ),
        (
            "MINT0731",
            1,
            6,
            "tags Enemy\n",
            "tagsStrict = true\ntags = Friend\n",
        ),
    ];
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-matrix-build-{}", std::process::id()));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"T","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#).unwrap();
    for (code, line, column, source, extra) in cases {
        fs::write(root.join("mint.config"), format!("src = src\nout = out\ncache = .mint\ndefaultSide = shared\nbootstrap = false\n{extra}")).unwrap();
        fs::write(root.join("src").join("Test.mint"), source).unwrap();
        let e = build_report(&root, BuildTarget::Roblox)
            .err()
            .unwrap_or_else(|| panic!("{code} unexpectedly succeeded"));
        let d =
            e.0.iter()
                .find(|d| d.code == code)
                .unwrap_or_else(|| panic!("wanted {code}: {e:?}"));
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (
                code,
                root.join("src").join("Test.mint").to_str().unwrap(),
                line,
                column
            )
        );
    }
    fs::remove_dir_all(root).unwrap();
}

fn rojo_and_remote_shape_diagnostic_locations() {
    use mint_core::{
        diagnostics::Span,
        remote::{self, DataShape, RemoteConfig},
    };
    let path = Path::new("missing-rojo-project-for-diagnostic-test.json");
    let errors = mint_core::rojo::RojoMap::load(path).err().unwrap();
    let d = &errors.0[0];
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        ("MINT0602", path.to_str().unwrap(), 1, 1)
    );
    let source = "static func Send(value: Secret)\nend\n";
    let path = Path::new("A.mint");
    let shapes = [DataShape {
        name: "Secret".into(),
        side: Side::Server,
        members: vec![],
        fields: vec![],
        is_enum: true,
        dir: "".into(),
    }];
    let config = RemoteConfig::from_config(&mint_core::config::Config::default());
    let start = source.find("Secret").unwrap();
    let errors = remote::resolve_type(
        path,
        source,
        Span::new(source, start, start + 6),
        "Secret",
        &config,
        &shapes,
        0,
    )
    .unwrap_err();
    let d = &errors.0[0];
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        ("MINT1005", "A.mint", 1, 25)
    );
}

fn build_warning_and_exhaustive_match_have_locations() {
    use mint_core::build::{BuildTarget, build_report};
    use std::fs;
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-matrix-match-{}", std::process::id()));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\ndefaultSide = shared\nbootstrap = false\nregistry = lazy\n").unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"T","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("src").join("Example.mint"),
        "var hp: number = 1\n",
    )
    .unwrap();
    let report = build_report(&root, BuildTarget::Lune).unwrap();
    let d = report
        .warnings
        .iter()
        .find(|d| d.code == "MINT0603")
        .unwrap();
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        ("MINT0603", root.join("mint.config").to_str().unwrap(), 1, 1)
    );
    fs::write(
        root.join("src").join("Phase.mint"),
        "enum Phase\n Idle\n Live\nend\n",
    )
    .unwrap();
    fs::write(root.join("src").join("Example.mint"), "func Go(value: any)\n    match value\n    case Phase.Idle\n        print(value)\n    end\nend\n").unwrap();
    let errors = build_report(&root, BuildTarget::Roblox).err().unwrap();
    let d = errors
        .0
        .iter()
        .find(|d| d.code == "MINT0810")
        .unwrap_or_else(|| panic!("{errors:?}"));
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        (
            "MINT0810",
            root.join("src").join("Example.mint").to_str().unwrap(),
            2,
            5
        )
    );
    fs::remove_dir_all(root).unwrap();
}

fn facade_and_replication_write_diagnostic_locations() {
    use mint_core::build::{BuildTarget, build_report};
    use std::fs;
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-matrix-facade-{}", std::process::id()));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\ndefaultSide = shared\nbootstrap = false\nplugins = replication\n").unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"T","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#).unwrap();
    let cases = [
        (
            "MINT1010",
            "View.mint",
            4,
            8,
            "@server\nclassName Shop\nstatic func Prices(): number\n return 1\nend\n@remote\nstatic func Buy(player: Player, id: string)\nend\n",
            "@client\nclassName View\nfunc F()\n print(Shop.Prices())\nend\n",
        ),
        (
            "MINT1011",
            "View.mint",
            4,
            11,
            "@server\nclassName Shop\n@remote\nstatic func Buy(player: Player, id: string)\nend\n",
            "@client\nclassName View\nfunc F()\n local s: Shop = nil\n print(s)\nend\n",
        ),
        (
            "MINT1207",
            "Server.mint",
            7,
            2,
            "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 1\n@replicated var loot: {string} = {}\nfunc F()\n hp, loot = 1, {}\nend\n",
            "",
        ),
        (
            "MINT1208",
            "Server.mint",
            7,
            2,
            "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 1\nvar capacity: number = 1\nfunc F()\n replicate(capacity)\nend\n",
            "",
        ),
        (
            "MINT1209",
            "View.mint",
            4,
            2,
            "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 1\n",
            "@client\nclassName View\nfunc F()\n Enemy.hp = 5\nend\n",
        ),
        (
            "MINT1206",
            "View.mint",
            4,
            2,
            "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 1\n",
            "@server\nclassName View\nfunc F(enemy: Enemy)\n enemy.hp = 5\nend\n",
        ),
    ];
    for (code, file, line, column, server, client) in cases {
        fs::write(root.join("src").join("Server.mint"), server).unwrap();
        fs::write(root.join("src").join("View.mint"), client).unwrap();
        let errors = build_report(&root, BuildTarget::Roblox)
            .err()
            .unwrap_or_else(|| panic!("{code} unexpectedly succeeded"));
        let d = errors
            .0
            .iter()
            .find(|d| d.code == code)
            .unwrap_or_else(|| panic!("wanted {code}: {errors:?}"));
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (
                code,
                root.join("src").join(file).to_str().unwrap(),
                line,
                column
            )
        );
    }
    fs::remove_dir_all(root).unwrap();
}

fn remote_rules_have_exact_locations() {
    use mint_core::{
        diagnostics::Span,
        project::{ProjectClass, ProjectIndex},
        remote::{self, RemoteConfig},
    };
    let cases = [
        (
            "MINT1001",
            3,
            1,
            Side::Server,
            "@server\nclassName Shop\n@remote\nfunc Buy(player: Player)\nend\n",
        ),
        (
            "MINT1002",
            2,
            1,
            Side::Shared,
            "className Shop\n@remote\nstatic func Buy(player: Player)\nend\n",
        ),
        (
            "MINT1003",
            3,
            1,
            Side::Server,
            "@server\nclassName Shop\n@remote\nstatic func Buy(id: number)\nend\n",
        ),
        (
            "MINT1004",
            3,
            1,
            Side::Server,
            "@server\nclassName Shop\n@remote\nstatic func Buy(player: Player, obj: Instance)\nend\n",
        ),
        (
            "MINT1006",
            3,
            1,
            Side::Client,
            "@client\nclassName Shop\n@remote(to = everyone)\nstatic func Buy(id: number)\nend\n",
        ),
        (
            "MINT1008",
            3,
            1,
            Side::Client,
            "@client\nclassName Shop\n@remote\nstatic func Buy(id: number): number\nend\n",
        ),
        (
            "MINT1009",
            3,
            1,
            Side::Server,
            "@server\nclassName Shop\n@remote(to = all)\nstatic func Buy(player: Player)\nend\n",
        ),
        (
            "MINT1013",
            3,
            1,
            Side::Client,
            "@client\nclassName Shop\n@remote\nstatic func Buy(player: Player)\nend\n",
        ),
        (
            "MINT1014",
            3,
            1,
            Side::Server,
            "@server\nclassName Shop\n@remote\nstatic func Buy(player: Player): number?\nend\n",
        ),
    ];
    let plugins = PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
    let config = RemoteConfig::from_config(&mint_core::config::Config::default());
    for (code, line, column, side, source) in cases {
        let path = Path::new("Shop.mint");
        let class =
            mint_core::skeleton::parse_class_with_plugins(path, source, Some(side), &plugins)
                .unwrap();
        let mut index = ProjectIndex::default();
        index
            .insert(ProjectClass {
                schema: class.header.schema,
                source: source.into(),
                declaration: Span::new(source, 0, 0),
            })
            .unwrap();
        let errors = remote::collect(&index, &[], &config, true).unwrap_err();
        let d = errors
            .0
            .iter()
            .find(|d| d.code == code)
            .unwrap_or_else(|| panic!("{code}: {errors:?}"));
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (code, "Shop.mint", line, column)
        );
    }
}

fn basic_diagnostic_locations() {
    use mint_core::{config::Config, runtime_assets, skeleton};
    let a = Config::parse(Path::new("mint.config"), "unknownSetting = true\n").unwrap_err();
    let b = Config::load(Path::new("/this-mint-test-path-does-not-exist")).unwrap_err();
    let c =
        skeleton::parse_class(Path::new("Sample.mint"), "className Sample\n", None).unwrap_err();
    let d = runtime_assets::collect(&["nonexistent-module"], false).unwrap_err();
    let plugins = PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
    let e = project_loader::index_sources_with_plugins(
        &[(
            PathBuf::from("View.mint"),
            include_str!("fixtures/t5-errors/bad-side.mint").into(),
        )],
        Some(Side::Shared),
        &plugins,
    )
    .unwrap_err();
    // MINT0003: a source that is not UTF-8, located at the first bad byte.
    let utf8_root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-matrix-utf8-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&utf8_root);
    std::fs::create_dir_all(utf8_root.join("src")).unwrap();
    std::fs::write(utf8_root.join("mint.config"), "src = src\nout = out\n").unwrap();
    std::fs::write(
        utf8_root.join("src").join("Bad.mint"),
        b"className Bad\nvar s = \"\xff\"\n",
    )
    .unwrap();
    let f = mint_core::build::build(&utf8_root).unwrap_err();
    // Compared as path components, so either separator matches.
    assert!(
        Path::new(&f.0[0].file).ends_with("src/Bad.mint"),
        "{:?}",
        f.0[0]
    );
    std::fs::remove_dir_all(&utf8_root).unwrap();
    for (errors, code, line, column) in [
        (&a, "MINT0001", 1, 1),
        (&b, "MINT0002", 1, 1),
        (&f, "MINT0003", 2, 10),
        (&c, "MINT0905", 1, 1),
        (&d, "MINT9001", 1, 1),
        (&e, "MINT1501", 2, 1),
    ] {
        let got = &errors.0[0];
        assert_diagnostic!(
            (got.code, got.span.line, got.span.column),
            (code, line, column)
        );
    }
}

fn remote_duplicate_and_limit_warning_locations() {
    use mint_core::{
        diagnostics::Span,
        project::{ProjectClass, ProjectIndex},
        remote::{self, RemoteConfig},
    };
    let plugins = PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
    let config = RemoteConfig::from_config(&mint_core::config::Config::default());
    let server =
        "@server\nclassName Shop\n@remote\nstatic func Buy(player: Player, text: string)\nend\n";
    let client = "@client\nclassName Shop\n@remote\nstatic func Buy(text: string)\nend\n";
    let mut index = ProjectIndex::default();
    for (file, source) in [("ShopServer.mint", server), ("ShopClient.mint", client)] {
        let class = mint_core::skeleton::parse_class_with_plugins(
            Path::new(file),
            source,
            Some(Side::Shared),
            &plugins,
        )
        .unwrap();
        index
            .insert(ProjectClass {
                schema: class.header.schema,
                source: source.into(),
                declaration: Span::new(source, 0, 0),
            })
            .unwrap();
        if file == "ShopServer.mint" {
            let manifest = remote::collect(&index, &[], &config, true).unwrap();
            let warnings = remote::limit_warnings(&manifest, &config, &[]);
            let d = &warnings[0];
            assert_diagnostic!(
                (d.code, d.file.as_str(), d.span.line, d.span.column),
                ("MINT1101", "ShopServer.mint", 4, 1)
            );
        }
    }
    let errors = remote::collect(&index, &[], &config, true).unwrap_err();
    let d = &errors.0[0];
    assert_diagnostic!((d.code, d.span.line, d.span.column), ("MINT1007", 4, 1));
}

fn narrowing_and_external_write_warning_locations() {
    use mint_core::build::{BuildTarget, build_report};
    use std::fs;
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-matrix-warnings-{}", std::process::id()));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\ndefaultSide = shared\nbootstrap = false\nplugins = replication\n").unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"T","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("src").join("Enemy.mint"),
        "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 1\n",
    )
    .unwrap();
    fs::write(root.join("src").join("Friend.mint"), "className Friend\n").unwrap();
    fs::write(root.join("src").join("Writer.mint"), "@server\nclassName Writer\nfunc Hit(other: any)\n other.hp = 3\n if other is Friend then\n  other = nil\n end\nend\n").unwrap();
    fs::write(root.join("src").join("Chunked.mint"), "@server\n@replicated(rate = 20, chunk = 5)\nclassName Chunked\n@replicated var value: number = 1\n").unwrap();
    fs::write(
        root.join("src").join("RateOnly.mint"),
        "@server\n@replicated(rate = 10)\nclassName RateOnly\n@replicated var value: number = 1\n",
    )
    .unwrap();
    // MINT1216: a client reads a replicated System field whose initial value
    // is not a literal, outside any readiness guard.
    fs::write(
        root.join("src").join("Clock.mint"),
        "@server\nextends System\nclassName Clock\n@replicated var started: number = os.time()\n",
    )
    .unwrap();
    fs::write(
        root.join("src").join("Face.mint"),
        "@client\nclassName Face\nstatic func Show()\n    print(1, Clock.started)\nend\n",
    )
    .unwrap();
    let report = build_report(&root, BuildTarget::Roblox).unwrap();
    let early = report
        .warnings
        .iter()
        .find(|d| d.code == "MINT1216")
        .unwrap_or_else(|| panic!("MINT1216: {:?}", report.warnings));
    assert_diagnostic!(
        (
            early.code,
            early.file.as_str(),
            early.span.line,
            early.span.column
        ),
        (
            "MINT1216",
            root.join("src").join("Face.mint").to_str().unwrap(),
            4,
            14
        )
    );
    assert_eq!(early.severity, mint_core::diagnostics::Severity::Warning);
    let chunk_warnings: Vec<_> = report
        .warnings
        .iter()
        .filter(|d| d.code == "MINT1215")
        .collect();
    assert_eq!(
        chunk_warnings.len(),
        1,
        "rate-only annotation must not warn"
    );
    let d = chunk_warnings[0];
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        (
            "MINT1215",
            root.join("src").join("Chunked.mint").to_str().unwrap(),
            2,
            24
        )
    );
    assert_eq!(d.severity, mint_core::diagnostics::Severity::Warning);
    assert!(d.message.contains("ignored") && d.fix.contains("replicationSnapshotChunk"));
    for (code, line, column) in [("MINT1214", 4, 2), ("MINT0331", 5, 5)] {
        let d = report
            .warnings
            .iter()
            .find(|d| d.code == code)
            .unwrap_or_else(|| panic!("{code}: {:?}", report.warnings));
        assert_diagnostic!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (
                code,
                root.join("src").join("Writer.mint").to_str().unwrap(),
                line,
                column
            )
        );
    }
    fs::remove_dir_all(root).unwrap();
}

fn lint_setting_diagnostic_locations() {
    use mint_core::{config::Config, lints};
    // MINT0005 in the config: an unknown lint name, on its own line.
    let unknown = Config::parse(
        Path::new("mint.config"),
        "mode = debug\nlint.netwrok = deny\n",
    )
    .unwrap_err();
    // MINT0007 in the config: the override sits on line 3.
    let lowered = Config::parse(
        Path::new("mint.config"),
        "mode = debug\nlint.network = forbid\nlint.MINT1214 = allow\n",
    )
    .unwrap_err();
    for (errors, code, line, column) in [(&unknown, "MINT0005", 2, 1), (&lowered, "MINT0007", 3, 1)]
    {
        std::assert_eq!(errors.0.len(), 1);
        let got = &errors.0[0];
        assert_diagnostic!(
            (got.code, got.span.line, got.span.column),
            (code, line, column)
        );
    }
    // MINT0006: a directive without a reason, located at the directive.
    let (_, errors) = lints::directives(
        Path::new("A.mint"),
        "className A\nvar hp: number -- mint:allow(uninitialized-field)\n",
        &[],
    );
    std::assert_eq!(errors.len(), 1);
    assert_diagnostic!(
        (errors[0].code, errors[0].span.line, errors[0].span.column),
        ("MINT0006", 2, 19)
    );
}

fn packages_diagnostic_locations() {
    use mint_core::packages::{
        mapping::{ClassNameSite, Mapping},
        toml::parse_wally_toml,
    };
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-matrix-packages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = Path::new("mint-packages.json");

    // MINT1601: a duplicate alias is located at the second key, and the
    // message names both lines.
    let duplicated = "{
  \"Promise\": {
    \"$path\": \"Packages/Promise.lua\",
    \"source\": \"wally\",
    \"from\": \"Promise\"
  },
  \"Promise\": {
    \"$path\": \"Packages/Promise.lua\",
    \"source\": \"wally\",
    \"from\": \"Promise\"
  }
}
";
    let errors = Mapping::parse(&root, file, duplicated).unwrap_err();
    let d = errors
        .0
        .iter()
        .find(|d| d.message.contains("mapped twice"))
        .unwrap_or_else(|| panic!("{errors:?}"));
    assert_diagnostic!((d.code, d.span.line, d.span.column), ("MINT1601", 2, 3));

    // MINT1602: a mapped path that does not exist is located at the alias.
    let missing = "{
  \"Promise\": {
    \"$path\": \"Packages/Absent.lua\",
    \"source\": \"wally\",
    \"from\": \"Promise\"
  }
}
";
    let errors = Mapping::parse(&root, file, missing).unwrap_err();
    let d = errors.0.iter().find(|d| d.code == "MINT1602").unwrap();
    assert_diagnostic!((d.code, d.span.line, d.span.column), ("MINT1602", 2, 3));

    // MINT1603: an alias that is a Roblox service name, located at the alias.
    std::fs::create_dir_all(root.join("Packages")).unwrap();
    std::fs::write(root.join("Packages/Players.lua"), "return nil\n").unwrap();
    let service = "{
  \"Players\": {
    \"$path\": \"Packages/Players.lua\",
    \"source\": \"wally\",
    \"from\": \"Players\"
  }
}
";
    let errors = Mapping::parse(&root, file, service).unwrap_err();
    let d = errors.0.iter().find(|d| d.code == "MINT1603").unwrap();
    assert_diagnostic!((d.code, d.span.line, d.span.column), ("MINT1603", 2, 3));

    // MINT1604: an alias that is a class name, located at the alias; the
    // class declaration is the related place.
    let text = "{
  \"Score\": {
    \"$path\": \"Packages/Score.lua\",
    \"source\": \"manual\"
  }
}
";
    std::fs::write(root.join("Packages/Score.lua"), "return nil\n").unwrap();
    let mapping = Mapping::parse(&root, file, text).unwrap();
    let classes = [ClassNameSite {
        name: "Score".to_owned(),
        file: "src/Score.mint".to_owned(),
        line: 1,
        column: 1,
    }];
    let errors = mint_core::packages::mapping::validate_class_clash(&mapping, file, text, &classes);
    let d = &errors.0[0];
    assert_diagnostic!((d.code, d.span.line, d.span.column), ("MINT1604", 2, 3));
    assert!(d.related[0].contains("src/Score.mint:1:1"));

    // MINT1608: a manual entry whose $path sits in a folder `wally install`
    // deletes is a warning located at the alias; the file still loads.
    let warning =
        mint_core::packages::mapping::manual_wally_folder_warnings(&root, file, text, &mapping)
            .pop()
            .expect("MINT1608 expected for a manual entry in Packages/");
    assert_diagnostic!(
        (warning.code, warning.span.line, warning.span.column),
        ("MINT1608", 2, 3)
    );

    // MINT1607: an unknown table, located at the table header.
    let errors = parse_wally_toml(
        &root,
        Path::new("wally.toml"),
        "[server_stuff]\nPromise = \"evaera/promise@2.0.1\"\n",
    )
    .unwrap_err();
    let d = &errors.0[0];
    assert_diagnostic!((d.code, d.span.line, d.span.column), ("MINT1607", 1, 1));

    // MINT1605: a declared package with no entry in the mapping file (the
    // file itself is missing here), located at the alias.
    // MINT1606: an entry with realm "server" used from shared code, located
    // at the alias.
    use mint_core::build::{BuildTarget, build_report};
    std::fs::write(
        root.join("default.project.json"),
        r#"{"name":"T","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"},"Packages":{"$path":"Packages"}},"ServerScriptService":{"Server":{"$path":"out/server"},"ServerPackages":{"$path":"ServerPackages"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\ndefaultSide = shared\nbootstrap = false\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("Packages")).unwrap();
    std::fs::create_dir_all(root.join("ServerPackages")).unwrap();
    // The missing-file case: no mint-packages.json at all.
    let _ = std::fs::remove_file(root.join("mint-packages.json"));
    std::fs::write(
        root.join("src").join("Test.mint"),
        "className Test\npackage Zoneplus\n",
    )
    .unwrap();
    let e = build_report(&root, BuildTarget::Roblox)
        .err()
        .unwrap_or_else(|| panic!("MINT1605 unexpectedly succeeded"));
    let d =
        e.0.iter()
            .find(|d| d.code == "MINT1605")
            .unwrap_or_else(|| panic!("wanted MINT1605: {e:?}"));
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        (
            "MINT1605",
            root.join("src").join("Test.mint").to_str().unwrap(),
            2,
            9
        )
    );
    // The file exists and parses; the alias is absent from it (a near
    // neighbour is listed as a fact, never applied).
    std::fs::write(root.join("Packages").join("ZonePlus.lua"), "return nil\n").unwrap();
    std::fs::write(
        root.join("mint-packages.json"),
        "{\n  \"ZonePlus\": {\n    \"$path\": \"Packages/ZonePlus.lua\",\n    \"source\": \"manual\"\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src").join("Test.mint"),
        "className Test\npackage Zonplus\n",
    )
    .unwrap();
    let e = build_report(&root, BuildTarget::Roblox)
        .err()
        .unwrap_or_else(|| panic!("MINT1605 unexpectedly succeeded"));
    let d =
        e.0.iter()
            .find(|d| d.code == "MINT1605")
            .unwrap_or_else(|| panic!("wanted MINT1605: {e:?}"));
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        (
            "MINT1605",
            root.join("src").join("Test.mint").to_str().unwrap(),
            2,
            9
        )
    );
    assert!(
        d.notes.iter().any(|note| note.contains("ZonePlus")),
        "a similar name is listed as a fact, never applied: {d:?}"
    );
    // A server-realm entry used from shared code.
    std::fs::write(
        root.join("ServerPackages").join("FastSpawn.lua"),
        "return nil\n",
    )
    .unwrap();
    std::fs::write(
        root.join("mint-packages.json"),
        "{\n  \"FastSpawn\": {\n    \"$path\": \"ServerPackages/FastSpawn.lua\",\n    \"source\": \"wally\",\n    \"from\": \"FastSpawn\",\n    \"realm\": \"server\"\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src").join("Test.mint"),
        "className Test\npackage FastSpawn\n",
    )
    .unwrap();
    let e = build_report(&root, BuildTarget::Roblox)
        .err()
        .unwrap_or_else(|| panic!("MINT1606 unexpectedly succeeded"));
    let d =
        e.0.iter()
            .find(|d| d.code == "MINT1606")
            .unwrap_or_else(|| panic!("wanted MINT1606: {e:?}"));
    assert_diagnostic!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        (
            "MINT1606",
            root.join("src").join("Test.mint").to_str().unwrap(),
            2,
            9
        )
    );

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn catalog_codes_have_exercised_location_fixtures() {
    composition_and_system_diagnostics_have_precise_locations();
    project_graph_diagnostic_locations();
    parser_and_body_diagnostic_locations();
    replication_spec_diagnostic_locations();
    replicated_class_key_collision_has_location();
    scheduler_diagnostics_have_exact_locations();
    compiler_warnings_have_exact_locations();
    build_only_diagnostics_have_exact_locations();
    rojo_and_remote_shape_diagnostic_locations();
    build_warning_and_exhaustive_match_have_locations();
    facade_and_replication_write_diagnostic_locations();
    remote_rules_have_exact_locations();
    basic_diagnostic_locations();
    remote_duplicate_and_limit_warning_locations();
    narrowing_and_external_write_warning_locations();
    lint_setting_diagnostic_locations();
    packages_diagnostic_locations();
    let catalog: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../../data/errors.json")).unwrap();
    // A runtime code (Round 9) is printed by a runtime module while the game
    // runs; it has no source position for the compiler to get right. Those
    // are tested in Lune (`tests/runtime/entry_points.test.luau`,
    // `tests/fixtures/r9-entry`).
    let expected: BTreeSet<&str> = catalog
        .iter()
        .filter(|entry| entry["stage"].as_str() != Some("runtime"))
        .map(|entry| entry["code"].as_str().unwrap())
        .collect();
    EXERCISED.with(|seen| {
        let seen = seen.borrow();
        let missing: Vec<_> = expected.difference(&seen).copied().collect();
        std::assert!(
            missing.is_empty(),
            "catalog codes without exercised code/line/column fixtures: {missing:?}"
        );
        let unknown: Vec<_> = seen.difference(&expected).copied().collect();
        std::assert!(
            unknown.is_empty(),
            "fixture codes missing from catalog: {unknown:?}"
        );
    });
}
