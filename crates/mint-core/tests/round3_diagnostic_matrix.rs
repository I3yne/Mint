use mint_core::{config::Side, diagnostics::Diagnostic, plugins::PluginSet, project_loader};
use std::path::{Path, PathBuf};

#[test]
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
        assert_eq!(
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

#[test]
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
        assert_eq!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (*expected, *file, *line, *column)
        );
    }
}

#[test]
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
    for (expected, line, column, source) in cases {
        let errors = mint_core::codegen::compile(Path::new("A.mint"), source, Some(Side::Shared))
            .unwrap_err();
        let d = errors
            .0
            .iter()
            .find(|d| d.code == expected)
            .unwrap_or_else(|| panic!("wanted {expected}: {errors:?}"));
        assert_eq!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (expected, "A.mint", line, column)
        );
    }
}

#[test]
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
        assert_eq!(
            (d.code, d.file.as_str(), d.span.line, d.span.column),
            (expected, "Enemy.mint", line, column)
        );
    }
}

#[test]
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
    assert_eq!(
        (d.code, d.file.as_str(), d.span.line, d.span.column),
        ("MINT1213", "C6CASoW4A3.mint", 3, 1)
    );
}
