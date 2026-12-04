# Use packages with Wally

From nothing to a class that uses a Wally-managed package, on a project that started as `mint init`. You need [Wally](https://github.com/UpliftGames/wally) (a package manager for Roblox projects) and Mint. Everything in this guide was checked as far as it can be without running real Wally here; the places where the guide shows output from a **stand-in** (fake `wally` script in a temporary `PATH`) are labelled, and real `wally install` was not run here (see the [verification status](../project/verification) page).

::: warning
**`wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/`.** Anything inside them, including files put there by hand, is removed immediately and cannot be recovered. Put hand-made packages in `ManualPackages/` instead. Mint warns via `MINT1608` and scans those three folders on disk by top-level entry name and type in `mint packages sync`, `mint packages`, and `mint doctor`, but Mint cannot stop the user from running `wally install` themselves.
:::

## 1. Create the project with Wally wired up

```sh
mint init --packages wally my-game
cd my-game
```

What that does (the same run works without flags and answers the question interactively):

- creates the project (as any `mint init`), with `wally.toml` written by `wally init` (Mint runs `wally init` under a 15-second timeout; if it cannot run or does not finish, Mint writes Wally's own placeholder manifest instead — the output says which two keys to edit);
- maps `Packages` in the fresh `default.project.json` automatically and creates `Packages/` with a `.gitkeep`, so the mapped `$path` exists before the first install (note: `.gitkeep` is not a Wally link file or `_Index/`, so on the first `mint packages sync` Mint's top-level scan lists `.gitkeep` as not recognised as Wally output and asks `run wally install anyway? [y/N]` at a terminal — answer `y` or remove `Packages/.gitkeep` first);
- asks `Create a ManualPackages folder?` (default **No**) — Wally needs no question for `Packages`;
- never creates or maps `ServerPackages/` or `DevPackages/`.

The output below is a real run of this mint build with a **stand-in** `wally` on `PATH` (labels as such); with the real Wally, `wally init` asks its own questions:

```text
Initialized Mint project in my-game
wally init wrote wally.toml.
default.project.json maps: Packages.
```

`default.project.json` now maps `Packages` under `ReplicatedStorage` and `out/shared` next to it; nothing else changed.

## 2. Add a dependency

There is no `wally add`: Wally has `init`, `install`, `login`, `logout`, `update`, `search`, `package`, `publish` and `manifest-to-json` (from its `src/commands/mod.rs`, read from source). You add a dependency by editing `wally.toml`.

```toml
[package]
name = "myuser/my-game"
version = "0.1.0"
registry = "https://github.com/upliftgames/wally-index"
realm = "shared"

[dependencies]
Promise = "evaera/promise@2.0.1"
```

`evaera/promise` is the Wally README's example dependency. Wally also has `[server-dependencies]` for server-only modules and `[dev-dependencies]` for tooling; the dev ones are never mapped by Mint.

## 3. Install, then sync

```sh
mint packages sync
```

`mint packages sync` runs the install and mapping steps in one command:

1. reads `wally.toml` (the strict reader: a manifest it cannot parse stops the sync, prints the problem, and runs and writes nothing) and checks any existing `mint-packages.json` without failing on missing link paths (`MINT1602`);
2. scans `Packages/`, `ServerPackages/`, and `DevPackages/` by top-level entry name and type only (ignoring `_Index/` without entering it, and recognising `<alias>.lua` and `<alias>.luau` matching `wally.toml`), asking `run wally install anyway? [y/N]` at a terminal (default **No**) or skipping install non-interactively if any unrecognised entry is present;
3. runs `wally install` **before** writing `mint-packages.json` (skipped under `--no-install` and `--check`, or when `wally` is missing), then checks that each mapped `<alias>.lua` or `<alias>.luau` link file exists on disk (never looking inside `_Index/`);
4. writes `mint-packages.json` atomically — here, one `Promise` entry with `source = "wally"`;
5. at a terminal: offers to write the Rojo mapping for the folders the configured project does not map yet (the same gaps `mint check` reports as MINT0602).

The output below is a real run of this binary with a fake `wally` script on `PATH` that creates `Packages/Promise.lua` (real `wally install` was not run here):

```text
installing 1 package (stand-in wally)
added Promise
mint-packages.json written (added 1, removed 0).
```

With the real Wally (not run here), step 3 streams Wally's own output live while Wally fetches packages into `Packages/_Index/` and writes the top-level link file `Packages/Promise.lua`, and step 4 then writes `mint-packages.json` pointing at that link file — the example below is the layout Wally produces, here with hand-made stand-ins in `examples/packages/` (not from a real install):

```json
{
  "Promise": {
    "$path": "Packages/Promise.lua",
    "from": "Promise",
    "realm": "shared",
    "source": "wally"
  }
}
```

::: warning
**With `mint packages sync --no-install`, `mint-packages.json` is written without running `wally install`.** When link files do not exist on disk yet, Step 7 prints a non-fatal `note:` listing them (real run of this binary with a fake `wally` on `PATH` that was not invoked because of `--no-install`):

```text
note: some Wally link files were not found on disk (run `wally install` to create them):
  Promise -> Promise.lua (or Promise.luau) in Packages/
added Promise
mint-packages.json written (added 1, removed 0).
```

Until `Packages/Promise.lua` exists on disk, `mint build` (when a class declares `Promise`), `mint check`, `mint lsp`, and `mint packages` report `MINT1602`. Running a plain `mint packages sync` afterwards (or running `wally install` yourself, with the deletion rules in the box at the top) installs the link files cleanly without failing on `MINT1602`.
:::

The sync also drops dev dependencies without mapping them, with one line saying how many were skipped. Server dependencies are mapped to entries with `realm = "server"`.

## 4. Use the package in a class

Declare it in the header; the name is the alias:

```mint no-check reason="the snippet project has no mint-packages.json; the declaration only resolves in a project that has one"
--!strict
className Loader
package Promise

func Load(): any
    return Promise.resolved(nil)
end
```

The one-name and block forms are both fine; see the [packages concept page](../concepts/packages#declaring-a-package) and the [language reference](../reference/language#headers). In the generated Luau, the package is required by path through your Rojo tree; the generated module for the `Promise` use above requires exactly `Packages/Promise` relative to the tree, not the alias.

A server-realm package can only be declared by a server-side class; a client or shared class that declares it is [MINT1606](../reference/errors#MINT1606).

## 5. Check that everything resolves

```sh
mint check
```

`mint check` type-checks the generated code and verifies every generated `require` against the Rojo sourcemap. With the right tree it passes; with the wrong one it fails, e.g. `Luau.TypeError: Unknown require: game/ReplicatedStorage/Packages/Typo_alias` (exit 1). `mint build` never checks the packages — a build succeeds with a broken mapping file only when the mapping is not used.

## 6. What the mapping does not do

- `wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/` on every run (the box at the top). After any manual edit you make under those folders — those edits are gone on the next install.
- Mint never creates or maps `ServerPackages/`. With a server dependency, write the mapping by hand (or use the snippet from `mint packages` / MINT0602):

```json
"ServerPackages": { "$path": "ServerPackages" }
```

placed under the server's parent in `default.project.json` (`ServerScriptService` in the fresh template).
- Dev dependencies (`[dev-dependencies]`) are never synced; they serve tooling, not the game.
- `Cargo`/`rojo`/other managers: there is one manager-agnostic boundary in the source (`Mint`'s `packages::source`), one manager is wired today — Wally. Other tools that produce a `wally.toml`-compatible layout would work through the same path; none is verified.

The worked example project `examples/packages/` (built by `scripts/check-examples.sh`) shows both sources together — Wally-style entries and a hand-made one — with classes using each on the matching side. Its README notes the fixtures are hand-made and that no real install was run here.

## If `wally` is not found

The sync then does everything except the install and prints one note naming `mint setup`. `mint setup` prints routes to install Wally, compiled from the same tool table the command uses (`crates/mint-cli/src/tools.rs`), never a hand-copied list: Rokit (`rokit init`, then `rokit add wally`, or `rokit add --global wally`; Wally's docs call this the preferred route), pre-built binaries from the [Wally releases page](https://github.com/UpliftGames/wally/releases), or building from source (`cargo install --locked --path .` after cloning; Wally's docs test it with a recent Rust). Those commands were not run in this sandbox; check the [verification status](../project/verification) before trusting any of them on a machine we have not seen.
