//! Goldens for generated facades and validators (replication plan R2).
//!
//! These assert the *shape* of the generated Luau. The companion script
//! `scripts/check-replication.sh` analyzes the same output with luau-lsp under
//! both solvers, which is the part a unit test cannot do without a toolchain.
use mint_core::remote::{Direction, Kind, Remote, RemoteManifest, RemoteParam, RemoteType, Target};
use mint_core::remote_backend::{Backend, RemoteEventBackend, luau_type};

fn number() -> RemoteType {
    RemoteType::Number {
        min: None,
        max: None,
    }
}

fn string(max_len: usize) -> RemoteType {
    RemoteType::String { max_len }
}

fn remote(class: &str, name: &str, direction: Direction, params: Vec<RemoteParam>) -> Remote {
    Remote {
        id: 0,
        qualified_name: format!("{class}.{name}"),
        class: class.into(),
        file: format!("src/{class}.mint"),
        dir: String::new(),
        line: 5,
        direction,
        target: None,
        kind: Kind::Event,
        reliable: true,
        params,
        returns: None,
        rate: 30.0,
        window: 1.0,
        timeout: 10.0,
    }
}

fn param(name: &str, sent_index: usize, type_name: RemoteType) -> RemoteParam {
    RemoteParam {
        name: name.into(),
        type_name,
        sent_index,
        limited: true,
    }
}

fn manifest(remotes: Vec<Remote>) -> RemoteManifest {
    RemoteManifest {
        ir_version: 1,
        remotes,
    }
}

#[test]
fn a_client_to_server_facade_exports_only_stubs() {
    let manifest = manifest(vec![remote(
        "Shop",
        "Buy",
        Direction::ClientToServer,
        vec![param("itemId", 0, string(32)), param("count", 1, number())],
    )]);
    let files = RemoteEventBackend::default().facades(&manifest, "Shared");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "shared/ShopRemotes.luau");
    let source = &files[0].source;

    // The exported type is the contract; the spike proved the analyzer enforces it.
    assert!(source.contains("export type ShopRemotes = {"));
    assert!(source.contains("Buy: (itemId: string, count: number) -> (),"));
    // Nothing but stubs is exported.
    assert!(!source.contains("Prices"));
    assert!(!source.contains("new"));
    // The stub is generated, not hand-written, and carries the transport name.
    assert!(source.contains("function Remotes.Buy(itemId: string, count: number)"));
    assert!(source.contains("name = \"Shop.Buy\""));
    assert!(source.contains("return Net.fireServer(SPEC_Buy, itemId, count)"));
    assert!(
        source.contains(
            "local Net = require(game:GetService(\"ReplicatedStorage\").Shared.Mint.Net)"
        )
    );
    assert!(source.contains("Net.handle(SPEC_Buy, class.Buy, 2)"));
    assert!(source.ends_with("return Remotes\n"));
}

#[test]
fn a_request_facade_returns_an_optional() {
    let mut request = remote(
        "Shop",
        "GetPrice",
        Direction::ClientToServer,
        vec![param("itemId", 0, string(32))],
    );
    request.kind = Kind::Request;
    request.returns = Some(number());
    request.timeout = 5.0;
    let files = RemoteEventBackend::default().facades(&manifest(vec![request]), "Shared");
    let source = &files[0].source;
    // `: T` in the source becomes `T?` at the call site.
    assert!(source.contains("GetPrice: (itemId: string) -> number?,"));
    assert!(source.contains("kind = \"request\""));
    assert!(source.contains("timeout = 5"));
    // The runtime returns `any`, so the facade asserts the declared type; the
    // validator and timeout paths both produce nil, which `T?` admits.
    assert!(source.contains("return (Net.invokeServer(SPEC_GetPrice, itemId) :: number?)"));
}

#[test]
fn a_server_to_client_facade_takes_the_target_first() {
    for (target, parameter, call) in [
        (
            Target::Player,
            "target: Player",
            "Net.fireClient(SPEC_Show, target, text)",
        ),
        (
            Target::Except,
            "except: Player",
            "Net.fireAllExcept(SPEC_Show, except, text)",
        ),
        (Target::All, "", "Net.fireAllClients(SPEC_Show, text)"),
    ] {
        let mut show = remote(
            "Hud",
            "Show",
            Direction::ServerToClient,
            vec![param("text", 0, string(200))],
        );
        show.target = Some(target);
        let files = RemoteEventBackend::default().facades(&manifest(vec![show]), "Shared");
        let source = &files[0].source;
        let signature = if parameter.is_empty() {
            "Show: (text: string) -> (),".to_string()
        } else {
            format!("Show: ({parameter}, text: string) -> (),")
        };
        assert!(
            source.contains(&signature),
            "missing {signature} in\n{source}"
        );
        assert!(source.contains(call), "missing {call} in\n{source}");
    }
}

