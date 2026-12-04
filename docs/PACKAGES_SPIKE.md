# Packages spike (Round 13, M0)

Answers to the questions in `docs/MINT_ROUND13_PLAN.md` §2 and §4 (M0), from source and from
runs on this branch (`arena/4281b7ae-mint`). Every claim below is backed either by a source
reference (file path, and for Wally the ref `main` of `UpliftGames/wally`, fetched
2026-11-30 via the GitHub API or `fetch_page`) or by a run in a `mktemp`-style scratch
project built with a `mint` compiled from this branch. Where a run and a source disagree,
the run wins. Wally facts that could not be executed are labelled **not run**.

Toolchain for the runs: the repository's own `tools/` tree (luau-lsp 1.70.1, Rojo 7.7.0,
lune 0.10.5) produced by `scripts/setup-tools.sh`. `mint build` does **not** run the
analyzer; `mint check` does (with the Rojo sourcemap); both re-verified this spike.
Lint note carried over from `docs/PLUGIN_SPIKE.md`: `mint check` exits 1 on analyzer
errors and 0 when clean.

Scratch projects lived in `/tmp/r13-p2/` (`demo/`, `demo-pkgs/`); nothing in this
repository was experimented on. The sandbox cannot reach `api.wally.run` (TLS reset,
see P1) and cannot download the Wally release binary (see P1), so **nothing about a real
Wally install was executed**; the install layout below is read from Wally's source and
from its README, and the Wally route stays labelled hand-built and unverified until the
owner runs it (plan §6).

## P1. Wally: manifest, install layout, realms, aliases, registry

### P1.1 The format of `wally.toml`

Source: `UpliftGames/wally` `src/manifest.rs` (ref `main`, fetched 2026-11-30), the Wally
README (fetched same day), and `src/commands/init.rs`.

- Manifest file name is a constant: `MANIFEST_FILE_NAME = "wally.toml"`. Loaded
  strictly: a parse error is `failed to parse manifest at path <path>` (source).
- `[package]` (all required unless marked optional): `name` — `SCOPE/NAME`
  (lowercase letters, numbers, dashes); `version` — semver; `registry` — the URL of the
  index, required; `realm` — `shared` or `server` (the `Realm` enum in source also has
  `Dev`, but `Package.realm` is documented as `shared`/`server`; a dev realm is implied
  by the dependency table, not declared); `description`, `license`, `authors`, `include`,
  `exclude`, `private`, `homepage`, `repository` (optional).
- `[dependencies]`, `[server-dependencies]`, `[dev-dependencies]` (serde kebab-case) —
  keys are **aliases**: the name the project refers to the package by. Values are
  `"SCOPE/NAME@VERSION_REQ"`; version requirements are Cargo-style semver (the README:
  "The default behavior matches Cargo, or npm with the `^` version specifier").
  Example from the README: `Promise = "evaera/promise@2.0.1"`.
- `[place]` with kebab-case keys `shared-packages` and `server-packages` — the dotted
  Roblox path of the installed folders, used to build cross-realm link modules
  (example: `shared-packages = "game.ReplicatedStorage.Packages"`). Only used in the
  root package of a project.
- `wally.lock` (README, "Lockfile Format"): TOML `[[package]]` entries with
  `name = "registry:SCOPE/NAME"` and a `checksum` (registry packages) or `rev`/`commit`
  (git packages). "Critical … ensures that everyone … is getting the exact same
  version." Not read by Mint this round.
- Two naming layers: Wally itself does not rewrite the alias — `Promise` stays `Promise`
  on disk (as `Packages/Promise.lua`) and in `require` paths. Renaming happens only by
  the developer editing the manifest key.

### P1.2 What `wally install` produces on disk

Source: `UpliftGames/wally` `src/commands/install.rs` and `src/installation.rs`
(ref `main`, fetched 2026-11-30). **Not run** (binary unreachable, see P1.5).

Order of operations in `install`:

1. `Manifest::load(project_path)` — missing `wally.toml` is an error.
2. `Lockfile::load(...)` or `Lockfile::from_manifest(...)` when absent.
3. Default registry: `PackageSource::Registry(Registry::from_registry_spec(…registry))`
   (a `TestRegistry` only under `GlobalOptions::test_registry`).
4. `PackageSourceMap::add_fallbacks()` — git "fallback registries" read from the index's
   `config.json` (`fallback_registries`); added as git sources, used if the registry
   itself cannot serve.
5. Resolution prints `Resolving packages...` then `Resolved N dependencies`.
6. `Lockfile::from_resolve(...).save(...)` — "Generated lockfile"; `wally.lock` is
   rewritten on every install.
