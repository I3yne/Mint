# Getting started

Mint compiles `.mint` files to readable Luau for Roblox. It does not replace the Luau type checker. Start from a checkout with Rust, Node, Python and the pinned tools described in `scripts/setup-tools.sh` and the implementation plan. Run:

```bash
scripts/setup-tools.sh
source tools/env.sh
cargo build -p mint-cli
export PATH="$CARGO_TARGET_DIR/debug:$PATH"
mint doctor examples/combat
mint build examples/combat
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
```

Fish users with the pinned tools on PATH can instead use:

```fish
cargo build -p mint-cli
fish_add_path (pwd)/target/debug
mint doctor examples/combat
mint build examples/combat
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
bash scripts/check-all.sh
echo $status
```

For a non-default `CARGO_TARGET_DIR`, use `fish_add_path $CARGO_TARGET_DIR/debug`.
Do not source the Bash-generated `tools/env.sh` into fish. Install npm for the
full gate and ripgrep (`rg`) for the scoped release grep; on Arch/CachyOS, use
`sudo pacman -S nodejs npm ripgrep`.

`mint` must be on your PATH (or use the built executable at `$CARGO_TARGET_DIR/debug/mint`). Example configs reference the checkout's `tools/` and Roblox definitions; adjust them if you copy a project elsewhere. `mint check` runs luau-lsp after building; the known type errors of the unmodified vendored libraries (D017, D018, D021) are not reported as diagnostics: one `note:` line says how many there are (D176), and `--deny-warnings` does not count them. For an isolated automated verification of both examples in both modes and solvers, run `scripts/check-examples.sh` after building the CLI. `scripts/check-all.sh` runs the wider suite.

Open `combat.rbxlx` in Studio or sync `examples/combat/default.project.json` with Rojo. The project puts shared modules in ReplicatedStorage, server code in ServerScriptService and client code in StarterPlayerScripts. The generated bootstrap starts registered phases. Follow `STUDIO_TODO.md` S24 for an interactive test. The headless `examples/combat/run.luau` uses mocks; it is not a Roblox integration test.

## Arena systems test bed

`examples/arena` is a systems test bed, not a finished or production-ready game
and not Round 3 real-use acceptance. It exercises generated server/client code,
replicated state and views, match transitions, validation, lifecycle and load
measurement. Its Lune scenarios are generated-module tests with mocks; they do
not establish Roblox Studio behavior, true networking or human playability.

```sh
mint build examples/arena
mint check examples/arena
rojo build examples/arena/default.project.json -o arena.rbxlx
bash scripts/check-r8-arena.sh
bash scripts/check-r9-arena-probe.sh
```

The optional Round 4 Studio recipe is UNRUN by owner decision; see `docs/STUDIO_TODO.md` for its exact attributes and mode requirements. Multi-client tests require Test > Clients and Servers; only S54 shutdown uses normal Play. Do not infer Studio behavior from headless checks.

## Tests and CI