#[test]
fn validators_are_generated_for_each_supported_type() {
    let manifest = manifest(vec![remote(
        "Shop",
        "Send",
        Direction::ClientToServer,
        vec![
            param(
                "count",
                0,
                RemoteType::Number {
                    min: Some(1.0),
                    max: Some(99.0),
                },
            ),
            param("name", 1, string(16)),
            param("flag", 2, RemoteType::Boolean),
            param(
                "ids",
                3,
                RemoteType::Array {
                    value: Box::new(string(8)),
                    max_count: 4,
                },
            ),
            param(
                "maybe",
                4,
                RemoteType::Optional {
                    value: Box::new(RemoteType::Vector3),
                },
            ),
        ],
    )]);
    let source = &RemoteEventBackend::default().facades(&manifest, "Shared")[0].source;
    assert!(
        source.contains("local function validate_Send(count, name, flag, ids, maybe): boolean")
    );
    assert!(source.contains("count >= 1"));
    assert!(source.contains("count <= 99"));
    assert!(source.contains("#(name) <= 16"));
    assert!(source.contains("type(flag) == \"boolean\""));
    assert!(source.contains("isArray(ids, 4)"));
    assert!(source.contains("(maybe == nil or typeof(maybe) == \"Vector3\""));
}

#[test]
fn structs_and_enums_validate_their_members() {
    let manifest = manifest(vec![remote(
        "Shop",
        "Buy",
        Direction::ClientToServer,
        vec![
            param(
                "rarity",
                0,
                RemoteType::Enum {
                    name: "Rarity".into(),
                    values: vec!["Common".into(), "Rare".into()],
                    dir: String::new(),
                },
            ),
            param(
                "order",
                1,
                RemoteType::Struct {
                    name: "Order".into(),
                    dir: String::new(),
                    fields: vec![
                        MintField {
                            name: "id".into(),
                            type_name: string(8),
                        },
                        MintField {
                            name: "count".into(),
                            type_name: number(),
                        },
                    ],
                },
            ),
        ],
    )]);
    let source = &RemoteEventBackend::default().facades(&manifest, "Shared")[0].source;
    assert!(source.contains("isOneOf(rarity, { \"Common\", \"Rare\" })"));
    assert!(source.contains("isPlainTable(order)"));
    assert!(source.contains("#(order.id) <= 8"));
}

use mint_core::remote::RemoteField as MintField;

#[test]
fn the_loader_requires_only_that_sides_handlers() {
    let mut hud = remote("Hud", "Show", Direction::ServerToClient, vec![]);
    hud.target = Some(Target::All);
    let manifest = manifest(vec![
        remote(
            "Shop",
            "Buy",
            Direction::ClientToServer,
            vec![param("id", 0, string(32))],
        ),
        hud,
    ]);
    let files = RemoteEventBackend::default().loaders(&manifest, "Shared", "MintRemotes");
    assert_eq!(files.len(), 2);
    let server = files
        .iter()
        .find(|f| f.path == "server/MintRemotes.luau")
        .unwrap();
    let client = files
        .iter()
        .find(|f| f.path == "client/MintRemotes.luau")
        .unwrap();
    assert!(server.source.contains("require(script.Parent.Shop)"));
    assert!(!server.source.contains("require(script.Parent.Hud)"));
    assert!(client.source.contains("require(script.Parent.Hud)"));
    assert!(!client.source.contains("require(script.Parent.Shop)"));
    // The loader requires facades by literal path so the analyzer can follow
    // them; `load()` is called with no receiver.
    assert!(
        server
            .source
            .contains("require(game:GetService(\"ReplicatedStorage\").Shared.ShopRemotes)")
    );
    assert!(
        server
            .source
            .contains("function MintRemotes.load(): Loader")
    );
    // The facade exports a table whose `register` takes the class; calling the
    // table itself would be a runtime error on every server boot.
    assert!(server.source.contains(".register(__Shop)"));
    assert!(!server.source.contains("__ShopFacade(__Shop)"));
}