7. `InstallationContext::clean()` — **deletes** the three realm directories
   (`Packages/`, `ServerPackages/`, `DevPackages/`) entirely, then re-creates what it
   installs. `wally install` is authoritative for those folders; they are not meant to be
   hand-edited or committed (the README does not say this in words; it follows from
   `clean()` — label: source-derived, not run).
8. `install(...)` writes, per realm:
   - `Packages/` (shared), `ServerPackages/` (server), `DevPackages/` (dev), all under
     `--project-path` (default `.`);
   - `<Realm>/_Index/<scope>_<name>@<version>/<name>/` — the package contents,
     unpacked;
   - `<Realm>/<Alias>.lua` — a **link/shim** at the root of the realm folder. Root-to-
     package, same index:
     `return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])`
   - `<Realm>/_Index/<scope>_<name>@<version>/<alias>.lua` — package-to-package, same
     index:
     `return require(script.Parent.Parent["<scope>_<name>@<version>"]["<name>"])`
   - Cross-realm links (server/dev depending on shared, etc.) use the `[place]` paths:
     `return require(game.ReplicatedStorage.Packages._Index["…"]["…"])`, and **fail**
     with "… you must declare where shared packages are placed in the roblox datamodel …
     `[place] shared-packages = …`" when `[place]` is missing.
   - Realm validity: a `dev` dependency may not be depended on by a non-dev dependency
     (bails in `write_root_package_links`/`write_package_links`).
   - Realm of the installed copy = the dependency **table** it came from:
     `[dependencies]` → shared, `[server-dependencies]` → server, `[dev-dependencies]` →
     dev. (`Realm` in `manifest.rs`; `is_dependency_valid`: server may depend on any,
     shared only on shared, dev on any.)

Alias naming: the root link file is named after the **manifest key** (`<Alias>.lua`), so
`Promise = "evaera/promise@2.0.1"` yields `Packages/Promise.lua` regardless of the package
name. The `_Index` folder key uses `<scope>_<name>@<version>` — both names are real file
paths; a name that is a poor file name is rejected at manifest parse time by Wally's
`PackageName` type (source), not by Mint.

### P1.3 The registry and its reachability from here

Source: `UpliftGames/wally` README ("Registries"), `src/package_source/registry.rs`, and
the index `config.json` (fetched 2026-11-30 via `api.github.com`).

- A Wally registry = a **Git repository** containing a package index **plus** an HTTP API
  that serves package contents. The official index is
  `https://github.com/UpliftGames/wally-index` — reachable from this sandbox
  (`git ls-remote` OK, HEAD = `92ec8fe4e05498469d5c3c79e237a71ad83a496e`).
- The index's `config.json` (read by Wally through the GitHub contents API):
  `{ "api": "https://api.wally.run/", "github_oauth_id": "7bd503594a0f9a9f7ed3" }`.
- The API endpoints (README): `GET /v1/package-contents/<scope>/<name>/<version>`
  (ZIP), `GET /v1/package-metadata/<scope>/<name>`, `GET /v1/package-search?query=…`,
  `POST /api/v1/publish`.
- Wally's download path (source `registry.rs`): parse the spec URL; lazily git-fetch the
  index; read `api` from the index `config.json`; then
  `GET {api}/v1/package-contents/<scope>/<name>/<version>` with a `Wally-Version:
  <crate version>` header and, if the user ran `wally login`, `Authorization: Bearer …`
  from an auth store keyed by the API URL. Non-2xx → error with status and body.
  **No checksum or signature verification happens at download time** — integrity comes
  from the lockfile's recorded `checksum` at resolution time (not re-verified per
  download); label: source-derived, not run.
- **Not reachable from this sandbox:** `api.wally.run:443` — connections die with
  `error:0A000126:SSL routines::unexpected eof` (SSL_ERROR_SYSCALL), both by `curl` and
  by `fetch_page`. So no package was downloaded and no publish/resolve was executed.
- **The release binary is also not downloadable here:** `GET
  https://github.com/UpliftGames/wally/releases/download/v0.3.2/wally-v0.3.2-linux.zip`
  fails with the same TLS error against `release-assets.githubusercontent.com`
  (release metadata itself *is* readable via `api.github.com`: latest tag `v0.3.2`,
  assets `wally-v0.3.2-{linux,macos,win64}.zip`). Consequence: every layout fact in
  P1.2 is **source-read, not executed**; the hand-made fixture in M1 must be labelled
  as such.
- GitHub Releases are how the README offers installation, together with
  `rokit add wally` (Rokit, "preferred" per the README) and `cargo install --locked
  --path .` from a clone ("Wally is tested with Rust 1.98.1 or newer"). None of these was
  executed here.

### P1.4 What a Mint `Packages` entry should record (answers §2.2)

