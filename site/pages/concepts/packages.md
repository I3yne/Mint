# Packages

A package is a Luau module that a `.mint` class uses, whose source lives outside your `src/` tree. In Mint, packages come from a **package manager** (today: [Wally](https://github.com/UpliftGames/wally)) or **by hand**, and both kinds are recorded in one file: `mint-packages.json`. This page explains the model. The two how-to guides are [use packages with Wally](../guide/packages-with-wally) and [a package that does not come from a manager](../guide/packages-by-hand); the file format and the error codes are in the [packages reference](../reference/packages).

::: warning
**`wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/`.** Anything inside them, including files put there by hand, is removed immediately and cannot be recovered. Put hand-made packages in `ManualPackages/` (or another folder Wally does not own). Mint warns (MINT1608, and the guard in `mint packages sync`), but Mint cannot stop the user from running `wally install` themselves.
:::

## Declaring a package

A `.mint` class names the packages it uses with a `package` header, either one per line or in a block. Names in the header must be declared in `mint-packages.json`; otherwise the build stops with an unknown-package error.

```mint no-check reason="the snippet project has no mint-packages.json; the declaration only resolves in a project that has one (see examples/packages)"
package Greeter
```

and the block form (one name per line, a trailing comma is allowed, comments are allowed, an empty block declares nothing):

```mint no-check reason="the snippet project has no mint-packages.json, so a declared package would not resolve"
package {
    Greeter,
    -- a comment is fine here
    Promise,
}
```

The one-name form takes exactly one name. The name is the alias the package is known by in the file: the mapping file can map one name in `.mint` code (`alias`) to another name in the manager's manifest (`from`) and to a different path.

## How a package reaches the compiled code

Mint does not bundle the package into your output. The generated Luau requires the package by path, through the Rojo tree you configured. For the example project under `examples/packages/`, the compiled module contains, verbatim:

```luau generated-file=examples/packages:shared/common/GreetUser.luau lines=4-5
local Greeter = require(script.Parent.Parent.Parent.Lib.Greeter);
local Promise = require(script.Parent.Parent.Parent.Packages.Promise);
```

That line is produced from `mint-packages.json` (the `$path` is mapped to its place in the Rojo project file) — Mint never evaluates the package, and `mint build` succeeds whether or not the package exists on disk. `mint check` is what proves the path resolves: it checks the generated requires against the Rojo sourcemap. With a wrong alias it fails with `Luau.TypeError: Unknown require` (exit 1); with the right one it passes.

## `mint-packages.json`

One JSON object at the root, one entry per alias. Mint writes the file (`mint packages sync`), you may edit it, and every edit is kept: the sync never overwrites an entry you changed by hand (rename, `$path`, `realm`, `dev`). A missing file is not an error; commands say so and name `mint packages sync`.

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

| Key | Meaning | Who writes it |
|---|---|---|
| `$path` | The module to require, relative to the project root. | The sync (from the manager's layout); you may edit it |
| `source` | `"manual"` for a package you keep by hand, or the name of the manager (`"wally"`). | Fixed by how the entry was made; you may edit it |
| `from` | The dependency key in the manager's manifest. Lets the sync recognise a renamed alias. | The sync; absent for manual entries; you may edit it |
| `realm` | `"shared"` (default) or `"server"`. A `server` package may only be used by a server-side class; the compiler rejects a client or shared class that declares it ([MINT1606](../reference/errors#MINT1606)). | The sync (from the manifest's realm tables); you may edit it |
| `dev` | Marks an entry from the manager's development dependencies. Mint never syncs dev dependencies (D194), so this never appears from a sync. | Nobody, in this version |

The file is strict: invalid JSON, a duplicate alias, an unknown key, a wrong type, an alias that is not a valid identifier, or a `$path` that does not exist are all located errors ([MINT1601](../reference/errors#MINT1601)–[MINT1607](../reference/errors#MINT1607); a missing path is [MINT1602](../reference/errors#MINT1602)). Nothing is guessed and no entry is silently repaired.

Which folder is a package in?

| Folder | Owned by | Written by |
|---|---|---|
| `Packages/` | Wally (shared dependencies) | `wally install` — deleted and recreated every run |
| `ServerPackages/` | Wally (server dependencies) | `wally install` — never created, mapped or managed by Mint |
| `DevPackages/` | Wally (dev dependencies) | `wally install` — never synced by Mint |
| `ManualPackages/` | you | you; Mint maps it on request and never writes inside it |

## Realms

Wally dependencies are `[dependencies]` (shared — they exist on both sides) or `[server-dependencies]` (server-only). Mint carries the realm into the mapping file (`realm`), and the compiler enforces it: a class on the wrong side that declares a server package is an error, not a warning. Dev dependencies are dropped at the sync, with one line saying how many were skipped.

## What the tools do, and when

| Command | Reads | Writes | Runs `wally install`? |
|---|---|---|---|
| `mint build` | the mapping file | nothing package-related | never |
| `mint check` | the mapping file | nothing | never |
| `mint lsp` | the mapping file | nothing | never |
| `mint doctor` | the mapping file (one line) | nothing | never |
| `mint setup` | nothing of yours | nothing | never |
| `mint packages` | the mapping file | nothing | never |
| `mint packages sync` | the mapping file and `wally.toml` | the mapping file (atomically), and with your yes the Rojo project | **yes, last, after a successful sync** — unless `--check`, `--no-install`, or the [data-loss guard](../reference/packages#the-data-loss-guard-mint-packages-sync) refuses |
| `mint packages sync --check` | the mapping file and `wally.toml` | nothing | never (`--check` is read-only in every sense) |

When `wally` is missing from `PATH` (or does not answer `--version`), the sync still does everything except the install, and prints one note naming `mint setup` — a missing tool is never an error for the sync.

## Order of operations in `mint packages sync`

1. read `wally.toml` and the mapping file; print every problem and stop on any failure;
2. compute what the manager wants; report dev dependencies (not mapped);
3. write `mint-packages.json` (atomically; your edits are kept);
4. offer to write the Rojo mapping for `Packages/` and `ManualPackages/` (at a terminal only; the same gaps `mint check` reports as MINT0602);
5. run `wally install` **last** — after the mapping exists on disk — unless `--check`, `--no-install`, no terminal for the question of step 4's successor guard, or no working `wally`.

::: warning
**Mint never creates or maps `ServerPackages/` (or `DevPackages/`).** If your project has a server dependency, you must write the Rojo mapping for `ServerPackages` into `default.project.json` by hand. `mint packages` prints the exact read-only snippet, and so does `mint check` when it reports MINT0602. A class on the server can use the package once the mapping exists; a class on the wrong side cannot.
:::

::: warning
**After `mint packages sync --no-install`, a later plain `mint packages sync` prints an error-style notice telling you to run `wally install` yourself.** It appears because the mapping file now names `Packages/Promise.lua`, and on a fresh project that file does not exist yet — the sync fails with `MINT1602` and its note says to run `wally install` first. This is not an error in the sync and it does not mean your project is broken. Running `wally install` by hand has exactly the same effect as letting the sync do it (with the deletion rules above); from then on the entries resolve and the notice is gone.
:::

See also: the [walkthrough with Wally](../guide/packages-with-wally), the [hand-made package walkthrough](../guide/packages-by-hand), the [packages reference](../reference/packages), and the [Rewriter's guide (Route D)](../guide/use-luau-or-packages).