`bash scripts/check-all.sh` is the full local gate (about 13 minutes; it needs the tools from `scripts/setup-tools.sh`). GitHub Actions (`.github/workflows/ci.yml`) runs the part that needs only Rust on every pull request, on Linux and Windows: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace --lib --bins --tests --no-fail-fast`, plus the catalog checks and the extension tests on Linux.

The property tests build projects written by a generator and check that the output re-parses, keeps its lines, maps back to the source, and is identical on a second build. To run more cases, or to replay a failure with the seed it printed:

```bash
MINT_PROP_CASES=300 MINT_PROP_SEED=7 cargo test -p mint-core --test generated_properties
```

## Documentation site

The public documentation is a VitePress project in `site/` (English, with a Thai translation). `docs/` is the internal record and is not published. To work on the site:

```sh
cd site
npm ci
npm run dev                      # local server
cd .. && bash scripts/check-site.sh   # generators, snippets, locale rules, build, built-HTML checks
```

`scripts/check-all.sh` includes `scripts/check-site.sh`. See [site/README.md](../site/README.md) for how pages, snippets and translations are written, and `docs/SITE_TODO.md` for the deployment steps that only the owner can take.

## Verification status

Studio verification from Rounds 1–3 includes Round 1 S01–S24 except S25, replication S26–S38, and the Round 2/3 probes recorded in `docs/STUDIO_TODO.md`. Round 4 owner observations on Windows Studio 0.745.0.7451137: debug/two-client S57, S52, S54 and S54-SHUTDOWN passed; S51/S58I/S58 initially failed because probes counted all views, later fixed per class but not rerun. Release/one-client S58 measured idle 5.016 ms, loaded 5.079 ms, server 805 frames at 5.10 ms average, 155.94 ops/s, 6237 estimated bytes/s, 159.59 flush µs/s and client apply 495 µs/s (40 synthetic enemies; short single-machine sample, not a budget). Human play showed Lost within seconds (bounded no-shot loss by design); quick restart was rate-limited as configured.

All remaining Round 3/Round 4 behavior is verified headlessly only, including arena match logic and S61–S64. Never verified in Studio: server kick; Shutdown beyond `shutdownTimeout`; `Destroying` on disconnect; LocalScript cleanup on destroy; S25, S49, S50; same-player rejoin (Studio assigns a new Player per added client). Late-join player-object visibility remains unresolved and was not confirmed by headless tests.

For state that every client should see, annotate a field in a `@server` class with
`@replicated` (same plugin). `examples/combat` is the worked example: a pooled `Enemy`
with hit points, a state enum, a position and a loot list, and a client view built on
`Enemy.onEach`. The client's copy is read-only, arrivals and changes arrive as signals,
and a `replicate(field)` call tells the runtime about a table that was mutated in
place. See the Replicated fields section of [LANGUAGE.md](LANGUAGE.md) for the rules and
[REPLICATION_R2.md](REPLICATION_R2.md) for the design and the limits.

For networking, `examples/shop` is the smallest complete game: a `@server` class with a client-to-server event, a request and a server-to-client call, and a `@client` class that shows a message to one player, to everyone, and to everyone but one. Add `plugins = replication` to `mint.config` and annotate `static func`s with `@remote`; see the Remotes section of [LANGUAGE.md](LANGUAGE.md). `scripts/check-replication.sh` builds that example, analyzes every generated file under both solvers, and runs its Lune harness, which drives the server and client halves of `runtime/Net.luau` against one fake `ReplicatedStorage`.

To create your own project, run `mint init my-game`, edit `my-game/mint.config` and `my-game/default.project.json`, and put `.mint` files under `my-game/src`. Use `mint build my-game --watch` while editing. A build reports every independent error in one run, ordered by file and line, and writes nothing if there is any error; an error that only follows from another one (for example, every use of a class whose file does not parse) is left out until the first is fixed. `mint check my-game --message-format json` is available for editor integration; `mint schema path/to/File.mint`, `mint map path/to/generated.luau:line:column`, and `mint explain MINT0311` help investigate issues. Warnings are lints: `mint lints my-game` lists them with their current level, and `mint.config` sets the level per lint, per category or by preset (`lints = strict`, `lint.network = deny`, `lint.yield-in-init = allow`); see `docs/LINTS.md`. `mint build my-game --mode release` selects release behavior; debug is useful for lifecycle and scheduler diagnostics.

For editor support in Zed, install the extension in `zed/` as a dev extension; see [ZED.md](ZED.md). Other editors can run `mint lsp` directly; see [LSP.md](LSP.md).

The VS Code extension is legacy. It can still be installed from the VSIX produced by `cd extension && npm ci && npm run package`, and provides commands, highlighting, snippets, diagnostics, completions and definitions. See S23 for UI verification. Read [LANGUAGE.md](LANGUAGE.md), [ERRORS.md](ERRORS.md), and [ARCHITECTURE.md](ARCHITECTURE.md) for the language and limitations.
