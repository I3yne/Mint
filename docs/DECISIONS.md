# Decisions

The implementation plan is authoritative. Entries below record environment discoveries and choices not already fixed by it; each includes how to reverse the choice.

## D001 — Verify tool pins on the actual runner
- Question: The feasibility host was Debian 13 / Node 20; this checkout runs Debian 12 / Node 22. Are pinned tools available?
- Choice: Retain the requested pins where available, use Cargo with at most two jobs, and record exact installed versions. Never silently substitute an unverified tool.
- Reason: Reproducibility and the plan’s resource limits.
- How to flip: Update `scripts/setup-tools.sh` and the toolchain pins together after a successful setup/check run.

## D002 — Retain supplied vendor repositories
- Question: Expected `runtime/vendor` modules are absent, but original owner-supplied sources exist under `vendor/`.
- Choice: Preserve both original directories and copy the exact modules and license texts into `runtime/vendor/`; isolate API differences in Maid/Signal adapters. Do not download a replacement.
- Reason: The owner has supplied the third-party code already.
- How to flip: Owner replaces the runtime copies with approved revisions and records provenance.

## D003 — Restricted-egress tool bootstrap
- Question: How can compilation continue when the pinned Rust endpoint and crate registry are blocked?
- Choice: `setup-tools.sh` tries the normal pinned route first. On this runner it uses SHA-256-verified `arena-rust-toolchain` 1.97.0 wheels and immutable upstream Git source archives for Cargo dependencies. Generated vendor manifests resolve workspace inheritance and omit unused optional/dev dependency graphs; source code is unchanged. Provenance is in each `.mint-source.json`. This is a development fallback, not a byte-identical crates.io supply-chain assertion.
- Reason: Continue autonomously using only allowed hosts, without substituting our own parser or runtime libraries.
- How to flip: Run with `MINT_ALLOW_TOOL_FALLBACK=0` on an unrestricted runner; remove generated `.cargo/config.toml` / vendor directory and use the committed Cargo.lock. `MINT_REQUIRE_PINNED_TOOLS=1` gates acceptance on exact pins.

+## D004 — Luau-lsp exact source build
- Question: Release ZIP redirects are blocked. Can the pinned analyzer still be verified?
- Choice: Build luau-lsp 1.70.1 from commit `0382dc76ca9b73df3c8e7c9cd85a8dd493cbd0ae`, with its exact Luau submodule `c0e346edd89066b44dca174c9f54ce84c746a540`. CMake comes from the allowed PyPI registry. Sentry and tests are disabled; the analyzer CLI is built at Release with two jobs.
- Reason: Preserve the exact analyzer version and test real output rather than skip analysis.
- How to flip: Replace `tools/luau-lsp` with the official release asset using the normal setup route.

+## D005 — Temporary Lune/Rojo binary fallback
- Question: Exact release assets cannot be downloaded, while runtime/layout tests are needed now.
- Choice: Use the checksum-verified public mirror `madswibejespersen-gif/roblox-lab-tools` for local tests with Lune 0.10.5 and Rojo 7.7.0. Print a warning and write `tools/.binary-fallback.json`; do not claim exact pinned acceptance.
- Reason: These are the upstream authors’ binaries, not replacement implementations. The mirror documents its provenance and its SHA256SUMS pass.
- How to flip: Install official 0.11.1 / 7.7.1 assets and rerun all checks; remove the marker. Exact-version verification remains a release gate.

+## D006 — Diagnostic renderer
- Question: miette or ariadne?
- Choice: Use ariadne 0.6.0 for human caret rendering, with a stable internal diagnostic model and JSON serialization independent of rendering.
- Reason: The plan requires one of these renderers; ariadne has a small dependency graph and supports precise source spans.
- How to flip: Replace the human renderer while retaining the diagnostic model and golden JSON.

+## D007 — API-derived service list
- Question: How should the initial service list handle undocumented and internal services?
- Choice: Follow section 6.7 and list every API class tagged `Service`, without claiming the tag establishes script security or side availability. Side data remains unverified.
- Reason: Filtering `NotCreatable` excluded ordinary services such as Players and RunService. A security-reviewed allowlist cannot be inferred reliably from the class tags alone.
- How to flip: Replace or augment the initial side/security data with evidence from Studio and update its provenance.

