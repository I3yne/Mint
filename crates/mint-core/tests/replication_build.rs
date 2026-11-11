//! Cross-side calls through a facade (replication plan R4).
//!
//! These drive a real build into a temporary project, because what R4 promises
//! is about the *emitted* tree: which module a client requires, that a facade
//! blocks non-remote members, that the bootstrap loads handlers first, and that
//! nothing from the server side leaks into the client output.
use std::fs;
use std::path::{Path, PathBuf};

/// A throwaway project with the replication plugin enabled.
struct Project {
    root: PathBuf,
}

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "mint-r4-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).expect("create src");
        // The default config is the template projects start from, so a test that
        // passes here passes for `mint init`.
        let config = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/default.config"),
        )
        .expect("default config");
        fs::write(
            root.join("mint.config"),
            config.replace("\nplugins =\n", "\nplugins = replication\n"),
        )
        .expect("write config");
        fs::write(
            root.join("default.project.json"),
            r#"{"name":"R4","tree":{"$className":"DataModel",
                "ReplicatedStorage":{"Shared":{"$path":"out/shared"}},
                "ServerScriptService":{"Server":{"$path":"out/server"}},
                "StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}"#,
        )
        .expect("write project");
        for (name, source) in files {
            let path = root.join("src").join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create dir");
            }
            fs::write(path, source).expect("write source");
        }
        Self { root }
    }

    fn build(&self) -> Result<(), String> {
        mint_core::build::build(&self.root)
            .map(|_| ())
            .map_err(|error| {
                // The diagnostic renders with code and location, which is what a
                // caller wants to see when a fixture fails for the wrong reason.
                format!("{error:?}")
            })
    }

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.root.join(relative))
            .unwrap_or_else(|_| panic!("missing output {relative}"))
    }

    fn exists(&self, relative: &str) -> bool {
        self.root.join(relative).exists()
    }

    /// Overrides `mode` in the generated config. The template ships debug, so
    /// only release needs an override today.
    fn mode(&mut self, mode: &str) {
        let path = self.root.join("mint.config");
        let config = fs::read_to_string(&path).expect("read config");
        let updated: String = config
            .lines()
            .map(|line| {
                if line.trim_start().starts_with("mode") {
                    format!("mode = {mode}\n")
                } else {
                    format!("{line}\n")
                }
            })
            .collect();
        fs::write(path, updated).expect("write config");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const SERVER_SHOP: &str = r#"--!strict
@server
className Shop

@remote
static func Buy(player: Player, itemId: string)
    print(player, itemId)
end
"#;

#[test]
fn a_client_reference_requires_the_facade_not_the_server_class() {
    let project = Project::new(
        "facade",
        &[
            ("Shop.mint", SERVER_SHOP),
            (
                "ClientShop.mint",
                r#"--!strict
@client
className ClientShop

func Touch()
    Shop.Buy("sword")
end
"#,
            ),
        ],
    );
    project.build().expect("builds");
    let client = project.read("out/client/ClientShop.luau");
    // The require must name the facade: the class module lives under the server
    // tree and is not reachable from a client.
    assert!(
        client.contains("Shared.ShopRemotes"),
        "client must require the facade, got:\n{client}"
    );
    assert!(
        !client.contains("ServerScriptService"),
        "client must not reach into the server tree, got:\n{client}"
    );
    // A facade exports stubs, not a class, so no class type alias is emitted.
    assert!(
        !client.contains("type Shop = "),
        "a facade has no class type to alias, got:\n{client}"
    );
}

#[test]
fn the_client_output_tree_never_mentions_a_server_path() {
    let project = Project::new(
        "leak",
        &[
            ("Shop.mint", SERVER_SHOP),
            (
                "ClientShop.mint",
                r#"--!strict
@client
className ClientShop

func Touch()
    Shop.Buy("sword")
end
"#,
            ),
        ],
    );
    project.build().expect("builds");
    // Walk the whole client tree, not just the one file: a stray require in the
    // loader or the registry would be just as broken at runtime.
    let client_root = project.root.join("out/client");
    let mut checked = 0;
    for entry in fs::read_dir(&client_root).expect("client output") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("luau") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("read");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert!(
            !source.contains("ServerScriptService"),
            "{name} must not mention a server path:\n{source}"
        );
        assert!(
            !source.contains("require(script.Parent.Shop)"),
            "{name} must not require the server class:\n{source}"
        );
        checked += 1;
    }
    assert!(
        checked >= 3,
        "expected several client modules, saw {checked}"
    );
}

