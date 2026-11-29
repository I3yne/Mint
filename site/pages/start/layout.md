# Project layout and builds

What is in a Mint project, what a build writes, and how to rebuild without thinking about it.

## The project directory

```text
my-game/
  mint.config             settings
  default.project.json    the Rojo project
  src/                    your .mint files (and .luau files, copied as they are)
  out/                    written by mint build; do not edit
    shared/               goes to ReplicatedStorage
    server/               goes to ServerScriptService
    client/               goes to StarterPlayerScripts
  definitions/            Roblox type definitions for luau-lsp
  .mint/                  Mint's cache: source maps, schemas, manifest
```

- **`src/`** can have any sub-directories. Where a file lies does not decide its side; `@server` and `@client` in the file do. The sub-directories are kept in the output: `src/enemies/Slime.mint` with `@server` becomes `out/server/enemies/Slime.luau`.
- **`out/`** is rebuilt from `src/`. Anything you change there is lost at the next build. `mint init` puts it into `.gitignore`, except `out/.luaurc`. That file is yours: a build never changes one that exists. When it is missing and `mint.config` says `typeStrict = true`, as the config of a new project does, a build writes it again and says so in a `note:` line.
- **`.mint/`** is a cache. Deleting it costs one full build.

All of these names can be changed in [`mint.config`](../reference/config).

## What a build writes

| In `out/` | What it is |
|---|---|
| `<side>/<Class>.luau` | one module per class |
| `<side>/Classes.luau` | the registry of the classes of that side |
| `server/MintBootstrap.server.luau`, `client/MintBootstrap.client.luau` | the scripts that load the classes and run the [start-up sequence](../concepts/lifecycle) |
| `shared/Mint/` | the runtime modules this project uses; under `vendor/`, the vendored libraries it needs, each with its license file |
| `shared/MintBuildInfo.luau` | whether this output is a debug or a release build |
| `shared/<Class>Remotes.luau`, `<side>/MintRemotes.luau` | only with `@remote` or `@replicated`: the facades and their loader |

A build that finds an error writes nothing: `out/` keeps the last good build.

## Rebuilding

```sh
mint build            # once
mint build --watch    # stay running, rebuild when a file under src/ changes
```

Builds are incremental: a file that did not change, and whose dependencies did not change, is taken from the cache.

`--watch` has been used on Linux. On Windows it has not been verified; if a change seems to be missed there, stop it and run `mint build`.

## Debug and release

```sh
mint build --mode debug
mint build --mode release
```

A new project has `mode = debug` in `mint.config`; `--mode` overrides it for one build. A **debug** build checks more while the game runs and explains errors: see [Debugging](../guide/debugging). A **release** build has none of that and is what you publish.

The two are different outputs in the same `out/` directory. Whatever you built last is what Rojo syncs. If Studio seems to run the wrong mode, build again and look at `out/shared/MintBuildInfo.luau`.

## Checking

```sh
mint check                    # build, then luau-lsp on the result
mint check --deny-warnings    # for CI: a warning in your code fails
mint build --deny-warnings    # the same for Mint's warnings, without luau-lsp
mint lints                    # which lints are on, and at which level
```

See [Strictness and lints](../guide/lints).

## Version control

Commit `mint.config`, `default.project.json`, `src/` and `definitions/`. Do not commit `.mint/` or the contents of `out/`, apart from `out/.luaurc`; the `.gitignore` of a new project already says so. Whoever clones the project runs `mint build`.