## D008 — Owner decisions: sandbox tools and vendor location
- Question: Must this sandbox continue chasing pinned binary versions or copy supplied libraries into a second vendor tree?
- Choice: Owner accepts the documented Rust 1.97.0, Lune 0.10.5 and Rojo 7.7.0 fallbacks permanently for this sandbox. Owner will verify the plan's pinned versions locally. Treat the existing `vendor/` directory as the authoritative vendor directory; do not duplicate its contents into `runtime/vendor/`. This supersedes D002's proposed copies and the sandbox-pinned gate in D003–D005.
- Reason: Focus effort on a working compiler vertical slice; preserve supplied vendor source and licenses.
- How to flip: Owner changes this decision; locally verify the pinned versions using the handoff in STUDIO_TODO.

### D009 — Parent-owned field factory
Inherited constructors obtain a fresh table from the generated parent `__fields()` factory before assigning child fields. Although a single literal can benchmark faster, evaluating parent initializers in their defining module preserves file-local scope and per-instance allocation. The factory and flattened method table are emitted only for classes that have indexed children; static variables are not copied. The preliminary Roblox emitter currently supports same-side parent paths only; Rojo-derived cross-root imports remain M4 work.

### D010 — Client shared imports default to direct indexing
- Question: Does luau-lsp resolve exported module types through `WaitForChild` chains with a Rojo sourcemap?
- Choice: Default `clientWaitForChild` to `false`; retain the opt-in setting. With luau-lsp 1.70.1, both solvers report `Unknown require: unsupported path` and `Unknown type` for a casted `WaitForChild` chain. The same module reached through direct indexing resolves cleanly with the same Rojo sourcemap and project working directory.
- Reason: The plan requires analyzer-clean output and explicitly selects this fallback when the experiment fails. Direct indexing may race replication in Studio; S06 contains a paste-ready test and the opt-in.
- How to flip: Set `clientWaitForChild = true` per project when replication safety outweighs the current analyzer limitation, or revisit when luau-lsp can statically resolve the chain.

### D011 — Rojo path resolution
- Question: How should the compiler derive imports when filesystem and DataModel layouts differ?
- Choice: Resolve each output path through the nearest `$path` mapping in the configured Rojo project tree, use `script.Parent` paths within a service and `game:GetService` across services, and reject missing/ambiguous mappings with MINT0602. Lune uses relative filesystem requires and ignores Rojo. Nested Rojo project inclusions are not yet expanded; an unmapped output fails rather than guessing.
- Reason: Rojo may place sibling output roots under unrelated services or rename their mounted folders. File-relative paths alone are not safe across roots.
- How to flip: Extend the mapping loader to traverse included projects, retaining ambiguity checks and the same integration fixture.

### D012 — Passthrough side precedence
A plain `.luau` file's exact first-line `--@server`, `--@client`, or `--@shared` marker takes precedence over its `.server.luau`/`.client.luau` suffix; otherwise the suffix determines the side, and an unmarked file is shared. Contents are copied byte-for-byte and never parsed. To flip the precedence, change `passthrough_side` and its integration test.

### D013 — Lazy registry and Lune's yielding require
- Question: Lune 0.10.5 uses an asynchronous require that cannot yield across an `__index` metamethod on first load; how should lazy registries be tested?
- Choice: Keep the specified Roblox lazy `__index`/require design and issue non-fatal MINT0603 for `--target lune` with `registry = lazy`. Test true load-once behavior with a synchronous test-only require stub, and test real module identity/caching in Lune after preloading. The lazy facade is `{[string]: any}`, so its field types intentionally degrade.
- Reason: Changing lazy registries to eager loading for Lune would silently violate their semantics. The sandbox's fallback Lune is not the pinned 0.11.1; Studio and the pinned version need separate verification.
- How to flip: If owner verification shows non-yielding first-load support, remove the warning and preloads; if Studio exhibits the same failure, redesign the registry API instead of silently loading eagerly.

### D014 — Self-contained initialized projects
`mint init` embeds the repository's current Roblox definitions snapshot into `definitions/globalTypes.d.luau` and configures `luau-lsp` from PATH, so generated projects can be analyzed without a Mint checkout. The definitions are a snapshot, not automatically updated; replace the file with current compatible definitions when needed. Initialization refuses to overwrite existing scaffold files.

