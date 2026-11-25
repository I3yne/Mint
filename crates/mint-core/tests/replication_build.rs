//! Cross-side calls through a facade (replication plan R4).
//!
//! These drive a real build into a temporary project, because what R4 promises
//! is about the *emitted* tree: which module a client requires, that a facade
//! blocks non-remote members, that the bootstrap loads handlers first, and that
//! nothing from the server side leaks into the client output.
use std::fs;
use std::path::{Path, PathBuf};

/// Read a text file with line endings normalised to LF.
///
/// The config template is edited with a literal `"\nplugins =\n"`, and a
/// checkout that gave it CRLF lines would make that replace a no-op -- the plugin
/// would never be enabled and 30 of these tests would fail with `MINT0121`
/// ("unsupported annotation"), which looks like a compiler bug rather than a
/// fixture one. `.gitattributes` pins the file to LF, but a clone made before it
/// existed keeps CRLF in its working tree, and `cargo test` must not depend on how
/// the repository was checked out. Every file this module reads from the repo goes
/// through here.
fn read_lf(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// A throwaway project with the replication plugin enabled.
struct Project {
    root: PathBuf,
}

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = mint_core::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!(
                "mint-r4-{name}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).expect("create src");
        // The default config is the template projects start from, so a test that
        // passes here passes for `mint init`.
        let config =
            read_lf(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/default.config"));
        // Assert the substitution landed. Without this, a template whose `plugins =`
        // line is spelled differently turns every test into a confusing `MINT0121`.
        let enabled = config.replace("\nplugins =\n", "\nplugins = replication\n");
        assert!(
            enabled != config,
            "the config template must have an empty `plugins =` line for the \
             replication plugin to be enabled; the tests cannot run without it"
        );
        fs::write(root.join("mint.config"), enabled).expect("write config");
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

// ---------------------------------------------------------------------------
// `replicate(...)`: the MINT1208 misuse rule and the MINT1207 write-form rule
// ---------------------------------------------------------------------------
//
// Both are *build-level* rules: the field list only exists once the class has
// been collected, so the check lives in codegen rather than in the per-field
// rule pass. The comments that introduced these tests say so, and a unit test on
// `explicit_marks` alone would not prove the diagnostic is reachable.

/// A replicated server class whose body is `body`, with `loot` as the one
/// replicated table field.
fn replicated_with_body(body: &str) -> String {
    format!(
        r#"--!strict
@server
@replicated
className Enemy

@replicated var hp: number = 100
@replicated var loot: {{ string }} = {{}}

{body}
"#
    )
}

/// Run a build and return the rendered first diagnostic, or panic if it succeeds.
fn expect_build_error(project: &Project) -> String {
    match project.build() {
        Ok(()) => panic!("expected the build to fail"),
        Err(error) => error,
    }
}

#[test]
fn replicate_of_an_unknown_field_is_mint1208_at_the_statement_line() {
    // `replicate(mana)` names a field this class does not replicate. The rule is
    // "one replicated field of this class", so this is a misuse, not a no-op:
    // silently ignoring it would leave the table dirty forever.
    let project = Project::new(
        "rep1208",
        &[(
            "Enemy.mint",
            &replicated_with_body(
                // `capacity` is a real member (static below), so the body
                // resolves and the *replication* rule is what fires. A name that
                // does not resolve at all would stop at MINT0320 first, which is
                // correct but tests the wrong rule.
                r#"static var capacity: number = 4

func AddLoot(item: string)
    table.insert(loot, item)
    replicate(capacity)
end"#,
            ),
        )],
    );
    let error = expect_build_error(&project);
    assert!(
        error.contains("MINT1208"),
        "expected MINT1208, got: {error}"
    );
    // `replicate(capacity)` starts at column 5 of line 13.
    assert!(
        error.contains("line: 13, column: 5"),
        "MINT1208 must point at the `replicate` statement, got: {error}"
    );
}

#[test]
fn replicate_with_two_arguments_is_mint1208() {
    let project = Project::new(
        "rep1208-arity",
        &[(
            "Enemy.mint",
            &replicated_with_body(
                r#"func AddLoot(item: string)
    table.insert(loot, item)
    replicate(loot, item)
end"#,
            ),
        )],
    );
    let error = expect_build_error(&project);
    assert!(
        error.contains("MINT1208"),
        "two arguments must be MINT1208, got: {error}"
    );
    assert!(
        error.contains("line: 11, column: 5"),
        "and at the statement, got: {error}"
    );
}

#[test]
fn replicate_of_a_replicated_field_builds_and_emits_a_mark() {
    // The positive control: the same shape, correct argument. Without this the
    // two negative tests above could pass on a rule that rejects everything.
    let project = Project::new(
        "rep1208-ok",
        &[(
            "Enemy.mint",
            &replicated_with_body(
                r#"func AddLoot(item: string)
    table.insert(loot, item)
    replicate(loot)
end"#,
            ),
        )],
    );
    project
        .build()
        .unwrap_or_else(|error| panic!("`replicate(loot)` must build: {error}"));
    let output = project.read("out/server/Enemy.luau");
    assert!(
        output.contains("__rmark"),
        "the intrinsic must lower to a mark, got:\n{output}"
    );
    assert!(
        !output.contains("replicate("),
        "no `replicate(` call may survive into the output, got:\n{output}"
    );
}

#[test]
fn an_unsupported_write_form_is_mint1207_at_the_field_line() {
    // Multiple assignment involving a replicated field is one of the documented
    // unsupported forms: the marker would be ambiguous, so it is an error rather
    // than a silent miss.
    let project = Project::new(
        "rep1207",
        &[(
            "Enemy.mint",
            &replicated_with_body(
                r#"func Damage(amount: number)
    hp, loot = amount, {}
end"#,
            ),
        )],
    );
    let error = expect_build_error(&project);
    assert!(
        error.contains("MINT1207"),
        "expected MINT1207, got: {error}"
    );
    // `hp, loot = ...` starts at column 5 of line 10: the header is eight lines
    // (`--!strict`, `@server`, `@replicated`, `className`, blank, two fields,
    // blank) and `func Damage` is line 9.
    assert!(
        error.contains("line: 10, column: 5"),
        "MINT1207 must point at the write, got: {error}"
    );
}

// ---------------------------------------------------------------------------
// MINT1210: the replica API's names are reserved
// ---------------------------------------------------------------------------
//
// These matter because the generated `<Class>Replica` facade exports them: a
// field called `count` on the replica would shadow `Enemy.count()`, and a caller
// would get a value where it expected a function. Each fixture pins the code and
// the exact line, so a rule that stops firing is a test failure.

/// A replicated class with one field named `name`.
fn replicated_with_field(name: &str, ty: &str) -> String {
    format!(
        r#"--!strict
@server
@replicated
className Enemy

@replicated var {name}: {ty} = 1
"#
    )
}

#[test]
fn count_is_reserved_because_the_facade_exports_it() {
    let project = Project::new(
        "rep1210-count",
        &[("Enemy.mint", &replicated_with_field("count", "number"))],
    );
    let error = expect_build_error(&project);
    assert!(
        error.contains("MINT1210"),
        "expected MINT1210, got: {error}"
    );
    assert!(
        error.contains("`count` is reserved by the replica API"),
        "the message must name the field, got: {error}"
    );
    // Line 6 is `@replicated var count: number = 1`.
    assert!(
        error.contains("line: 6"),
        "MINT1210 must point at the field, got: {error}"
    );
    // The fix is derivable from the diagnostic: it must list the whole surface.
    assert!(
        error.contains("onEach") && error.contains("getById"),
        "the fix should name the reserved surface, got: {error}"
    );
}

#[test]
fn every_facade_member_is_reserved() {
    // One test per name would be noise; the point is that the whole set is
    // covered, so a name dropped from RESERVED_NAMES fails here.
    for name in [
        "Id",
        "Destroyed",
        "Added",
        "Removed",
        "getAll",
        "getById",
        "onEach",
        "count",
    ] {
        let project = Project::new(
            &format!("rep1210-{name}"),
            &[("Enemy.mint", &replicated_with_field(name, "number"))],
        );
        let error = expect_build_error(&project);
        assert!(
            error.contains("MINT1210"),
            "`{name}` must be reserved, got: {error}"
        );
    }
}

#[test]
fn a_changed_suffix_is_rejected_separately() {
    // `hpChanged` would collide with the signal generated for `hp`, so it is the
    // same code with a different message -- worth pinning, because the two
    // branches are adjacent and easy to merge by accident.
    let project = Project::new(
        "rep1210-changed",
        &[("Enemy.mint", &replicated_with_field("hpChanged", "number"))],
    );
    let error = expect_build_error(&project);
    assert!(
        error.contains("MINT1210"),
        "expected MINT1210, got: {error}"
    );
    assert!(
        error.contains("`<Field>Changed` signal naming"),
        "the Changed-suffix branch must explain the collision, got: {error}"
    );
}

#[test]
fn a_normal_field_still_builds() {
    // Negative control for the whole file: if the reserved set accidentally
    // matched everything, the fixtures above would all "pass".
    let project = Project::new(
        "rep1210-ok",
        &[("Enemy.mint", &replicated_with_field("hp", "number"))],
    );
    project
        .build()
        .unwrap_or_else(|error| panic!("a plain replicated field must build: {error}"));
}

// ---------------------------------------------------------------------------
// The facade path agreement: what `require_for` emits vs where the file lands
// ---------------------------------------------------------------------------
//
// These are two independent computations of the same thing -- `opposite_module`
// decides the require target, and the emission loop decides the write path -- so
// they can drift apart silently. When they do, the generated client requires a
// module that does not exist, and nothing type-checks the require until Studio.

/// A replicated server class plus a client that uses its facade.
fn replicated_and_client() -> Vec<(&'static str, String)> {
    vec![
        (
            "server/Enemy.mint",
            replicated_with_body("func Damage(amount: number)\n    hp -= amount\nend"),
        ),
        (
            "client/EnemyView.mint",
            r#"--!strict
@client
className EnemyView

static func Count(): number
    return Enemy.count()
end
"#
            .to_owned(),
        ),
    ]
}

#[test]
fn the_client_requires_the_facade_the_build_wrote() {
    let body = replicated_and_client();
    let files: Vec<(&str, &str)> = body.iter().map(|(a, b)| (*a, b.as_str())).collect();
    let project = Project::new("facade-path", &files);
    project
        .build()
        .unwrap_or_else(|error| panic!("build must succeed: {error}"));

    // Where the build wrote it. `src/server/Enemy.mint` keeps its folder below
    // `src`, so the facade lands in `shared/server/`.
    assert!(
        project.exists("out/shared/server/EnemyReplica.luau"),
        "the facade must be written to out/shared/server/EnemyReplica.luau"
    );

    // What the generated client requires.
    let client = project.read("out/client/client/EnemyView.luau");
    assert!(
        client.contains("EnemyReplica"),
        "the client must require the replica facade, got:\n{client}"
    );
    // The two must agree. The fixture project maps `out/shared` to `Shared`, so
    // the require is `Shared.server.EnemyReplica`; the point is that the folder
    // segment comes from the source layout and the name from the class.
    let expected = ".server.EnemyReplica";
    assert!(
        client.contains(expected),
        "the require must name {expected}, got:\n{client}"
    );
    // And the path the require names must exist, which is the whole point. A
    // require reads `game:GetService("ReplicatedStorage").<a>.<b>.<c>`, so take
    // the dotted chain after the GetService call and stop at the first character
    // that cannot be part of a module path.
    let marker = "game:GetService(\"ReplicatedStorage\")";
    let required = client
        .split(marker)
        .nth(1)
        .map(|chain| {
            chain
                .trim_start_matches('.')
                .split(|c: char| !(c.is_alphanumeric() || c == '.' || c == '_'))
                .next()
                .unwrap_or_default()
                .replace('.', "/")
        })
        .unwrap_or_default();
    assert!(
        !required.is_empty(),
        "could not find a facade require in:\n{client}"
    );
    // The require names the *Rojo* folder (`Shared`), while the build writes
    // under `out/shared`, so the first segment is remapped before the existence
    // check. This mapping is exactly what `replica_facade_output_path` and the
    // Rojo module require have to agree on.
    let on_disk = required.replacen("Shared/", "shared/", 1);
    assert!(
        project.exists(&format!("out/{on_disk}.luau")),
        "the require names {required}, which must exist at out/{on_disk}.luau"
    );
}

#[test]
fn the_client_type_alias_points_at_the_replica() {
    // `Enemy?` in client code has to mean "a replica". Luau does not re-export a
    // module's own `export type`, so the alias must be spelled against the
    // required module rather than left to the facade.
    let body = replicated_and_client();
    let files: Vec<(&str, &str)> = body.iter().map(|(a, b)| (*a, b.as_str())).collect();
    let project = Project::new("facade-alias", &files);
    project.build().unwrap_or_else(|error| panic!("{error}"));
    let client = project.read("out/client/client/EnemyView.luau");
    assert!(
        client.contains("type Enemy = Enemy.EnemyReplica"),
        "the client needs the replica type alias, got:\n{client}"
    );
}

#[test]
fn a_server_importing_a_visible_replicated_class_keeps_the_class_type() {
    // The negative control for the alias: only a cross-side import gets it. A
    // server importing its own replicated class must keep `Enemy` meaning the
    // class, or every server-side annotation breaks.
    let files: Vec<(&str, &str)> = vec![
        (
            "server/Enemy.mint",
            "--!strict\n@server\n@replicated\nclassName Enemy\n\n@replicated var hp: number = 100\n\nfunc Hit(): number\n    return hp\nend\n",
        ),
        (
            "server/Spawner.mint",
            "--!strict\n@server\nclassName Spawner\n\nstatic var roster: { Enemy } = {}\n",
        ),
    ];
    let project = Project::new("facade-server", &files);
    project.build().unwrap_or_else(|error| panic!("{error}"));
    let spawner = project.read("out/server/server/Spawner.luau");
    assert!(
        !spawner.contains("EnemyReplica"),
        "a visible class must not be aliased to its replica, got:\n{spawner}"
    );
    assert!(
        spawner.contains("script.Parent.Enemy"),
        "and must require the class module itself, got:\n{spawner}"
    );
}

// ---------------------------------------------------------------------------
// MINT1209: a client cannot assign to a replicated field
// ---------------------------------------------------------------------------
//
// The runtime ignores the write in release and raises in debug, so without this
// the failure only appears in Studio -- and in release shows up as state that
// silently disagrees with the server.

/// A client whose body is `body`, importing a replicated `Enemy` facade.
fn client_writing(body: &str) -> Project {
    let server = replicated_with_body("func Damage(amount: number)\n    hp -= amount\nend");
    let client = format!(
        r#"--!strict
@client
className EnemyView

{body}
"#
    );
    Project::new(
        "rep1209",
        &[
            ("server/Enemy.mint", server.as_str()),
            ("client/EnemyView.mint", client.as_str()),
        ],
    )
}

#[test]
fn a_client_assigning_a_replicated_field_is_rejected() {
    let project = client_writing("func Cheat()\n    Enemy.hp = 9999\nend");
    let error = expect_build_error(&project);
    assert!(
        error.contains("MINT1209"),
        "expected MINT1209, got: {error}"
    );
    assert!(
        error.contains("hp"),
        "MINT1209 must name the field, got: {error}"
    );
    assert!(
        error.contains("EnemyView.mint"),
        "MINT1209 must blame the client, got: {error}"
    );
}

#[test]
fn every_compound_assignment_form_is_rejected() {
    // `+=` is the shape the damage loop would use if it were moved client-side,
    // so it is the one most likely to be written by accident.
    for form in ["Enemy.hp += 1", "Enemy.hp *= 2", "Enemy.hp -= 1"] {
        let project = client_writing(&format!("func Cheat()\n    {form}\nend"));
        let error = expect_build_error(&project);
        assert!(
            error.contains("MINT1209"),
            "expected MINT1209 for `{form}`, got: {error}"
        );
    }
}

#[test]
fn reading_a_replicated_field_is_allowed() {
    // The whole point of the facade is reading. If the check were a substring
    // match on the field name, this would fail -- so it guards the shape of the
    // rule, not just its presence.
    let project = client_writing("func Read(): number\n    return Enemy.hp\nend");
    project
        .build()
        .unwrap_or_else(|error| panic!("reading a replica field must build: {error}"));
}

#[test]
fn calling_a_replica_api_method_is_allowed() {
    // `count` is a method on the replica API and also a replicated-looking name;
    // a call is a read.
    let project = client_writing("func HowMany(): number\n    return Enemy.count()\nend");
    project
        .build()
        .unwrap_or_else(|error| panic!("calling a replica API method must build: {error}"));
}

#[test]
fn comparing_a_replicated_field_is_allowed() {
    // `==` starts with `=`, so a naive check would reject the commonest read.
    let project = client_writing("func Dead(): boolean\n    return Enemy.hp == 0\nend");
    project
        .build()
        .unwrap_or_else(|error| panic!("an equality test must build: {error}"));
}

#[test]
fn a_server_may_still_assign_its_own_replicated_field() {
    // The same text, server-side, is the normal case and must stay legal.
    let project = Project::new(
        "rep1209-server-ok",
        &[(
            "Enemy.mint",
            &replicated_with_body("func Damage(amount: number)\n    hp -= amount\nend"),
        )],
    );
    project
        .build()
        .unwrap_or_else(|error| panic!("a server assigning its own field must build: {error}"));
}

// ---------------------------------------------------------------------------
// Line preservation
// ---------------------------------------------------------------------------
//
// Source maps and `Mint: Map Roblox error` both translate a generated line back
// to a `.mint` line. The write-capture rewrite injects `__rmark(self, n)` after a
// write, and if it ever emitted a *newline* doing so, every generated line below
// the first write would shift and every trace would blame the wrong line. The
// rewrite is inline (`do ... end` on the same line), so this holds by design --
// this test is what keeps it from being broken by a future edit.

#[test]
fn every_generated_line_keeps_its_source_line() {
    let body =
        replicated_with_body("func Damage(amount: number)\n    hp -= amount\n    loot = {}\nend");
    let project = Project::new("line-preserve", &[("Enemy.mint", &body)]);
    project
        .build()
        .unwrap_or_else(|error| panic!("build must succeed: {error}"));
    let generated = project.read("out/server/Enemy.luau");

    // Each of these appears on exactly one source line, and the rewrite must not
    // have moved the generated occurrence off it. `line_of` is 1-based.
    let line_of = |needle: &str| -> usize {
        generated
            .lines()
            .position(|line| line.contains(needle))
            .map(|index| index + 1)
            .unwrap_or_else(|| panic!("`{needle}` is not in the generated file"))
    };
    let source_line_of = |needle: &str| -> usize {
        body.lines()
            .position(|line| line.contains(needle))
            .map(|index| index + 1)
            .unwrap_or_else(|| panic!("`{needle}` is not in the source"))
    };

    for needle in ["hp -= amount", "loot = {}"] {
        assert_eq!(
            line_of(needle),
            source_line_of(needle),
            "`{needle}` moved: the rewrite must not add newlines"
        );
    }

    // The mark call has to be on the same line as the write it follows, or the
    // error it produces would point at the wrong statement.
    let marked = generated
        .lines()
        .find(|line| line.contains("hp -= amount"))
        .expect("the damage line");
    assert!(
        marked.contains("__rmark"),
        "the mark for `hp -= amount` belongs on its own line, got: {marked}"
    );
}

// ---------------------------------------------------------------------------
// The facade has to be a *complete* client view (D088)
// ---------------------------------------------------------------------------
// Studio session A found two gaps that the build tests did not: the generated
// facade never called `describe`, so the client resolved no class key at all, and
// never created the class signals, so a `[startup]` handler that connected
// `Enemy.Added` indexed nil at 0.000 s of the phase. Both are properties of these
// bytes, so both are asserted here as well as in the Lune harness -- this test
// catches a generator regression without needing a build of the example.

#[test]
fn the_facade_registers_its_spec_at_load_time() {
    let body = replicated_and_client();
    let files: Vec<(&str, &str)> = body.iter().map(|(a, b)| (*a, b.as_str())).collect();
    let project = Project::new("facade-describe", &files);
    project.build().unwrap_or_else(|error| panic!("{error}"));
    let facade = project.read("out/shared/server/EnemyReplica.luau");

    // `describe` is the only thing that fills the runtime's `specs` table, so a
    // facade without this line makes every Create for the class unknown.
    assert!(
        facade.contains("Replication.describe(CLASS"),
        "the facade must register its spec; without it every class key is unknown:\n{facade}"
    );
    // Field order is mask-bit order, not declaration order in the file: `describe`
    // builds the wire parse from it. The fixture's Enemy has `hp` then `loot`.
    let describe = facade
        .lines()
        .find(|line| line.contains("Replication.describe(CLASS"))
        .expect("the describe line");
    let hp = describe.find("\"hp\"").expect("hp in the field list");
    let loot = describe.find("\"loot\"").expect("loot in the field list");
    assert!(
        hp < loot,
        "the field list must be in mask order (hp before loot), got: {describe}"
    );
}

#[test]
fn the_facade_creates_the_class_signals_at_load_time() {
    let body = replicated_and_client();
    let files: Vec<(&str, &str)> = body.iter().map(|(a, b)| (*a, b.as_str())).collect();
    let project = Project::new("facade-signals", &files);
    project.build().unwrap_or_else(|error| panic!("{error}"));
    let facade = project.read("out/shared/server/EnemyReplica.luau");

    // Created by a top-level call, so requiring the facade is enough and a Startup
    // handler that runs before `Replication.start` has a real signal to connect.
    assert!(
        facade.contains("Replication.signals(CLASS)"),
        "the facade must create its signals when required:\n{facade}"
    );
    for needle in [
        "Enemy.Added = ",
        "Enemy.Removed = ",
        "Enemy.HpChanged = Replication.changed(CLASS, \"hp\")",
        "Enemy.LootChanged = Replication.changed(CLASS, \"loot\")",
    ] {
        assert!(
            facade.contains(needle),
            "the facade is missing `{needle}`:\n{facade}"
        );
    }
}

#[test]
fn the_client_bootstrap_loads_every_replicated_facade() {
    // A client can only resolve the keys of classes whose facade it required, so
    // the bootstrap has to load all of them from the IR rather than relying on
    // which `.mint` files happen to import one. The fixture's Enemy is referenced
    // by EnemyView; add a second class nothing on the client mentions, which is the
    // session-A case (a server class no client file references).
    let mut body = replicated_and_client();
    body.push((
        "server/Projectile.mint",
        r#"--!strict
@server
@replicated
className Projectile

@replicated var speed: number = 10
"#
        .to_owned(),
    ));
    let files: Vec<(&str, &str)> = body.iter().map(|(a, b)| (*a, b.as_str())).collect();
    let project = Project::new("facade-eager", &files);
    project.build().unwrap_or_else(|error| panic!("{error}"));
    let bootstrap = project.read("out/client/MintBootstrap.client.luau");

    for needle in ["EnemyReplica", "ProjectileReplica"] {
        assert!(
            bootstrap.contains(needle),
            "the client bootstrap must load the {needle} facade even though no \
             client file references it:\n{bootstrap}"
        );
    }
    // ...and it must do so *before* `Replication.start`, because the server can
    // send the first batch on the frame the runtime starts listening.
    let projectile = bootstrap
        .find("ProjectileReplica")
        .expect("the Projectile facade require");
    let start = bootstrap
        .find("Replication.start(")
        .expect("the runtime start call");
    assert!(
        projectile < start,
        "every facade must be required before Replication.start:\n{bootstrap}"
    );
}

#[test]
fn the_build_info_module_records_the_mode() {
    // The independent half of the build-identity pair (D089). `--mode` must win
    // over `mint.config`'s `mode`, because that is what the owner types.
    for (mode, expected) in [("debug", "debug"), ("release", "release")] {
        let body = replicated_and_client();
        let files: Vec<(&str, &str)> = body.iter().map(|(a, b)| (*a, b.as_str())).collect();
        let mut project = Project::new(&format!("build-info-{mode}"), &files);
        project.mode(mode);
        project.build().unwrap_or_else(|error| panic!("{error}"));
        let stamp = project.read("out/shared/MintBuildInfo.luau");
        assert!(
            stamp.contains(&format!("mode = \"{expected}\"")),
            "--mode {mode} must be what the stamp records, got:\n{stamp}"
        );
        assert!(
            stamp.contains(&format!("debug = {}", expected == "debug")),
            "the debug flag must agree with the mode, got:\n{stamp}"
        );
        assert!(
            stamp.contains("mintVersion"),
            "the stamp must carry the compiler version, got:\n{stamp}"
        );
    }
}

#[test]
fn r3_default_and_override_rates_reach_both_generated_descriptors() {
    let project = Project::new(
        "r3-rate-config",
        &[
            (
                "Slow.mint",
                "@server\n@replicated\nclassName Slow\n@replicated var value: number = 0\n",
            ),
            (
                "Fast.mint",
                "@server\n@replicated(rate = 30)\nclassName Fast\n@replicated var value: number = 0\n",
            ),
        ],
    );
    let path = project.root.join("mint.config");
    let config = fs::read_to_string(&path).unwrap();
    let config = config.replace("replicationRate = 20", "replicationRate = 5");
    assert!(config.contains("replicationRate = 5"));
    fs::write(path, config).unwrap();
    project.build().unwrap();
    for (name, rate) in [("Slow", 5), ("Fast", 30)] {
        for path in [
            format!("out/server/{name}.luau"),
            format!("out/shared/{name}Replica.luau"),
        ] {
            let generated = project.read(&path);
            assert!(
                generated.contains(&format!("{{ \"value\" }}, {rate})")),
                "{path}: {generated}"
            );
        }
    }
}