Realm exists in Wally and is load-bearing (shared/server/dev per dependency table). The
mapping file therefore may carry an optional `realm` key per entry — same word plugins
use — with `shared` as the default when the source does not give one. For Wally, the
source gives the realm **per dependency table**, not per package, and a package's *own*
realm is not visible from the root manifest at all (it lives in the dependency's own
`wally.toml`, which is not read). The realm Mint records is therefore the realm of the
**dependency edge**: `[dependencies]` → `shared`, `[server-dependencies]` → `server`,
`[dev-dependencies]` → `shared` with a `"dev": true` marker (Wally installs those into
`DevPackages/` — still development tooling, not a Roblox context, so `dev` is a flag,
not a realm; logged in D183).

Path per entry: for Wally, the alias shim relative to the project root —
`Packages/<Alias>.lua` (shared), `ServerPackages/<Alias>.lua` (server) or
`DevPackages/<Alias>.lua` (dev) — because that is the instance the generated `require`
targets; `_Index/…` is Wally's internal layout and is never referenced by Mint.
Rojo maps the folder, not the file (P2). Hand-made (manual) entries may set either
realm or omit the key (default `shared`).

### P1.5 Summary labels

| Fact | Label |
|---|---|
| `wally.toml` tables and alias semantics | verified from source (`manifest.rs`) + README |
| Install layout (`_Index`, realm folders, shim contents) | verified from source (`install.rs`, `installation.rs`); **not run** |
| `wally.lock` format | verified from README; not run |
| Registry index reachable (`wally-index` HEAD) | verified by run (`git ls-remote`) |
| Registry API reachable | **not reachable** (TLS reset) |
| Release binary download | **not possible** (TLS reset) |
| Checksum verification at download | none in source (`registry.rs`) |
| Realms per dependency table | verified from source (`manifest.rs::is_dependency_valid`, `install.rs`) |

## P2. How services work today, and where `Packages` sits in the game tree

### P2.1 Declaration, parsing, codegen (verified by run)

`service Players, RunService` in a class header becomes `header.services` in
`parse_header` (`crates/mint-core/src/parser.rs`): the keyword list at line 169 names
`service`, the line is routed to `parse_name_list` (385–405) which requires strictly
alternating `identifier,` tokens with odd length — **no trailing comma today**; one bad
name fails the whole list with `MINT0101 'service' requires a comma-separated list of
names`. The header parser is line-based (tokens grouped by physical line, lines 60–69),
so a multi-line block form needs cross-line handling that does not exist yet (see §P5).

Codegen (`codegen.rs`): explicit declarations emit on the original header line,
**line-preserving**, e.g. for a class with `service Players, RunService`:

```
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local Warrior = {} :: any; Warrior.__index = Warrior; … local Players = game:GetService("Players"); local RunService = game:GetService("RunService");
```

(run: `/tmp/r13-p2/demo/out/shared/Warrior.luau`). Inferred services used but not
declared get a prologue line instead, also before everything else, e.g.
`local RunService = game:GetService("RunService"); local __mint_Object = …`
(run: `…/out/shared/Infer.luau`). Inference candidates come from `free_references` +
`direct_service_references` + `event_references`, filtered by `sides::is_service`
(`project_loader.rs`); unknown names declared explicitly are `MINT0320` (run:
`service NotAService` → `error[MINT0320]: unknown Roblox service 'NotAService'` with
"possible causes", exit 1); unknown names in inference are silently not services (they
would be unknown-reference errors elsewhere). `data/sides.json` lists 344
"API Service-tagged classes" (snapshot 2026-10-27; only six services' sides verified in
Studio — `NOTES` in `data/sides.json`). `is_service` uses the same 344-key list.

### P2.2 `mint init` lays out the Rojo project **without** any Packages mapping

Source: `crates/mint-cli/src/scaffold.rs` (`const PROJECT`), verified by run
(`mint init demo`). `default.project.json` maps **only**:

```
ReplicatedStorage.MintShared            → out/shared
ServerScriptService.MintServer          → out/server
StarterPlayer.StarterPlayerScripts.MintClient → out/client
```

No `Packages` entry is written. The developer's own Rojo file therefore lacks it on every
existing Mint project; per the plan (§2.7), `mint doctor`/diagnostics may say so as a
`possible` cause and must **not** rewrite the user's `default.project.json`.

### P2.3 Adding a Wally-style mapping works with the stock tools (verified by run)

In a scratch copy of the demo project, `Packages/Promise.lua` (hand-made, layout read from
`installation.rs`) plus `Packages/_Index/evaera_promise@2.0.1/promise/init.lua`, and one
JSON edit adding `"Packages": { "$path": "Packages" }` under `ReplicatedStorage` in
`default.project.json`:

```
$ rojo sourcemap default.project.json   # Rojo 7.7.0
→ exit 0; the map contains
ReplicatedStorage.Packages            (children: Promise → Packages/Promise.lua,
                                       _Index/evaera_promise@2.0.1/promise → …/init.lua)
```

