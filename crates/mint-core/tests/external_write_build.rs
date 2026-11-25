use mint_core::{
    build::{BuildTarget, build_report_with_mode},
    config::Mode,
};
use std::fs;

#[test]
fn typed_external_writes_error_and_unknown_receivers_warn() {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-external-write-{}", std::process::id()));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("default.project.json"), r#"{"name":"Test","tree":{"$className":"DataModel","ReplicatedStorage":{"SharedContent":{"$path":"out/shared"}},"ServerScriptService":{"ServerCode":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"ClientCode":{"$path":"out/client"}}}}}"#).unwrap();
    fs::write(root.join("mint.config"), "src = src\nout = out\ncache = .mint\nbootstrap = false\ndefaultSide = shared\nplugins = replication\n").unwrap();
    fs::write(
        root.join("src/Enemy.mint"),
        "@server\n@replicated\nclassName Enemy\n@replicated var hp: number = 100\n",
    )
    .unwrap();
    let writer = root.join("src/Writer.mint");
    let cases = [
        (
            "@server\nclassName Writer\nfunc Hit(enemy: Enemy)\n    enemy.hp -= 1\nend\n",
            4,
            5,
        ),
        (
            "@server\nclassName Writer\nfunc Hit(enemy: any)\n    local other: Enemy = enemy\n    other[\"hp\"] = 3\nend\n",
            5,
            5,
        ),
    ];
    for (source, line, column) in cases {
        fs::write(&writer, source).unwrap();
        let errors = build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug))
            .expect_err("expected external write error");
        let error = errors
            .0
            .iter()
            .find(|d| d.code == "MINT1206")
            .unwrap_or_else(|| panic!("{errors:?}"));
        assert_eq!((error.span.line, error.span.column), (line, column));
    }
    fs::write(
        &writer,
        "@server\nclassName Writer\nfunc Hit(other: any)\n    other.hp = 3\nend\n",
    )
    .unwrap();
    let report = build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Debug)).unwrap();
    let warning = report
        .warnings
        .iter()
        .find(|d| d.code == "MINT1214")
        .unwrap();
    assert_eq!((warning.span.line, warning.span.column), (4, 5));
    fs::write(&writer, "@server\nclassName Writer\nfunc Hit(enemy: Enemy)\n    do\n        local enemy: {hp: number} = {hp = 0}\n        enemy.hp = 3\n    end\nend\n").unwrap();
    let report = build_report_with_mode(&root, BuildTarget::Lune, Some(Mode::Release)).unwrap();
    assert!(!report.warnings.iter().any(|d| d.code == "MINT1214"));
    fs::remove_dir_all(root).unwrap();
}