### D015 — Owner-supplied vendor APIs (M5)
- Trove `vendor/trove/init.luau` is sleitnick/trove 1.8.0, MIT; `new()` returns a Trove with `Add`, `Connect`, `Once`, `Remove`, `Pop`, `Extend`, `Clean`, and `Destroy` (alias of `Clean`). `Connect` requires both `Connect` and `Once`; cleanup order is explicitly unspecified. Functions are scheduled with `task.spawn`; threads are cancelled, and tables use `Destroy`/`Disconnect` (or lowercase equivalents).
- SignalPlus `vendor/signalplus/source/init.luau` is 3.7.2, MIT; the module returns a **constructor function**, not a table with `.new`. Instances expose `Connect`, `Once`, `Wait`, `Fire`, `DisconnectAll`, and `Destroy`; connections expose `Connected` and `Disconnect`. `Fire` reuses coroutine threads; callbacks use `task.spawn` unless the ModuleScript's `Deferred` attribute selects `task.defer`. Disconnect unlinks list nodes; `DisconnectAll`/`Destroy` clear links, and `Destroy` removes the metatable.
- Adapters must honor these actual shapes and preserve vendor files unchanged. Callback/disconnection scheduling behavior in Roblox is queued for Studio verification; Lune tests must provide Roblox globals/module-script context to the real sources rather than silently replacing them.
- The supplied Trove source exactly matches `Sleitnick/RbxUtil` commit `d796d91231b526f56410c0aa1eb5f227b76ed7ae` (Git blob `338d5cfc42eabd0b7c95e95f85e927faf40ba481`). Its supplied folder lacked the MIT license text, so `vendor/trove/LICENSE.md` was added unchanged from that upstream commit; original vendor files remain untouched.

### D016 — Runtime asset distribution
The compiler embeds its checked-in runtime sources and the unchanged owner-supplied vendor modules/licenses, so initialized projects do not need a second Mint checkout. A versioned manifest determines the transitive modules copied to `out/shared/Mint/`; Lune changes only adapter require paths, never vendor bytes. Missing manifest entries fail MINT9001. To use project-provided vendors instead, add an explicit override policy and retain the same validation and license copying.

### D017 — Unchanged upstream Trove analyzer diagnostic

The supplied Trove 1.8.0 source triggers luau-lsp 1.70.1's new solver on its `Once` closure at `Trove.luau:489` (a recursive optional connection inference error); the old solver accepts it. The source and MIT license stay byte-for-byte unchanged. `mint check` reports this exact bundled-vendor diagnostic as a warning instead of failing solely for that known upstream error; all other analyzer errors remain fatal. Generated Maid construction uses an `any` assignment cast to avoid a separate old-solver alias-invariance error while the protected field retains Trove's exported type. Verify both in Studio (S16).

### D018 — SignalPlus generic typing

The unchanged SignalPlus 3.7.2 source reports generic/return errors at lines 69, 73, 97 and 107 in luau-lsp 1.70.1 (varying by solver). The adapter wraps the real constructor in a generic `new` with an internal cast, so a typed `Signal<number>` connect/fire probe is clean in both solvers; vendor diagnostics are narrowly downgraded to warnings by `mint check` while all others stay fatal. Studio must verify its analyzer and runtime (S17).

### D019 — Reactive instrumentation limits and `read`

Reactive writes use line-preserving AST insertions; statically named `self["field"]` is supported, while dynamic `self[key]` writes in reactive classes report MINT0722 because they could silently bypass notifications. Writes from outside a class are not instrumented. `useReadModifier = true` emits read-only public reactive properties plus mutable internal fields: luau-lsp 1.70.1's new solver accepts and enforces this, while the old solver rejects `read`, so the default stays false pending Studio S01. Enum reactive types remain for M7.

### D020 — Side-aware schedule selection

A shared class module executes in both server and client VMs, but ordering can differ between those sides. The build emits the requested per-side `MintSchedule.luau` tables plus a generated shared selector under `Mint/` that uses `Services.get("RunService"):IsClient()`; each scheduled class configures the shared scheduler from that selector before registering. This keeps ordering correct even for instances created before bootstrap. Ready-time membership supports inherited handlers, with a distinct per-event/class swap index. Lower numeric priority wins ties; class name breaks remaining ties. Studio validation remains S04.