`rojo sourcemap` is exactly what `mint check` and `mint lsp` spawn, so a project that
follows this layout analyses end-to-end with the stock Mint pipeline (verified for the
unmapped case: `mint check` in the demo exits 0). The mapping must be added by the
developer (or a future explicit command) — Mint never rewrites the Rojo file.

### P2.4 Where `Packages` sits, and what the generated `require` should look like

For Rojo, `$path` folders become Folder instances; children become ModuleScripts/Scripts.
A Mint class in `out/shared/` lives at `ReplicatedStorage.MintShared.<Name>`; a manually
mapped `Packages` folder sits at `ReplicatedStorage.Packages`. A generated package require
therefore targets, from shared/server/client code respectively:
`game.ReplicatedStorage.Packages.<Alias>` (shared realm),
`game.ServerScriptService.ServerPackages.<Alias>` or wherever the developer maps it
(server realm — note the two folders have different roots and the developer chooses
both), and the same for dev (not emitted by Mint unless used).
The concrete emission (GetService+index vs WaitForChild), and how cross-root requires are
spelled, is an M3 decision; the constraint from this spike is only that the path must be
derived from **Rojo's own mapping** (Mint already parses `default.project.json` in
`rojo.rs` for exactly this purpose — `RojoMap` locates instance paths; unmapped or
ambiguous roots are `MINT0602` today), never guessed. Direct indexing without WaitForChild
is the Studio-verified default ("direct shared requires did not race in normal Play",
`data/sides.json` notes, S11), consistent with service codegen not waiting on services.

## P3. Parsers available offline: JSON yes, TOML no

### P3.1 What is in the workspace (offline, `Cargo.lock`, vendored tree)

- `serde` 1.0.229 and `serde_json` 1.0.154 — workspace dependencies, already used by
  `mint-core` and `mint-cli` (checked: `crates/*/Cargo.toml`, `Cargo.lock`).
