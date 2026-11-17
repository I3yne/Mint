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
        std::env::temp_dir().join(format!(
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