#[test]
fn a_non_remote_member_through_a_facade_is_mint1010() {
    let project = Project::new(
        "mint1010",
        &[
            (
                "Shop.mint",
                r#"--!strict
@server
className Shop

static func Prices(): number
    return 1
end

@remote
static func Buy(player: Player, itemId: string)
    print(player, itemId)
end
"#,
            ),
            (
                "ClientBad.mint",
                r#"--!strict
@client
className ClientBad

func Touch()
    print(Shop.Prices())
end
"#,
            ),
        ],
    );
    let error = project.build().expect_err("MINT1010 expected");
    assert!(error.contains("MINT1010"), "got:\n{error}");
}

#[test]
fn using_an_opposite_side_remote_class_as_a_type_is_mint1011() {
    let project = Project::new(
        "mint1011",
        &[
            ("Shop.mint", SERVER_SHOP),
            (
                "ClientType.mint",
                r#"--!strict
@client
className ClientType

func Touch()
    local s: Shop = nil
    print(s)
end
"#,
            ),
        ],
    );
    // A facade exports stubs, not the class, so the type does not exist on this
    // side. Value references still resolve, which is why this needs its own code.
    let error = project.build().expect_err("MINT1011 expected");
    assert!(error.contains("MINT1011"), "got:\n{error}");
}

#[test]
fn a_remote_call_through_the_facade_is_not_an_error() {
    let project = Project::new(
        "mint1010-ok",
        &[
            ("Shop.mint", SERVER_SHOP),
            (
                "ClientGood.mint",
                r#"--!strict
@client
className ClientGood

func Touch()
    Shop.Buy("sword")
end
"#,
            ),
        ],
    );
    // The same class, the same import: only the member differs, so this pins
    // that MINT1010 keys on the member and not on the import.
    project.build().expect("a remote call is allowed");
}

#[test]
fn the_bootstrap_loads_remote_handlers_before_any_phase() {
    let project = Project::new("bootstrap", &[("Shop.mint", SERVER_SHOP)]);
    project.build().expect("builds");
    let bootstrap = project.read("out/server/MintBootstrap.server.luau");
    let load = bootstrap
        .find("MintRemotes.load()")
        .unwrap_or_else(|| panic!("bootstrap must load handlers, got:\n{bootstrap}"));
    let phases = bootstrap
        .find("Mint.runPhases")
        .unwrap_or_else(|| panic!("bootstrap must run phases, got:\n{bootstrap}"));
    assert!(
        load < phases,
        "handlers must exist before phases run:\n{bootstrap}"
    );
}

#[test]
fn a_class_without_remotes_still_reports_a_side_error() {
    let project = Project::new(
        "side-error",
        &[
            (
                "Plain.mint",
                r#"--!strict
@server
className Plain

static func Ping()
    print("pong")
end
"#,
            ),
            (
                "ClientUse.mint",
                r#"--!strict
@client
className ClientUse

func Touch()
    Plain.Ping()
end
"#,
            ),
        ],
    );
    // The opt-out is deliberate: only a class that declares remotes becomes
    // reachable from the other side, so the existing side rules still hold for
    // everything else.
    let error = project.build().expect_err("side error expected");
    assert!(
        error.contains("MINT09"),
        "expected a side diagnostic, got:\n{error}"
    );
}

