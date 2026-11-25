//! Incremental descriptor build tests; hosts remain guarded until integration.
use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::Mode,
};
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn component_modules_build_with_nested_imports_and_maps() {
    let persistent =
        std::env::var_os("MINT_COMPONENT_BUILD_FIXTURES").map(std::path::PathBuf::from);
    let root = persistent.clone().unwrap_or_else(|| {
        mint_core::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!(
                "mint-component-build-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ))
    });
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();

    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\n",
    )
    .unwrap();
    fs::write(root.join("src/Inner.mint"), "extends Component\nclassName Inner\ntags Vital\nrequires var trace: {string}\nreactive var hp: number = 100\non PreStartup()\n    print(\"inner phase\")\nend\nfunc Hit()\n    hp -= 1\nend\nfunc Explode()\n    error(\"component traceback probe\")\nend\non Heartbeat(dt)\n    table.insert(trace, \"inner tick\")\nend\nfunc _init()\n    table.insert(trace, \"inner init\")\nend\nfunc _ready()\n    table.insert(trace, \"inner ready\")\nend\nfunc _destroy()\n    table.insert(trace, \"inner destroy\")\nend\n").unwrap();
    fs::write(
        root.join("src/Outer.mint"),
        "extends Component\nclassName Outer\nuse Inner\nrequires var trace: {string}\non PreStartup()\n    print(\"outer phase\")\nend\nfunc Read(): number\n    return hp\nend\non Heartbeat(dt)\n    table.insert(trace, \"outer tick\")\nend\nfunc _init()\n    table.insert(trace, \"outer init\")\nend\nfunc _ready()\n    table.insert(trace, \"outer ready\")\nend\nfunc _destroy()\n    table.insert(trace, \"outer destroy\")\nend\n",
    )
    .unwrap();
    fs::write(root.join("src/Hero.mint"), "className Hero\nuse Outer\nvar trace: {string} = {}\non PreStartup()\n    print(\"host phase\")\nend\nfunc _init()\n    table.insert(trace, \"host init\")\nend\nfunc _ready()\n    table.insert(trace, \"host ready\")\nend\nfunc _destroy()\n    table.insert(trace, \"host destroy\")\nend\nfunc Damage()\n    hp -= 2\nend\non Heartbeat(dt)\n    table.insert(trace, \"host tick\")\nend\n").unwrap();
    fs::write(
        root.join("src/Knight.mint"),
        "extends Hero\nclassName Knight\nuse Armor\nfunc Special(): number\n    return hp + armor\nend\noverride func _destroy()\n    table.insert(trace, \"knight destroy\")\n    super._destroy()\nend\n",
    )
    .unwrap();
    fs::write(root.join("src/Armor.mint"), "extends Component\nclassName Armor\nrequires var trace: {string}\nvar armor: number = 3\nfunc _init()\n    table.insert(trace, \"armor init\")\nend\nfunc _ready()\n    table.insert(trace, \"armor ready\")\nend\nfunc _destroy()\n    table.insert(trace, \"armor destroy\")\nend\n").unwrap();
    fs::write(
        root.join("src/Pooled.mint"),
        "className Pooled\nuse Outer\npooled 1\nvar trace: {string} = {}\n",
    )
    .unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        build_report_with_mode(&root, BuildTarget::Lune, Some(mode))
            .unwrap_or_else(|error| panic!("{mode:?}: {error:?}"));
        let inner = fs::read_to_string(root.join("out/shared/Inner.luau")).unwrap();
        let outer = fs::read_to_string(root.join("out/shared/Outer.luau")).unwrap();
        assert!(inner.contains("self.HpChanged:Fire"));
        assert!(outer.contains("export type Outer = __mint_component_0.Inner &"));
        assert!(outer.contains("return self.hp"));
        let map_path = root.join(".mint/maps/shared/Inner.mintmap");
        let map: mint_core::sourcemap::SourceMap =
            serde_json::from_slice(&fs::read(map_path).unwrap()).unwrap();
        let (line, body) = inner
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("self.hp -= 1"))
            .unwrap();
        let column = body.find("self.hp -= 1").unwrap() + 1;
        assert_eq!(map.lookup(line + 1, column).unwrap().0, 10);
        let (line, body) = inner
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("component traceback probe"))
            .unwrap();
        assert_eq!(
            map.lookup(line + 1, body.find("error").unwrap() + 1)
                .unwrap()
                .0,
            13
        );
        if persistent.is_some() {
            let dir = root.join(format!("{mode:?}"));
            fs::create_dir_all(&dir).unwrap();
            fs::copy(root.join("out/shared/Inner.luau"), dir.join("Inner.luau")).unwrap();
            fs::copy(root.join("out/shared/Outer.luau"), dir.join("Outer.luau")).unwrap();
            fs::copy(root.join("out/shared/Hero.luau"), dir.join("Hero.luau")).unwrap();
            fs::copy(root.join("out/shared/Armor.luau"), dir.join("Armor.luau")).unwrap();
            fs::copy(root.join("out/shared/Knight.luau"), dir.join("Knight.luau")).unwrap();
            fs::copy(root.join("out/shared/Pooled.luau"), dir.join("Pooled.luau")).unwrap();
        }
    }
    if persistent.is_some() {
        for mode in [Mode::Debug, Mode::Release] {
            build_report_with_mode(&root, BuildTarget::Roblox, Some(mode)).unwrap();
            let dir = root.join(format!("Roblox{mode:?}"));
            fs::create_dir_all(&dir).unwrap();
            for name in ["Inner", "Outer", "Hero", "Armor", "Knight", "Pooled"] {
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

#[test]
fn component_shutdown_manual_lifecycle() {
    let persistent =
        std::env::var_os("MINT_COMPONENT_BUILD_FIXTURES").map(std::path::PathBuf::from);
    let root = persistent
        .clone()
        .unwrap_or_else(|| {
            mint_core::paths::canonical(&std::env::temp_dir())
                .unwrap()
                .join(format!("mint-component-phase-{}", std::process::id()))
        })
        .join("shutdown");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("mint.config"),
        "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\n",
    )
    .unwrap();
    fs::write(root.join("src/Mixin.mint"), "@server\nextends Component\nclassName Mixin\non Shutdown()\n    print(\"component shutdown\")\nend\n").unwrap();
    fs::write(
        root.join("src/Host.mint"),
        "@server\nclassName Host\nuse Mixin\non Shutdown()\n    print(\"host shutdown\")\nend\n",
    )
    .unwrap();
    for mode in [Mode::Debug, Mode::Release] {
        build_report_with_mode(&root, BuildTarget::Lune, Some(mode)).unwrap();
        let lifecycle = fs::read_to_string(root.join("out/server/MintLifecycle.luau")).unwrap();
        assert!(lifecycle.contains("Mint.shutdownHandler(\"Host\")"));
        assert!(!lifecycle.contains("Mint.shutdownHandler(\"Mixin\")"));
        if persistent.is_some() {
            let dir = root.join(format!("{mode:?}"));
            fs::create_dir_all(&dir).unwrap();
            for name in ["Host", "Mixin", "MintLifecycle", "Classes"] {
                fs::copy(
                    root.join(format!("out/server/{name}.luau")),
                    dir.join(format!("{name}.luau")),
                )
                .unwrap();
            }
            fs::copy(
                root.join("out/shared/Mint/MintSchedule.luau"),
                dir.join("MintSchedule.luau"),
            )
            .unwrap();
        }
    }
    fs::write(root.join("src/Mixin.mint"), "@server\nextends Component\nclassName Mixin\nvar value: number = 1\non Shutdown()\n    print(value)\nend\n").unwrap();
    let errors = build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug))
        .expect_err("static phase must reject instance access");
    assert!(format!("{errors:?}").contains("MINT0313"), "{errors:?}");
    if persistent.is_none() {
        fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }
}
