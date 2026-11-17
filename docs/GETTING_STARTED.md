# Getting started

Mint compiles `.mint` files to readable Luau for Roblox. It does not replace the Luau type checker. Start from a checkout with Rust, Node, Python and the pinned tools described in `scripts/setup-tools.sh` and the implementation plan. Run:

```sh
scripts/setup-tools.sh
source tools/env.sh
cargo build -p mint-cli
export PATH="$CARGO_TARGET_DIR/debug:$PATH"
mint doctor examples/combat
mint build examples/combat
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
```

`mint` must be on your PATH (or use the built executable at `$CARGO_TARGET_DIR/debug/mint`). Example configs reference the checkout's `tools/` and Roblox definitions; adjust them if you copy a project elsewhere. `mint check` runs luau-lsp after building; it may report the narrowly identified upstream vendor warnings documented in D018/D021, not changes to vendor files. For an isolated automated verification of both examples in both modes and solvers, run `scripts/check-examples.sh` after building the CLI. `scripts/check-all.sh` runs the wider suite.

Open `combat.rbxlx` in Studio or sync `examples/combat/default.project.json` with Rojo. The project puts shared modules in ReplicatedStorage, server code in ServerScriptService and client code in StarterPlayerScripts. The generated bootstrap starts registered phases. Follow `STUDIO_TODO.md` S24 for an interactive test. The headless `examples/combat/run.luau` uses mocks; it is not a Roblox integration test.

## Round 3 arena flow

`examples/arena/src/Enemy.mint` composes `Health` using `use Health`.
The component declares the host's `hp` and `SetHp` requirements; its `Damage`
method calls the host method rather than writing the replicated field directly.
Build the example with `mint build examples/arena` and inspect
`out/server/Enemy.luau`, `Health.luau`, and `out/shared/EnemyReplica.luau`.
The Rojo project maps these into the normal Roblox services. The example's
`bootstrap = false` makes it a small library, not an automatically running game:
provide your own bootstrap, start replication and create an `Enemy` before
expecting a client replica. The generated classes and lifecycle behavior are
exercised by the headless arena fixture, not yet in Studio. For a complete
playable startup and client view, continue with `examples/combat` below.

For state that every client should see, annotate a field in a `@server` class with
`@replicated` (same plugin). `examples/combat` is the worked example: a pooled `Enemy`
with hit points, a state enum, a position and a loot list, and a client view built on
`Enemy.onEach`. The client's copy is read-only, arrivals and changes arrive as signals,
and a `replicate(field)` call tells the runtime about a table that was mutated in
place. See the Replicated fields section of [LANGUAGE.md](LANGUAGE.md) for the rules and
[REPLICATION_R2.md](REPLICATION_R2.md) for the design and the limits.

For networking, `examples/shop` is the smallest complete game: a `@server` class with a client-to-server event, a request and a server-to-client call, and a `@client` class that shows a message to one player, to everyone, and to everyone but one. Add `plugins = replication` to `mint.config` and annotate `static func`s with `@remote`; see the Remotes section of [LANGUAGE.md](LANGUAGE.md). `scripts/check-replication.sh` builds that example, analyzes every generated file under both solvers, and runs its Lune harness, which drives the server and client halves of `runtime/Net.luau` against one fake `ReplicatedStorage`.

To create your own project, run `mint init my-game`, edit `my-game/mint.config` and `my-game/default.project.json`, and put `.mint` files under `my-game/src`. Use `mint build my-game --watch` while editing. `mint check my-game --message-format json` is available for editor integration; `mint schema path/to/File.mint`, `mint map path/to/generated.luau:line:column`, and `mint explain MINT0311` help investigate issues. `mint build my-game --mode release` selects release behavior; debug is useful for lifecycle and scheduler diagnostics.

Install the optional VS Code extension from the VSIX produced by `cd extension && npm ci && npm run package`. It provides commands, highlighting, snippets, diagnostics, completions and definitions. See S23 for UI verification. Read [LANGUAGE.md](LANGUAGE.md), [ERRORS.md](ERRORS.md), and [ARCHITECTURE.md](ARCHITECTURE.md) for the language and limitations.