#[test]
fn a_server_to_client_remote_is_declared_by_its_own_facade() {
    // The handler is on the client, so the server has to create the instance or
    // `fireClient` drops every message. The facade owns the spec, so it declares.
    let mut hud = remote("Hud", "Show", Direction::ServerToClient, vec![]);
    hud.target = Some(Target::All);
    let manifest = manifest(vec![hud]);
    let facade = &RemoteEventBackend::default().facades(&manifest, "Shared")[0].source;
    assert!(facade.contains("Net.declare(SPEC_Show)"), "{facade}");
    // The loader requires the facade so the declare runs on the server.
    // Both sides get a loader: the client registers the handler, the server
    // only creates the instance.
    let loaders = RemoteEventBackend::default().loaders(&manifest, "Shared", "MintRemotes");
    assert_eq!(loaders.len(), 2);
    let server = loaders
        .iter()
        .find(|file| file.path == "server/MintRemotes.luau")
        .unwrap();
    assert!(
        server
            .source
            .contains("require(game:GetService(\"ReplicatedStorage\").Shared.HudRemotes)"),
        "{}",
        server.source
    );
    // Nothing is registered here: the server has no handler for this remote.
    assert!(!server.source.contains(".register("));
}

#[test]
fn a_client_to_server_remote_is_not_declared() {
    let manifest = manifest(vec![remote(
        "Shop",
        "Buy",
        Direction::ClientToServer,
        vec![param("id", 0, string(8))],
    )]);
    let facade = &RemoteEventBackend::default().facades(&manifest, "Shared")[0].source;
    // The server side creates it through `Net.handle`; declaring it too would
    // register the spec twice and assert at runtime.
    assert!(!facade.contains("Net.declare"));
}

#[test]
fn a_side_without_handlers_has_no_loader() {
    let manifest = manifest(vec![remote(
        "Shop",
        "Buy",
        Direction::ClientToServer,
        vec![],
    )]);
    let files = RemoteEventBackend::default().loaders(&manifest, "Shared", "MintRemotes");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "server/MintRemotes.luau");
}

#[test]
fn luau_types_are_written_without_leaking_internals() {
    assert_eq!(luau_type(&string(16)), "string");
    assert_eq!(
        luau_type(&RemoteType::Optional {
            value: Box::new(number())
        }),
        "number?"
    );
    assert_eq!(
        luau_type(&RemoteType::LiteralUnion {
            strings: vec!["a".into()],
            numbers: vec![1.0]
        }),
        "\"a\" | 1"
    );
}

#[test]
fn a_custom_remote_folder_is_named_once_in_the_loader() {
    // `remoteFolder` was parsed and validated but never read, so a project that
    // set it silently kept using `MintRemotes`. The loader is where it belongs:
    // it runs before any facade, on both sides.
    let mut hud = remote("Hud", "Show", Direction::ServerToClient, vec![]);
    hud.target = Some(Target::All);
    let manifest = manifest(vec![hud]);
    let files = RemoteEventBackend::default().loaders(&manifest, "Shared", "MyRemotes");
    let server = files
        .iter()
        .find(|file| file.path == "server/MintRemotes.luau")
        .unwrap();
    assert!(
        server.source.contains("setFolderName(\"MyRemotes\")"),
        "{}",
        server.source
    );
    // The default emits nothing, so the usual build has no call to explain.
    let plain = RemoteEventBackend::default().loaders(&manifest, "Shared", "MintRemotes");
    let plain_server = plain
        .iter()
        .find(|file| file.path == "server/MintRemotes.luau")
        .unwrap();
    assert!(!plain_server.source.contains("setFolderName"));
}

#[test]
fn a_struct_rejects_an_extra_field_not_just_a_missing_one() {
    // REPLICATION.md promises "table, exact field set"; the generated validator
    // only checked the declared fields, so a client could smuggle a key the
    // handler would later read. `hasExactFields` closes that.
    let manifest = manifest(vec![remote(
        "Shop",
        "Buy",
        Direction::ClientToServer,
        vec![param(
            "order",
            0,
            RemoteType::Struct {
                name: "Order".into(),
                dir: String::new(),
                fields: vec![
                    MintField {
                        name: "id".into(),
                        type_name: string(8),
                    },
                    MintField {
                        name: "count".into(),
                        type_name: number(),
                    },
                ],
            },
        )],
    )]);
    let source = &RemoteEventBackend::default().facades(&manifest, "Shared")[0].source;
    assert!(
        source.contains("hasExactFields(order, { \"id\", \"count\" })"),
        "{source}"
    );
    // The helper must count keys, because a missing field is already caught by
    // the per-field checks and only the count rejects an unknown one.
    assert!(source.contains("return count == #allowed"), "{source}");
}
