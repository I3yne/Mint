//! Small guarded-System integration test. Lifecycle remains a separate step.
use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::Mode,
};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn system_build_basic_project_in_both_modes() {
    let persistent = std::env::var_os("MINT_SYSTEM_BUILD_FIXTURES").map(PathBuf::from);
    let root = persistent.clone().unwrap_or_else(|| {
        mint_core::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!(
                "mint-system-basic-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ))
    });
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\n",
    )
    .unwrap();
    fs::write(root.join("src/Internal.mint"), "--!strict\nextends System\nclassName Score\nprivate var secret: number = 10\nreactive var count: number = 1\nfunc Add(value: number)\n    Score.count += value\nend\nfunc _init()\n    Add(2)\nend\n").unwrap();
    fs::write(
        root.join("src/Hero.mint"),
        "--!strict\nfunc Touch()\n    Score.count += 1\nend\n",
    )
    .unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        build_report_with_mode(&root, BuildTarget::Lune, Some(mode))
            .unwrap_or_else(|e| panic!("{mode:?}: {e:?}"));
        let system = fs::read_to_string(root.join("out/shared/Internal.luau")).unwrap();
        let hero = fs::read_to_string(root.join("out/shared/Hero.luau")).unwrap();
        assert!(system.contains("local Score = Internal;"));
        assert!(system.contains("Score.CountChanged:Fire"));
        assert!(system.contains("export type Score = Internal"));
        assert!(hero.contains("Score.CountChanged:Fire"));
        assert!(!system.contains(".new ="));
        if persistent.is_some() {
            fs::copy(
                root.join("out/shared/Internal.luau"),
                root.join(format!("system-{mode:?}.luau")),
            )
            .unwrap();
            fs::copy(
                root.join("out/shared/Hero.luau"),
                root.join(format!("hero-{mode:?}.luau")),
            )
            .unwrap();
        }
    }
    if persistent.is_none() {
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn system_bootstrap_emits_transitive_layers_for_both_sides() {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-system-layers-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\nbootstrap = true\ndefaultSide = shared\nshutdownTimeout = 12\n").unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("src/First.mint"),
        "extends System\nclassName First\nvar value: number = 1\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Bridge.mint"),
        "className Bridge\nstatic func Read(): number\n    return First.value\nend\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Last.mint"),
        "extends System\nclassName Last\nfunc Read(): number\n    return Bridge.Read()\nend\n",
    )
    .unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        let report = build_report_with_mode(&root, BuildTarget::Lune, Some(mode))
            .unwrap_or_else(|e| panic!("{mode:?}: {e:?}"));
        for side in ["server", "client"] {
            assert_eq!(
                report.system_startup[side],
                vec![vec!["First"], vec!["Last"]]
            );
            let manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(root.join(".mint/manifest.json")).unwrap())
                    .unwrap();
            assert_eq!(
                manifest["system_startup"][side],
                serde_json::json!([["First"], ["Last"]])
            );
            let bootstrap =
                fs::read_to_string(root.join(format!("out/{side}/MintBootstrap.{side}.luau")))
                    .unwrap();
            let layers = bootstrap
                .split("local __mint_startup_layers = {")
                .nth(1)
                .unwrap()
                .split("local __mint_shutdown_layers")
                .next()
                .unwrap();
            let first = layers.find("name = \"First\"").unwrap();
            let last = layers.find("name = \"Last\"").unwrap();
            assert!(
                first < last && layers[first..last].contains("},\n"),
                "indirect dependencies must be in earlier layers: {layers}"
            );
            assert!(bootstrap.contains("Mint.runPhases(10, __mint_startup_layers)"));
            if side == "server" {
                assert!(bootstrap.contains("Mint.runSystemShutdown(__mint_shutdown_layers, 12)"));
            } else {
                assert!(!bootstrap.contains("BindToClose"));
            }
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn system_lifecycle_project_fixture() {
    let Some(root) = std::env::var_os("MINT_SYSTEM_LIFECYCLE_FIXTURES").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\nbootstrap = true\ndefaultSide = shared\nshutdownTimeout = 12\n").unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(root.join("src/First.mint"), "@server\nextends System\nclassName First\nvar trace: string = \"\"\nsignal Ping()\non Ping()\n    trace ..= \"ping,\"\nend\nfunc _init()\n    trace ..= \"init,\"\nend\non PreStartup()\n    trace ..= \"pre,\"\nend\nprivate func _ready()\n    trace ..= \"ready,\"\n    task.wait()\n    trace ..= \"ready-end,\"\nend\non Startup()\n    trace ..= \"startup,\"\nend\non Heartbeat(deltaTime) after Ticker\n    trace ..= tostring(deltaTime) .. \",\"\nend\non RunService.Heartbeat(deltaTime)\n    trace ..= \"expr,\"\nend\non Shutdown()\n    trace ..= \"shutdown,\"\nend\nfunc Explode()\n    error(\"traceback probe\")\nend\n").unwrap();
    fs::write(root.join("src/Last.mint"), "@server\nextends System\nclassName Last\nfunc _ready()\n    First.trace ..= \"dependent,\"\nend\non PostStartup()\n    First.trace ..= \"post,\"\nend\non Shutdown()\n    First.trace ..= \"last-shutdown,\"\nend\n").unwrap();
    fs::write(root.join("src/Ticker.mint"), "@server\nclassName Ticker\non Heartbeat(deltaTime: number)\n    First.trace ..= \"ticker,\"\nend\n").unwrap();
    fs::write(root.join("src/SharedSystem.mint"), "extends System\nclassName SharedSystem\nvar count: number = 0\nsignal Ping()\non Ping()\n    count += 1\nend\nfunc _ready()\n    count += 10\nend\n").unwrap();
    fs::write(root.join("src/ClientSystem.mint"), "@client\nextends System\nclassName ClientSystem\nvar count: number = 0\nsignal Ping()\non Ping()\n    count += 1\nend\nfunc _ready()\n    count += 10\nend\n").unwrap();
    fs::write(root.join("src/Final.mint"), "@server\nclassName Final\non Shutdown()\n    if false then Last._ready() end\n    First.trace ..= \"ordinary-shutdown,\"\nend\n").unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        build_report_with_mode(&root, BuildTarget::Lune, Some(mode))
            .unwrap_or_else(|e| panic!("{mode:?}: {e:?}"));
        fs::copy(
            root.join("out/client/MintBootstrap.client.luau"),
            root.join(format!("client-bootstrap-{mode:?}.luau")),
        )
        .unwrap();
        fs::copy(
            root.join("out/shared/SharedSystem.luau"),
            root.join(format!("shared-system-{mode:?}.luau")),
        )
        .unwrap();
        fs::copy(
            root.join("out/client/ClientSystem.luau"),
            root.join(format!("client-system-{mode:?}.luau")),
        )
        .unwrap();
        fs::copy(
            root.join("out/server/MintBootstrap.server.luau"),
            root.join(format!("bootstrap-{mode:?}.luau")),
        )
        .unwrap();
        fs::copy(
            root.join("out/server/First.luau"),
            root.join(format!("first-{mode:?}.luau")),
        )
        .unwrap();
        fs::copy(
            root.join("out/server/Last.luau"),
            root.join(format!("last-{mode:?}.luau")),
        )
        .unwrap();
        fs::copy(
            root.join("out/server/Ticker.luau"),
            root.join(format!("ticker-{mode:?}.luau")),
        )
        .unwrap();
        fs::copy(
            root.join("out/server/Final.luau"),
            root.join(format!("final-{mode:?}.luau")),
        )
        .unwrap();
    }
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\nshutdownTimeout = 12\n").unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        build_report_with_mode(&root, BuildTarget::Lune, Some(mode))
            .unwrap_or_else(|e| panic!("manual {mode:?}: {e:?}"));
        fs::copy(
            root.join("out/server/MintLifecycle.luau"),
            root.join(format!("manual-server-{mode:?}.luau")),
        )
        .unwrap();
        fs::copy(
            root.join("out/client/MintLifecycle.luau"),
            root.join(format!("manual-client-{mode:?}.luau")),
        )
        .unwrap();
    }
}