- **No TOML crate** (`toml`, `toml_edit`, `toml_de`, `winnow`, `serde_spanned`: all
  absent from `Cargo.lock` and from `.cargo/vendor/`). The plan anticipated this: the
  Wally manifest must be read by a **strict hand-written reader**, scoped to exactly what
  §2.5 needs: the `[dependencies]`, `[server-dependencies]`, `[dev-dependencies]` tables
  (alias → `"scope/name@req"` strings, both sides trimmed, double-quoted basic strings;
  bare keys; comment lines `# …`; `--`-style comments are **not** TOML comments and must
  error) and the `[package]` `name`/`version`/`registry`/`realm` for the source query
  ("does this project use Wally?"). Everything else in the file — inline tables, arrays of
  tables, multiline strings, dates, escapes beyond `\"` and `\\`, dotted keys — is an
  error naming the line ("this TOML construct is not supported by Mint's reader"), never
  a silent skip. Scope decision: do not read `[place]` in v1 (sync writes no shims and
  needs no game path; cross-realm link generation stays Wally's job). Logged in D183.
- `serde_json` default `Map` is BTree-ordered (sorted keys) — the writer cannot emit
  insertion order without the `preserve_order` feature, which is **not** enabled anywhere
  in the workspace, and enabling it now would widen the vendored tree. Decision for the
  mapping file: **Mint writes sorted keys, 2-space indent, trailing newline; the writer
  cannot preserve the developer's key order, comments (JSON has none), or formatting.**
  What it *can* do — and must — is: atomic write (temp file + rename, same directory),
  stable byte output for a stable input, and never touching a file it cannot fully
  re-render faithfully *in semantics* (it re-renders the whole file; developer edits to
  **values** survive because they belong to entries; comments do not — the file format is
  documented as tool-written, human-editable, comment-free). Entries the developer renamed
  or re-pathed are preserved by the sync algorithm (see the §2.4 table), not by the
  writer.

### P3.2 M3 grammar note that P3 forces

Nothing about JSON/TOML affects the language grammar; the block-form work in P5 is
independent.

## P4. External tools Mint starts, and how they are located

Complete inventory (grep: `Command::new` over `crates/`, non-test code; 2026-11-30):

| Tool | Started by | How located | Why / for which commands |
|---|---|---|---|
| `luau-lsp` (`analyze`) | `mint check` (`check.rs:508`) | `mint.config` `analyzer` key; default `tools/luau-lsp`; absolute or single-component values used as-is (PATH), otherwise relative to the project root (`doctor.rs::analyzer_path`); `mint init` rewrites the default to `luau-lsp` | type analysis of generated Luau |
| `luau-lsp` (`lsp`) | `mint lsp` (`lsp/luau.rs`) | same key, same rule | proxying Mint's compiler output to the editor |
| `rojo` (`sourcemap`) | `mint check` (`check.rs:470`), `mint lsp` (`lsp/luau.rs`) | `mint lsp`: server option `rojo` (default `"rojo"`, set in editor/serverOptions — `lsp/server.rs`); `mint check`: **PATH only** | sourcemap for luau-lsp |
| `luau-lsp --version` | `mint doctor` | as above | version check (expects **1.70.1** — matches `tools/`) |
| `rojo --version` | `mint doctor` | PATH only | version check (expects **7.7.1** — the repo's `tools/` carries **7.7.0**, so `mint doctor` on this machine reports a mismatch; pre-existing, not this round) |
| `fake-luau-lsp` | tests only | — | test double |

No other process is spawned. `build` spawns nothing. Cargo/rustc are **never** started by
a Mint command (only to build Mint itself). `git` is never started. ~~`wally` is **not**
started by anything this round~~ — ~~**superseded 2026-12-03 by the owner's Round 13 design change (item C, D196):** `mint packages sync` runs `wally install` LAST once the sync itself succeeded~~ — **superseded again 2026-11-30 by the owner's post-Round-14 correction (D204):** `mint packages sync` runs a non-recursive top-level scan of `Packages`, `ServerPackages`, and `DevPackages`, runs `wally install` **before** writing `mint-packages.json` (every time except under `--check`, `--no-install`, no `wally.toml`, missing `wally`, or when the data-loss scan says no), checks user-facing `<alias>.lua` / `.luau` link files without entering `_Index/`, and then writes `mint-packages.json` atomically. Everything above this line is the spike's record as written on 2026-12-01. For `mint setup` (M5) this gives:

- **required**: `luau-lsp`, `rojo` (both are on the path of `mint check`/`mint lsp`;
  without them those commands fail; `doctor` already treats them as required).
- **optional**: `rust`/`cargo` (only to build Mint from source), `rokit` (one install
  route for Roblox tooling, per the Wally README; also installs rojo and wally — the
  official alternative to GitHub Releases), `wally` (needed only to *install/publish*
  Roblox packages; Mint never invokes it), `zed`/`code` are editors, not tools Mint runs.
- The tool list for `mint setup` must come with per-tool install lines from official docs,
  each with a source and a "not run here" label — M5 work, not this spike.

Non-standard locations: `mint.config`'s `analyzer` already accepts an absolute path; the
LSP `rojo` server option accepts a path; `mint check`'s `rojo` and `mint doctor`'s PATH
only. `mint setup` should explain these (they are Mint overrides that exist today) plus
PATH itself; **no new override mechanism is added this round**.

## P5. Grammar, Zed, VS Code, LSP impact of the new declaration form

### P5.1 What the block form costs, wherever the keyword choice lands

Two forms will exist for both `service` and `package` (plan §0.3, §2.9): one-name and a
brace block with one name per line, trailing comma allowed, comments and blank lines
allowed inside.

- **Hand-written header parser** (`crates/mint-core/src/parser.rs`): `parse_name_list`
  is line-local and forbids trailing commas (`len.is_multiple_of(2) → None`). The block
  form needs the header parser to (a) recognise `<keyword> {` … `}` spanning lines,
  (b) allow a trailing comma, `--` comments and blank lines inside, (c) emit **one name
  per line** into `header.services`/`header.packages` so each diagnostic line points at
  the name's own line, and (d) accept the empty block (decide and test: allowed,
  declares nothing — matching TOML/JSON empty-table precedent and keeping
  `{ }` copy-pasteable; logged in D183). The body skeleton parser has brace-depth logic
  (`skeleton.rs::parts`, continuation tracking) that shows the pattern, but the header
  parser does not use it; this is real work, and it is the same work for `service` and
  `package`.
- **Tree-sitter grammar** (`tree-sitter-mint/grammar.js`): `service_directive` is
  `seq('service', commaSep1(field('service', $.identifier)))` and `commaSep1` =
  `seq(rule, repeat(seq(',', rule)))` — **no trailing comma today**; block form needs a
  new rule (e.g. `service_block`/`package_block` sharing one shape) or a reworked list
  rule. Procedure for grammar changes is recorded: `scripts/zed_check.py generate`
  (tree-sitter CLI 0.25.10), `update-corpus`, commit, `set-rev`, commit (docs/ZED.md
  §"After a change to grammar.js"); `zed/extension.toml` pins the commit GitHub serves;
  ZED.md §"What has been checked" lists the gates. Zed 1.29.3/1.30.2 accept ABI 14.
- **Zed queries**: `zed/languages/mint/highlights.scm` — add the keyword(s) to the
  `"service"`-adjacent keyword group; an `indents.scm`/`brackets` check for the braces is
  likely needed for good editing inside the block (outline/brackets counts will change —
  those live in `zed_check.py` and docs/ZED.md counts must be regenerated in M6).
- **Legacy VS Code grammar** (`extension/syntaxes/mint.tmLanguage.json`): three spots —
  the `^(?=\s*(?:className|…|service|…))` begin pattern, the keyword lookahead list and
  the `\b(?:…|service|…)\b` match in the header block, and the big keyword alternation.
  The header-begin pattern also drives the star (`*`) highlighting of the following
  identifier.
- **LSP**: no `service`-specific code in `crates/mint-cli/src/lsp/` — the LSP consumes
  `mint-core`'s header/skeleton, so block-form names flow automatically once the parser
  emits one-per-line entries. Existing LSP tests must stay green untouched (M3).
- **Characterization risk**: the old single-name `service` form must produce **byte-identical**
  output — the round's guard is the Round 11 characterization tests plus M1's pins.

### P5.2 Declaration syntax comparison (§2.9), and the choice

Owner's lean (to be overridden only by evidence): a separate `package` keyword sharing
the parsing code with `service`. Evidence, point by point:

**(a) Grammar and editor impact.** The block form must be added to `service` regardless,
and `package` adds only: one more keyword in `grammar.js` (a second `*_directive` with
identical shape, or a shared `list_directive` rule), one keyword in
`highlights.scm`, three regexes in `mint.tmLanguage.json`, one `keywords` row in the
generated docs. This is additive and mechanical; it adds no new grammar state, no new
conflicts, and no new ambiguity class (Mint's grammar has a fixed keyword table; two
list-keywords are no harder than tags/implements which already share shapes). Not sharing
the keyword avoids *any* change to what `service` means.

**(b) How the compiler tells service from package in a shared list, and the error quality.**
With one shared keyword the compiler would have to try the alias map **and** the service
list per name. A name in neither is an error whose honest text is "unknown service or
package 'X'" — strictly worse than today's `MINT0320` wording and worse than a precise
`unknown package 'X' (not found in mint-packages.json; similar: …)`. Worse: a name in
**both** (a service `Zoneplus` someday, and a package aliased `Zoneplus`) forces an
arbitrary precedence rule — either the package silently shadows the service (a
`game:GetService` that changes target when the API dump changes) or vice versa, and both
are silent. With two keywords there is no shared list at all: `service` consults only the
service data, `package` consults only the mapping file, and each error is exact. (The
clash rule *between* a package alias and a service name still exists for diagnostics —
`Zoneplus`-the-package may not be declared as a class name, §2.3 — but that is a name
clash, not a resolution ambiguity, and it is symmetric and explicit.)

**(c) Future API-dump drift.** Mint knows Roblox services from a generated list
(`data/sides.json`/`data/services.json`, 344 entries, snapshot 2026-10-27, derived from
the Roblox API dump; statuses like `AccountService`… may change with any engine release).
In a shared-`service` design, a later dump that adds a service named exactly like a
project's package alias (`Zoneplus` can plausibly be a future service name; it is derived
from "zone plus") would silently reclassify every `service Zoneplus` in existing projects
— from "package alias, require the mapped path" to "engine service, `game:GetService`" —
or turn working code into MINT0320, with no syntax change by the project. In the split-
keyword design the dump change is invisible to package declarations by construction:
the keyword fixes the lookup table before any name is read. This is the strongest
argument against the shared namespace, and it has no counter-argument: the shared design
saves exactly one keyword.

