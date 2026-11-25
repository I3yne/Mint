use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::Mode,
};
use std::fs;

#[test]
fn narrowing_maps_branches_and_warns_on_reassignment() {
    let persistent = std::env::var_os("MINT_NARROW_FIXTURES").map(std::path::PathBuf::from);
    let root = persistent.clone().unwrap_or_else(|| {
        mint_core::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!("mint-narrow-{}", std::process::id()))
    });
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\nplugins = replication\n",
    )
    .unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("src/Damageable.mint"),
        "interface Damageable\nfunc Hit(): number\nend\n",
    )
    .unwrap();
    fs::write(
        root.join("src/Enemy.mint"),
        "className Enemy\nimplements Damageable\nvar hp: number = 2\nfunc Hit(): number\n return 2\nend\n",
    )
    .unwrap();
    let source = "--!strict\nclassName Example\nfunc Test(x: Enemy | Damageable | nil): number\n if x is Enemy then\n  return x.hp\n elseif x is Damageable then\n  return x:Hit()\n end\n return 0\nend\nfunc Reassign(x: any)\n if x is Enemy then\n  x = nil\n end\nend\n";
    fs::write(root.join("src/Example.mint"), source).unwrap();
    fs::write(
        root.join("src/Mob.mint"),
        "@server\n@replicated\nclassName Mob\n@replicated var hp: number = 1\n",
    )
    .unwrap();
    fs::write(
        root.join("src/View.mint"),
        "@client\nclassName View\nfunc Check(x: any)\n if x is Mob then\n  x = nil\n end\nend\n",
    )
    .unwrap();
    fs::write(root.join("src/Observer.mint"), "--!strict\nextends System\nclassName Observer\nfunc Check(x: Enemy | nil): number\n if x is Enemy then\n  return x.hp\n end\n return 0\nend\n").unwrap();
    fs::write(root.join("src/Watcher.mint"), "--!strict\nextends Component\nclassName Watcher\nfunc Check(x: Enemy | nil): number\n if x is Enemy then\n  return x.hp\n end\n return 0\nend\n").unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        let report = build_report_with_mode(&root, BuildTarget::Roblox, Some(mode))
            .unwrap_or_else(|e| panic!("{e:?}"));
        let warnings = report
            .warnings
            .iter()
            .filter(|d| d.code == "MINT0331")
            .collect::<Vec<_>>();
        assert_eq!(warnings.len(), 1, "{:?}", report.warnings);
        assert_eq!((warnings[0].span.line, warnings[0].span.column), (12, 5));
        for name in ["Observer", "Watcher"] {
            let text = fs::read_to_string(root.join(format!("out/shared/{name}.luau"))).unwrap();
            assert!(
                text.contains("then local x = x :: Enemy;"),
                "{name}: {text}"
            );
        }
        let view = fs::read_to_string(root.join("out/client/View.luau")).unwrap();
        assert!(view.contains("Mob.is(x)"));
        assert!(!view.contains("local x = x :: Mob"));
        let output = fs::read_to_string(root.join("out/shared/Example.luau")).unwrap();
        assert!(output.contains("then local x = x :: Enemy;"), "{output}");
        assert!(
            output.contains("then local x = x :: Damageable;"),
            "{output}"
        );
        assert_eq!(output.matches("local x = x :: Enemy;").count(), 1);
        let map = fs::read_to_string(root.join(".mint/maps/shared/Example.mintmap")).unwrap();
        let map: mint_core::sourcemap::SourceMap = serde_json::from_str(&map).unwrap();
        let line = output.lines().nth(3).unwrap();
        let column = line.find("local x = x :: Enemy").unwrap() + 1;
        assert_eq!(map.lookup(4, column).unwrap().0, 4);
        let line = output.lines().nth(4).unwrap();
        let column = line.find("return").unwrap() + 1;
        assert_eq!(map.lookup(5, column), Some((5, 3)));

        if persistent.is_some() {
            let dir = root.join(format!("{mode:?}"));
            fs::create_dir_all(&dir).unwrap();
            for name in ["Example", "Observer", "Watcher"] {
                fs::copy(
                    root.join(format!("out/shared/{name}.luau")),
                    dir.join(format!("{name}.luau")),
                )
                .unwrap();
            }
        }
    }
    if persistent.is_none() {
        fs::remove_dir_all(root).unwrap();
    }
}
