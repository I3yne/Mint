use mint_core::{
    codegen,
    config::{Config, Side},
    project_loader, runtime_assets, skeleton,
};
use std::path::{Path, PathBuf};

#[test]
fn additional_catalog_diagnostics_have_codes_and_locations() {
    let path = Path::new("Sample.mint");
    let config_path = Path::new("mint.config");
    let bad_config = Config::parse(config_path, "unknownSetting = true\n")
        .err()
        .unwrap();
    assert_eq!(bad_config.0[0].code, "MINT0001");
    assert_eq!(bad_config.0[0].span.line, 1);
    let missing_config = Config::load(Path::new("/this-mint-test-path-does-not-exist"))
        .err()
        .unwrap();
    assert_eq!(missing_config.0[0].code, "MINT0002");
    let side = skeleton::parse_class(path, "className Sample\n", None)
        .err()
        .unwrap();
    assert_eq!(side.0[0].code, "MINT0905");
    assert_eq!(side.0[0].span.line, 1);
    let parent = project_loader::index_sources(
        &[(
            PathBuf::from("Sample.mint"),
            "className Sample\nextends MissingParent\n".into(),
        )],
        Some(Side::Shared),
    )
    .err()
    .unwrap();
    assert_eq!(parent.0[0].code, "MINT0202");
    assert_eq!(parent.0[0].span.line, 1);
    let method = codegen::compile(
        path,
        "className Sample\nfunc Foo()\nend\nfunc Bar()\n    local callback = Foo\nend\n",
        Some(Side::Shared),
    )
    .err()
    .unwrap();
    assert_eq!(method.0[0].code, "MINT0312");
    assert_eq!(method.0[0].span.line, 5);
    let missing_runtime = runtime_assets::collect(&["nonexistent-module"], false)
        .err()
        .unwrap();
    assert_eq!(missing_runtime.0[0].code, "MINT9001");
}
