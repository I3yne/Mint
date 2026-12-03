# Use packages with Wally

From nothing to a class that uses a Wally-managed package, on a project that started as `mint init`. You need [Wally](https://github.com/UpliftGames/wally) (a package manager for Roblox projects) and Mint. Everything in this guide was checked as far as it can be without running Wally here; the two places the guide shows output from a **stand-in** (`wally` that prints a line and writes nothing) are labelled, and `wally install` itself was never run in this sandbox — the owner ran it on their machine (see the [verification status](../project/verification) page).

::: warning
**`wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/`.** Anything inside them, including files put there by hand, is removed immediately and cannot be recovered. Put hand-made packages in `ManualPackages/` instead. Mint warns (MINT1608, and the guard inside `mint packages sync`), but Mint cannot stop the user from running `wally install` themselves.
:::

## 1. Create the project with Wally wired up

```sh
mint init --packages wally my-game
cd my-game
```

What that does (the same run works without flags and answers the question interactively):

- creates the project (as any `mint init`), with `wally.toml` written by `wally init` (Mint runs `wally init` under a 15-second timeout; if it cannot run or does not finish, Mint writes Wally's own placeholder manifest instead — the output says which two keys to edit);
- maps `Packages` in the fresh `default.project.json` automatically, creates `Packages/` with a `.gitkeep`, so the mapped `$path` exists before the first install;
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

The sync:

1. reads `wally.toml` (the strict reader: a manifest it cannot parse stops the sync, prints the problem and writes nothing);
2. writes `mint-packages.json` — here, one `Promise` entry with `source = "wally"`;
3. at a terminal: offers to write the Rojo mapping for the folders the configured project does not map yet (the same gaps `mint check` reports as MINT0602);
4. runs `wally install` **last** — after the mapping exists on disk — so the packages match the manifest;
5. with `--no-install`, skips step 4 entirely (the mapping is still written and the roles are unchanged); `--check` never starts anything.

The output is a real run with the same stand-in `wally` (labels as such):

```text
added Promise
mint-packages.json written (added 1, removed 0).
fake-wally install ran in .../my-game
installing 1 package (stand-in)
```

With the real Wally, step 4 prints Wally's own output, and Wally fetches the packages from the registry (this may take longer). The mapping file then points at the files Wally created — the example below is the layout Wally produces, here with hand-made stand-ins in `examples/packages/` (not from a real install):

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
**After `mint packages sync --no-install`, a later plain `mint packages sync` prints an error-style notice telling you to run `wally install` yourself.** It appears because the mapping file now names `Packages/Promise.lua`, and until Wally ran, that file does not exist. The sync fails with `MINT1602` and its note says to run `wally install` first:

```text
error[MINT1602]: the path 'Packages/Promise.lua' of package 'Promise' does not exist
 --> /path/to/project/mint-packages.json:2:3

error: 1 error reported
note: every problem above is a missing path; if you use Wally, run `wally install` first, then `mint packages sync` again.
```

That output is from a real run of this binary in a scratch project with a stand-in `wally`. This is not an error in the sync and not a broken project: running `wally install` by hand has exactly the same effect as letting the sync do it (and the same deletion rules — see the box above).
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
