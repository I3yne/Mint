use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::Mode,
};
use std::fs;
#[test]
fn binding_project_builds_in_both_modes() {
    let persistent = std::env::var_os("MINT_BINDING_FIXTURES").map(std::path::PathBuf::from);
    let root = persistent.clone().unwrap_or_else(|| {
        mint_core::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!("mint-binding-build-{}", std::process::id()))
    });
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("src/Enemy.mint"),
        "@server\nclassName Enemy\n@replicated var hp: number = 1\n",
    )
    .unwrap();
    fs::write(root.join("src/View.mint"), "@client\n@bind(Enemy)\nclassName View\nfunc _init()\n print(\"init\", target.Id)\nend\non target.HpChanged(new, old)\n print(\"changed\", new, old)\nend\nfunc _destroy()\n print(\"destroy\", target.Id)\nend\n").unwrap();
    for target in [BuildTarget::Lune, BuildTarget::Roblox] {
        for mode in [Mode::Debug, Mode::Release] {
            for bootstrap in [false, true] {
                fs::write(root.join("mint.config"), format!("src = src\nout = out\ncache = .mint\nbootstrap = {bootstrap}\ndefaultSide = shared\nplugins = replication\nreplicationReport = 2.5\n")).unwrap();
                build_report_with_mode(&root, target, Some(mode))
                    .unwrap_or_else(|e| panic!("{target:?} {mode:?} {bootstrap}: {e:?}"));
                let view = fs::read_to_string(root.join("out/client/View.luau")).unwrap();
                assert!(view.contains("__mint_Binding.register(View, Enemy, \"View\")"));
                assert!(view.contains("self.target = __mint_target"));
                let facade = fs::read_to_string(root.join("out/shared/EnemyReplica.luau")).unwrap();
                assert!(facade.contains("Destroyed: { Connect:"));
                assert!(facade.contains("HpChanged: { Connect:"));
                let loader = fs::read_to_string(root.join("out/client/MintRemotes.luau")).unwrap();
                assert!(loader.contains("Binding.start()"));
                assert_eq!(loader.contains("Mint.addLeakReporter"), mode == Mode::Debug);
                if bootstrap {
                    let boot =
                        fs::read_to_string(root.join("out/client/MintBootstrap.client.luau"))
                            .unwrap();
                    assert!(
                        boot.find("MintRemotes.load()").unwrap()
                            < boot.find("Mint.runPhases").unwrap()
                    );
                    assert!(
                        boot.find("Mint.runPhases").unwrap()
                            < boot.find("Replication.start").unwrap()
                    );
                    assert_eq!(boot.contains("report = 2.5"), mode == Mode::Debug);
                }
                if persistent.is_some() && !bootstrap {
                    let dir = root.join(format!("{target:?}{mode:?}"));
                    fs::create_dir_all(&dir).unwrap();
                    for (source, dest) in [
                        ("out/client/View.luau", "View.luau"),
                        ("out/client/MintRemotes.luau", "MintRemotes.luau"),
                        ("out/shared/EnemyReplica.luau", "EnemyReplica.luau"),
                    ] {
                        fs::copy(root.join(source), dir.join(dest)).unwrap();
                    }
                }
            }
        }
    }
    fs::write(root.join("src/Hud.mint"), "@client\nclassName Hud\n@remote(to = all)\nstatic func Announce(text: string)\n print(text)\nend\n").unwrap();
    build_report_with_mode(&root, BuildTarget::Roblox, Some(Mode::Debug)).unwrap();
    let loader = fs::read_to_string(root.join("out/client/MintRemotes.luau")).unwrap();
    assert!(loader.contains("__HudFacade.register"));
    assert!(loader.contains("Binding.start()"));
    assert_eq!(loader.matches("Binding.start()").count(), 1);
    if persistent.is_none() {
        fs::remove_dir_all(root).unwrap();
    }
}
