# Packages

`mint-packages.json`, the Wally integration and the manual-package flow, spelled out in full. The concept page is [Packages](../concepts/packages); the two walkthroughs are [packages with Wally](../guide/packages-with-wally) and [a package not managed by a manager](../guide/packages-by-hand). Everything on this page was checked against the source (`crates/mint-core/src/packages/`) and, where it shows output, against real runs of this binary — the stand-ins are labelled.

::: warning
**`wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/`.** Anything inside them, including files put there by hand, is removed immediately and cannot be recovered. Put hand-made packages in `ManualPackages/` (or another folder Wally does not own). Mint warns via `MINT1608` and scans those three folders on disk by top-level entry name and type in `mint packages sync`, `mint packages`, and `mint doctor`, but Mint cannot stop the user from running `wally install` themselves.
:::

## The mapping file

One JSON object at the root, one entry per alias. Keys, in canonical order as written:

| Key | Required | Written by | Meaning |
|---|---|---|---|
| `$path` | yes | sync / you | The module to require, relative to the project root. |
| `dev` | no | sync / you | `true` when the entry came from the manager's development dependencies. The sync never produces one (dev dependencies are dropped, with a count printed). |
| `from` | for synced entries | sync | The dependency key in the manager's manifest. The sync recognises a developer-renamed alias by this key. Manual entries have no `from`. |
| `realm` | no (default `shared`) | sync / you | `shared` or `server`. |
| `source` | yes | fixed by the entry's origin | `manual`, or the manager's name (`wally`). |

