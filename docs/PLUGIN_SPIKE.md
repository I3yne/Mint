# Plugin spike (Round 12, M0)

Answers to the questions in `docs/MINT_ROUND12_PLAN.md` §2 (M0), from source and from runs
on this branch (`6ed89a3`). Every claim below is backed either by a source reference
(`file:line`) or by a run in a `mktemp -d` project built with `mint` 0.1.0 compiled from
this branch. Where an experiment contradicted a source assumption, the experiment wins and
the disagreement is listed in §10.

Toolchain for the runs: the repository's own `tools/` tree (luau-lsp 1.70.1, Rojo 7.7.0,
lune 0.10.5) produced by `scripts/setup-tools.sh`. `mint build` does **not** run the
analyzer; `mint check` does (with the Rojo sourcemap). Both facts were re-verified this
spike: a project whose only defect is a bad `require` builds with exit 0 and
`mint check` exits 1 with `error[Luau.TypeError]: Unknown require: game/...`.

Scenario scripts used for this spike live in `/tmp/m0/` (`m01-matrix.sh`, `m02-demo-plugin.sh`,
`m02b-markers.sh`). Every experiment project was a `mktemp -d` scratch project; nothing in
this repository was experimented on.

A note on `mint check` exit codes: `check` exits 1 on analyzer errors, 0 when the analyzer
is clean; `build` exits 0 on the same project. Analyzer failures do not stop `build`
(there is no analysis in `build`).

## 1. How `plugins = ...` is resolved

Source: `crates/mint-core/src/plugins/mod.rs` — `PluginSet::load` (~681–770),
`builtin` (107–173), `parse_plugin` (174–361).

1. `mint.config` carries a comma-separated list: `plugins = input, component`. `--` starts
   a comment; entries are identifiers; the list is split on commas.
2. Each name is checked: a name that is not a valid identifier is rejected before any file
   is read: `error[MINT0001]: invalid or reserved plugin '1bad'` (S08, exit 1).
3. Duplicate names: `error[MINT0001]: duplicate plugin 'input'` (S07, exit 1).
4. For each name, **the project wins**: if `plugins/<name>/` exists as a directory in the
   project root, it is loaded as a user plugin — the built-in of the same name is **not**
   consulted (`load`, `directory.is_dir()` first). A `plugins/component/` directory
   therefore silently shadows the built-in. (Source; no built-in shadowing experiment was
   run because it would require writing a full user `component` descriptor — noted as a
   possible footgun for the docs.)
5. If there is no directory and the name is a built-in (`input`, `component`,
   `replication`), the embedded copy is used (`include_str!` of the repository files —
   same bytes as `plugins/input/Input.luau`, `plugins/component/ComponentService.luau`
   and `runtime/Net.luau`).
6. Otherwise it is a user plugin and `plugins/<name>/plugin.config` must exist. Missing
   directory with a non-built-in name, or a directory without `plugin.config`:
   `error[MINT0001]: cannot read plugin 'nope': No such file or directory (os error 2)`
   (S01/S02, exit 1). The message is the OS error; S01 and S02 are indistinguishable to
   the reader.
7. The descriptor's `name = ` must equal the directory name, and the directory name is
   what the user wrote in `mint.config`: `error[MINT0001]: plugin name must match directory 'thing'`
   (S03, exit 1).
8. A `plugins/<name>/` directory that is **not** listed in `mint.config` is ignored
   entirely, even if its `plugin.config` is garbage (M23). `mint` never scans `plugins/`
   on its own.
9. Plugin requirement graph: `requires = alpha, beta` lists plugins that must also be
   in `mint.config` (built-ins allowed, M11). A required plugin that is not listed:
   `error[MINT0001]: plugin 'alpha' requires enabled plugin 'beta'` (S09). A cycle:
   `error[MINT0001]: plugin dependency cycle involving 'alpha'` (S10). `requires` is
   validation only — it does **not** reorder anything; plugins run in `mint.config`
   order (see §5).

Descriptor file rules (`parse_plugin`, 174–361; the config itself):