**(d) Readability.** `service Players` reads "engine service"; `package Zoneplus` reads
"library module". The plan's own stance: services and packages are different things that
happen to share a usage shape (declare, then use by name). A reader who cannot tell which
is which will reach for the wrong documentation; the split keyword is free
documentation.

**Choice (logged in D183): a separate `package` keyword**, syntactically identical to
`service` — same two forms, same one-name-per-line compilation, shared parsing routine,
`service` output byte-identical to before. The block form is accepted for both, with the
one-name form unchanged. Empty block: accepted (declares nothing). This matches the
owner's working form (`package Zoneplus`) and the plan's lean; the evidence does not
override it.

## §2.4 Sync scenario table (required)

`mint packages sync` semantics, fixed by the plan (§2.4) and validated here as a design.
The mapping file is `mint-packages.json` (decision D183) in the project root (same
directory as `mint.config`). Wally side = the dependency tables of `wally.toml`; the
alias is the table key; the path written is `Packages/<Alias>.lua` (shared),
`ServerPackages/<Alias>.lua` (server) or `DevPackages/<Alias>.lua` (dev) relative to
the project root. Entry model (D183): the JSON key is the alias; values carry
`$path`, `source` (`"manual"` or `"wally"`), `from` (the `wally.toml` dependency key the
entry came from — only for manager entries), optional `realm` (`shared`|`server`,
default `shared`), optional `dev: true` (from `[dev-dependencies]`). Manual entries
carry `source: "manual"` and no `from`.

