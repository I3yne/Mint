//! `@remote` rules, arguments and the IR (replication plan R1).
//!
//! Each fixture asserts the code *and* where it points, so a diagnostic that
//! drifts to the wrong line fails here rather than in review.
use mint_core::{
    config::{Config, Side},
    diagnostics::{Diagnostics, Span},
    plugins::PluginSet,
    project::ProjectIndex,
    remote::{self, Direction, Kind, RemoteConfig, RemoteManifest, RemoteType, Target},
    skeleton::parse_class,
};
use std::path::Path;

fn config() -> Config {
    Config::default()
}

fn remote_config() -> RemoteConfig {
    RemoteConfig::from_config(&config())
}

/// Build a one-class project and collect its remotes.
fn collect_one(source: &str, side: Side, enabled: bool) -> Result<RemoteManifest, Diagnostics> {
    let path = Path::new("Shop.mint");
    // The annotation only parses when the plugin is enabled, which is itself
    // the rule that keeps MINT0121 for projects that never opt in.
    let plugins = PluginSet::load(Path::new("."), &["replication".to_owned()])
        .expect("builtin replication plugin");
    let parsed = mint_core::skeleton::parse_class_with_plugins(path, source, Some(side), &plugins)?;
    let mut index = ProjectIndex::default();
    index.insert(mint_core::project::ProjectClass {
        schema: parsed.header.schema.clone(),
        source: source.into(),
        declaration: Span::new(source, 0, 0),
    })?;
    remote::collect(&index, &[], &remote_config(), enabled)
}

fn expect_error(source: &str, side: Side, code: &str, line: usize) {
    let error =
        collect_one(source, side, true).expect_err(&format!("expected {code} for {source:?}"));
    let found = &error.0[0];
    assert_eq!(found.code, code, "{source:?}");
    assert!(found.obeys_honesty_rule(), "{code}: fix or causes");
    assert_eq!(found.span.column, 1, "{code}: {source:?}");
    assert_eq!(
        found.span.line, line,
        "{code} must point at line {line} of {source:?}, got {}",
        found.span.line
    );
}

const SERVER_HEADER: &str = "--!strict\n@server\nclassName Shop\n\n";

// ---------------------------------------------------------------------------
// Rule 2.2.1: static func, explicit side, plugin enabled
// ---------------------------------------------------------------------------

#[test]
fn remote_requires_a_static_func() {
    let source = format!("{SERVER_HEADER}@remote\nfunc Buy(player: Player, id: string)\nend\n");
    expect_error(&source, Side::Server, "MINT1001", 5);
}

#[test]
fn remote_requires_an_explicit_side() {
    let source =
        "--!strict\nclassName Shop\n\n@remote\nstatic func Buy(player: Player, id: string)\nend\n";
    // defaultSide = shared is set by Config::default, and rule 2.2.1 says that
    // is still not enough: the class needs @server/@client.
    expect_error(source, Side::Shared, "MINT1002", 4);
}

#[test]
fn remote_without_the_plugin_keeps_the_reserved_annotation_code() {
    // With no plugin loaded the annotation is unknown, so the parser reports
    // the reserved-annotation code before `remote::collect` is ever reached.
    let source =
        format!("{SERVER_HEADER}@remote\nstatic func Buy(player: Player, id: string)\nend\n");
    let error = parse_class(Path::new("Shop.mint"), &source, Some(Side::Server))
        .expect_err("expected the reserved annotation to be rejected");
    assert_eq!(error.0[0].code, "MINT0121", "{source:?}");
    assert_eq!(error.0[0].span.line, 5);
}

// ---------------------------------------------------------------------------
// Rule 2.2.3: player placement
// ---------------------------------------------------------------------------

#[test]
fn client_to_server_requires_player_first() {
    let missing = format!("{SERVER_HEADER}@remote\nstatic func Buy(id: string)\nend\n");
    expect_error(&missing, Side::Server, "MINT1003", 5);

    let mistyped =
        format!("{SERVER_HEADER}@remote\nstatic func Buy(sender: Player, id: string)\nend\n");
    expect_error(&mistyped, Side::Server, "MINT1003", 5);

    let wrong_type =
        format!("{SERVER_HEADER}@remote\nstatic func Buy(player: Instance, id: string)\nend\n");
    expect_error(&wrong_type, Side::Server, "MINT1003", 5);
}

