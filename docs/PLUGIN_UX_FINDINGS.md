# Plugin UX findings (Round 12)

Two questions the owner asked (`docs/MINT_ROUND12_PLAN.md` §1):

1. Can the current plugin system do X, and how hard is it? (this file, M1)
2. How easy is it for a first-time reader, following only the new guide? (M5, appended below)

Everything here is about the current compiler on this branch (`6ed89a3` + the Round 12 M0
commit). "Works" means verified by a run in a `mktemp -d` project, or by the gate
(`check-plugins.sh` pattern); "not possible" means read from the source, not from absence
of imagination. Bugs/ambiguities found along the way go to the same table's evidence column
and are **not fixed** (Round 12 is docs-only); they are cross-referenced to
`docs/PLUGIN_SPIKE.md` §10/§11 and DECISIONS D182.

## 1. Task table

| # | Task | Works today? | How hard | Evidence |
|---|---|---|---|---|
| 1 | Add a shared Luau module to my project (no plugin) | **Yes, with caveats**: drop a `.luau` file under `src/` (it is copied to `out/<side>/…` mirroring its path relative to `src/`, first component kept), then `local X = require(script.Parent…)` from a top-level local of a `.mint` file. Mint never checks X; `mint check` (luau-lsp + Rojo sourcemap) fails on a bad path (`Luau.TypeError`, exit 1). `mint build` does not check anything. | Easy to write; moderate to wire up correctly (path must match the Rojo tree); nothing Mint-side helps you | Spike §5, §9 Route B/C, M15/M19-redo |
| 2 | Add a client-only (or server-only) Luau module | **Yes, as a plugin**: `provides = Thing:client:path` is side-checked (`MINT0901/0902/0903`). Outside a plugin there is no side checking for plain Luau at all — a client module is just a file; wrong-side requires are runtime errors (or `mint check` failures only if the tree path is wrong) | Easy–moderate | Spike §5 matrix, §9 |
| 3 | Give my classes an annotation of my own | **Yes**: `annotations = audit:class` in `plugins/<name>/plugin.config`. The annotation carries arguments (raw Luau source, never evaluated) and does **nothing at all** unless a hook/epilogue template reads it via `{% if class.annotationArgs.audit %}…{% endif %}` | Moderate: write the descriptor, the template, and understand the schema JSON (`annotations`, `annotationArgs` as raw strings) | Spike §2, §3, §7 |
| 4 | Add a field to (all or some) classes | **Partially**: `adds.field = Name:Type` injects the field into every class whose parent is exactly `Object` — no opt-out, no per-annotation gating, inherited classes are skipped silently. The field is in the exported type and initialized to `nil` in the constructor. A *typed field that only annotated classes get* is **not possible** | Easy to enable; hard to use precisely, and there is no way around the "every plain class" scope | Spike §4 (`apply_fields`), demo run with Base/Child/Unrelated |
| 5 | Run my code per class/instance (a "hook") | **Yes**: `hook.init` (in `new()`, before `_init`), `hook.ready` (after `_init`, in `task.spawn`), `hook.destroy` (in `Destroy()`, re-entry guarded), `hook.epilogue`/`templates` (at module end, require time). Not conditional per class — hooks run for **every** class; the only gate is `{% if … %}` inside the template | Easy to add; moderate to write safely (`self` is `any`, nothing is checked) | Spike §6 (codegen call sites, order, destroy reversal) |
| 6 | Use a plugin's module from `.mint` code | **Yes**: the provided module's bare name auto-imports into member bodies; side rules enforced; generated code requires `script.Parent.Mint.<Name>` | Trivial | Spike §5, M13/M14 |
| 7 | Use a plain `.luau` file from `.mint` code | **Yes, untyped passthrough**: top-level `local X = require(<instance path>)` after the class header; copied verbatim; `mint check` is the only verifier (`Luau.TypeError: Unknown require` on a wrong path, exit 1); `mint build` passes regardless | Easy | Spike §9 Route B, M15 |
| 8 | Use a package-manager package (e.g. Wally) from `.mint` | **Not supported; possible with hands on the ropes**: hand-map `Packages/` into `default.project.json`, hand-build or Wally-install the `_Index/<scope>_<name>@<version>/<name>/` layout, require via an instance-relative path in a top-level `local`. Verified end to end with a **hand-built** tree; layout read from Wally's installer source; **Wally itself never run**; nothing is checked by Mint; `mint check` verifies the require through the Rojo sourcemap. The `Packages.<Alias>` proxy is a `.lua` file | Hard, and every step is unsupported | Spike §9 Route D (all evidence) |
| 9 | Distribute my plugin to another project | **Manually only**: copy the `plugins/<name>/` directory into the target project and add `plugins = <name>` to its `mint.config`. No versioning, no registry, no lockfile, no `mint plugin add`, no namespace protection beyond "first directory wins" over built-ins | Trivial to copy; no guarantees | Spike §1 resolution rules |
| 10 | Test my plugin | **No plugin test framework**: the honest pattern is a scratch project built/checked/run in CI (this repository's `check-plugins.sh` does exactly that: temp dir, `mint check`, golden output compare, `rojo build`, luau-lsp both solvers, `lune run`). Docs can teach copying the pattern; the gate cannot be reused by users as-is | Moderate | `scripts/check-plugins.sh`, `tests/fixtures/plugins/` |
| 11 | Stop hooks from running for one specific class | **Not supported**: the only conditional is `{% if %}` inside the template (which can emit nothing for the classes you don't want). The hook itself is unconditional | Easy via template `{% if %}`; impossible otherwise | Spike §6, §8 (built-in's own `{% if %}` pattern) |
| 12 | Annotation with arguments, checked by the compiler | **Syntax-checked only**: arguments are stored as the raw source string, validated only to parse as a Luau expression list (`full_moon`, `local __mint_annotation = { … }`); never evaluated, never type-checked; empty `()` allowed; no-parens form stores `""` (falsy in `{% if %}`) | Easy; zero safety | Spike §2, `annotation_args` in plugins/mod.rs:805 |
| 13 | Make my plugin's annotation change how code is generated | **Not possible**: no new syntax, no body rewriting, no new build stages; the compiler recognizes only the built-in annotation names (`remote`, `replicated`, `bind`, `component`) for codegen. A user plugin can add data + template text + a module, nothing more | Impossible | Spike §8 (whole section) |
| 14 | Import my plugin's module with types (autocomplete, checking) | **Not possible**: provided modules are ordinary Luau copied verbatim; the analyzer sees them as untyped `ModuleScript`s; no `.d.luau` is generated or consumed for them; names are invisible to the LSP outside class bodies that use them | Impossible today | Spike §5, §8 |
| 15 | Name a provided module after a project class | "Possible", silently: builds fine; the class shadows the plugin module inside member bodies (class locals are `any`, analyzer blind); the call fails at runtime | Trivial to do by accident; nothing warns | Spike §5 (M21), §11.5 |
| 16 | Add lints / diagnostics from a plugin | **Not possible**: no plugin hook exists for diagnostics; unknown names are `MINT0320` regardless of plugins; annotation misuse is `MINT0120` and is compiler-owned | Impossible | Spike §8 |
| 17 | Package the plugin itself as a Luau package (Wally) for Roblox use | **Not verified and not sane**: there is no defined story for a plugin as a *runtime* package; the runtime halves (provided modules) are plain Luau and could be copied out, but nothing in Mint helps, and this round does not explore it | Unverified | Not researched (out of scope; flagged here honestly) |

## 2. Reading of the table (for the owner)

- The plugin system is a **template injection system with annotations as payload**, plus
  verbatim module shipping with side rules. It is genuinely good at: shipping a helper
  module with a side check, tagging classes and reacting at build/require time, and
  keeping per-instance setup/teardown next to the class.
- It is not a macro system, not a code generator hook, and not a package manager. Every
  task that needs "different codegen" (13, 14, 16) is out.
- The two worst traps are *silent*: `provides` + class with the same name (15) and
  `adds.field` quietly landing on every plain class (4). Both are documented, neither is
  fixed this round.
- The unsupported-but-real escape hatches (7, 8) both lean on `mint check` as the only
  verifier; they fail open in `mint build`. Docs must say this every time.

## 3. Page plan (what M2–M5 will write)

All pages English in this section except where noted; Thai hand-written translations in M4
(`reviewed: false`). Every `.mint` block compiles in the docs harness; every
`plugin.config`-family block is extracted and run in a temp project by the M3 gate check.

| # | Page | Type | Contents (honest scope) |
|---|---|---|---|
| 1 | `site/pages/concepts/plugins.md` — **How plugins work** | Concept | The model: `mint.config` list → directory-shadows-builtin resolution → descriptor → classes compiled with hooks injected → output layout (`out/<side>/Mint/`) → what is lazy/unchecked. The 11 runtime modules and `__MINT_REQUIRE_*__`. The built-ins exist because the compiler knows them by name; that is the line your plugin cannot cross |
| 2 | `site/pages/guide/write-a-plugin.md` — **Write your own plugin** | Guide | Copy-paste from empty project: `mint init`, make `plugins/audit/`, descriptor, one provided module with a `__MINT_REQUIRE_TableUtil__` marker, one `{% if %}`-gated init hook, one annotated class, build, inspect `out/`, `mint check`. Exact file texts, matching `examples/plugin/` byte-for-byte |
| 3 | `site/pages/guide/use-luau-or-packages.md` — **Use a Luau file or a package** | Guide | The four routes (plugin provides / top-level local passthrough / plain `.luau` under `src/` / hand-mapped package-manager tree), each with verified status, what Mint does and does not check, and the Wally subsection labeled unverified (layout read from Wally's installer source; Wally not run; not a supported Mint feature) |
| 4 | `site/pages/reference/plugin-config.md` — **plugin.config** | Reference | One row per descriptor key with grammar, validation and failure mode; error table (`MINT0001`, `MINT0101`, `MINT0120`); the template language in one section. English in both locales. (The *generated* descriptor table in `reference/plugins.md` gets accuracy fixes in place, generated with `--check` like the other reference pages) |
| 5 | `site/pages/reference/plugins-built-in.md` — **The built-in plugins** | Reference | Per built-in: its descriptor (real file), the compiler behavior beyond the descriptor (with the §8 honesty wording), module API (`Input.*`, `ComponentService.*`, `Net.*` signatures), debug-build `setTrace(true)` emission. English in both locales |
| 6 | `reference/plugins.md` (generated) — accuracy fixes | Reference | `site/data/reference.json` texts: `annotations`/`hook.*` no longer say "annotated class"; `adds.field` says "every class whose parent is `Object`"; the "a plugin of your own is on its own" sentence is replaced by links to the new pages. `plugins.note` updated. Regenerated with `--check` |
| 7 | `examples/plugin/` — **The `audit` example** | Example | The small-but-real example used by page 2: a `plugins/audit/` that logs instance creation/destruction of `@audit` classes into a shared `Audit` module; a two-class project (`Enemy` annotated, `Villager` not, to show the gate); README, `mint.config`, `default.project.json`; wired into `check-examples.sh`-style gate coverage in M3 |
| 8 | Sidebar + search (`site/nav.json`) | Site | Guides += pages 2–3; Concepts += page 1; Reference += pages 4–5; Examples += `plugin` |
| 9 | Existing "Plugins" reference links | Site | "Write your own plugin", "How plugins work", "Built-in plugins" linked from `reference/plugins.md` (via the generated note from `reference.json`) |

Explicitly **not** in the plan (deferred, §3 of the round plan): Wally support, plugin
manager, descriptor changes, fixes for anything in §1, plugin publishing story, translating
generated references.

## 4. Evidence index

- Resolution, error matrix, all "verified" cells above: `docs/PLUGIN_SPIKE.md` §1–§11.
- The gate pattern for "test a plugin": `scripts/check-plugins.sh`, `tests/fixtures/plugins/`.
- Generated-file spot checks (hook placement, epilogue position, shadowing): the temp
  projects cited in spike §5, §6, §10.

## 5. Findings from M2–M4 (2026-12-01)

Found while writing the pages and wiring the gate. None of these are fixed (docs-only
round); two of them changed what the gate can check.

1. **The built-in plugin descriptors are embedded in the compiler; the on-disk
   `plugin.config` files are reference copies that nothing reads.** `builtin()` in
   `crates/mint-core/src/plugins/mod.rs` declares each built-in's `name`/`provides`/
   `annotations`/`hooks` as Rust literals. The module bodies (`plugins/input/Input.luau`,
   `plugins/component/ComponentService.luau`, `plugins/component/register.luau.template`,
   `runtime/Net.luau`) are embedded with `include_str!`, so those files are byte-identical
   to what runs. The descriptor files `plugins/input/plugin.config` and
   `plugins/component/plugin.config` are *not* embedded and *not* read by any build or
   test — equality between a reference copy and the embedded declaration is enforced by
   nothing. `replication` has no descriptor file at all. The docs quote the reference
   copies where they exist (and now say so) and the embedded source for `replication`.
2. **The `replication` built-in's descriptor cannot be reproduced as a project plugin.**
   `bind`, `remote` and `replicated` are reserved annotation names and are refused with
   `MINT0001: invalid or reserved annotation` — verified by a temp project with a
   `plugins/replication/plugin.config` copied from the embedded declaration: the build
   fails at the descriptor. That refusal is presumably intentional (it is what keeps
   codegen-defining names out of user plugins); it also means the built-in cannot be
   shadowed or tested outside the compiler.
3. **Descriptor validation reads every declared file at load time, not at use time.**
   A `hook.init` naming a missing file fails the build with
   `MINT0001: plugin file 'missing.luau.template'` at the `plugin.config` line even if no
   class ever references anything (verified). Likewise a `provides` file that does not
   exist fails at the `provides` line (verified). A missing *provided module* is therefore
   an error even if no class references it — unlike the documented "emitted only when
   referenced" behavior, which concerns copying, not validation.
4. **The docs harness silently ignored `ini` and `text` fences.** No `file=` excerpt in
   those languages was ever checked; the plugin.config blocks M2 wrote would have been
   unverified text. Fixed in M3: `text file=`/`ini file=` are now excerpt-checked, and a
   new `ini plugin-parse name=<plugin> [from=<dir>]` mode parses the block with the real
   `mint` in a temp project (the `from` directory is copied to `plugins/<name>/` first and,
   when it holds a `plugin.config`, the block must equal it). All descriptor blocks in the
   new pages are either parsed this way or quoted against source. Self-test mutations for
   both modes are in `scripts/site_selftest.py`.
5. **`mint init` writes a default `plugins =` line**, so a `mint.config` gains the key by
   editing that line, not by appending one (appending yields `MINT0001: duplicate key`).
   Worth knowing when writing fixtures by hand.
6. **No disagreement was found between the built-ins' on-disk reference copies and the
   embedded declarations** (input: `name`/`provides` only; component: `component:class`,
   `ComponentService:shared`, `hook.epilogue`). They could drift silently in the future
   (finding 1).

Not findings, recorded for completeness: `mint build` still performs no analysis
anywhere; provided modules are copied verbatim and only parsed by `mint check`; the
`TableUtil` marker story is as documented.

## 6. M5 ease-of-use test (2026-12-01): following only the new guide

Method: a fresh temp directory (`mktemp -d`-style, outside the repository), the `mint`
binary built from this branch, `rojo`/`lune` from `tools/` on `PATH`, and nothing but
`site/pages/guide/write-a-plugin.md` as instruction. Every fenced block was extracted
programmatically from the page source (equivalent to copy-paste from the rendered site,
whose fences show no info-string directives). The project built, checked and packaged.
Stops and guesses, in order, with exact output:

**S1 (step 1 — the one real blocker in the guide).** `mint init audit-demo` created the
project. The guide says: edit `mint.config` "so it ends with" `plugins = audit`. The file
already contains an empty `plugins =` line (mid-file, after `definitions =`), which the
guide never mentions. The most literal reading of "ends with" is to append a line at the
end — which is what was done, and which fails immediately:

```
error[MINT0001]: duplicate key 'plugins'
  --> ./mint.config:43:1
   |
43 | plugins = audit
   | ^^^^^^^^^^^^^^^
   |
```

The working edit (replace the empty `plugins =` line with `plugins = audit`) is not what
the words on the page say. A first-time reader has to guess that the empty line exists and
that it must be replaced. Fix for the page: one sentence — "`mint.config` already contains
an empty `plugins =` line; replace it".

**S1b (step 1 — expected, but the page never says not to build yet).** After fixing the
config but before creating `plugins/audit/`, an impatient `mint build` fails with:

```
error[MINT0001]: cannot read plugin 'audit': No such file or directory (os error 2)
 --> ./plugins/audit/plugin.config:1:1
  = help: correct the plugin configuration or its files
```

The directory the error makes me create next is exactly step 2, so the page's order is
self-consistent; but the guide never warns that building before step 2 fails, and the
error names a file (`plugins/audit/plugin.config`) that does not exist yet. Not a blocker.

**S2 (step 6 — only for a reader who skipped the requirements line).** `mint check`
without `rojo` on `PATH`:

```
cannot run rojo sourcemap: No such file or directory (os error 2)
```

exit code 2. The message never mentions `rojo`; the requirements line does ("`mint check`
with `rojo` on your `PATH`"), but nothing on the page quotes this failure, so a reader
whose `PATH` is wrong gets an unexplained exit 2.

**S3 (step 7 — the command is the repository's, not the reader's).** In the reader's own
fresh project, the guide's
`mint build examples/plugin --target lune && (cd examples/plugin && lune run run.luau)`
fails as written:

```
error[MINT0002]: cannot read config: No such file or directory (os error 2)
 --> examples/plugin/mint.config:1:1
  = help: run mint init or select a project containing mint.config
```

exit code 1. `examples/plugin` only exists inside a Mint repository checkout; the guide
does not say the command is for the repo example, and the reader has no `run.luau` of
their own anywhere in the guide, so **there is no headless way given to run the plugin the
reader just wrote** — verification stops at `mint check` and at reading `out/`.

**S4 (wording stumbles, not stops).** "Villager-less builds with `@audit` print nothing"
is hard to parse on first read; the bare-`@audit`-stores-`""` explanation arrives in the
same breath as the `{% if %}` semantics it depends on. The `plugin.config` reference
cross-link in that paragraph is correct, but the paragraph rewards a re-read.

**What worked exactly as the page claims** (so the docs are load-bearing there):

- After S1, `mint build` printed `Compiled 3 class(es)` and wrote 23 files, exit 0, on the
  first attempt — including emitting `out/shared/Mint/Audit.luau` lazily (an annotated
  class referenced `Audit`).
- `mint check` printed `Mint check passed.` (plus the standing note about 15 known type
  errors in vendored SignalPlus, D018/D021), exit 0.
- `rojo build default.project.json -o demo.rbxlx` succeeded, exit 0.
- `out/shared/Enemy.luau` contains `Audit.record("combat", "init", "Enemy")` inside
  `__plugin_init`, matching the page's excerpt byte-for-byte;
  `out/shared/Villager.luau` has an empty `__plugin_init` and no `Audit` require at all.
- The fenced blocks in the page extract with no mangling, so copy-paste yields the working
  files (the `hello.mint` left behind by `mint init` also compiled harmlessly and is never
  mentioned in the guide — worth one sentence for tidiness).

Net: one true blocker (S1, a one-sentence fix in the page), one environment failure with
an unhelpful message (S2), one command that cannot run outside the repo (S3), two wording
stumbles (S4). The guide is otherwise accurate — every behavioural claim that was exercised
held.

## 7. Questions for the owner

Listed as design options with their evidence, not chosen and not recommended (round
scope: no design work). The evidence columns point at this file and `docs/PLUGIN_SPIKE.md`.

**What "Wally support" could mean, option by option:**

1. **Docs-only (status quo, already partly written).** The hand-mapped `Packages/` route
   documented honestly with its caveat. Evidence: task 8 of the table — verified with a
   hand-built tree; layout read from Wally's installer source; **Wally itself never run**;
   every step unsupported; Mint checks nothing. Cost: reader effort, no guarantee any
   Wally version works; benefit: zero compiler work.
2. **Mint-side recognition of a package tree** (compiler learns where `Packages/` lives,
   what an alias maps to). Evidence: would close the silent-failure modes of route D
   (wrong tree path fails only in `mint check`; nothing in `mint build`; provided modules
   stay invisible to the analyzer — task 14). Cost: compiler change, out of this round.
3. **Package-manager command** (`mint pkg add …`). Evidence: there is no precedent in the
   CLI for an install command; `mint init` is the only project-generating command today.
   Cost: implementation + manifest semantics + lockfile questions.

**What a "plugin manager" could mean, option by option:**

1. **Nothing (status quo).** Distribute by copying `plugins/<name>/` and adding
   `plugins = <name>`. Evidence: task 9; no versioning, no registry, no namespace
   protection beyond directory shadows built-in, reserved names unusable by user plugins
   (§5.2). Cost: every consumer edits config by hand and inherits no update story.
2. **A copy-and-register command** (`mint plugin add <dir-or-url>`): copies the directory
   into `plugins/`, inserts/replaces the `plugins =` line (which today means replacing,
   not appending — §5.5, and S1 above), validates the descriptor by loading it. No
   registry, no versions. Cost: small; but it *hard-codes* the one distribution pattern
   that exists and blesses copy-paste as the answer.
3. **A registry with versions and a lockfile.** Evidence: nothing in the descriptor format
   carries a version (§5.1); `requires` lists only *enabled* plugins, not ranges; the
   eleven runtime names are the only reserved namespace and nothing stops a publisher
   providing a name another project expects. Cost: the largest option; also the only one
   that answers "how do I get someone else's plugin durably".

Also open, from §1: whether `adds.field` should stay "every plain class" scope (task 4);
whether provided modules should get analyzer-visible types (task 14); whether diagnostics
from plugins should exist at all (task 16). None of these is answerable from the evidence
in this file alone; they need the owner's call.
