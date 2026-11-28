# Mint

Personal project by I3nyx, published as-is under the MIT License. No support or stability guarantees are provided; issues and pull requests may be ignored.

Mint is a source-to-source compiler for Roblox. You write `.mint` files — Luau plus class declarations, lifecycle hooks, signals, scheduling, tags, pooling and typed remotes — and it compiles them to **readable Luau** that you can read, diff and debug. The output looks like code you would have written by hand; it is not a framework runtime you have to learn.

Mint is not a type checker. It emits Luau and `mint check` runs `luau-lsp` over the result, so your types are checked by the same analyzer Roblox uses, on the generated code that actually runs.

```mint
--!strict
className Player
extends Actor

var Health: number = 100
signal Damaged(amount: number)

func ApplyDamage(amount: number)
    Health -= amount
    Damaged:Fire(amount)
end

on Heartbeat(dt)
    if Health <= 0 then
        Destroy()
    end
end
```

## Verification status

Roblox Studio verification was performed in Rounds 1–3: Round 1 S01–S24 (S25 remains unverified), replication probes S26–S38, and the recorded Round 2/3 probe sessions; exact passes, failures and limitations are listed in [STUDIO_TODO.md](docs/STUDIO_TODO.md). Round 4 owner data: Windows Studio 0.745.0.7451137, debug with two clients then release with one. S57, S52, S54 and S54-SHUTDOWN passed. Initial S51 (`replicas=1 views=3`), S58I (`views=1`) and S58 (`views=41`) failed due to all-bound-view counting; task A fixed the counts, but those probes were not rerun. Release S58 reported idle 5.016 ms, loaded 5.079 ms (ratio 1.013), server 805 frames / 5.10 ms average / 155.94 ops/s / 6237 estimated bytes/s / 159.59 flush µs/s, client apply 495 µs/s. This was a short, one-machine run of 40 synthetic enemies, not a performance budget. Human play showed Lobby→Playing→Lost within seconds (bounded no-shot loss by design); a quick restart was rate-limited as configured. Remaining Round 4 Studio recipe is optional and UNRUN by owner decision.

Round 9 owner data: Studio 0.748.0.7481526 through Vinegar on Linux, server only, Run mode. The probes S65 to S72 of [examples/explain](examples/explain) passed in a debug build and in a release build: the `MINT2001` report of a frame handler, `MINT2101` at `deny`, `MINT2102` at `warn`, and the cost of a frame handler (209 ns per object per frame in debug, 79 ns in release, one run each). The other run-time reports and runtime lints of Round 9, and everything on a client, are verified in Lune only.

Everything else in Round 3 and Round 4 is verified headlessly only, including arena match logic and S61–S64; these checks do not establish Studio, live-network or human-play behavior. Never verified in Studio: server kick; a Shutdown handler longer than `shutdownTimeout`; `Destroying` on disconnect; LocalScript cleanup on destroy; S25, S49 or S50; same-player rejoin (Studio creates a new Player for each added client). A reported late joiner seeing only its own player objects remains unresolved; the headless test does not confirm that observation.

## Install

Mint is a single Rust binary. From a checkout:

```sh
cargo install --path crates/mint-cli --locked
```

This installs `mint` into `~/.cargo/bin`, which `rustup` already puts on your `PATH`. If `mint` is not found afterwards, add it yourself:

```sh
export PATH="$HOME/.cargo/bin:$PATH"      # add to ~/.bashrc or ~/.zshrc to persist
```