## D021 — SignalPlus under a strict project configuration

**Question:** How should `mint check` handle the unchanged bundled SignalPlus when a project's `.luaurc` enables strict mode globally?

**Choice:** As in D018, downgrade only upstream `TypeError` diagnostics at exact known lines of the bundled `out/shared/Mint/vendor/SignalPlus.luau`. Strict mode exposes additional upstream errors at lines 174, 185, 237, 284, 288, 306, 309, 323, 326, and 335; the original four lines remain covered. Other errors and user/vendor paths still fail. The vendor source remains unmodified. A newer fixed upstream library can replace this line-specific workaround after validation.

## D022 — Startup bootstrap and explicit phase loading

**Question:** How can startup work with eager and lazy registries, anonymous classes, and a disabled bootstrap?

**Choice:** Each generated side-specific bootstrap waits for game load, requires its registry and each visible class explicitly, then invokes `Mint.runPhases(startupWarnSeconds)`. Explicit requires ensure phase registration even for lazy registries or classes without `className`. Phase methods are static, sorted by the same per-side schedule as RunService handlers, spawned individually in order, and joined before the next phase; errors are warned and do not prevent other handlers. `Mint.started`, `Mint.Started`, and `Mint.onStarted` expose completion. Running phases again after completion is a no-op; a simultaneous run errors. With `bootstrap = false`, the user may require relevant classes and invoke `Mint.runPhases` manually. Roblox game-load timing and event behavior remain queued for Studio in S07.

## D023 — Scheduler pcall benchmark

**Question:** What is the measured cost of the planned debug per-instance isolation versus release batch isolation?

**Choice and result:** Keep debug per-instance `pcall` and release per-class batch `pcall`: debug continues after each failing instance, while release continues at the next class. On this sandbox with Lune 0.10.5, `tools/lune run bench/scheduler.luau` (real scheduler, mocked event, 5 samples of 100 frames, median, trivial callback) measured ns/instance/call: 1,000 release 47.6 / debug 183.6; 10,000 release 47.3 / debug 184.8; 50,000 release 43.9 / debug 189.8. Each event made one connection. These include the callback and dispatch, not just pcall, and are not Roblox performance claims. Re-run the companion Studio script and compare interpreter/native there (S04); pinned Lune remains owner verification.

## D024 — Debug scheduler leak reports

`Mint.leakReport()` returns a newly allocated snapshot of `{ object, class, trace }` for each unique live instance in debug scheduler batches; `class` identifies one registered batch (an inherited object can belong to more than one), and `trace` is the constructor traceback. It walks scheduler arrays only when called and adds no per-frame tracking or duplicate strong registry. Debug generated scheduler classes install the reporter; release-only builds return an empty array. Keeping a snapshot retains its object references until the caller releases it. Destroy/removal eliminates instances from future snapshots.

## D025 — Class tag inheritance (incremental)

Static class tags use one class-level set, shared by a child with no new tags and cloned when a child adds tags; instances allocate no tag set. `Object.HasTag` is copied to all generated classes and appears in their exported type. `tagsStrict` currently validates static/tracked header names against the config with MINT0731; string-literal calls, dynamic and tracked runtime tags are still pending and must not be considered complete. The current compiler permits one user-class inheritance level (existing MINT0201 restriction).

## D026 — Dynamic tag sets (incremental)

`dynamic tags` exposes typed `AddTag`/`RemoveTag`, inherited by a child. The first mutation lazily clones the effective class tag set so removing a static tag affects only that instance and never the class or siblings. Without the header, unshadowed bare calls and `self:...` calls produce MINT0730; the lexical collector respects local shadowing. Calls on other typed class references and strict checks on string literals are not yet covered, and tracked tag registration remains pending. Dynamic modifications do not yet publish tracked events, because tracked tags remain explicitly rejected.

## D027 — Tracked tag membership

**Question:** Does `tracked tags Enemy` itself assign a tag, or select which existing/dynamic tags participate in the registry?

**Choice:** Tracking selects membership to observe; declare `tags Enemy` or dynamically add `Enemy` to make an instance a member. Registration happens after `_init`, captures its mutations, and skips instances destroyed in `_init`. Inherited tracked sets are merged; only tracked, currently present tags enter the strong registry. Dynamic membership updates are idempotent; Destroy unregisters before signal/maid cleanup, and reentrant destruction during a TagAdded callback cannot re-register. `Mint.getTagged` returns an independent unordered snapshot; `Mint.TagAdded`/`TagRemoved` are SignalPlus signals allocated lazily on first use. Retaining snapshots holds their objects. If owner intent is that tracked names also imply static assignment, merge the tracked names into the generated class tag set instead.