#[test]
fn server_to_client_must_not_declare_player() {
    let source = "--!strict\n@client\nclassName Hud\n\n@remote\nstatic func Show(player: Player, t: string)\nend\n";
    expect_error(source, Side::Client, "MINT1013", 5);
}

// ---------------------------------------------------------------------------
// Rule 2.2.4: return types
// ---------------------------------------------------------------------------

#[test]
fn server_to_client_cannot_return_a_value() {
    let source = "--!strict\n@client\nclassName Hud\n\n@remote\nstatic func Ask(t: string): number\nreturn 1\nend\n";
    expect_error(source, Side::Client, "MINT1008", 5);
}

#[test]
fn a_declared_optional_return_is_a_different_error() {
    // The stub already returns T?; declaring it optional would be T??.
    let source = format!(
        "{SERVER_HEADER}@remote\nstatic func Get(player: Player, id: string): number?\nend\n"
    );
    expect_error(&source, Side::Server, "MINT1014", 5);
}

// ---------------------------------------------------------------------------
// Rule 2.2.5/2.3: annotation arguments
// ---------------------------------------------------------------------------

#[test]
fn an_unknown_to_value_is_mint1006() {
    let source = "--!strict\n@client\nclassName Hud\n\n@remote(to = everyone)\nstatic func Show(t: string)\nend\n";
    expect_error(source, Side::Client, "MINT1006", 5);
}

#[test]
fn to_on_a_client_to_server_remote_is_rejected() {
    let source = format!(
        "{SERVER_HEADER}@remote(to = all)\nstatic func Buy(player: Player, id: string)\nend\n"
    );
    expect_error(&source, Side::Server, "MINT1009", 5);
}

#[test]
fn bad_arguments_report_mint1006() {
    for args in [
        "reliable = maybe",        // not a boolean
        "rate = 0",                // not positive
        "window = -1",             // not positive
        "timeout = 0",             // not positive
        "nonsense = 1",            // unknown key
        "count = { limit = 1 }",   // unknown limit
        "count = { min = \"x\" }", // not a number
        "count = {}",              // no limits at all
        "missing = { min = 1 }",   // names no parameter
        "itemId = { max = 3 }",    // max does not apply to a string
    ] {
        let source = format!(
            "{SERVER_HEADER}@remote({args})\nstatic func Buy(player: Player, itemId: string, count: number)\nend\n"
        );
        expect_error(&source, Side::Server, "MINT1006", 5);
    }
}

// ---------------------------------------------------------------------------
// Rule 2.2.6: types
// ---------------------------------------------------------------------------

#[test]
fn unsupported_parameter_types_report_mint1004() {
    for ty in ["Instance", "Map", "any", "() -> ()", "table", "Shop"] {
        let source =
            format!("{SERVER_HEADER}@remote\nstatic func Buy(player: Player, value: {ty})\nend\n");
        expect_error(&source, Side::Server, "MINT1004", 5);
    }
}

#[test]
fn a_parameter_without_a_type_reports_mint1004() {
    let source = format!("{SERVER_HEADER}@remote\nstatic func Buy(player: Player, value)\nend\n");
    expect_error(&source, Side::Server, "MINT1004", 5);
}

// ---------------------------------------------------------------------------
// Rule 2.2.7: duplicate names across the two sides
// ---------------------------------------------------------------------------

#[test]
fn the_same_remote_name_on_both_sides_is_rejected() {
    // Same className on both sides is the case the plan calls out: each side
    // may have its own class, but the pair must not declare the same remote.
    let server = "--!strict\n@server\nclassName Shop\n\n@remote\nstatic func Buy(player: Player, id: string)\nend\n";
    let client =
        "--!strict\n@client\nclassName Shop\n\n@remote\nstatic func Buy(id: string)\nend\n";
    let plugins = PluginSet::load(Path::new("."), &["replication".to_owned()]).unwrap();
    let mut index = ProjectIndex::default();
    for (file, source) in [("ShopServer.mint", server), ("ShopClient.mint", client)] {
        let path = Path::new(file);
        let parsed = mint_core::skeleton::parse_class_with_plugins(
            path,
            source,
            Some(Side::Shared),
            &plugins,
        )
        .unwrap();
        index
            .insert(mint_core::project::ProjectClass {
                schema: parsed.header.schema.clone(),
                source: source.into(),
                declaration: Span::new(source, 0, 0),
            })
            .unwrap();
    }
    let error = remote::collect(&index, &[], &remote_config(), true).unwrap_err();
    assert_eq!(error.0[0].code, "MINT1007", "{:?}", error.0[0].message);
    assert!(error.0[0].message.contains("Shop.Buy"));
    assert_eq!((error.0[0].span.line, error.0[0].span.column), (6, 1));
}