- Lines are split at `--` (comments), `key = value`, both sides trimmed. A line without
  `=`: `error[MINT0001]: expected key = value` at the line (M24).
- Duplicate key: `error[MINT0001]: duplicate plugin key 'name'` (S05).
- Unknown key: `error[MINT0001]: unknown plugin key 'bogus'` (S04).
- One-megabyte cap on **every file the plugin reads** (the descriptor, provided modules,
  hooks, templates): `error[MINT0001]: plugin file exceeds one megabyte` (S06).
- Paths inside the descriptor (`provides`, hooks, templates) are relative to the plugin
  directory; paths that escape it are rejected (`invalid plugin path` /
  `plugin file escapes its directory`; covered by
  `plugins::tests::rejects_invalid_configuration_and_path_traversal` in `plugins/mod.rs:944`,
  not re-run as a shell experiment).

## 2. The descriptor keys, exactly as implemented

| Key | Value shape | Meaning (as implemented) |
|---|---|---|
| `name` | identifier | Must equal the directory name (S03). |
| `annotations` | comma list of `name:target` | Declares an annotation the plugin owns. `target` is `class`, `field` or `func`. |
| `provides` | comma list of `Name:side:path` | Ships a Luau file as a runtime module under `out/<side>/Mint/`. |
| `adds.field` | `name:Type` (one only) | Adds a **synthetic, unannotated, non-static** field to every `Object`-rooted class (see §4). |
| `hook.init` | path | Template run for every class at `new()`, before `_init`, per instance. |
| `hook.ready` | path | Template run for every class at ready time (in `task.spawn`, after `_init`). |
| `hook.destroy` | path | Template run for every class in `Destroy()`, before the object's teardown. |
| `hook.epilogue` | path | Template run once per class module at require time, appended at module end. |
| `templates` | path list | Extra files rendered at the epilogue position (same timing as `hook.epilogue`). |
| `requires` | comma list | Other enabled plugins this plugin needs (validation only). |

### `annotations = name:target`

Validated at load time:

- `target` must be one of `class`, `field`, `func`: `error[MINT0001]: invalid or reserved annotation 'mark:wobble'` (S15).
- Reserved annotation names (a user plugin may not claim them): `ready`, `server`,
  `client`, `remote`, `replicated`, `bind` — `error[MINT0001]: invalid or reserved annotation 'bind:class'` (S13).
- Only one plugin may own an annotation name: `error[MINT0001]: annotation 'mark' has multiple owners` (S14).

Where annotations attach (verified, §3): `@decorate` line above `className` → class;
`@mark` on a `var` declaration → field; `@trace` on a `func` line → func.

Annotation **arguments** are captured as raw source text (everything between the outermost
parentheses), validated only to parse as a Luau expression list (`plugins/mod.rs`
`annotation_args`, 805–855: wrapped in `local __mint_annotation = { ... }` and fed to
full_moon). They are **never evaluated** and stored as text; in templates they surface as
the raw string, e.g. `annotationArgs.tagger` is `"\"Boss\""` (with the quotes) — verified
with `mint schema`. Unclosed arguments: `error[MINT0120]: unclosed annotation arguments`;
unparseable arguments: `error[MINT0120]: invalid annotation arguments`.

Wrong member kind → compile-time error, but **only for `field`-target and
`func`-target annotations, not for `class`-target annotations** (verified):

| annotation target ↓ / declaration | class header | `var` | `func` |
|---|---|---|---|
| `name:class` | OK | **silently OK** (builds) | **silently OK** (builds) |
| `name:field` (on a class header) | `error[MINT0120]: annotation '@mark' targets field declarations` | OK | `error[MINT0120]: annotation '@mark' targets field declarations` |
| `name:func` | `error[MINT0120]: annotation '@trace' targets func declarations` | `error[MINT0120]: annotation '@trace' targets func declarations` | OK |

An annotation that no enabled plugin owns: `error[MINT0120]: unsupported annotation '@nonexistent'`.

## 3. What annotations actually do (nothing, unless a template reads them)