#[test]
fn a_shared_file_may_reference_a_facade() {
    let project = Project::new(
        "shared",
        &[
            ("Shop.mint", SERVER_SHOP),
            (
                "SharedCaller.mint",
                r#"--!strict
className SharedCaller

static func Touch()
    Shop.Buy("sword")
end
"#,
            ),
        ],
    );
    // A file without a side annotation is shared. Facades are shared modules, so
    // such a file may import one; the stub itself fails loudly at runtime if
    // called from the wrong place.
    project.build().expect("shared file may reference a facade");
    let shared = project.read("out/shared/SharedCaller.luau");
    assert!(shared.contains("ShopRemotes"), "got:\n{shared}");
}

#[test]
fn a_facade_gets_a_source_map_pointing_at_its_remote_line() {
    let project = Project::new("map", &[("Shop.mint", SERVER_SHOP)]);
    project.build().expect("builds");
    let map = project.read(".mint/maps/shared/ShopRemotes.mintmap");
    let map: serde_json::Value = serde_json::from_str(&map).expect("map is JSON");
    // The annotation is on line 5 and `static func Buy` on line 6; the map points
    // at the declaration, because that is the line an author edits.
    assert!(
        map["source"]
            .as_str()
            .expect("source")
            .ends_with("Shop.mint"),
        "got {map}"
    );
    let generated = &map["generated"][0];
    assert_eq!(
        generated["mapTo"].as_u64(),
        Some(6),
        "a trace through the facade must land on the remote declaration: {map}"
    );
}

#[test]
fn the_generated_tree_contains_the_loader_and_the_runtime() {
    let project = Project::new(
        "tree",
        &[
            ("Shop.mint", SERVER_SHOP),
            (
                "Hud.mint",
                r#"--!strict
@client
className Hud

@remote(to = all)
static func Announce(text: string)
    print(text)
end
"#,
            ),
        ],
    );
    project.build().expect("builds");
    for required in [
        "out/shared/ShopRemotes.luau",
        "out/shared/HudRemotes.luau",
        "out/server/MintRemotes.luau",
        "out/client/MintRemotes.luau",
        "out/shared/Mint/Net.luau",
        // Net depends on Services, so the runtime closure must include it.
        "out/shared/Mint/Services.luau",
    ] {
        assert!(project.exists(required), "missing {required}");
    }
    // The loader on each side names only that side's handlers.
    let server = project.read("out/server/MintRemotes.luau");
    assert!(server.contains("script.Parent.Shop"), "got:\n{server}");
    assert!(!server.contains("script.Parent.Hud"), "got:\n{server}");
    let client = project.read("out/client/MintRemotes.luau");
    assert!(client.contains("script.Parent.Hud"), "got:\n{client}");
    assert!(!client.contains("script.Parent.Shop"), "got:\n{client}");
}

#[test]
fn a_project_without_remotes_gets_no_replication_output() {
    let project = Project::new(
        "empty",
        &[(
            "Plain.mint",
            r#"--!strict
@server
className Plain

static func Ping()
    print("pong")
end
"#,
        )],
    );
    project.build().expect("builds");
    // The plugin is enabled but no class declares a remote, so the runtime must
    // not be copied: paying for `Net` in every project would be a regression.
    assert!(!project.exists("out/server/MintRemotes.luau"));
    assert!(!project.exists("out/shared/Mint/Net.luau"));
}

