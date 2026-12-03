# Packages Mint project

This small project demonstrates how a `.mint` class uses packages from
`mint-packages.json`. Two sources are shown together, the way a real
project has them:

- **Wally-style install** — `Packages/` and `ServerPackages/` with link
  files and unpacked `_Index/` trees, in the layout `wally install` writes
  (UpliftGames/wally, ref main, `src/installation.rs`), plus the
  `wally.toml` / `wally.lock` the mapping file mirrors. The fictional
  `example/fastspawn` package does not exist on any registry;
  `evaera/promise` is the Wally README's own example dependency. The link
  files and package bodies are **hand-made stand-ins, not the real
  packages**, and nothing here was installed or run by Wally; `wally
  install` itself deletes and recreates `Packages/`, `ServerPackages/` and
  `DevPackages/` on every run, so editing files under those folders by
  hand is lost on the next install — the hand-made package below lives in
  `lib/` instead.
- **A hand-installed package** — `lib/Greeter.luau`, declared in
  `mint-packages.json` with `source = "manual"` (no manager to trace it to).

`mint-packages.json` is committed on purpose: it is Mint's file, edited by
you, and `mint packages sync` writes or updates entries in it without
overwriting edits you made (rename, `$path`, `realm`, `dev`).

The classes:

- `src/common/ManualUser.mint` — `package Greeter` (one-name form), uses the
  hand-installed package.
- `src/common/GreetUser.mint` — `package { Greeter, Promise }` (block form,
  one name per line, trailing comma allowed), uses both the hand-installed
  and the Wally-style package.
- `src/server/FastUser.mint` — `package FastSpawn`, a server-realm package
  only a server class may use (the compiler rejects a client or shared
  class that declares it, MINT1606).
- `src/client/ClientUser.mint` — `package Promise` from client code.

From the repository root, `scripts/check-examples.sh` builds the project in
both modes, checks it with luau-lsp (with the Rojo sourcemap, so the
generated requires resolve through the game tree), builds its Rojo project,
and runs `run.luau` with Lune. Note what Lune does and does not exercise:
the Lune-target build emits path-relative requires, so the manual package
runs fine; the Wally link files use DataModel paths
(`script.Parent._Index[...]`), which Lune cannot execute, so `run.luau`
calls the manual-package class only. The Wally-backed classes are verified
by `mint check` and luau-lsp through the sourcemap, not by execution. The
config points at the repository's tool and Roblox-definition snapshots;
change those paths when copying the project elsewhere.

## ServerPackages is mapped by hand on purpose

Mint never creates or maps `ServerPackages/`; the Rojo project file here maps
it by hand into `ServerScriptService`, exactly what the docs tell you to do
when your project has server dependencies. `mint packages` prints the same
read-only snippet, and `mint check` reports the gap as MINT0602 when the
mapping is missing.