// ---------------------------------------------------------------------------
// Happy path and the IR shape
// ---------------------------------------------------------------------------

#[test]
fn a_client_to_server_request_produces_the_expected_ir() {
    let source = format!(
        "{SERVER_HEADER}@remote(timeout = 5, itemId = {{ maxLen = 32 }}, count = {{ min = 1, max = 99 }})\n\
         static func Buy(player: Player, itemId: string, count: number): boolean\n\
         \treturn true\nend\n"
    );
    let manifest = collect_one(&source, Side::Server, true).unwrap();
    assert_eq!(manifest.ir_version, 1);
    let remote = &manifest.remotes[0];
    assert_eq!(remote.qualified_name, "Shop.Buy");
    assert_eq!(remote.direction, Direction::ClientToServer);
    assert_eq!(remote.kind, Kind::Request);
    assert_eq!(remote.id, 0);
    assert_eq!(remote.timeout, 5.0);
    // The IR records the declaration line, which `mint map` reports.
    assert_eq!(remote.line, 6);
    // `player` is never part of the transport parameters.
    assert_eq!(remote.params.len(), 2);
    assert_eq!(remote.params[0].name, "itemId");
    assert_eq!(remote.params[0].sent_index, 0);
    assert_eq!(
        remote.params[0].type_name,
        RemoteType::String { max_len: 32 }
    );
    assert_eq!(
        remote.params[1].type_name,
        RemoteType::Number {
            min: Some(1.0),
            max: Some(99.0)
        }
    );
    assert_eq!(remote.returns, Some(RemoteType::Boolean));
    assert!(remote.reliable);
}

#[test]
fn a_server_to_client_event_produces_targets_and_no_player_parameter() {
    let source = "--!strict\n@client\nclassName Hud\n\n@remote(to = except)\nstatic func Joined(name: string)\nend\n";
    let manifest = collect_one(source, Side::Client, true).unwrap();
    let remote = &manifest.remotes[0];
    assert_eq!(remote.direction, Direction::ServerToClient);
    assert_eq!(remote.target, Some(Target::Except));
    assert_eq!(remote.kind, Kind::Event);
    assert_eq!(remote.returns, None);
    assert_eq!(remote.params.len(), 1);
}

#[test]
fn defaults_come_from_the_config() {
    let source =
        format!("{SERVER_HEADER}@remote\nstatic func Ping(player: Player, text: string)\nend\n");
    let manifest = collect_one(&source, Side::Server, true).unwrap();
    let remote = &manifest.remotes[0];
    assert_eq!(remote.rate, 30.0);
    assert_eq!(remote.window, 1.0);
    assert_eq!(remote.timeout, 10.0);
    assert_eq!(
        remote.params[0].type_name,
        RemoteType::String { max_len: 200 }
    );
}

#[test]
fn arrays_and_optionals_round_out_the_type_set() {
    let source = format!(
        "{SERVER_HEADER}@remote\nstatic func Send(player: Player, ids: {{string}}, pos: Vector3?, mode: \"a\" | \"b\")\nend\n"
    );
    let manifest = collect_one(&source, Side::Server, true).unwrap();
    let params = &manifest.remotes[0].params;
    assert_eq!(
        params[0].type_name,
        RemoteType::Array {
            value: Box::new(RemoteType::String { max_len: 200 }),
            max_count: 64
        }
    );
    assert!(matches!(params[1].type_name, RemoteType::Optional { .. }));
    assert_eq!(
        params[2].type_name,
        RemoteType::LiteralUnion {
            strings: vec!["a".into(), "b".into()],
            numbers: vec![]
        }
    );
}