## D028 — Strict literal tag checks (incremental)

Under `tagsStrict`, direct unshadowed bare or `self:` calls to `HasTag`/`AddTag`/`RemoveTag`, and `Mint.getTagged`, validate simple string-literal arguments against the config (MINT0731). Lexically shadowed locals are not mistaken for runtime APIs. Escaped/interpolated/dynamic strings are deliberately not guessed; receiver references to other typed instances remain future work. Header validation from D025 still applies.

## D029 — Typed tag parameter diagnostics

Direct `other:AddTag`/`RemoveTag` and simple literal checks now also apply when `other` is a method parameter with an explicit, visible Mint class type. Inherited dynamic capability is considered, lexical shadowing is respected, and cache keys include visible class capabilities. Arbitrary local/type aliases, field receivers, escaped strings and untyped values cannot be reliably determined without type checking and remain analyzer/runtime responsibilities; D028's narrower description is superseded for explicitly typed parameters.

## D030 — Standalone data modules in the project index

Enum and struct files are indexed under their declared name, use shared side (their syntax has no side header), participate in duplicate-name checks, imports, registries and dependency cycles, and cannot be extended as classes. Data-only projects with bootstrap disabled copy no Object runtime. Struct field types/default expressions contribute project imports; defaults may use other fields/parameters, shared services and project modules. Constructors evaluate defaults on each call. Default expressions are emitted in the epilogue, with generated default lines mapped back to their member declarations; line/column mapping within a relocated expression is currently anchored to the declaration. Test goldens, `mint check`, Rojo, both solvers and Lune are in `scripts/check-data.sh`.

## D031 — Enum matches and reactive enum values

Known visible enum cases compare singleton strings, reject unknown members (MINT0811), and require every member when a match uses only one known enum and has no `else` (MINT0810); exhaustive debug matches emit a same-line unreachable error, while release emits no extra branch. Enum metadata participates in cache keys. Legacy qualified expressions that do not resolve to an enum remain supported; if a name is locally bound anywhere in a method, enum-specific checking for that name is conservatively disabled to avoid changing shadowed behavior. Both analyzers can still require a following return in a value-returning function in release mode, despite Mint exhaustiveness. Reactive fields accept visible enum types and preserve signal argument typing, including an explicit old-value cast needed by the solvers.

## D032 — Diagnostic catalog and CLI exit codes

`data/errors.json` is the single source for `mint explain` and the generated `docs/ERRORS.md`; `scripts/gen-errors.py --check` verifies catalog coverage and documentation freshness. Mint diagnostics exit 1; usage/internal/tool failures exit 2. `--deny-warnings` is supported by build, watch builds and check, including vendor warnings; warnings remain warnings in JSON. Human build diagnostics render source excerpts when readable, and human check output includes a caret and fix guidance. `--mode` overrides debug/release for one build or watch session without modifying `mint.config`; it is included in cache identity. Analyzer diagnostics remain Luau's own messages rather than a separate Mint type checker.

## D033 — Timer, Spring and TweenHelper runtime foundations

Timer uses one lazy shared Heartbeat connection, disconnects when empty, and creates tasks only to run due callbacks rather than one waiting thread per timer. A repeating timer fires at most once per frame and carries its remainder; timers created during dispatch begin on a later tick. Handles support `Cancel` and `Destroy` for Trove cleanup. Spring uses bounded semi-implicit integration for number/Vector2/Vector3, with `Spring.critical` setting critical damping; very large time steps are capped at 4096 substeps and should not be treated as physically exact. TweenHelper plays a TweenService tween and adds a cancellation closure to the supplied maid. Both-solver and mock Lune tests exist; auto-import/copy integration is the next step.

## D034 — Scoped auto-import of built-in helpers

Unbound `Timer`, `Spring`, and `TweenHelper` references (including parameter defaults and type annotations) import only the referenced shared runtime modules; local/parameter/member shadows and visible project classes take precedence. Struct defaults/types participate. Runtime module paths are included in the incremental cache key and unused modules are removed by the existing output manifest. Lune/Roblox generated fixtures, Rojo, `mint check`, both solvers, lexical-shadow and no-copy tests pass; Studio verification is S19.

