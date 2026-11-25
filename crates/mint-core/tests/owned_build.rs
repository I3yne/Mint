use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::Mode,
};
use std::fs;
#[test]
fn owned_host_build_fixture() {
    let persistent = std::env::var_os("MINT_OWNED_FIXTURES").map(std::path::PathBuf::from);
    let root = persistent.clone().unwrap_or_else(|| {
        mint_core::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!("mint-owned-{}", std::process::id()))
    });
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\n",
    )
    .unwrap();
    fs::write(root.join("src/Inventory.mint"), "className Inventory\nfunc Add(item: string, count: number = 2): number\n return count\nend\nfunc _destroy()\n print(\"owned destroy\")\nend\n").unwrap();
    fs::write(root.join("src/Hero.mint"), "className Hero\nhas inventory := Inventory.new() delegates Add\nsignal Ping()\non Ping()\n print(\"ping\")\nend\nfunc _destroy()\n print(\"host destroy\")\nend\n").unwrap();
    fs::write(root.join("src/Knight.mint"), "extends Hero\nclassName Knight\nhas extra := Inventory.new()\noverride func _destroy()\n print(\"child destroy\")\n super._destroy()\nend\n").unwrap();
    fs::write(root.join("src/Marker.mint"), "extends Component\nclassName Marker\nfunc _destroy()\n print(\"component destroy\")\nend\n").unwrap();
    fs::write(root.join("src/Pooled.mint"), "className Pooled\nuse Marker\npooled 1\nhas inventory := Inventory.new() delegates Add\nfunc _destroy()\n print(\"pooled destroy\")\nend\n").unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        build_report_with_mode(&root, BuildTarget::Lune, Some(mode))
            .unwrap_or_else(|error| panic!("{mode:?}: {error:?}"));
        let hero = fs::read_to_string(root.join("out/shared/Hero.luau")).unwrap();
        assert!(hero.contains("function Hero.Add"));
        assert!(hero.contains("self.inventory:Add(item, count)"));
        if persistent.is_some() {
            let dir = root.join(format!("{mode:?}"));
            fs::create_dir_all(&dir).unwrap();
            for name in ["Inventory", "Hero", "Knight", "Marker", "Pooled"] {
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
            for name in ["Inventory", "Hero", "Knight", "Marker", "Pooled"] {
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