#[test]
fn the_ir_is_stable_and_ordered_by_qualified_name() {
    let source = format!(
        "{SERVER_HEADER}@remote\nstatic func Zebra(player: Player)\nend\n\
         @remote\nstatic func Apple(player: Player)\nend\n\
         @remote\nstatic func Mango(player: Player)\nend\n"
    );
    let manifest = collect_one(&source, Side::Server, true).unwrap();
    let names: Vec<_> = manifest
        .remotes
        .iter()
        .map(|r| r.qualified_name.as_str())
        .collect();
    assert_eq!(names, ["Shop.Apple", "Shop.Mango", "Shop.Zebra"]);
    assert_eq!(
        manifest.remotes.iter().map(|r| r.id).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    // The id must never appear in generated Luau; the IR is the only place it
    // lives, and the JSON round-trips.
    let json = manifest.to_json();
    assert!(json.contains("\"qualifiedName\": \"Shop.Apple\""));
    assert!(!json.contains("remoteEvent"));
}

#[test]
fn handlers_are_grouped_by_side() {
    let source = format!("{SERVER_HEADER}@remote\nstatic func Buy(player: Player)\nend\n");
    let manifest = collect_one(&source, Side::Server, true).unwrap();
    assert_eq!(manifest.handlers_on(true).count(), 1);
    assert_eq!(manifest.handlers_on(false).count(), 0);
}

#[test]
fn an_empty_project_has_an_empty_manifest() {
    let manifest = RemoteManifest::empty();
    assert!(manifest.is_empty());
    assert_eq!(manifest.ir_version, 1);
}

#[test]
fn an_unlimited_string_parameter_warns_once_and_an_explicit_limit_does_not() {
    // `MINT1101` exists because the resolved IR cannot tell an unset limit from
    // one that happens to equal the default, so the flag travels with the param.
    let unlimited =
        format!("{SERVER_HEADER}@remote\nstatic func Send(player: Player, text: string)\nend\n");
    let manifest = collect_one(&unlimited, Side::Server, true).unwrap();
    assert!(!manifest.remotes[0].params[0].limited);
    let warnings = remote::limit_warnings(&manifest, &remote_config(), &[]);
    assert_eq!(warnings.len(), 1);
    assert_eq!(
        (
            warnings[0].code,
            warnings[0].span.line,
            warnings[0].span.column
        ),
        ("MINT1101", 6, 1)
    );
    assert_eq!(
        warnings[0].severity,
        mint_core::diagnostics::Severity::Warning
    );
    assert!(warnings[0].fix.contains("maxLen"));

    let limited = format!(
        "{SERVER_HEADER}@remote(text = {{ maxLen = 200 }})\nstatic func Send(player: Player, text: string)\nend\n"
    );
    let manifest = collect_one(&limited, Side::Server, true).unwrap();
    assert!(manifest.remotes[0].params[0].limited);
    assert!(remote::limit_warnings(&manifest, &remote_config(), &[]).is_empty());
}

#[test]
fn an_array_parameter_without_max_count_warns() {
    let source =
        format!("{SERVER_HEADER}@remote\nstatic func Send(player: Player, ids: {{string}})\nend\n");
    let manifest = collect_one(&source, Side::Server, true).unwrap();
    let warnings = remote::limit_warnings(&manifest, &remote_config(), &[]);
    // One warning for the array's own `maxCount`, not a second for its element
    // limit: both defaults land on the same declaration.
    assert_eq!(warnings.len(), 1, "{warnings:#?}");
    assert!(warnings[0].fix.contains("maxCount"));
}

#[test]
fn the_ir_written_to_disk_holds_project_relative_paths() {
    // An absolute path in the artifact would make two checkouts of the same
    // project produce different IR, and every consumer that keys on `file`
    // would see a change that is not one. `Remote.file` stays absolute in
    // memory (the build opens it); only the written form is relative.
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-ir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    let mut remote = collect_one(
        &format!("{SERVER_HEADER}@remote\nstatic func Buy(player: Player)\nend\n"),
        Side::Server,
        true,
    )
    .unwrap()
    .remotes
    .remove(0);
    remote.file = root.join("src/Shop.mint").to_string_lossy().into_owned();
    let manifest = RemoteManifest {
        ir_version: 1,
        remotes: vec![remote],
    };
    remote::write_ir(&root, std::path::Path::new(".mint"), &manifest).unwrap();
    let written = std::fs::read_to_string(root.join(".mint/remotes.ir.json")).unwrap();
    assert!(written.contains("\"file\": \"src/Shop.mint\""), "{written}");
    assert!(
        !written.contains(&root.to_string_lossy().into_owned()),
        "{written}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
