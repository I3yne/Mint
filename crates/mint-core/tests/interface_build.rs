use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::Mode,
};
use std::fs;
#[test]
fn interface_host_builds_with_inheritance() {
    let persistent = std::env::var_os("MINT_INTERFACE_FIXTURES").map(std::path::PathBuf::from);
    let root = persistent.clone().unwrap_or_else(|| {
        mint_core::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!("mint-interface-build-{}", std::process::id()))
    });
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\n",
    )
    .unwrap();
    fs::write(root.join("src/Damageable.mint"), "interface Damageable\nfunc Hit(amount: number): boolean\nsignal Died(reason: string)\nend\n").unwrap();
    fs::write(root.join("src/Hero.mint"), "className Hero\nimplements Damageable\nsignal Died(reason: string)\nfunc Hit(amount: number): boolean\n return amount > 0\nend\n").unwrap();
    fs::write(
        root.join("src/Knight.mint"),
        "extends Hero\nclassName Knight\n",
    )
    .unwrap();
    fs::write(root.join("src/Living.mint"), "extends Component\nclassName Living\nimplements Damageable\nrequires func Hit(amount: number): boolean\n").unwrap();
    fs::write(
        root.join("src/Layer.mint"),
        "extends Component\nclassName Layer\nuse Living\n",
    )
    .unwrap();
    fs::write(root.join("src/Composite.mint"), "className Composite\nuse Layer\nsignal Died(reason: string)\nfunc Hit(amount: number): boolean\n return amount > 0\nend\n").unwrap();
    fs::write(
        root.join("src/Elite.mint"),
        "extends Composite\nclassName Elite\n",
    )
    .unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        build_report_with_mode(&root, BuildTarget::Lune, Some(mode))
            .unwrap_or_else(|error| panic!("{mode:?}: {error:?}"));
        let interface = fs::read_to_string(root.join("out/shared/Damageable.luau")).unwrap();
        let host = fs::read_to_string(root.join("out/shared/Hero.luau")).unwrap();
        let child = fs::read_to_string(root.join("out/shared/Knight.luau")).unwrap();
        assert!(interface.contains("function Damageable.is"));
        assert!(host.contains("__mint_interface_0.Damageable &"));
        assert!(host.contains("__mint_Mint.implement(Hero"));
        assert!(child.contains("__mint_Mint.implement(Knight"));
        let composed = fs::read_to_string(root.join("out/shared/Composite.luau")).unwrap();
        let elite = fs::read_to_string(root.join("out/shared/Elite.luau")).unwrap();
        assert!(composed.contains("__mint_interface_0.Damageable &"));
        assert!(composed.contains("__mint_Mint.implement(Composite"));
        assert!(elite.contains("__mint_Mint.implement(Elite"));
        if persistent.is_some() {
            let dir = root.join(format!("{mode:?}"));
            fs::create_dir_all(&dir).unwrap();
            for name in [
                "Damageable",
                "Hero",
                "Knight",
                "Living",
                "Layer",
                "Composite",
                "Elite",
            ] {
                fs::copy(
                    root.join(format!("out/shared/{name}.luau")),
                    dir.join(format!("{name}.luau")),
                )
                .unwrap();
            }
        }
    }
    if persistent.is_some() {
        for mode in [Mode::Debug, Mode::Release] {
            build_report_with_mode(&root, BuildTarget::Roblox, Some(mode)).unwrap();
            let dir = root.join(format!("Roblox{mode:?}"));
            fs::create_dir_all(&dir).unwrap();
            for name in [
                "Damageable",
                "Hero",
                "Knight",
                "Living",
                "Layer",
                "Composite",
                "Elite",
            ] {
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