Rules: sync **adds** missing dependencies, **keeps** everything else, reports entries
whose source dependency disappeared as **stale**, deletes stale entries only with an
explicit flag (`--remove-stale`), and **never** overwrites a developer's edit to an
entry (alias, path, realm, or source) and never deletes a `manual` entry. `--check`
exits non-zero when behind, writes nothing.

| # | Scenario | File before sync | wally.toml (or other source) | Sync outcome |
|---|---|---|---|---|
| 1 | New dependency | no entry | `[dependencies] Promise = "evaera/promise@2.0.1"` added | **Added** `Packages/Promise.lua` ← `{ "$path": "Packages/Promise.lua", "source": "wally", "from": "Promise", "realm": "shared" }`; exit 0; prints `added Promise` |
| 2 | Removed dependency | entry (`"source": "wally", "from": "Promise"`) | line removed | Entry kept, reported `stale: Promise (source dependency gone; kept; pass --remove-stale to drop)`; exit 0 (or a dedicated code, M4); with `--remove-stale`: entry deleted; exit 0 |
| 3 | Renamed alias in the file | developer edited key `Promise`→`MyPromise` (path untouched) | `[dependencies] Promise = …` | Sync recognises the edit by the unchanged record it wrote (`"from": "Promise"` stored inside the entry) → keeps `MyPromise` untouched; prints `kept MyPromise (renamed by you)`; no new `Promise` entry is added (the source now maps to the renamed entry) |
| 4 | Edited path in the file | developer changed `$path` to `Packages/promise-fork/init.lua` (`"source": "wally", "from": "Promise"`) | `[dependencies] Promise = …` | Sync recognises the entry by `from`, sees a `$path` it would not have written, keeps it untouched; prints `kept Promise (path overridden by you)`; nothing overwritten |
| 5 | Manual-only entry | `"MyPkg": { "$path": "lib/mypkg", "source": "manual", "realm": "shared" }` | no Wally dependency | Untouched; printed as `manual MyPkg`; never stale, never removed |
| 6 | Hand-edited invalid JSON | file contains `}` error or an unknown `$` key, or a `$path` that does not exist | anything | **Located error** (file + line where the parser can give one); nothing written; exit 2 (usage/environment) — never a partial write; `--check` also exits non-zero |
| 7 | Behind `wally.toml` only (`--check`) | file exists, missing the new dep | new dependency present | `--check`: prints `mint-packages.json is behind wally.toml: missing Promise`; writes nothing; exit non-zero (findings code 1, logged in M4) |
| 8 | File absent entirely | no `mint-packages.json` | `wally.toml` lists dependencies | `mint build`/`check`/`lsp`/`doctor` **do not create it**; they print one line naming `mint packages sync` (plan §2.4) — a `definite` message only because the fix is deterministic; `mint packages sync` creates it with the new entries; header comment not supported (JSON) |
| 9 | Duplicate alias | two entries resolve to one alias (impossible in JSON object keys, but: same alias from file and from a hand-added second file? not supported — the file is one JSON object; duplicates are caught by JSON parser with a located error) | — | Located error; exit 2 |
| 10 | Alias clashes with a Roblox service or a project class | `"Players": {…}` | — | `definite` error naming both places (the file, and the service data / the class declaration), checked when the file loads (plan §2.3) |

Rows 1–6 were required by the plan; 7–10 record decisions the table forced (the file
being a single JSON object makes alias duplication unrepresentable rather than merely
rejected; clashes are load-time errors). The `#3` rule needs the written entry to record
**the dependency key it came from** (`from`), not just its current alias — that is what
makes "developer renamed it" recognisable on the next sync, and it is why the file stores
`from` alongside `source`.

## P6. Types through Wally link modules (verified by run, with limits)

Question (plan §2.8): does a package reached through a Wally link module keep its types
when luau-lsp analyses the generated Luau?

**Run, not memory.** Hand-built Wally-style tree (layout from `installation.rs`, labelled
hand-made): `Packages/TypedPkg.lua` → `return require(script.Parent._Index["example_typedpkg@1.0.0"].typedpkg)`,
and `Packages/_Index/example_typedpkg@1.0.0/typedpkg/init.{luau,lua}` containing a typed
`--!strict` function `add(a: number, b: number): number`. `default.project.json` gained a
`ReplicatedStorage.Packages → Packages` mapping (P2.3); consumer
`out/shared/Use.luau --!strict` called `TypedPkg.add(1, "two")`.
Analysed with `luau-lsp analyze --platform=roblox --sourcemap=<rojo sourcemap>
--base-luaurc=out/.luaurc --defs=definitions/globalTypes.d.luau`:

- `init.luau` package: `TypeError: Expected this to be 'number', but got 'string'`
  (and a second error at the annotated assignment) — **types flow through the `.lua` link**.