#[test]
fn system_shutdown_only_and_manual_bootstrap_safety() {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-shutdown-only-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("src/Handler.mint"),
        "@server\nclassName Handler\non Shutdown()\n    print(\"closing\")\nend\n",
    )
    .unwrap();
    let config = "src = src\nout = out\ncache = .mint\ndefaultSide = shared\n";
    fs::write(
        root.join("mint.config"),
        format!("{config}bootstrap = true\n"),
    )
    .unwrap();
    build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug)).unwrap();
    let server = fs::read_to_string(root.join("out/server/MintBootstrap.server.luau")).unwrap();
    assert!(server.contains("Mint.shutdownHandler(\"Handler\")"));
    assert!(server.contains("BindToClose"));
    assert!(!server.contains("local __mint_startup_layers"));
    fs::write(
        root.join("mint.config"),
        format!("{config}bootstrap = false\n"),
    )
    .unwrap();
    build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug)).unwrap();
    let manual = fs::read_to_string(root.join("out/server/MintLifecycle.luau")).unwrap();
    assert!(manual.contains("Mint.shutdownHandler(\"Handler\")") && manual.contains("BindToClose"));
    fs::remove_file(root.join("src/Handler.mint")).unwrap();
    fs::write(
        root.join("src/Singleton.mint"),
        "extends System\nfunc _ready()\nend\n",
    )
    .unwrap();
    build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug)).unwrap();
    let manual = fs::read_to_string(root.join("out/server/MintLifecycle.luau")).unwrap();
    assert!(manual.contains("Mint.setSystemLayers(__mint_startup_layers)"));
    fs::write(
        root.join("src/MintLifecycle.mint"),
        "@server\nclassName UserFile\n",
    )
    .unwrap();
    let error = build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug))
        .expect_err("must reject generated output collision");
    assert!(
        error
            .to_string()
            .contains("source output collides with generated MintLifecycle module")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn system_diagnostics_report_real_build_locations() {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-system-diags-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    type DiagnosticCase<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, usize, usize);
    let cases: &[DiagnosticCase<'_>] = &[
        (
            "MINT1401",
            &[("Bad.mint", "extends System\npooled 5\n")],
            "Bad.mint",
            2,
            1,
        ),
        (
            "MINT1402",
            &[("Bad.mint", "extends System\ntags Enemy\n")],
            "Bad.mint",
            2,
            1,
        ),
        (
            "MINT1403",
            &[("Bad.mint", "@client\nextends System\non Shutdown()\nend\n")],
            "Bad.mint",
            3,
            1,
        ),
        (
            "MINT1404",
            &[(
                "Bad.mint",
                "extends System\nfunc Tick()\n    print(self.hp)\nend\n",
            )],
            "Bad.mint",
            3,
            11,
        ),
        (
            "MINT1405",
            &[
                ("Score.mint", "@server\nextends System\nclassName Score\n"),
                ("Child.mint", "@server\nextends Score\n"),
            ],
            "Child.mint",
            2,
            9,
        ),
        (
            "MINT1406",
            &[("Bad.mint", "className System\n")],
            "Bad.mint",
            1,
            11,
        ),
        (
            "MINT1407",
            &[
                (
                    "Score.mint",
                    "extends System\nclassName Score\nfunc Ping()\nend\n",
                ),
                (
                    "Wave.mint",
                    "extends System\nfunc _init()\n    Score.Ping()\nend\n",
                ),
            ],
            "Wave.mint",
            3,
            5,
        ),
        (
            "MINT1408",
            &[("Bad.mint", "extends System\noverride func Run()\nend\n")],
            "Bad.mint",
            2,
            1,
        ),
        (
            "MINT1409",
            &[("Bad.mint", "extends System\nfunc Destroy()\nend\n")],
            "Bad.mint",
            2,
            6,
        ),
        (
            "MINT0901",
            &[
                (
                    "Score.mint",
                    "@server\nextends System\nclassName Score\nfunc Ping()\nend\n",
                ),
                ("Bad.mint", "@client\nfunc Tick()\n    Score.Ping()\nend\n"),
            ],
            "Bad.mint",
            3,
            5,
        ),
        (
            "MINT0710",
            &[(
                "Bad.mint",
                "@server\nextends System\non RenderStepped(dt: number)\nend\n",
            )],
            "Bad.mint",
            3,
            1,
        ),
        (
            "MINT0721",
            &[(
                "Bad.mint",
                "extends System\nreactive var values: {number} = {}\n",
            )],
            "Bad.mint",
            2,
            1,
        ),
    ];
    for (code, sources, filename, line, column) in cases {
        let project = root.join(code);
        fs::create_dir_all(project.join("src")).unwrap();
        fs::write(
            project.join("mint.config"),
            "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\n",
        )
        .unwrap();
        for (name, source) in *sources {
            fs::write(project.join("src").join(name), source).unwrap();
        }
        let errors = build_report_with_mode(&project, BuildTarget::Lune, Some(Mode::Debug))
            .expect_err("expected diagnostic");
        let d = &errors.0[0];
        assert_eq!(
            (d.code, d.span.line, d.span.column),
            (*code, *line, *column),
            "{code}: {errors:?}"
        );
        assert_eq!(
            std::path::Path::new(&d.file)
                .file_name()
                .unwrap()
                .to_str()
                .unwrap(),
            *filename
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn replicated_system_client_writes_report_mint1209_at_source() {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-system-replica-diag-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\nplugins = replication\n").unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(root.join("src/World.mint"), "@server\nextends System\nclassName World\n@replicated var score: number = 1\n@replicated var items: {number} = {}\n").unwrap();
    for write in [
        "World.score = 2",
        "World.score += 1",
        "World['score'] = 4",
        "World.items[1] = 2",
        "table.insert(World.items, 2)",
    ] {
        let text =
            format!("@client\nextends System\nclassName Hud\non Startup()\n    {write}\nend\n");
        fs::write(root.join("src/Hud.mint"), text).unwrap();
        let errors = build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug))
            .expect_err("expected MINT1209");
        let diag = &errors.0[0];
        assert_eq!(
            (diag.code, diag.span.line, diag.span.column),
            ("MINT1209", 5, 5),
            "{write}: {errors:?}"
        );
    }
    // Reads, comparisons and a lexically shadowed name are not replica writes.
    fs::write(root.join("src/Hud.mint"), "@client\nextends System\nclassName Hud\nfunc Read(): boolean\n    return World.score == 1\nend\nfunc Shadow()\n    do\n        local World = { score = 0 }\n        World.score = 2\n    end\nend\n").unwrap();
    build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug)).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn replicated_system_facade_defaults_and_reserved_names() {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!(
            "mint-system-replica-defaults-{}",
            std::process::id()
        ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\nplugins = replication\n").unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("src/State.mint"),
        "enum State\n    Idle\n    Running\nend\n",
    )
    .unwrap();
    let source = "@server\nextends System\nclassName World\n@replicated var points: number = -2\n@replicated var active: boolean = true\n@replicated var title: string = \"hello\"\n@replicated var phase: State = State.Idle\n@replicated var items: {number} = {}\n";
    fs::write(root.join("src/World.mint"), source).unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        build_report_with_mode(&root, BuildTarget::Lune, Some(mode)).unwrap();
        let facade = fs::read_to_string(root.join("out/shared/WorldReplica.luau")).unwrap();
        for expected in [
            "[\"points\"] = -2",
            "[\"active\"] = true",
            "[\"title\"] = \"hello\"",
            "[\"phase\"] = State.Idle",
            "Replication.describe(CLASS",
            "Replication.singleton(CLASS",
        ] {
            assert!(
                facade.contains(expected),
                "{mode:?} missing {expected}: {facade}"
            );
        }
        assert!(
            !facade.contains("[\"items\"] ="),
            "nonconstant defaults must not run on clients"
        );
        assert!(!facade.contains("getAll"));
    }
    for (field, other) in [
        ("onReady", ""),
        ("isReady", ""),
        ("ScoreChanged", "@replicated var score: number = 0\n"),
    ] {
        fs::write(root.join("src/World.mint"), format!("@server\nextends System\nclassName World\n{other}@replicated var {field}: number = 0\n")).unwrap();
        let errors = build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug))
            .expect_err("reserved name must fail");
        assert_eq!(errors.0[0].code, "MINT1210", "{field}: {errors:?}");
    }
    fs::remove_dir_all(root).unwrap();
}