## D035 — Pooled instance lifecycle

`pooled` uses a class-private free list; `pooled N` preallocates N empty tables, not initialized/live objects. Destroy runs child/parent hooks, tracked-tag and scheduler unregister, signal cleanup and maid cleanup before returning a cleared table to the pool. Acquisition assigns a new generation, re-evaluates defaults, recreates signals/maid, and calls `_init`; inherited defaults currently use a temporary field table. Pending ready tasks are generation-guarded and suspended ready tasks are cancelled on destruction. Generated own/inherited event callbacks check the captured generation, and the parent cache key changes when a pooled descendant appears. Debug mode warns on double Destroy before reuse. Stale user references cannot be distinguished after reuse, including user callbacks already executing or yielding; callers must explicitly destroy pooled objects and must not retain/use references after Destroy. Debug pools intentionally do not install the usual nonpooled use-after-Destroy trap. Runtime, goldens, tracked tags, reentrant destruction, inherited cleanup, yielding ready, cache, Lune, Rojo and both solvers pass; Studio verification S20 remains owner-only.

## D036 — Declarative plugin foundation

Project-local plugins use `plugins/<name>/plugin.config`; the configuration grammar uses `name:field|func|class` annotation ownership, `name:Type` added fields, and `Name:shared|server|client:path` provided modules. Hook values and template entries are paths relative to the plugin directory, never absolute or escaping it. Enabled-plugin order is retained; missing dependencies, dependency cycles, duplicate owners, unknown keys and reserved replication annotations are rejected. The deterministic template subset supports scalar `{{ class.name }}` paths, nested `{% for field in class.fields %}` loops and `{% if ... %}/{% else %}`; it is non-executable, strict about missing values, and output-limited. This is a tested foundation only: build/schema integration, builtin plugins and annotation/hook lowering remain in progress.

## D037 — Initial schema and lifecycle plugin integration

Enabled project-local plugins now add public fields to root classes before indexing/name resolution; children inherit those fields. Hook templates are rendered against the versioned schema into generated epilogues; init and ready hooks run in config order, destroy hooks in reverse order, with init hooks before user `_init` and destroy hooks before user `_destroy`/cleanup. Hook `self.maid` use activates the existing Maid closure. Code/template content is in cache keys and watch mode observes the plugin directory. `mint schema` finds the enclosing project and includes added fields. Unknown or invalid templates, field collisions, and invalid plugin metadata fail with diagnostics. Provided modules and plugin annotations still produce an explicit diagnostic rather than being silently ignored; their integration and Input/Component remain M10 work.

## D038 — Side-aware plugin-provided modules

A plugin `provides` entry is copied into `out/<side>/Mint` only when a scoped reference or rendered hook needs it. Generated imports use the same target-specific Rojo/Lune resolution as other runtime modules; inaccessible references are rejected with MINT0901/0902/0903. Local/parameter/member shadows and visible project classes retain precedence. Runtime-name and duplicate-module collisions are rejected, and the existing manifest removes modules when unused. Tests cover an imported helper used only by a plugin hook, side failures, shadowing and stale cleanup. Plugin annotations remain explicitly unsupported until the next integration step.

## D039 — Plugin annotations and schema arguments

Enabled plugin annotations are validated against their declared `class`, `field` or `func` target. Class annotations occupy a header line; field/function annotations may be inline or on their own preceding line. Optional same-line Luau argument lists are retained verbatim as `annotationArgs` by name, alongside `annotations`, in the class/field/method schema for templates and `mint schema`. Unknown annotations report MINT0120; disabled reserved annotations retain MINT0121, and `remote`/`replicated` remain reserved. Removing standalone annotation syntax preserves source line numbers; this also fixes standalone `@ready`. Plugin fixture goldens, JSON schema, wrong target, disabled annotation, line mapping, both solvers and full suite pass. Input and Component implementations remain pending.

## D040 — Built-in Input and Component plugins

