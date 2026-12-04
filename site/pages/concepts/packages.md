# Packages

A package is a Luau module that a `.mint` class uses, whose source lives outside your `src/` tree. In Mint, packages come from a **package manager** (today: [Wally](https://github.com/UpliftGames/wally)) or **by hand**, and both kinds are recorded in one file: `mint-packages.json`. This page explains the model. The two how-to guides are [use packages with Wally](../guide/packages-with-wally) and [a package that does not come from a manager](../guide/packages-by-hand); the file format and the error codes are in the [packages reference](../reference/packages).

::: warning
**`wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/`.** Anything inside them, including files put there by hand, is removed immediately and cannot be recovered. Put hand-made packages in `ManualPackages/` (or another folder Wally does not own). Mint warns via `MINT1608` and scans those three folders on disk by top-level entry name and type in `mint packages sync`, `mint packages`, and `mint doctor`, but Mint cannot stop the user from running `wally install` themselves.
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
| `mint doctor` | `wally.toml`, the mapping file, and top-level Wally folders (warnings only) | nothing | never |
| `mint setup` | nothing of yours | nothing | never |
| `mint packages` | `wally.toml`, the mapping file, and top-level Wally folders (warnings only) | nothing | never |
| `mint packages sync` | `wally.toml`, the mapping file, and top-level Wally folders | the mapping file (atomically), and with your yes the Rojo project | **yes, every time before writing `mint-packages.json`** — unless `--check`, `--no-install`, no `wally.toml`, no `wally` on `PATH`, or the [data-loss scan](../reference/packages#the-data-loss-guard-mint-packages-sync) says no |
| `mint packages sync --check` | `wally.toml`, the mapping file, and top-level Wally folders | nothing | never (`--check` is read-only in every sense) |

When `wally` is missing from `PATH`, cannot start, or exits non-zero, `mint packages sync` prints a warning with the command, working directory, lookup or executable used, `PATH` searched, Wally's output, a note that failure does not prove Wally is missing, and instructions to run `wally install` yourself — then still writes `mint-packages.json` without changing the exit code.

## Order of operations in `mint packages sync`

1. locate the project root and verify `mint.config`;
2. read `wally.toml` (if absent, skip steps 4 to 7, handle manual entries as usual, and state that there is no `wally.toml` so nothing was installed);
3. read any existing `mint-packages.json` while skipping `MINT1602` missing-link-path checks — if the file cannot be read or is structurally invalid (`MINT1601`, `MINT1603`), stop **before** any scan or install and say sync cannot merge into it and nothing was run or written;
4. non-recursively scan `Packages/`, `ServerPackages/`, and `DevPackages/` by top-level entry name and type only: ignore `_Index/` without entering it, recognise exact-case `<alias>.lua` and `<alias>.luau` matching that realm's `wally.toml` table, never open files or enter subfolders, and label entries declared as `manual` in `mint-packages.json` (`MINT1608`);
5. if unrecognised entries exist, warn grouped by folder (labelled entries first), state that Mint cannot prevent a later manual `wally install`, recommend `ManualPackages/`, and ask `run wally install anyway? [y/N]` at an interactive terminal (default **No**) or skip install non-interactively;
6. run `wally install` in the `wally.toml` directory (skipped under `--check`, `--no-install`, or a No in step 5; warning-only on failure);
7. check whether `<alias>.lua` or `<alias>.luau` exists for each mapped Wally dependency (never looking inside `_Index/`) and list any missing link files in a non-fatal `note:`;
8. merge and atomically write `mint-packages.json` (preserving manual entries, renames, and `$path` edits);
9. offer to write the Rojo mapping for `Packages/` and `ManualPackages/` (at a terminal only; the same gaps `mint check` reports as `MINT0602`);
10. print the summary and exit per D180 (`--check` runs steps 1 to 4 and 7 read-only, never prompts, runs `wally`, or writes files, and exits `1` when behind).

::: warning
**Mint never creates or maps `ServerPackages/` (or `DevPackages/`).** If your project has a server dependency, you must write the Rojo mapping for `ServerPackages` into `default.project.json` by hand. `mint packages` prints the exact read-only snippet, and so does `mint check` when it reports MINT0602. `mint packages sync` still scans `ServerPackages/` and `DevPackages/` for unrecognised entries before running `wally install` and checks `<alias>.lua` / `.luau` link files in `ServerPackages/`. A class on the server can use the package once the Rojo mapping exists; a class on the wrong side cannot.
:::

::: warning
**After `mint packages sync --no-install`, `mint-packages.json` is written before Wally creates the link files on disk.** During that `--no-install` run, Step 7 prints a non-fatal `note:` listing the missing `<alias>.lua` (or `.luau`) link files and reminding you to run `wally install`. Until those link files exist, `mint build` (when a class declares the package), `mint check`, `mint lsp`, and `mint packages` report `MINT1602`. Running a plain `mint packages sync` afterwards (or running `wally install` yourself, with the deletion rules in the first box above) installs the link files cleanly without failing on `MINT1602`.
:::

See also: the [walkthrough with Wally](../guide/packages-with-wally), the [hand-made package walkthrough](../guide/packages-by-hand), the [packages reference](../reference/packages), and the [Rewriter's guide (Route D)](../guide/use-luau-or-packages).
