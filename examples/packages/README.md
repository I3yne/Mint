# Packages Mint project

This small project demonstrates how a `.mint` class uses packages from
`mint-packages.json` (see `docs/MINT_ROUND13_PLAN.md`; the mapping file and
the `package` keyword are Round 13). Two sources are shown together, the way
a real project has them:

- **Wally-style install** — `Packages/` and `ServerPackages/` with link
  files and unpacked `_Index/` trees, exactly the layout `wally install`
  writes (UpliftGames/wally, ref main, `src/installation.rs`), plus the
  `wally.toml` / `wally.lock` the mapping file mirrors. The fictional
  `example/fastspawn` package does not exist on any registry;
  `evaera/promise` is the Wally README's own example dependency. The link
  files and package bodies are **hand-made stand-ins, not the real
  packages**, and nothing here was installed or run by Wally. `wally install`
  is what writes these files in a real project; Mint never writes or runs it.
- **A hand-installed package** — `lib/Greeter.luau`, declared in
  `mint-packages.json` with `source = "manual"` (no manager to trace it to).

`mint-packages.json` is committed on purpose: it is Mint's file, edited by
you, and `mint packages sync` (Round 13, M4) writes entries into it without
overwriting edits. Until M4 lands, treat it as hand-maintained.

The classes:

- `src/common/ManualUser.mint` — `package Greeter` (one-name form), uses the
  hand-installed package.
- `src/common/GreetUser.mint` — `package { Greeter, Promise }` (block form,
  one name per line, trailing comma allowed), uses both the hand-installed
  and the Wally-style package.
- `src/server/FastUser.mint` — `package FastSpawn`, a server-realm package
  only a server class may use (the compiler rejects a client or shared
  class that declares it).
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