The reader is strict and rejects the file (nothing is guessed, nothing is repaired): invalid JSON, a duplicate alias, an unknown `$` key, a value of the wrong type, an alias that is not a valid identifier, and — separately, [MINT1602](./errors#MINT1602) — a mapped `$path` that does not exist. The first group is [MINT1601](./errors#MINT1601); an alias equal to a Roblox service name is [MINT1603](./errors#MINT1603), an alias that is a known class name is [MINT1604](./errors#MINT1604). A missing file is not an error; commands print one line and name `mint packages sync`.

The file is written atomically (temp file + rename in the same directory) and re-rendered in canonical form (sorted keys, two-space indent, trailing newline); your values are preserved because they belong to entries.

## `mint packages`

Prints every entry of the mapping file (alias, `$path`, realm, dev flag, origin). Problems the strict reader finds (`MINT1601`, `MINT1602`, `MINT1603`) are printed as diagnostics with exit code `1`. When `wally.toml` is present and parses cleanly, `mint packages` (and `mint doctor`) also runs the non-recursive top-level scan of `Packages/`, `ServerPackages/`, and `DevPackages/` and prints a warning to standard error without prompting if any entry is not recognised as Wally output, keeping `MINT1602` and `MINT1608` intact. It never contacts the network and never runs `wally install`. The exit code is `0` in every other case, including a missing `mint-packages.json`.

## `mint packages sync` {#the-data-loss-guard-mint-packages-sync}

`mint packages sync` installs Wally packages on disk and only ever **adds** (or, with `--remove-stale`, removes stale manager entries) in `mint-packages.json`. In exact ten-step order:

1. **Locate project root and verify `mint.config`.** Stops with exit `2` if not in a Mint project.
2. **Read `wally.toml`.** If absent, skips steps 4 to 7 (no folder scan, no `wally install`, no link-file check), keeps manual entries in `mint-packages.json` untouched, and states that there is no `wally.toml` so nothing was installed. If present and valid, derives the three per-realm alias sets in memory (`[dependencies]` → `Packages`, `[server-dependencies]` → `ServerPackages`, `[dev-dependencies]` → `DevPackages`; empty sets are valid). If invalid (`MINT1607`), stops with exit `1` and writes nothing.
3. **Read existing `mint-packages.json` (if present).** Validates JSON syntax, schema, duplicate keys, identifier rules (`MINT1601`), and Roblox service-name clashes (`MINT1603`) via `Mapping::parse_for_sync`, while skipping `MINT1602` missing-link-path checks (which belong to step 7). If unreadable or invalid, stops **before** any scan or install and reports that sync cannot merge into `mint-packages.json` and nothing was run or written.
4. **Top-level Wally-folder data-loss scan.** Non-recursively lists the top-level entries of `Packages/`, `ServerPackages/`, and `DevPackages/` if they exist on disk, inspecting only entry names and types (never opening files and never entering `_Index/` or any subfolder). Ignores `_Index` (exact case) when it is a folder; recognises `<alias>.lua` and `<alias>.luau` files when `<alias>` matches (exact case) a key in that folder's `wally.toml` table (including `[dev-dependencies]` for `DevPackages`). Lists everything else by folder, entry name, and type (`file`, `folder`, `symlink`, `other`) as `"not recognised as Wally output"`, reusing `MINT1608` detection to label entries `"declared as a manual package in mint-packages.json"`. States that `"not recognised as Wally output"` describes only what Mint recognises from entry names and types without opening files, and that an unrecognised `.lua` or `.luau` file may also be a stale link file from a dependency that was removed from `wally.toml` (or `Packages/.gitkeep` created by `mint init --packages wally`). Never moves, copies, or deletes anything.
5. **Handle scan findings.** When findings exist, prints them grouped by folder (labelled entries first), states that `wally install` deletes and recreates those three folders and that Mint cannot prevent a later manual `wally install`, and recommends `ManualPackages/` (or another non-Wally folder). At an interactive terminal (`stdin` and `stdout` both terminals, without `--check` or `--no-install`), asks `run wally install anyway? [y/N]: ` (default **No**); in a non-interactive session, prints the same warning and skips install. On No or skip, continues directly to step 7 without installing.
6. **Run `wally install`.** Runs `wally install` in the directory containing `wally.toml` every time, unless `--check`, `--no-install`, no `wally.toml`, missing `wally`, or step 5 skipped it (live output, `stdin` null, Ctrl-C shared via process group). If `wally` is missing, cannot start, or exits non-zero, prints a warning with the command, working directory, executable or lookup used, `PATH` searched, Wally's output, a note that failure does not prove Wally is missing, and instructions to run `wally install` yourself — never failing `sync`.
7. **Link-file check.** Checks whether `<alias>.lua` or `<alias>.luau` exists in `Packages/` or `ServerPackages/` for each mapped Wally dependency (never looking inside `_Index/`). Missing link files never fail `sync`; they are listed in a `note:` naming the alias, expected file, folder, and reminding you to run `wally install`. `mint build`, `mint check`, `mint lsp`, and `mint packages` keep reporting `MINT1602`.
8. **Write `mint-packages.json` atomically.** Preserves manual entries, developer renames (matched by `from`), `$path`/`realm`/`dev` edits, and stale entries (unless `--remove-stale` is passed), never overwrites conflicts, and drops `[dev-dependencies]` with a count line. There is no post-write re-read that gates install or fails `sync` on missing link files.
9. **Rojo mapping offer.** At a terminal when there is something to map and no conflict, offers to insert missing `Packages` / `ManualPackages` mappings into the configured Rojo project (`shared` → `ReplicatedStorage`, `server` → `ServerScriptService`, previewed before `[y/N]`, preserving key order and formatting).
10. **Summary and exit code.** Prints the summary and exits per D180 (`--check` runs steps 1 to 4 and 7 read-only, never prompts, runs `wally`, or writes files, may print step 4 warnings, and exits `1` when behind, including when combined with `--no-install`).

::: warning
**Mint never creates or maps `ServerPackages/` (or `DevPackages/`).** If your project has a server dependency, you must write the Rojo mapping for `ServerPackages` into `default.project.json` yourself. `mint packages` prints the read-only snippet, and so does `mint check` when it reports MINT0602. `mint packages sync` still scans `ServerPackages/` and `DevPackages/` in step 4 and checks `<alias>.lua` / `.luau` link files in `ServerPackages/` in step 7. Client packages are not a thing in Wally: dependencies are shared (`Packages/`) or server (`ServerPackages/`); dev dependencies are never synced.
:::

::: warning
**After `mint packages sync --no-install`, `mint-packages.json` is written before Wally creates the link files on disk.** During that `--no-install` run, Step 7 prints a non-fatal `note:` listing the missing `<alias>.lua` (or `.luau`) link files and reminding you to run `wally install`. Until those link files exist, `mint build` (when a class declares the package), `mint check`, `mint lsp`, and `mint packages` report `MINT1602`. Running a plain `mint packages sync` afterwards (or running `wally install` yourself, with the deletion rules in the first box above) installs the link files cleanly without failing on `MINT1602`.
:::

## The codes of the packages family

From the generated error catalog ([Error catalog](./errors) — titles there are the authoritative wording):

| Code | Title |
|---|---|
| [MINT1601](./errors#MINT1601) | Invalid mapping file |
| [MINT1602](./errors#MINT1602) | Mapped path does not exist |
| [MINT1603](./errors#MINT1603) | Package alias is a Roblox service name |
| [MINT1604](./errors#MINT1604) | Package alias is a class name |
| [MINT1605](./errors#MINT1605) | Declared package is not in the mapping file |
| [MINT1606](./errors#MINT1606) | Server-realm package used from client or shared code |
| [MINT1607](./errors#MINT1607) | wally.toml could not be read |
| [MINT1608](./errors#MINT1608) | Manual package points inside a Wally-managed folder |

[MINT0602](./errors#MINT0602) (Invalid Rojo mapping) is the mapping-related code you meet most often when packages are in play: `mint check` reports it when a generated path cannot be mapped unambiguously, including when a realm folder exists on disk but the Rojo project does not map it. When the gap is a Wally realm folder, the note prints the exact member line to add, e.g.:

```text
note: the configured Rojo project does not map the ServerPackages folder on disk; add "ServerPackages": { "$path": "ServerPackages" } under "ServerScriptService" in <project> — Mint does not offer to write it and does not create ServerPackages; add it by hand
```

(the wording is from `note_wally_rojo_gap` in `crates/mint-cli/src/packages.rs`; the `Packages`/`ManualPackages` gaps say instead that `mint packages sync` offers to write it).

The flags, with their generated, exact help text, are in [Command line → mint packages sync](./cli#packages-sync) — that page is generated from the binary's own help and fails the gate on drift.

## Wally's folder ownership

| Folder | Owned by | Written by |
|---|---|---|
| `Packages/` | Wally (shared dependencies) | `wally install` — deleted and recreated every run |
| `ServerPackages/` | Wally (server dependencies) | `wally install` — deleted and recreated every run; never created, mapped or managed by Mint (see the second warning box) |
| `DevPackages/` | Wally (dev dependencies) | `wally install` — never synced by Mint |
| `ManualPackages/` | you | you; Mint maps it on request (`mint packages sync`'s offer) and never writes inside it |

A manual entry whose `$path` points inside a Wally-managed folder is [MINT1608](./errors#MINT1608) at read time (and the guard at install time).

## Source layout on disk after `wally install`

From Wally's installer source (`UpliftGames/wally`, `v0.3.2` / `main` `src/installation.rs`, `src/manifest.rs`, `src/resolution.rs`, read 2026-12-01 and re-verified — real Wally was not run here) and the owner's observations on real `wally install`: `wally install` deletes and recreates `Packages/`, `ServerPackages/`, and `DevPackages/` (note: Wally's `src/resolution.rs` and `minimal.snap` omit creating a realm folder when its dependency table is empty, whereas the owner observed `Packages/` deleted and recreated in practice; Mint's user-facing wording follows the owner's observation). Each populated realm has `_Index/<scope>_<name>@<version>/<name>/` (exact case `_Index`, never entered or inspected by Mint) holding the real package contents, and top-level link files `<alias>.lua` (`[dependencies]` → `Packages`, `[server-dependencies]` → `ServerPackages`, `[dev-dependencies]` → `DevPackages`; Mint also recognises `<alias>.luau`) of the form `return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])`. `wally.lock` is written in the project root, and Wally creates nothing else inside those three folders. The example project's link files under `examples/packages/Packages/` and `ServerPackages/` are hand-made stand-ins in this layout.

## Exit codes

| Invocation | Exit |
|---|---|
| `mint packages` (mapping loads) | `0` |
| `mint packages` (mapping does not load) | `1` |
| `mint packages sync` (succeeded) | `0` |
| `mint packages sync --check` (file behind) | `1` |
| `mint packages sync` (mapping problem or conflict — nothing overwritten) | `1` |
| `mint packages sync` (install failed) | `0` — the failure is a warning; the exit code is unchanged |
