# Package fixtures (Round 13, hand-made)

Both projects in this directory are **hand-made fixtures, written from the
documentation and source of the tools they imitate**. Nothing here was
installed, downloaded or produced by Wally, Rojo or any package manager.
They exist so the package work (Round 13) can be tested without network
access to the Wally registry.

## `wally-project/` — a Wally-style install layout

Modelled on what `wally install` writes, read from the source of
`UpliftGames/wally` (ref `main`, fetched 2026-11-30):

- `wally.toml` — the manifest format from the Wally README ("Manifest
  Format", fetched 2026-11-30) and `src/manifest.rs`. `[dependencies]`,
  `[server-dependencies]`, `[dev-dependencies]` map to the shared, server and
  dev realms. `example/fastspawn` and `example/testhelper` are **fictional**
  packages invented for this fixture; `evaera/promise` is the README's own
  example. The `[package]` table names the fixture itself.
- `wally.lock` — the `[[package]]` stanza layout from the README ("Lockfile
  Format"). **The checksums are placeholders (all zeros); this file was not
  produced by a real `wally install`.**
- `Packages/Promise.lua`, `ServerPackages/FastSpawn.lua`,
  `DevPackages/TestHelper.lua` — the link/shim files at the root of each
  realm folder, in the shape `installation.rs` writes for a root-to-package
  dependency in the same index: `return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])`.
- `Packages/_Index/evaera_promise@2.0.1/promise/init.luau` and the two other
  `_Index/` trees — the unpacked package contents. The package sources are
  **fictional stand-ins**, not the real packages.
- `mint-packages.json` — the mapping file Mint's `mint packages sync` would
  write after `wally install` (sorted keys, `source`, `from`, `realm`, and
  the `dev` flag for `[dev-dependencies]`; see `docs/PACKAGES_SPIKE.md` and
  D183). It is committed on purpose: the file is meant to be committed.
- `default.project.json` — maps `ReplicatedStorage.Packages` and
  `ServerScriptService.ServerPackages` to the realm folders, and
  `out/shared|server|client` to the three code roots. `DevPackages/` is
  deliberately **not** mapped into the game tree. Mint never edits this
  file; the mapping is the developer's edit.

## `manual-project/` — a hand-installed package

A package that did not come from a package manager, added to the mapping
file by hand:

- `lib/Greeter.luau` — the "package" module (hand-made).
- `mint-packages.json` — one entry with `source = "manual"` and no `from`
  (there is no manager to trace it to). No realm key: the default is
  `shared`.
- `default.project.json` — maps `ReplicatedStorage.Lib` to `lib/`.

## Not verified

- Nothing in either fixture was executed by Wally; no version of Wally was
  run at any point (the release binary and the registry API were
  unreachable from the sandbox — see `docs/PACKAGES_SPIKE.md` P1.3).
- The `wally.lock` checksums are placeholders.
- The fictional packages (`fastspawn`, `testhelper`) do not exist on any
  registry.