Verified by building a demo plugin (`decorate:class, mark:field, trace:func`) and reading
the output: **no user-plugin annotation name appears anywhere in the generated Luau.**
Annotations are data, stored in the class schema; they become visible only to the plugin's
templates through `class.annotations` / `class.annotationArgs`. To make an annotation do
something, the plugin must consume it from a hook template (`{% if class.annotationArgs.component %}…{% endif %}`
is the built-in component plugin's own pattern, `plugins/component/register.luau.template`).

## 4. `adds.field = Order:{string}`

Source: `plugins/mod.rs::apply_fields` (376–560). Verified by build:

- Adds the field to **every class whose parent is `Object`** in the project — no opt-out,
  no per-annotation gating, not inherited classes (`parent != "Object"` skips injection;
  classes extending another class get nothing new).
- The field is in the exported type (`export type Base = { Order: {string}, … }`) and is
  initialized to `nil` in the constructor's defaults table (`{ Order = nil }`).
- A name colliding with any class member: `error[MINT0101]: plugin '<name>' field '<field>' conflicts with a class member`.
- A field type that full_moon cannot parse: `error[MINT0101]: plugin '<name>' field '<field>' has an invalid type`.
- The type text is validated with `type __MintPluginField = <type_name>` for syntax only;
  it is never resolved.

## 5. `provides`, emitted where, required how, seen by whom

Source: `build/emit_classes.rs` (emission at ~311–352), `plugins/mod.rs` (`ProvidedModule`,
`module`, ~369–374), `builtins.rs` (`used`, ~1–120).

- Grammar: `Name:shared|server|client:path`. Invalid side word:
  `error[MINT0001]: invalid provided module side`. `Name` must be a valid identifier.
- **Runtime-module names are reserved**: `Object Mint Services Scheduler Maid Signal Pool
  Timer Spring TweenHelper TableUtil` — a provided module named any of those is
  `error[MINT0001]: plugin module 'Services' collides with a Mint runtime module` (S11).
  No other name restriction exists (a module may be named like a project class — see the
  footgun below).
- Duplicate provided module name across plugins — rejected globally, not per side:
  `error[MINT0001]: duplicate provided module 'Helper' on shared` (S12).
- **Emission is lazy**: a provided module is copied to `out/<side>/Mint/<Name>.luau` only
  when some emitted class (transitively) references its bare name. A provided module whose
  file contains *invalid Luau* builds with exit 0 when never referenced (verified); when
  referenced it is copied **verbatim** (still no parse — the file is never parsed by Mint)
  and only the `__MINT_REQUIRE_<runtime>__` markers are substituted (plain string
  replacement for the 11 known names, then a lexer scan for any remaining
  `__MINT_REQUIRE_*` token, which is `error[MINT0001]: unknown runtime dependency placeholder '__MINT_REQUIRE_Bogus__'`, M02).
  `mint check` (the analyzer) catches the invalid file: exit 1, diagnostics pointing at
  `out/shared/Mint/Bad.luau` (verified).
- **Not validated unless used, not checked by `build`, but checked by `mint check`.**
- Rojo: the file appears as `ReplicatedStorage.MintShared.Mint.<Name>` (shared),
  `ServerScriptService.MintServer.Mint.<Name>` (server) or the client equivalent, as an
  ordinary `ModuleScript`. Generated code requires it with a relative instance require
  (`require(script.Parent.Mint.SharedHelper)`) — verified in generated output.
- Bare name in class member bodies resolves the provided module (auto-import; no
  `local` needed), subject to side visibility (verified matrix):

| naming side ↓ / module side → | server module | shared module | client module |
|---|---|---|---|
| server class | OK | OK | `error[MINT0902] … not visible on the server side` |
| shared class | `error[MINT0903] … not visible on the shared side` | OK | `error[MINT0903] … not visible on the shared side` |
| client class | `error[MINT0901] … not visible on the client side` | OK | OK |

- `__MINT_REQUIRE_<RuntimeName>__`: exactly these 11, and only these may appear in a
  `provides` file: `Services Signal Mint Object Maid Scheduler Pool Timer Spring
  TweenHelper TableUtil` (`build/emit_classes.rs:16–28`). Substitution target is the
  module in `out/shared/Mint/` with the Rojo resolver path (output observed:
  `require(script.Parent.TableUtil)`). **Markers are substituted in provided modules
  only.** In a hook template or an epilogue template the raw text
  `__MINT_REQUIRE_Services__` ends up verbatim in the generated class module (verified,
  M01) — Mint does not scan hook output for markers.
- One provided module requiring **another plugin's** provided module has no supported
  marker. A provided module can require a sibling with the ordinary Luau instance path
  (`require(script.Parent.Other)`), since all provided modules of a side are emitted into
  the same `Mint/` folder — **not verified at runtime** (no Roblox/lune run of this
  pattern); label it as unverified wherever documented.
- **Footgun (verified)**: a provided module whose name equals a project class name
  compiles silently. Inside member bodies the class wins (the class table shadows the
  plugin import), so `return SharedHelper.value()` calls the class — `SharedHelper.value`
  does not exist on the class, and because class locals are `any` the analyzer does not
  flag it; the call fails at runtime (M21/M21b). No diagnostic exists today.

## 6. `hook.*` — where they run, in what order, against what schema

Source: `plugins/mod.rs::render_hooks` (618–680), `codegen.rs` (`__plugin_init` call site
~3507, `__plugin_ready` ~3611, destroy guard ~2978–2987, hook emission ~2940–2970,
epilogue append ~3701).

- `hook.init` / `hook.ready` / `hook.destroy` run **once per instance**, for **every
  class** in the project (no annotation gating). A hook body is ordinary Luau source text
  with `{{ … }}` substitutions; in the output it becomes `<Class>.__plugin_init(self)`,
  `…ready…`, `…destroy…` functions whose bodies are wrapped in `do … end`.
- Order: plugins run in `mint.config` order for `init`/`ready`/`epilogue`, and in
  **reverse** order for `destroy` (verified, M06 — init prints alpha, beta; destroy prints
  beta, alpha). `requires` does not change execution order.
- `new()`: `<Class>.__plugin_init(self)` is called **before** `_init` (codegen.rs ~3507).
  If a plugin's init sets the destroyed flag, the rest of `new()` is skipped and
  `_init` never runs (the guard `if rawget(self, "__destroyed") then return self end`).
- `ready`: hook runs inside the `task.spawn` block after `_init`, guarded by the
  readiness/destroy checks (codegen.rs ~3611).
- `destroy`: hook runs inside `Destroy()` with an `__mintPluginDestroying` re-entry
  guard (two nested `rawset`/`rawget` pairs), then `__mint_Object.Destroy(self)`.
  Pooled classes use a different `Destroy` wrapper but the same re-entry guard
  (codegen.rs:2978–2987).
- `hook.epilogue` and `templates` are identical in effect: epilogue-position text is
  appended **verbatim** at the end of the module, after the exported types and before
  `type <Name>Class` + `return` (verified in generated output). Epilogue code runs at
  **require time** — the built-in component plugin's register call lives there. Epilogue
  is not wrapped in any function; `self` is meaningless there.
- Hook bodies see only `self` (declared `self: any`) — **no static typing of hooks**; the
  generated `__plugin_*` functions are checked by the analyzer as `any` code.
- The `__mint_plugin_test` wrapper (`local function __mint_plugin_test(self: any) … end`)
  exists only to parse-check init/ready/destroy hooks with full_moon before rendering;
  it is never emitted.
- Errors: a template that does not render (`{{ class.nope }}`) →
  `error[MINT0101]: plugin '<name>' epilogue template: unknown template path 'class.nope'`
  (M04, blamed at the class header of the class being built). A template whose rendering
  is not Luau → `error[MINT0101]: plugin '<name>' epilogue emits invalid Luau: …`
  (M05b). Unterminated constructs inside the template text itself → `MINT0101` with
  `unclosed template expression`. Render errors are reported per class and abort the
  build; they are never attributed to the `.mint` line that is wrong (there is none).

## 7. The template language

Source: `plugins/template.rs` (read fully).

- Syntax: `{{ dotted.path }}` (value — must resolve to a scalar; arrays/objects are
  rejected: `template value '<path>' is not scalar`; `null` is rejected:
  `template value '<path>' is null`), `{% for name in dotted.path %}…{% endfor %}`
  (the path must resolve to a JSON array; the binding is a fresh scope), `{% if dotted.path %}…{% else %}…{% endif %}`
  (truthiness: `null`/`false`/`0`/empty string/empty array/empty object are false;
  everything else true).
- Paths are `identifier(.identifier)*` only (`valid_path`); no expressions, no filters,
  no string literals. Unknown head variable → `unknown template variable '<first>'`;
  unknown tail → `unknown template path '<path>'`.
- Nesting cap: 32 levels (`template nesting exceeds 32 levels`); rendered output cap:
  1 MB (`rendered template exceeds one megabyte`); input file cap: 1 MB (lexer/descriptor caps).
- The root scope is `{ "class": <ClassSchema as JSON> }` (template.rs:168), the schema
  being `serde_json::to_value(class_schema)` with **camelCase** keys: `name`, `className`,
  `side`, `explicitSide`, `parent`, `tags`, `dynamicTags`, `trackedTags`, `annotations`
  (array of strings), `annotationArgs` (object of name → **raw source string**, e.g.
  `"\"Boss\""`), `fields`, `methods`, `signals`, `ons`, `usesMaid`, `schemaVersion`.
  `mint schema <file.mint>` prints exactly this JSON (verified) — the same object is the
  template root.
- For-loop bindings shadow nothing (each binding is a new nested scope).

## 8. What the built-in plugins do beyond their descriptors

This is the honest answer to "what can a plugin of my own do". A user plugin gets
everything in §2–§7 — and **none of the following**, which is compiler code that recognizes
the built-ins by name (embedded plugins, `plugins/mod.rs::builtin`) and by their annotation
names (special-cased in codegen/indexing):

**input** (`Input` module, client side; descriptor: no annotations, no hooks, no fields)
- `Input.luau` is ordinary Luau with markers, but the compiler also recognizes the name
  `Input` by name: debug builds emit `Input.setTrace(true)` from the epilogue of the first
  class that imports Input (codegen.rs ~3080/3111; release builds never do).

**component** (`ComponentService` module, shared side; descriptor: `component:class` +
`register.luau.template` epilogue)
- `@component` requires a literal non-empty string tag: `error[MINT0120]: @component requires a non-empty literal tag`
  (plugins/mod.rs, `apply_fields` ~376–410).
- `@component` classes must define (or inherit) a public `_init(instance: Instance)` with
  exactly one `Instance` parameter: `error[MINT0120]: @component requires _init(instance: Instance)` (validation in
  `validate_component_init`, ~563–618; verified in a build).
- The register call comes from the descriptor's epilogue template only; the compiler adds
  no other code for `@component` classes. The service itself is ordinary Luau
  (binding list, `Mint.registerPhase("Startup", …)`, tag scanning, Instance→class pool).

**replication** (`Net` module, shared side; descriptor: `bind:class`, `remote:func`, `replicated:field`)
- Reserved in user plugins (S13). Compiler behavior far beyond any template:
  - `@bind(TargetClass)` injects a **synthetic field `target`** of the given type
    (pre-verified identifier, collision → `error[MINT1501]`, plugins/mod.rs ~412–455);
    bound writes/reads are rewritten into remote calls (`body/replication.rs`,
    `replication_ir` stages) and Net handles are created.
  - `@remote func` collects an IR (`build/remote_ir.rs`), declares `RemoteEvent`/`RemoteFunction`
    under the configured folder, emits rate limiting, argument validation, wait/timeout
    handling; `replication_ir::collect`/`commit` runs as separate build stages.
  - `@replicated` fields get snapshot replication at the configured Hz, batching and desync
    auditing; the `replication_ir_commit` stage writes the manifest.
  - `@replicated(rate = 10)` on the class header sets per-class options.
- None of this is expressible with a user plugin: user plugins cannot rewrite member
  bodies, cannot declare remotes, cannot register build stages, cannot add reserved
  annotation names.

**Common to all built-ins**: the module name is in scope in `.mint` files (auto-import),
debug-trace emission, and the side rules of §5. Nothing else they share is special.

### So, honestly, what can your own plugin do?

A user plugin can, today: ship Luau modules into the Rojo tree (`provides`); declare up to
three annotation *kinds* (class/field/func) that carry raw arguments; inject one
untyped-ish field per plugin into every plain class (`adds.field`); run template text at
four well-defined points (init/ready/destroy per instance; epilogue + extra template
files at require time); order itself with `requires`; and that is all. It cannot: change
how a class body is compiled, add new syntax, add lints, add build stages, import its
modules into the type system (the analyzer sees provided modules only as untyped
`ModuleScript`s), or attach to a class only when an annotation is present (hooks can
emit nothing conditionally — `{% if %}` inside a hook *can* do this; verified pattern
below), or opt a specific class out of `adds.field`/hooks.

Verified conditional-epilogue pattern (used by the built-in component plugin):
`{% if class.annotationArgs.component %}ComponentService.register({{ class.name }}, {{ class.annotationArgs.component }}, "{{ class.name }}"){% endif %}`

## 9. Can a `.mint` file use a plain Luau file or a package? (No plugin involved)

Route A — **ship it as a plugin `provides` module** (§5). The only route with Mint's name
resolution, side checking and auto-import.

Route B — **top-level `local` in the `.mint` file**, a verbatim Luau passthrough:

```mint
--!strict
className Hello
local Helper = require(script.Parent.util.Helper)
func Get(): number
	return Helper.answer()
end
```

- Verified: builds, and the line is copied verbatim into the output module (the output
  keeps `local Helper = require(script.Parent.util.Helper)`).
- Mint never resolves `Helper` at compile time; the name is unknown as far as Mint is
  concerned. Bodies using it (`return Helper.answer()`) build regardless.
- **Placement**: a top-level `local` placed *before* `className` makes the parser reject
  the class header (`error[MINT0102]: code outside func` at the `className` line); after
  the header (or after the last func) builds fine. Tested positions: directly after the
  header line (works), after the last func (works).
- **Verified by `mint check`**: an instance-require to a nonexistent module fails with
  `error[Luau.TypeError]: Unknown require: game/ReplicatedStorage/MintShared/util/DoesNotExist`
  and `mint check` exits 1; `mint build` exits 0 either way (no analysis in build).
  So path typos are caught only by `mint check` (which needs `rojo` on PATH — this repo's
  toolchain tree provides it).
- Top-level locals must be real Luau that parses; Mint does not interpret them beyond
  passing them through and mapping the source lines.

Route C — **a plain Luau file under `src/`** is copied to `out/<side>/` mirroring its path
**relative to `src/`, first component included**, exactly like generated classes:
`src/util/Helper.luau` → `out/shared/util/Helper.luau`; `src/shared/util/Helper.luau` →
`out/shared/shared/util/Helper.luau` (verified); `src/server/SrvMod.luau` →
`out/shared/server/SrvMod.luau`; and a `@server className ScoreManager` at
`src/server/` of the basic example lands at `out/server/server/ScoreManager.luau`
(also checked against `scripts/check-examples.sh`, which requires exactly that path).
Side selection is never taken from the folder — only `@server`/`@client`/`defaultSide` —
but the *path* under `out/<side>/` is always the src-relative path; the folder layout is
mirrored, not interpreted.

Route D — **package manager folders (Wally-style)**. Not supported by Mint in any form;
not tested with Wally (Wally is not installed; its registry is unreachable from this
sandbox). The on-disk layout below was read from the Wally source at
`UpliftGames/wally` `src/installation.rs` (fetched via the GitHub API, 2026-12-01), not
from memory: shared deps go to `Packages/`, server deps to `ServerPackages/`, dev deps to
`DevPackages/`; each realm dir contains `_Index/<scope>_<name>@<version>/<name>/`
(unpacked package), plus root-level proxies `Packages/<Alias>.lua` containing
`return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])`.

A hand-built tree with that exact layout (a fake `acme_lib` package, no Wally run),
plus `default.project.json` extended with `"Packages": { "$path": "Packages" }` under
`ReplicatedStorage`, makes this work, verified end to end this spike:

```mint
--!strict
className Hello
local Acme = require(script.Parent.Parent.Packages.lib)
func Get(): number
	return Acme.answer()
end
```

- `mint build`: OK. The line is verbatim Luau in the output.
- `mint check`: **passes** (the analyzer resolves the proxy through the Rojo sourcemap;
  a typo'd alias (`typo_alias`) fails with `error[Luau.TypeError]: Unknown require: game/ReplicatedStorage/Packages/typo_alias`, exit 1 — verified both ways).
- `rojo build --output test.rbxl default.project.json`: OK; `rojo sourcemap` lists
  `ReplicatedStorage.Packages._Index.acme_lib_lib@1.0.0.lib` and the `Packages.lib`
  proxy as ModuleScripts.
- Caveats: the require path is instance-relative (`script.Parent.Parent…`) and depends on
  where the generated module lands (MintShared under ReplicatedStorage); the proxy is a
  `.lua` file written by Wally, not `.luau`; nothing here was verified through Wally
  itself; and none of it is verified on a real Roblox client/server. The docs must label
  this whole route "works with a hand-assembled tree, not a supported Mint feature,
  unverified with Wally".
- `require(game.ReplicatedStorage.Packages.<Alias>)`-style absolute paths were not tested;
  the instance-relative form was, and is what the docs should show.

## 10. Error matrix (S01–S15 + follow-ups), all `mint build --mode release` unless noted

| # | Scenario | Exact stderr (first lines) | exit |
|---|---|---|---|
| S01 | `plugins = nope`, no such plugin, not built-in | `error[MINT0001]: cannot read plugin 'nope': No such file or directory (os error 2)` | 1 |
| S02 | `plugins/thing/` without `plugin.config` | `error[MINT0001]: cannot read plugin 'thing': No such file or directory (os error 2)` | 1 |
| S03 | descriptor `name` ≠ directory | `error[MINT0001]: plugin name must match directory 'thing'` | 1 |
| S04 | unknown key | `error[MINT0001]: unknown plugin key 'bogus'` | 1 |
| S05 | duplicate key | `error[MINT0001]: duplicate plugin key 'name'` | 1 |
| S06 | file over one megabyte | `error[MINT0001]: plugin file exceeds one megabyte` | 1 |
| S07 | duplicate plugin in `mint.config` | `error[MINT0001]: duplicate plugin 'input'` | 1 |
| S08 | plugin name not an identifier | `error[MINT0001]: invalid or reserved plugin '1bad'` | 1 |
| S09 | required plugin not listed | `error[MINT0001]: plugin 'alpha' requires enabled plugin 'beta'` | 1 |
| S10 | requirement cycle | `error[MINT0001]: plugin dependency cycle involving 'alpha'` | 1 |
| S11 | provided module named `Services` | `error[MINT0001]: plugin module 'Services' collides with a Mint runtime module` | 1 |
| S12 | two plugins provide `Helper` | `error[MINT0001]: duplicate provided module 'Helper' on shared` | 1 |
| S13 | `annotations = bind:class` in a user plugin | `error[MINT0001]: invalid or reserved annotation 'bind:class'` | 1 |
| S14 | two plugins own `mark` | `error[MINT0001]: annotation 'mark' has multiple owners` | 1 |
| S15 | annotation with bad target | `error[MINT0001]: invalid or reserved annotation 'mark:wobble'` | 1 |
| M01 | `__MINT_REQUIRE_Services__` inside a hook template | no substitution; the raw text is emitted into the generated class module; build exit 0 | 0 |
| M02 | unknown `__MINT_REQUIRE_Bogus__` in a **used** provided module | `error[MINT0001]: unknown runtime dependency placeholder '__MINT_REQUIRE_Bogus__'` + note `use a supported __MINT_REQUIRE_<runtime module>__ placeholder` | 1 |
| M02b | the same module **never referenced** | not emitted, not checked, build exit 0 | 0 |
| M02c | used provided module with invalid Luau | file copied verbatim; `build` exit 0; `mint check` exit 1 with diagnostics at `out/.../Bad.luau` | 0/1 |
| M03 | `@decorate`/`@mark`/`@trace` with no parentheses | builds exit 0; annotation args default to `""` | 0 |
| M04 | template reads unknown path `class.nope` | `error[MINT0101]: plugin 'demo' epilogue template: unknown template path 'class.nope'` | 1 |
| M05 | template unterminated expression | `error[MINT0101]: plugin 'demo' epilogue template: unclosed template expression` | 1 |
| M05b | template renders non-Luau | `error[MINT0101]: plugin 'demo' epilogue emits invalid Luau: [AstError...]` (multi-line; the exact `AstError` vector is version-dependent) | 1 |
| M06 | init/ready/epilogue order = `mint.config`, destroy reversed | verified in generated output | 0 |
| M07 | `templates =` extra files | rendered at the epilogue position for every class | 0 |
| M08 | `@mark` on a class / `@trace` on a var / `@decorate` on a var or func | field/func-target annotations on wrong kinds → `error[MINT0120]`; class-target annotations → **silently accepted** (no diagnostic) | 1/0 |
| M09 | shared class naming a client module | `error[MINT0903]: plugin module 'ClientHelper' is not visible on the shared side` | 1 |
| M11 | user plugin `requires = replication` (built-in) | builds exit 0 | 0 |
| M13 | provided module required from `.mint` by bare name | auto-import works; the generated code requires `script.Parent.Mint.<Name>` | 0 |
| M14 | `.mint` calls `SharedHelper.new()` | works; ordinary table constructor | 0 |
| M15 | top-level `local X = require(...)` before `className` | `error[MINT0102]: code outside func` at the `className` line | 1 |
| M17 | server class naming a client module | `error[MINT0902] … not visible on the server side` | 1 |
| M21 | class and provided module both named `SharedHelper` | builds silently (exit 0); class shadows the plugin import inside member bodies; no diagnostic | 0 |
| M23 | `plugins/demo/` present but not listed in `mint.config` | ignored; builds exit 0 even with garbage config | 0 |
| M24 | descriptor line without `=` | `error[MINT0001]: expected key = value` | 1 |

All diagnostics above report line 1:1 of `mint.config` (or the plugin.config line) where the
problem is in the plugin graph; template errors are blamed at the class header of the class
being compiled, not at the template file (the template file is named in the message).

## 11. Discrepancies and notes to carry into DECISIONS

1. The plan assumed an epilogue `if` is required to keep hooks optional — confirmed, and
   confirmed the built-in relies on exactly this (`{% if class.annotationArgs.component %}`).
   There is no other gate on hooks.
2. `mint build` never analyzes; every "the analyzer will probably catch that" claim in
   docs must be routed through `mint check` (needs `rojo` for the sourcemap).
3. Provided modules are verbatim: syntax errors, unknown names, even unterminated strings
   pass `mint build`; `mint check` is the only net. Docs must not promise otherwise.
4. Class-target annotations on the wrong member kind are silently accepted (M08);
   field/func-target annotations are not. This is existing behavior; documentation states
   it, never fixes it.
5. Class name == provided module name is a silent shadow with no diagnostic (M21).
6. `requires` is order-insensitive (validation only); execution order is `mint.config`
   order (reverse for destroy).
7. Side visibility codes are per naming side: `MINT0901` client naming a server module,
   `MINT0902` server naming a client module, `MINT0903` shared naming a server or client
   module.
8. The fixture tree (`tests/fixtures/plugins/`) is the best existing end-to-end example
   of a user plugin (alpha: annotations + adds.field + all four hooks + templates; beta:
   requires + provides) and is what the gate's `check-plugins.sh` exercises. It is the
   right base for the M2 example.
9. Wally layout verified from source, not by running Wally; crates.io and the Wally
   registry are unreachable from this sandbox. The Wally page, if any, must say "unverified
   with Wally itself; layout read from Wally's installer source".
10. No run of a provided module on Studio/lune was performed; side-visibility and
    `script.Parent` requires in emitted provided modules are verified only at the
    build-output level. Everything runtime-shaped is labeled accordingly.