- `init.lua` package, `--!strict`: same result — **types flow through the `.lua` link
  into a `.lua` package too**.
- Both runs used luau-lsp 1.70.1 and Rojo 7.7.0 on this machine.

**Limits, honestly.** (1) The fixture is hand-made; no real published package (e.g.
promise, zoneplus) was downloaded — the registry is unreachable (P1.3). Whether a *real*
package ships type annotations is package-specific (much published Roblox Lua is
untyped or `.lua` with heavy inference), so **member types are only as good as the
package's own annotations**; an unannotated package yields `any` and no checking.
(2) The link layer itself is `.lua` and untyped — it does not erase types, it does not
add any. (3) Zed/luau-lsp hover and completion on package members are unverified until
the owner tries them (plan §6.6). (4) `WaitForChild` vs direct index was not exercised
against a client; the Studio-verified "no race in normal Play" note is quoted in P2.4 and
applies to the direct-index form only.

Verdict: **known, with the above limits** — not "unknown", and not unconditional.

## Deviations from the plan (if any)

- The plan anticipated the Wally binary might be fetchable ("if a release binary can be
  fetched and run offline, from a run", §4 P1) — it cannot (TLS reset), so P1 is
  source-read throughout. No plan text is contradicted beyond that assumption.
- The registry reachability guess ("probably not reachable (verify)", §1) is confirmed:
  not reachable.
- Nothing else in the plan was contradicted. The `mint-packages.json` name and the
  `package` keyword are both consistent with the plan (§2.4, §2.9 lean).

## Decisions logged from this spike

D183 (this round, M0): mapping-file name `mint-packages.json`; entry model (`alias`,
`$path`, `source`, `from`, `realm` default `shared`, `dev` flag for `[dev-dependencies]`);
the `package` keyword with the block form for both declarations; empty block allowed;
sorted-key atomic writer; the strict TOML-reader scope (dependency tables + the
`[package]` fields needed for detection; everything else a located error); the sync
scenario table as the normative `sync` spec; the note that D182's "Wally route not
supported" is superseded by this round for the supported path (Round 14 docs still
pending).

## What this spike did NOT verify

- Any real Wally run (`wally install`, lockfile semantics in practice, exit codes,
  cross-realm link error paths in practice) — binary unreachable, registry unreachable.
- The real promise/zoneplus packages and their type quality.
- `mint lsp` against a Packages-mapped project (the LSP was not modified yet; the
  mapping only exercises code paths that already exist — `RojoMap` parses the same
  project file `rojo sourcemap` was run on).
- The block form itself (not implemented; P5 scopes it).
- The sync algorithm (designed here, implemented in M2/M4).

## Addendum (2026-11-30, D204): Wally disk layout re-verification & `mint packages sync` order

Re-checked against `UpliftGames/wally` (`main` @ `009558bc417f0901b1de3015e5c3f89afed1a933` and `v0.3.2` @ `8fcb1d862fe490909fa21d392b1a6c5cccafdfa8`) and the owner's observations on real `wally install` (`docs/PROGRESS.md` Round 13 verification item 4, `docs/ROUND14_INPUTS.md` (a)(2), and the post-Round-14 `knit` reproduction):

1. **Index folder (`_Index`)**: `src/installation.rs` (`InstallationContext::new`, lines 36–42) joins `"_Index"` (exact case) inside `Packages`, `ServerPackages`, and `DevPackages`. Mint ignores `_Index` when it is a folder and never reads or enters it.
2. **User-facing link files**: `src/manifest.rs` (lines 15–31), `src/resolution.rs` (lines 81–108), and `src/installation.rs` (`write_root_package_links`, lines 99–144) write `<alias>.lua` at the top level of `Packages` (`[dependencies]`), `ServerPackages` (`[server-dependencies]`), and `DevPackages` (`[dev-dependencies]`); Mint recognises both `<alias>.lua` and `<alias>.luau` (exact case).
3. **Nothing else inside those three folders**: `wally.lock` is written in the project root (`src/commands/install.rs` line 66); inside the three folders Wally creates only `_Index/` and `<alias>.lua`.
4. **Zero-dependency and missing-folder behavior**: `InstallationContext::clean` (`src/installation.rs` lines 58–73) runs unconditionally before `install()` and calls `fs::remove_dir_all` on `Packages`, `ServerPackages`, and `DevPackages`, ignoring `ErrorKind::NotFound` when folders do not exist (so hand-placed files are deleted even when `wally.toml` has 0 dependencies). In Wally source (`src/resolution.rs` lines 37–45 and `minimal.snap`), empty dependency tables leave the corresponding folders uncreated after `clean()`, whereas the owner observed `Packages/` deleted and recreated in practice; Mint's user-facing messages follow the owner's observation while scanning all existing folders even when `wally.toml` has 0 dependencies.