/// D067: the bootstrap is where `Net`'s debug flag gets turned on, because
/// `debugMode` defaults to false and nothing else in generated code sets it.
/// Without it every debug-only behaviour is dead in a real build -- which is
/// exactly what Studio round 2 found (BUG I and J).
#[test]
fn a_debug_build_turns_nets_debug_flag_on_from_the_bootstrap() {
    let project = Project::new(
        "debug-flag",
        &[(
            "Plain.mint",
            r#"--!strict
@server
className Plain

@remote
static func Ping(player: Player, text: string)
    print(text)
end
"#,
        )],
    );
    project.build().expect("builds");
    assert!(
        project.exists("out/shared/Mint/Net.luau"),
        "a facade needs Net, so it must be emitted"
    );
    for side in ["server", "client"] {
        let bootstrap = project.read(&format!("out/{side}/MintBootstrap.{side}.luau"));
        assert!(
            bootstrap.contains("setDebug(true)"),
            "{side} debug bootstrap must turn Net's debug flag on:\n{bootstrap}"
        );
        // Before the remotes load: the first forwarded call must already be
        // validated, and the first handler must already report its errors.
        if let Some(load_at) = bootstrap.find("MintRemotes.load()") {
            assert!(
                bootstrap.find("setDebug(true)").unwrap() < load_at,
                "{side} must set the flag before loading remotes:\n{bootstrap}"
            );
        }
        // And after the runtime is required, or there is no `Net` to call.
        assert!(
            bootstrap.find("local Mint = ").unwrap() < bootstrap.find("setDebug(true)").unwrap(),
            "{side} must set the flag after requiring the runtime:\n{bootstrap}"
        );
    }
}

/// The same project built for release must not carry the debug line: release
/// stays quiet, and a release server that logged every contained error would be
/// noise in production (D067).
#[test]
fn a_release_build_leaves_nets_debug_flag_alone() {
    let mut project = Project::new(
        "release-flag",
        &[(
            "Plain.mint",
            r#"--!strict
@server
className Plain

@remote
static func Ping(player: Player, text: string)
    print(text)
end
"#,
        )],
    );
    project.mode("release");
    project.build().expect("builds");
    for side in ["server", "client"] {
        let bootstrap = project.read(&format!("out/{side}/MintBootstrap.{side}.luau"));
        assert!(
            !bootstrap.contains("setDebug"),
            "{side} release bootstrap must not enable debug flags:\n{bootstrap}"
        );
    }
}

/// A generated replication descriptor must be blamed on its field, not line 1.
///
/// The descriptor is spliced into the prologue, which is above every source
/// line, so `SourceMap::from_offsets` maps it to the start of the file. A
/// traceback through `__mint_Rep.describe` would name `--!strict`, which is not
/// a line an author can act on; the first `@replicated` field is.
#[test]
fn a_replicated_descriptor_maps_to_the_first_field_line() {
    let project = Project::new(
        "rep-map",
        &[(
            "Enemy.mint",
            "--!strict\n@server\nclassName Enemy\n\n@replicated var hp: number = 100\n\nfunc Hurt(n: number)\n    hp -= n\nend\n",
        )],
    );
    project.build().expect("builds");
    let output = project.read("out/server/Enemy.luau");
    let line = output
        .lines()
        .position(|text| text.contains("__mint_Rep.describe("))
        .map(|index| index + 1)
        .expect("the descriptor is in the prologue");
    let map = project.read(".mint/maps/server/Enemy.mintmap");
    let map: serde_json::Value = serde_json::from_str(&map).expect("map is JSON");
    // `@replicated var hp` is line 5. Before the fix this lookup answered 1.
    let remap = map["remap"]
        .as_array()
        .unwrap_or_else(|| panic!("no remap entry: {map}"));
    assert!(
        remap.contains(&serde_json::json!([line, 5])),
        "the descriptor on generated line {line} must map to line 5: {map}"
    );
    // The point of the entry: `mint map` on that line resolves to the field.
    let parsed: mint_core::sourcemap::SourceMap =
        serde_json::from_str(&project.read(".mint/maps/server/Enemy.mintmap")).expect("map parses");
    assert_eq!(parsed.lookup(line, 1), Some((5, 1)));
    // The directive is untouched: the remap applies to one line, not to the file.
    assert_eq!(parsed.lookup(1, 1), Some((1, 1)));
}