`input` and `component` are embedded built-ins, with readable configs and sources in `plugins/`; project-local directories of the same name override the embedded versions. Provided modules may use `__MINT_REQUIRE_<runtime-module>__` placeholders, resolved to side-correct Rojo or Lune requires and included in the minimal runtime closure. Input is client-only: `Input.bind(name, {EnumItem...}, touchButton?)`, `rebind`, `unbind`, `getBindings`, `touchButton`, `keyLabel`, `clear`, and lazy `Input.<Action>` signals carrying `(pressed, input)`. Rebind keeps the touch-button setting unless overridden; `ContextActionService` handles keys/mouse/gamepad and optional mobile buttons, `UserInputService` supplies key labels. Mixed enum arrays need an explicit `{EnumItem}` annotation for both solvers.

`@component("Tag")` requires a literal tag and a public `_init(instance: Instance)`, including an inherited constructor. Its epilogue registers a shared ComponentService startup handler. Listeners are connected before scanning existing tags; per-class/per-instance bookkeeping handles duplicate adds, removal/destruction during a yielding constructor, explicit stop, and late registration. `get(class, instance)` exposes the current object. Startup failure reporting follows Mint's existing warn-and-continue semantics. Both features pass Lune mocks, `mint check`, Rojo and both solvers; owner-only Studio checks are S21–S22.

## D041 — Static plugin template entries

In addition to `hook.epilogue`, plugin `templates` entries are emitted as schema-rendered epilogue fragments in the order listed, following that plugin's epilogue hook; duplicate entries are errors. Unknown `__MINT_REQUIRE_*__` dependency placeholders fail at build time instead of leaking unresolved globals. Conditional lookup of a missing schema property is false; direct interpolation remains strict. Goldens, invalid-placeholder tests, both solvers and the full suite pass.

## D042 — VS Code extension architecture

The extension uses a pure TypeScript core and a thin VS Code adapter. Grammar keywords regenerate from `data/keywords.json`; missing external `source.luau` falls back to a bundled minimal Luau grammar. Build/watch launch process tasks without a shell; check consumes JSON into a diagnostic collection, converts Unicode columns to UTF-16 and debounces save checks. Schema-driven Connect completion emits a bare private handler call and a blank handler body, avoiding member/parameter collisions; definitions and field semantic tokens use saved schemas. Semantic shadowing is intentionally conservative and suppresses bare field coloring when any same-name local/parameter is found in the file. Roblox trace mapping uses Rojo's sourcemap and refuses ambiguous suffixes. `mint schema` now supports enum/struct names. CLI/schema providers use the last saved content, and VS Code UI testing remains owner-only S23. TypeScript 7.0.2 and vsce 4.1.0 are pinned; dev-only minimatch is overridden to 11.0.1 to address its advisory and `npm audit` reports zero vulnerabilities.

## D043 — Pooled default helper return types and dual-solver vendor diagnostics

Pooled fields are assigned individually, so Luau can widen the result of an unannotated default helper (for example an enum constant) to `string`. Pooled default helpers now declare their field's emitted return type, preserving analyzer validation rather than casting away errors. The combat example is the regression. For the old solver under the strict basic example configuration, unchanged SignalPlus additionally reports upstream TypeErrors at lines 191, 206, 223, 242, 244, 245, 254 and 270; the dual-solver example script permits only these exact vendor locations in addition to D021. No vendor source is changed, and generated/user diagnostics remain failures.

## D044 — M12 performance measurements and documentation audit

On the sandbox fallback Lune 0.10.5, `bench/features.luau` (median of five, 1M operations/sample) measured constructor literal 57.5 ns/op, empty+assign 99.1, chained lookup 56.3, flattened lookup 23.8, private local 13.3, plain write 6.1, guarded write 9.9, and tag-table lookup 4.1. These are simplified microbenchmarks, not the full reactive Signal or tag registry cost. The actual Scheduler benchmark measured release/debug ns per instance: 1k 44.9/176.4; 10k 43.7/181.0; 50k 42.5/182.1, one mocked connection per event. Results vary with hardware, runtime and noise; do not treat them as Studio results or guarantees. Studio companion scripts and interpreter/native instructions are S04/S05. The 100-file cold `mint check` on this sandbox took 2.799 s (includes build and analyzer); `scripts/measure-analyzer.sh` reproduces it without a performance threshold. D001–D043 were reviewed; the stated owner-verification items, tooling fallbacks, upstream exceptions and optional narrowing remain open, not silently promoted to verified.
