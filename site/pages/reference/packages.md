# Packages

`mint-packages.json`, the Wally integration and the manual-package flow, spelled out in full. The concept page is [Packages](../concepts/packages); the two walkthroughs are [packages with Wally](../guide/packages-with-wally) and [a package not managed by a manager](../guide/packages-by-hand). Everything on this page was checked against the source (`crates/mint-core/src/packages/`) and, where it shows output, against real runs of this binary — the stand-ins are labelled.

::: warning
**`wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/`.** Anything inside them, including files put there by hand, is removed immediately and cannot be recovered. Put hand-made packages in `ManualPackages/` (or another folder Wally does not own). Mint warns (MINT1608, and the guard in `mint packages sync`), but Mint cannot stop the user from running `wally install` themselves.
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

Prints every entry of the mapping file (alias, `$path`, realm, dev flag, origin). Problems the reader finds are printed as diagnostics with exit code `1`. The output reads only the mapping file — nothing about the manifest, nothing about the network. The exit code is `0` in every other case, including a missing file.

## `mint packages sync` {#the-data-loss-guard-mint-packages-sync}

Sync only ever **adds**. In order:

1. read the manifest and the mapping file; print every problem; stop on any failure (nothing is written);
2. compute what the manager wants, with the realm from the manifest's tables;
3. add entries for dependencies the file lacks — reporting dev dependencies everywhere and never mapping them;
4. keep everything else: your edits (`$path`, realm, dev flag), renamed aliases (recognised by `from`), manual entries (never touched), stale entries (reported, kept — removed only with `--remove-stale`), and a conflict where a manager wants an alias the file already maps (reported, never an overwrite);
5. write the file atomically;
6. at a terminal, offer to write the Rojo mapping for the realm folders the configured project does not map (the same gaps `mint check` reports as MINT0602) — `shared` → `ReplicatedStorage`, `server` → `ServerScriptService`, and deliberately no client choice; only a yes changes the file, and the members are inserted into the existing text (key order and formatting preserved);
7. run `wally install` **last** — after the mapping is on disk — so the packages on disk match the manifest.

`--check` is read-only in every sense: it prints what it would do, writes nothing, never runs the install, and exits `1` when the file is behind the manifest (for CI). `--no-install` writes the mapping but never runs the install. Without a `wally.toml` there is nothing to sync (the command says so); without a working `wally` the sync does everything except the install and prints one note naming `mint setup`.

The data-loss guard runs inside the install step: when the mapping file holds a manual entry inside `Packages/`, `ServerPackages/` or `DevPackages/`, a plain sync at a terminal asks before running `wally install` (default **No**; only `y`/`yes` proceeds), and in any non-terminal situation it prints a warning and skips the install. `--no-install` and `--check` bypass the guard entirely (nothing is installed). The guard never changes an exit code.

::: warning
**Mint never creates or maps `ServerPackages/` (or `DevPackages/`).** If your project has a server dependency, you must write the Rojo mapping for `ServerPackages` into `default.project.json` yourself. `mint packages` prints the read-only snippet, and so does `mint check` when it reports MINT0602. Client packages are not a thing in Wally: dependencies are shared (`Packages/`) or server (`ServerPackages/`); dev dependencies are never synced.
:::

::: warning
**After `mint packages sync --no-install`, a later plain `mint packages sync` prints an error-style notice telling you to run `wally install` yourself.** It appears because the mapping file now names `Packages/Promise.lua`, and on a fresh project that file does not exist yet — the sync fails with `MINT1602` and its note says to run `wally install` first. This is not an error in the sync and it does not mean your project is broken. Running `wally install` by hand has exactly the same effect as letting the sync do it (with the deletion rules above); from then on the entries resolve and the notice is gone.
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

From Wally's installer source (`UpliftGames/wally`, `src/installation.rs`, read 2026-12-01 — Wally was never run in this sandbox): each realm has `_Index/<scope>_<name>@<version>/<name>/` with the package contents; the realm roots hold proxies named after the dependency key, `.lua` files (not `.luau`) of the form `return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])`. The example project's link files under `examples/packages/Packages/` and `ServerPackages/` are hand-made stand-ins in exactly this layout.

## Exit codes

| Invocation | Exit |
|---|---|
| `mint packages` (mapping loads) | `0` |
| `mint packages` (mapping does not load) | `1` |
| `mint packages sync` (succeeded) | `0` |
| `mint packages sync --check` (file behind) | `1` |
| `mint packages sync` (mapping problem or conflict — nothing overwritten) | `1` |
| `mint packages sync` (install failed) | `0` — the failure is a warning; the exit code is unchanged |