You also need [Rojo](https://rojo.space) — both to sync into Studio and because `mint check` asks it for a sourcemap — and `luau-lsp` for the analysis itself:

```sh
rojo --version
luau-lsp --version
mint doctor            # reports which tools Mint can find
```

## Quick start

```sh
mint init my-game      # never overwrites: writes mint.config, default.project.json, src/Hello.mint
cd my-game
mint build .           # compiles src/ -> out/
rojo serve             # sync default.project.json into Studio
```

`mint build . --watch` rebuilds while you edit, and `--mode release` selects release behavior (debug is the default and is better for reading lifecycle and scheduler diagnostics). `mint init` also copies Roblox definitions and an `out/.luaurc`, so a new project analyzes without a Mint checkout.

The interesting part of `mint.config` is where sources and output live and which side is the default:

```ini
src = src                 -- input directory
out = out                 -- output directory
project = default.project.json
defaultSide = shared      -- shared | none
mode = debug              -- debug | release
```

See [Getting started](docs/GETTING_STARTED.md) for a guided walkthrough and [configuration](docs/LANGUAGE.md#configuration-and-diagnostics) for every key.

## Command line

```
mint init [path]
mint doctor [project-directory]
mint check [project-directory] [--message-format human|json] [--deny-warnings]
mint build [project-directory] [--target roblox|lune] [--mode debug|release] [--deny-warnings] [--watch]
mint schema <file.mint> [--stdin] [--tolerant]
mint map <out-file>:<line>[:<col>]
mint explain <code>
mint --version
```

`mint check` builds first and then analyzes the output, mapping diagnostics back to the `.mint` line and column. `mint map` resolves a runtime traceback from generated Luau back to source, and `mint explain MINT0311` prints the long form of any diagnostic code. `mint schema` is the editor interface; `--stdin --tolerant` let an editor ask about a buffer that is still being typed (see the extension README). `mint lints` lists every lint with its level in the project; lints of stage `runtime` are conditions the Mint runtime detects while the game runs (an object used after `Destroy`, a client write to replicated state, a start phase that does not finish), and their level from `mint.config` is applied in debug builds: `allow` is silent, `warn` prints `[MINT21xx] message`, `deny` raises it. See "Runtime lints" in [docs/LANGUAGE.md](docs/LANGUAGE.md).

In a debug build, an error raised in a callback that Mint runs (a frame handler, a start phase, a System's startup or shutdown, a `@remote` handler, a bound view) is printed as a report with a `MINT2xxx` code, the `.mint` line, the VM's message and the possible causes Mint can see in that method; see "Errors at run time" in [docs/LANGUAGE.md](docs/LANGUAGE.md). A release build prints the plain message as before.

## Editor support

**Zed.** The extension in [zed](zed) gives `.mint` files highlighting, an outline, brackets and indentation, and connects Zed to `mint lsp` for diagnostics, hover and go-to-definition. Install it as a dev extension; [docs/ZED.md](docs/ZED.md) has the steps, the limits and what has and has not been verified (it has been run in Zed 1.29.3 on Linux; other versions and systems have not).

**Any other editor** with a language client can use `mint lsp` directly; see [docs/LSP.md](docs/LSP.md).

### VS Code extension (legacy)

The VS Code extension is legacy: it still builds and its tests still run, but new editor work goes into `mint lsp` and the Zed extension. It lives in [extension](extension) and provides highlighting, snippets, compiler diagnostics, schema-driven completion, semantic field colors, go-to-definition and Roblox stack mapping.

```sh
cd extension
npm ci
npm test
npm run package          # writes mint-language-0.1.0.vsix
```

Install the `.vsix` with **Extensions: Install from VSIX**, then set `mint.executablePath` and `mint.rojoPath` if the tools are not on your `PATH`. The extension recommends but does not require the Luau extension (`JohnnyMorganz.luau-lsp`); [extension/README.md](extension/README.md) explains exactly what changes with and without it, and how to report a colouring problem.

## Configuration you may want

Four keys deserve a decision rather than a default. All are documented in [LANGUAGE.md](docs/LANGUAGE.md#configuration-and-diagnostics) and reasoned about in [DECISIONS.md](docs/DECISIONS.md).

| Key | Default | What it does |
|---|---|---|
| `useReadModifier` | `false` | Emits Luau's `read` property modifier. **Leave it off:** Studio's analyzer rejects `read` with `read keyword is illegal here` (S01, D048). Only `luau-lsp`'s new solver accepts it. |
| `nativeScheduler` | `false` | Emits `--!native` on the generated `Scheduler` module only. Studio measured ~17–26% faster release dispatch and ~13% in debug, at the cost of per-platform native compile time (D051). Turn it on when profiling says scheduler dispatch is hot. |
| `clientWaitForChild` | `false` | Makes client requires use `:WaitForChild` chains. Off is the Studio-verified default because the analyzer cannot resolve those chains statically (D008). Turn it on when replication safety matters more. |
| `registry` | `eager` | `eager` requires all classes at startup; `lazy` requires on first `__index`. |

`mode`, `defaultSide`, `bootstrap`, `tagsStrict`, `tags`, `startupWarnSeconds`, `analyzer`, `definitions`, `typeStrict`, `plugins` and `allowFakeVendor` are covered in the language reference.

## Pinned tool versions

| Tool | Version | Why this one |
|---|---|---|
| Rust | 1.99.1 | Edition 2024; pinned in `rust-toolchain.toml` |
| luau-lsp | 1.70.1 | Matches the analyzer Studio ships closely enough to trust `mint check` |
| Lune | 0.11.1 | Runs the headless example and runtime harnesses |
| Rojo | 7.7.1 | Builds and serves the example projects |

`scripts/setup-tools.sh` installs exactly these into `tools/` and prints what it got. The sandbox fallbacks (Rust 1.97.0, Lune 0.10.5, Rojo 7.7.0) are documented in [DECISIONS.md](docs/DECISIONS.md) and the owner's pinned-version run is the one open item in [STUDIO_TODO.md](docs/STUDIO_TODO.md).

## Documentation

| Document | Contents |
|---|---|
| [GETTING_STARTED.md](docs/GETTING_STARTED.md) | Build from source, run the examples, create a project |
| [LANGUAGE.md](docs/LANGUAGE.md) | The full language and configuration reference |
| [REPLICATION.md](docs/REPLICATION.md) | `@remote`: the design, the IR and the security checklist |
| [ERRORS.md](docs/ERRORS.md) | Diagnostic codes and how to fix them |
| [LSP.md](docs/LSP.md) | `mint lsp`, the language server: how to run it, what it answers, its limits |
| [ZED.md](docs/ZED.md) | The Zed extension: install, settings, limits, and the checklist for a run in Zed with the results of the first one |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) | How the compiler, runtime and editor fit together |
| [DECISIONS.md](docs/DECISIONS.md) | Why each non-obvious choice was made, and how to reverse it |
| [PROGRESS.md](docs/PROGRESS.md) | Milestone history and verification results |
| [STUDIO_TODO.md](docs/STUDIO_TODO.md) | Studio/VS Code verification queue and its results |

Runnable projects: [examples/basic](examples/basic), [examples/combat](examples/combat) and [examples/shop](examples/shop), which is a two-class networked game built on `@remote`.

[examples/explain](examples/explain) is not a game. It is the Studio probe place for the run-time reports of debug builds; one of its classes fails on purpose, so `mint check` reports one error there.

## Repository layout

```
crates/mint-cli      the mint binary: build, watch, check, schema, map, explain, init, doctor
crates/mint-core     parser, skeleton, codegen, plugins, project index, runtime assets
data/                generated Roblox data (services, sides, instance classes, keywords)
examples/            runnable projects used by the test suite
extension/           VS Code extension (TypeScript), legacy
zed/                 Zed extension: manifest, language configuration, queries, Rust glue
tree-sitter-mint/    Tree-sitter grammar for Mint, used by the Zed extension
vendor/              unmodified Trove 1.8.0 and SignalPlus 3.7.2 sources
scripts/             setup, verification and data-generation scripts
```

## License

MIT — see [LICENSE](LICENSE). Vendored third-party code keeps its own license; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
