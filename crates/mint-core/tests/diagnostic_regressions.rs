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
    assert_eq!(
        (bad_config.0[0].span.line, bad_config.0[0].span.column),
        (1, 1)
    );
    let missing_config = Config::load(Path::new("/this-mint-test-path-does-not-exist"))
        .err()
        .unwrap();
    assert_eq!(
        (
            missing_config.0[0].code,
            missing_config.0[0].span.line,
            missing_config.0[0].span.column
        ),
        ("MINT0002", 1, 1)
    );
    let side = skeleton::parse_class(path, "className Sample\n", None)
        .err()
        .unwrap();
    assert_eq!(side.0[0].code, "MINT0905");
    assert_eq!((side.0[0].span.line, side.0[0].span.column), (1, 1));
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
    assert_eq!(
        (
            missing_runtime.0[0].code,
            missing_runtime.0[0].span.line,
            missing_runtime.0[0].span.column
        ),
        ("MINT9001", 1, 1)
    );
}

#[test]
fn t4_error_fixtures_pin_codes_and_locations() {
    type Case = (
        &'static [(&'static str, &'static str)],
        &'static str,
        usize,
        usize,
    );
    let cases: &[Case] = &[
        (
            &[(
                "Hero.mint",
                include_str!("fixtures/t4-errors/interface-missing.mint"),
            )],
            "MINT1313",
            2,
            12,
        ),
        (
            &[
                (
                    "Contract.mint",
                    include_str!("fixtures/t4-errors/Contract.mint"),
                ),
                (
                    "Hero.mint",
                    include_str!("fixtures/t4-errors/interface-mismatch.mint"),
                ),
            ],
            "MINT1314",
            2,
            12,
        ),
        (
            &[
                (
                    "Inventory.mint",
                    include_str!("fixtures/t4-errors/Inventory.mint"),
                ),
                (
                    "Hero.mint",
                    include_str!("fixtures/t4-errors/owned-missing.mint"),
                ),
            ],
            "MINT1315",
            2,
            5,
        ),
    ];
    for (sources, code, line, column) in cases {
        let inputs: Vec<_> = sources
            .iter()
            .map(|(path, text)| (PathBuf::from(path), (*text).to_owned()))
            .collect();
        let errors = project_loader::index_sources(&inputs, Some(Side::Shared)).unwrap_err();
        let diagnostic = &errors.0[0];
        assert_eq!(
            (
                diagnostic.code,
                diagnostic.span.line,
                diagnostic.span.column
            ),
            (*code, *line, *column)
        );
    }
}

#[test]
fn binding_error_fixture_pins_code_and_location() {
    let plugins =
        mint_core::plugins::PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
    let inputs = [(
        PathBuf::from("View.mint"),
        include_str!("fixtures/t5-errors/bad-side.mint").to_owned(),
    )];
    let error = project_loader::index_sources_with_plugins(&inputs, Some(Side::Shared), &plugins)
        .unwrap_err();
    assert_eq!(
        (
            error.0[0].code,
            error.0[0].span.line,
            error.0[0].span.column
        ),
        ("MINT1501", 2, 1)
    );
}
