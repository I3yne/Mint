# Progress

## Session 2026-11-03 — starting M0

- Read `MINT_IMPLEMENTATION_PLAN.md` in full (sections 0–18).
- Existing Git checkout and `origin` verified; no workspace exists yet, so the initial `cargo test` is not applicable.
- Current host: Debian 12, Node 22.22.3, Python 3; memory ~3.8 GiB. Keep Cargo jobs at 2; do not assume feasibility host versions.
- Owner-provided vendor sources are already present under `vendor/`; retain them unchanged.

## Milestones

### M0: Scaffolding and tools
- [x] Workspace, crates, CI-less scripts, `scripts/setup-tools.sh` (idempotent: installs rustup toolchain into /tmp, downloads luau-lsp/lune/rojo into `tools/`, prints versions), `scripts/check-all.sh`
- [x] `docs/PROGRESS.md`, `DECISIONS.md`, `STUDIO_TODO.md` (seeded with section 15), `ARCHITECTURE.md` (summarize section 6)
- [x] Reuse spike code: move working parts of `spikes/fullmoon` into `crates/mint-core/body` (keep the spike dir)
- [x] `data/` generator script and generated data files (6.7)


**M0 partial result (2026-11-03):** Workspace and scripts created; setup was rerun on this host, but clean-checkout and exact pinned-tool setup still need verification. `check-all.sh` passes formatting, clippy, five Rust tests (18 resolver rewrites + syntax probes), and deterministic data regeneration. Original spikes retained; collector/wrapper ported into `mint-core::body`.

**Tool qualification:** This runner blocks static.rust-lang.org, index.crates.io, and GitHub release-asset redirect hosts. Exact luau-lsp 1.70.1 was built from release source. Explicit, marked fallbacks are Rust 1.97.0, Lune 0.10.5 and Rojo 7.7.0; the requested Rust 1.99.1 / Lune 0.11.1 / Rojo 7.7.1 run remains unverified. The owner permanently accepted the documented sandbox fallbacks; pinned verification is queued for the owner in STUDIO_TODO. Full-moon is exactly 3.0.0. See D003–D005.
## Active milestone plan — M1

Implement strict config parsing with stable diagnostics; a contextual skeleton lexer/parser; the project index and side/import validation; and reusable golden/error harnesses. Keep all later feature semantics represented in the schema without prematurely implementing codegen. Verify malformed headers and modifier order before starting M2.

### M1: Front end
- [x] Config parser (`mint.config`) with diagnostics
- [x] Skeleton lexer/parser: header, `var`, `func`, `signal`, `on`, top-level Luau statements, annotations, enum/struct files
- [x] Diagnostics infrastructure + codes 0001, 01xx
- [x] Project index (classes, sides, import graph)
- [x] Golden/error test harness

### M2: Body engine
- [x] Prepass (`is`, `match` token handling, nesting counter) with edit list
- [x] Body wrapper with correct position mapping
- [x] Resolver: fields, methods (bare calls), statics, `super`, `self`, shadow errors, helper-function errors, interpolation, table keys vs values, member names (all 18 spike cases + new cases for methods/statics/super)
- [x] Parser gate `MINT0301`, `docs/parser-gaps.md`

### M3: Class codegen
- [x] Prologue/epilogue, internal/exported types, constructor (7.1, 5.4), private funcs as locals, default params (7.4), `:=` level 1 (5.5)
- [x] User-class inheritance (7.2), statics (7.3), per-class `is`/`cast` (7.5); Object-specific marker and Object `super` deferred to runtime M5
- [x] Source map generation + `mint map`
- [x] Line-preservation invariant test on all goldens
- [ ] Narrowing rewrite (7.6), optional stretch deferred

### M4: Project build
- [x] Auto-import (7.7) from Rojo mapping, side checking (7.17), output layout (7.18), passthrough `.luau`, cycle detection `MINT0601`, name collisions. Runtime copying is M5; nested Rojo inclusion remains D011.
- [x] Registry (eager/lazy), manifest/stale cleanup, incremental build, `--watch`, `--target lune`. Lazy first-load on Roblox and pinned Lune remains owner verification (D013/S15); bootstrap belongs to M6.
- [x] `mint init`, `mint doctor`

### M5: Runtime core
- [x] `Services`, `Mint`, `Object`, `Maid`, `Signal` adapters (vendor files or fakes per 1.4), `TableUtil`
- [x] Lifecycle (7.8): `_init`, `_ready`, `@ready var`, `_destroy`, `Destroy`
- [x] Runtime copying with dependency closure
- [x] Lune e2e tests for classes/inheritance/lifecycle

### M6: Events
- [x] `signal`, `on` (all forms), `reactive var`, tags (class-level, dynamic, tracked). Enum reactive types belong to M7; tag static-analysis limits are documented in D028–D029.
- [x] Scheduler, schedule generation with ordering, startup phases, bootstrap scripts, debug/release modes, leak report
- [x] Benchmarks for pcall strategy and scheduler overhead (D023; Studio verification S04)

### M7: Data and syntax sugar
- [x] `enum`, `struct` files, `match` (+ exhaustiveness), `service` + auto-service (D030–D031; shadowed/unknown qualified cases remain conservative)

### M8: Diagnostics and analyzer integration
- [x] `mint check` (run luau-lsp, parse GNU output, map back), JSON message format, `mint explain`, `docs/ERRORS.md` (D032)

### M9: Built-ins
- [x] `Pool` + `pooled`, `Timer`, `Spring`, `TweenHelper` (D033–D035; Studio S19–S20 pending)

### M10: Plugin system (levels 1 and 2) + first plugins
- [x] **Input** (client): runtime module `Input` with action maps (keyboard, mouse, gamepad), rebinding API, signals per action (`Input.Jump`) so `on Input.Jump()` works through the generic `on <expr>.<Event>` form; auto-import `Input`; side client. Built on `UserInputService`/`ContextActionService` via `Services`.
- [x] **Component** (`@component("TagName")` on a class): runtime `ComponentService` binding a CollectionService tag to class instances (constructor receives the Instance via `_init(instance: Instance)`; instance destroyed on tag removal / Instance destroying; maid cleanup); epilogue registers the class; startup phase starts watchers.
- [x] Reserve (do not implement) `replication` plugin name and `@remote`, `@replicated`.

### M11: VS Code extension (`extension/`)
- [x] X1: language id `mint`, `.mint` association, TextMate grammar (keywords from `data/keywords.json`, Luau body highlighting by including `source.luau` if available else a bundled minimal Luau grammar), language configuration (comments `--`, brackets, indentation rules on `func|on|match|enum|struct ... end`)
- [x] X2: commands `Mint: Build`, `Mint: Watch`, `Mint: Check`; problem matcher/diagnostics from `mint check --message-format json`; run on save
- [x] X3: static snippets (class skeleton, func, signal, on, enum, struct, match)
- [x] X4: schema-driven features: completion for `<Signal>:Connect` that inserts `private func _onX(params)` with blank lines (per owner request), semantic tokens making fields distinct from locals, go-to-definition for class names, map Roblox stack-trace paths to `.mint` locations (command `Mint: Map Roblox error`)
- [x] `vsce package` produces a VSIX (report size). Tests: Node tests for core. List manual checks in STUDIO_TODO (VS Code isn't available).

### M12: Examples, docs, final report
- [x] `examples/basic`, `examples/combat` (server/client/shared by feature folders, signals, scheduler, tags, enum, struct, match, pool, Input plugin)
- [x] `docs/LANGUAGE.md` (user-facing reference with every syntax form, in simple English), `docs/GETTING_STARTED.md`, `docs/ERRORS.md`, updated `ARCHITECTURE.md`
- [x] Final `docs/PROGRESS.md` summary, DECISIONS audit, STUDIO_TODO completed and ordered
- [x] `scripts/check-all.sh` green

## Historical checkpoint (superseded by M12 summary below)

The owner accepted sandbox fallback tool versions and designated `vendor/` as the vendor directory (D008). Local pinned-version verification is handed off in `STUDIO_TODO.md`; do not spend further sandbox effort on it.

**Historical checkpoint (superseded below):** The initial vertical slice worked, while M1–M3 were incomplete. `mint build <project-directory>` reads `mint.config`, indexes named classes, compiles the supported class subset to `out/<side>/<path>.luau`, and `mint schema <file.mint>` emits the class schema. The fixture covers fields (including private fields), `_init`, public methods, bare method calls, default parameters including `false`, simple inference, complex default helpers, strict analysis under both solvers, and Lune execution. Unsupported codegen features are rejected rather than claimed as implemented.

**Next exact step:** implement M4 safe manifest/stale cleanup and dependency-aware incremental builds, then watch, `mint init`/`doctor` and `mint check`; finish direct-service side detection and remaining project integration.

## Session 2026-11-03 — M1 partial checkpoint

- Added config parsing, stable diagnostic model with ariadne byte-span rendering, contextual lossless full-moon lexer, versioned class schema, and a side-aware index for named classes and explicit import edges. The index is not yet connected to a parser or CLI.
- Corrected service generation to include the API dump's Service-tagged set (344 entries); tag membership is not a security or side guarantee.
- `scripts/setup-tools.sh && scripts/check-all.sh` passed on this host using explicitly identified fallback versions. `MINT_REQUIRE_PINNED_TOOLS=1 scripts/check-all.sh` correctly fails; exact pinned verification and clean-checkout setup remain open.
- The baseline check covers Rust formatting, clippy, 16 Rust tests and data regeneration only; it does not yet establish analyzer-clean output, runtime behavior, examples or VSIX packaging.

- Added an incremental header parser with contextual recognition, side/header validation, names/tags/services/pool metadata and enum/struct kind detection. This is not yet a complete skeleton parser; member declarations and bodies are the next work item. Rust suite now has 20 passing tests on the marked fallback.

## Session 2026-11-03 — first end-to-end class slice

- Added skeleton parsing for fields, functions, signals, handlers and ordering metadata; body spans retain original text. The build currently emits only ordinary fields and public methods, and rejects signals, handlers, inheritance, statics, reactive/ready fields, private functions and other unsupported constructs. Enum/struct bodies and full top-level Luau parsing remain open.
- Added preliminary parser/index/build integration, duplicate named-class diagnostics, public-method and field body rewriting, parameter-shadow and method-value errors, simple inference and complex-default helpers. Added the CLI `build` and `schema` commands. Source mapping and full import graph resolution remain open.
- Added a golden fixture, CLI error/integration tests and `scripts/check-slice.sh`: the generated output passes `luau-lsp` with both solvers and runs in Lune with field mutation, default arguments and a method call. `scripts/check-all.sh` runs the full slice on the owner-approved fallback toolchain.
- The sandbox fallback is accepted permanently by the owner; local verification of the original pins is listed in `STUDIO_TODO.md`. Existing `vendor/` is authoritative. No vendor sources were modified or copied.

### M1 subtask checkpoint — data files and top-level Luau
- [x] Parse enum/struct files into typed data-file structures with source spans and duplicate/unterminated diagnostics (code generation remains M7).
- [x] Preserve multiline top-level locals, local functions and type declarations as source spans; reject helper captures with MINT0310.
- [x] Add annotation handling, parser/error fixtures, and project-index integration for Luau bodies.
- [x] Feed preprocessed Mint bodies into dependency collection in M2; unsupported full-moon syntax remains behind the documented parser gate.
- Targeted `cargo test -p mint-core skeleton`, `data_file`, and `codegen` pass.

### M1 subtask checkpoint — annotations, fixtures and indexing
- [x] Added standalone `@ready`, annotation/modifier error tests, side-conflict and missing-side diagnostics, nested block and contextual-keyword fixtures.
- [x] Project loader parses all classes before emission, resolves inheritance and Luau-body class references with lexical shadowing, rejects side violations/cycles and one-level inheritance violations. References in bodies with Mint-only syntax await the M2 prepass.
- [x] Targeted tests and milestone-boundary `scripts/check-all.sh` passed on the owner-approved tools. Skeleton parsing still has edge cases and M1 remains unchecked overall.

### M2 subtask checkpoint — line-preserving prepass
- [x] Token-level `is` and nested `match` lowering with per-stage edit lists, unique temporary names, case validation, MINT0330 and MINT0811, line-count preservation, and original-position mapping.
- [x] Integrated prepass into the body parser gate, code generator and class-reference index. Enum exhaustiveness is part of M7 and remains open. Targeted prepass/codegen/index tests passed.
- [ ] Complete method/static/private/super/unknown-name resolution and parser-gap report before marking M2 done.

### M2 subtask checkpoint — resolver categories
- [x] Added lexical-context resolution for public methods, private calls, static fields/functions, `super.Method(...)`, static-context violations, unknown names with suggestions, and distinct MINT0310–0314/0320 diagnostics. Existing field/closure/interpolation cases remain green.
- [x] Wired contextual unknown-name checks, file-local discovery and source-position mapping into the supported class build. Private/static/inherited code generation is still intentionally rejected until M3.
- [x] Classify and document parser compatibility gaps; add known-gap regressions.

### M1/M2 milestone checkpoint
- [x] M1 parser/index foundations and golden/error fixtures are in place. M4 must extend dependency analysis to initializer expressions, type references and Rojo mapping; enum/struct code generation and exhaustiveness belong to M7.
- [x] M2 prepass, scope-aware resolver and parser gate are implemented and tested. The M3 emitter must pass inherited member metadata and enable private/static/super features already supported by the resolver.
- [x] Reproduced the feasibility corpus at its recorded Luau commit; reconstructed full-moon produced 49/58 rather than historical 50/58. Classified all nine current failures with luau-lsp, documented both confirmed gaps and encoding limitations in `docs/parser-gaps.md`, and added `known_gap` regressions plus analyzer-oracle checks.
- [x] `scripts/check-all.sh` passed: 46 core unit tests, 9 integration tests, two-solver analysis and Lune runtime fixture.

### M3 plan
Implement private local functions and statics first, then flattened inheritance/super and identity helpers, then source maps and CLI. Preserve source line count and verify every emitted golden with both analyzers and Lune where applicable.

### M3 private functions and statics checkpoint
- [x] Emit private funcs as forward-declared locals, rewrite calls to pass `self`, reject private/file-local collisions, and omit them from exported instance types.
- [x] Emit static vars/functions on the class table, qualify bare references, exclude statics from instance construction, and diagnose instance access from statics. Private static fields are now supported and hidden from the typed class facade (see later checkpoint).
- [x] Return a typed class facade so consumer analysis enforces private-field and private-function hiding; fixture exercises static mutation and a private call with Lune. Both luau-lsp solver modes accept the output and reject the intentional private-access negative fixture.

### M3 identity helpers checkpoint
- [x] Generate per-class `is` and `cast` helpers with guarded metatable/parent checks, typed class facades, and reserved generated member names. `is` prepass calls these helpers.
- [x] Both analyzer modes and Lune cover matching/nonmatching instances, non-tables, `nil` and cast results. The CLI schema fixture assertion now searches fields by name after adding a static field; all four CLI integration tests pass. Inherited-object identity must be covered when inheritance lands; Object marker behavior belongs to the runtime Object integration.

### M3 source maps checkpoint
- [x] Emit versioned `.mint/maps/<side>/<path>.mintmap` outside `out/` with line counts, Unicode column-shift edits and generated ranges. The configured cache must not overlap the source/output directories and symlink checks apply to map writes.
- [x] Carry resolver edit offsets through prepass transformations and skeleton/prologue edits; generated replacement text maps to its originating source span, not a fabricated interior location. Added `mint map <out-file>:<line>[:<col>]` and CLI tests for rewritten body columns and constructor blame.
- [x] Targeted core/CLI tests and workspace clippy pass. Golden integration asserts preserved body lines and output line count.

### M3 inheritance validation checkpoint
- [x] The project index validates required/invalid overrides (MINT0210/MINT0211), inherited field conflicts, and bare/explicit references to private parent members (MINT0212), respecting local shadows. Inheritance emission remains intentionally blocked until the parent factory and method-table work lands.
- [x] Targeted project loader tests cover missing/extra override, private fields/methods, and local shadowing.

### M3 inheritance emission checkpoint
- [x] Indexed same-side parent classes generate an on-demand `__fields` factory and flattened public/static function table. Child prologues copy methods, set `__parent`, and constructors obtain fresh parent fields in parent module scope before child fields and `_init`. Public inherited methods/statics and `super.Method(self, ...)` are wired through the resolver and class facade.
- [x] Added `--target lune` early to execute inheritance without Roblox; Lune fixture verifies parent-private use inside parent methods, inherited `_init`, independent table defaults, override/super, static-function inheritance without static-var copying, and parent/child `is`/`cast`. Generated base/child goldens pass both analyzer solvers; CLI covers no-partial-output override failure.
- [ ] Cross-side Roblox requires Rojo mapping in M4; the preliminary builder explicitly rejects them rather than emitting incorrect paths. Object marker behavior remains tied to the later Object runtime.

### M3 default parameter checkpoint
- [x] Resolve default expressions in the function's instance/static context, so fields (including inherited ones) are qualified and static functions reject instance-field defaults. Defaults still execute once on the header line and preserve explicit `false`.
- [x] Unit/CLI tests, two-solver goldens and Lune exercise a default referring to an inherited field and reject a static function using an instance field.

### M3 syntactic inference checkpoint
- [x] Level-1 inference now recognizes literal values, Vector2/Vector3 constructors and constants, CFrame constructors/identity, Color3 constructors/fromRGB, UDim2.new and known `Instance.new("Class")` types from generated API data. AST shape checks prevent inferring binary expressions or arbitrary calls.
- [x] Simple literal/vector/Color3 defaults inline; complex expressions and Instance construction retain same-line `__def_` helpers. The Roblox datatype golden is analyzer-clean in both solver modes.
- [x] Mint `ClassName.new(...)` inference and MINT0410 warning emission were subsequently implemented (see later checkpoints).

### M3 static initialization checkpoint
- [x] Resolve static initializer expressions in static scope: bare static members become class-table accesses, while instance access is MINT0313. Support `private static var` and omit it from the returned class facade, matching the type-level privacy of private instance fields.
- [x] The fixture executes static-to-static initializers and accesses a private static internally; both solvers reject external private-static access. Targeted core/CLI tests and workspace clippy pass.

### M3 directive boundary checkpoint
- [x] A file ending immediately after a `--!strict` directive now receives its generated prologue on the next line rather than inside the directive comment. Added a parser regression test.

### M3 expanded golden checkpoint
- [x] Added nine additional distinct class-shape goldens (empty, constructor, private method/field, boolean defaults, fresh table defaults, file-local helpers, match, Unicode interpolation, and `is`). Together with the earlier Warrior, inheritance and Roblox-inference goldens, 13 generated classes are compared byte-for-byte and analyzed with both solvers.
- [x] Lune executes all nine additional shapes; every golden is checked for output length and the generated-epilogue boundary immediately after its source lines, while the compiler rejects edits that change newline counts.

### M3 field-initialization warnings checkpoint
- [x] `mint build` emits non-fatal MINT0410 warnings for non-optional instance fields without defaults or syntactically visible `_init` assignments. Detection supports bare/`self` multi-assignments, ignores optional/any/unknown types, and is intentionally syntactic rather than a control-flow proof. Build reports retain config warnings too.
- [x] Targeted core/CLI tests verify diagnostic code, severity, location and successful output; clippy and all class golden/runtime checks pass.

### M3 project-inference prerequisite checkpoint
- [x] Project dependency discovery now includes field initializers and parameter defaults, enforcing side visibility and MINT0601 cycles. File-local names suppress false class edges in bodies and initializers. Exposed deterministic dependency iteration for the emitter.
- [x] Targeted project-index tests verify initializer cycles and file-local shadowing. Type-only dependency discovery and Rojo/cross-root resolution remain M4.

### M3 project class inference checkpoint
- [x] `ClassName.new(...)` infers the project class type; indexed value references generate target-specific same-side imports plus type aliases. The Lune fixture covers per-instance construction, exported type use and `is` against an imported class.
- [x] Sixteen class goldens now pass both analyzer solvers and line-boundary checks; class inference fixtures also pass Lune. Cross-side Roblox imports and Rojo-derived paths were implemented in the M4 checkpoint below; type-only references are implemented in the M4 checkpoint below.

### M3 class-codegen acceptance checkpoint
- [x] Sixteen class-shape goldens pass the required line-boundary checks and both solver modes; Lune exercises private/static members, defaults, user-class inheritance/super, identity, match, and inferred class construction. `scripts/check-all.sh` passed (59 core unit tests, 11 integration tests, data determinism and all analyzer/runtime fixtures).
- [ ] `Object` marker checks and root-class `super` necessarily depend on the M5 Object runtime, which is not yet implemented; they are not claimed as verified by this checkpoint. Cross-side Roblox imports are now provided by the M4 Rojo mapping checkpoint below. Narrowing is the plan’s optional stretch and is deferred.

### M4 plan
Build a Rojo model from the configured project, derive stable same-root/cross-root require paths, extend reference/side/cycle checks to types, and integrate output layout. Then implement registries, safe manifest/stale cleanup, incremental/watch, init/doctor, `mint check`, examples/basic and Rojo acceptance.

### M4 client-require analyzer experiment checkpoint
- [x] Tested the same mapped shared module using a Rojo sourcemap with luau-lsp 1.70.1 and both solver modes. Direct indexing resolves cleanly; casted `WaitForChild` chains produce `Unknown require: unsupported path` and `Unknown type`. Per the plan, changed the default `clientWaitForChild` to `false`, documented D010 and replaced S06 with exact Studio reproduction steps. Existing explicit config values are respected.

### M4 Rojo mapping and cross-root imports checkpoint
- [x] Load the configured Rojo project tree, map output paths through nearest `$path` entries, reject ambiguous/unmapped modules, and generate same-service `script.Parent` or cross-service `game:GetService` requires. `clientWaitForChild` is honored for client-to-shared imports; Lune continues to use relative paths. Nested project inclusions are explicitly deferred in D011.
- [x] The Rojo fixture covers shared-to-shared imports, client-to-shared imports and server inheritance from shared. It passes `rojo build`, sourcemap-based luau-lsp analysis under both solvers, and Lune runtime using `--target lune`. A second build verifies opt-in WaitForChild emission. Both Rojo scripts are part of `check-all.sh`.

### M4 Luau passthrough checkpoint
- [x] Preserve `.luau` bytes without parsing or UTF-8 conversion, route first-line side annotations and Roblox filename suffixes to the correct output root, and retain filenames/directories. D012 records marker precedence.
- [x] CLI integration covers all three sides, suffixes, explicit marker precedence, and non-UTF-8 bytes; targeted tests and workspace clippy pass.

### M4 type-only dependency checkpoint
- [x] Discover project classes in field, parameter, return, local and passthrough type annotations via Luau AST type nodes, including module-qualified and generic forms. Local type aliases/generic binders and table keys are not mistaken for imports. Type-only edges participate in side checking and cycle detection.
- [x] Preserve the separate value/type namespaces when a file-local type alias has the same name as an imported class; inferred constructor types use the qualified module type. Rojo fixture covers client-to-shared type-only references and this collision under both analyzers and Lune. Targeted loader, codegen, CLI and clippy checks pass.
- [ ] `typeof` value-expression reference discovery retains the feasibility prototype limitation and needs a dedicated scoped resolver refinement.

### M4 service/event side-analysis checkpoint
- [x] Check explicit and unbound referenced services against provisional generated side metadata; MINT0901/MINT0902 report server/client-only use, respecting local/member shadowing. Bare RunService handler events are checked against generated event sides before unsupported handler code reaches the emitter.
- [x] Service names are indexed separately from class imports; targeted tests cover DataStoreService, UserInputService, RenderStepped and lexical shadowing. Service declaration/auto-injection codegen is the immediate next subtask.

### M4 service codegen checkpoint
- [x] Explicit `service` headers emit `game:GetService` locals on their consumed source line; unbound service references are auto-injected into the prologue and participate in side checking. Class and service references in top-level Luau helpers are indexed as well.
- [x] Added a server golden exercising explicit RunService and automatic DataStoreService, checked with both Rojo-sourcemap analyzer modes. Targeted tests, the Rojo integration fixture, and clippy pass.
- [ ] Direct `game:GetService("...")` side detection and exact file-local activation ordering need refinement; current automatic name discovery handles unbound service names.

### M4 registries checkpoint
- [x] Generate configurable eager/lazy registries for each side with className-only membership and shared visibility. Eager facades are inferred from require results; lazy facades intentionally degrade to string-keyed `any`. Classes do not import registries.
- [x] Both modes are analyzer-clean in both solvers. Lune verifies eager membership, side isolation, cached lazy access and a synchronous-stub first-load/caching test. The fallback Lune 0.10.5 cannot yield on an uncached require inside `__index`; MINT0603 warns, D013 documents the limitation, and S15 is a paste-ready Studio/pinned-Lune test.
- [ ] Bootstrap files/startup behavior are not emitted yet; they depend on the M6 scheduler/runtime rather than a misleading no-op script.

### M4 manifest and incremental-build checkpoint
- [x] Persist a versioned `.mint/manifest.json` and remove only previously listed stale files within the current output/cache roots; reject unsafe paths, symlink traversal and output collisions. Preserve unlisted user files. Manifest replacement is atomic and unchanged files are not rewritten.
- [x] Cache generated class output/maps with exact source, dependency schemas, config, imports, target, parent use and compiler executable fingerprint; verify key and artifact checksums before reuse. Full indexing and diagnostics still run. CLI reports compiled/reused/written counts and cache hits retain warnings.
- [x] Integration tests cover warm reuse, mtime preservation, body versus dependency-schema invalidation, tampered output restoration, stale cleanup, untouched files, unsafe manifest paths, symlinks, and registry collisions. Targeted tests, clippy, both class and Rojo analyzer/runtime scripts pass.
- [ ] Next: implement `--watch`, then init/doctor/check and basic example acceptance. Additional scoped-reference and direct service-call refinements remain.

### M4 project scaffolding and doctor checkpoint
- [x] `mint init [path]` creates strict sample source, commented config, Rojo project, strict `.luaurc`, ignore rules, output side directories and an embedded Roblox definitions snapshot. It refuses existing files or linked directories. D014 documents the definitions snapshot.
- [x] `mint doctor [path]` validates configuration, source, Rojo JSON, definitions, luau-lsp and Rojo availability and exact plan versions. Tests use fake executables and verify mismatches fail; the sandbox's accepted Rojo fallback is intentionally reported as a mismatch.
- [ ] Next: implement `mint check`, example acceptance and `--watch`. An initial attempt to bootstrap `notify` exposed missing GitHub mirrors for GitLab-hosted BSD-only transitive crates; no dependency or half-working watcher was committed. Revisit using a reproducible cross-platform dependency source.

### M4 check and basic example checkpoint
- [x] `mint check [path] [--message-format human|json]` builds, obtains a Rojo sourcemap, runs luau-lsp, maps GNU diagnostics through stored source maps (including generated-epilogue blame), and emits structured JSON or human diagnostics. Build diagnostics also appear in JSON. Analyzer/tool failures fail rather than masquerading as a clean check.
- [x] Added `examples/basic` with shared Score and client/server users; `scripts/check-examples.sh` builds, checks, performs `rojo build`, then runs a Lune-target build and runtime assertions. A real analyzer mismatch was verified to map back to `src/Hello.mint`; automated fake-tool tests cover source mapping and JSON/build errors. Clippy and example acceptance pass.
- [ ] Next: implement notify-based `--watch`, direct service-call side checking, and remaining M4 regressions; run the full suite before marking M4 complete. JSON severity classification for mixed lint/type diagnostics follows the analyzer's GNU category names; additional real-analyzer cases remain useful.

### M4 watch checkpoint
- [x] `mint build --watch [--target ...]` uses `notify` with debounced source/config/Rojo project events, ignores output/cache changes, reconfigures watches after project changes, and keeps running after compilation errors. Incremental builds retain previous valid outputs until a successful rebuild. An integration test verifies edit, error recovery, and stale output deletion.
- [x] Restored a restricted-egress `notify` bootstrap using upstream Git sources and a checksum-verified GitHub cargo-vendor mirror for the GitLab-hosted BSD `kqueue-sys` dependency. Git-source vendor limitations from D008 still apply; a fresh independent bootstrap and non-Linux watcher behavior remain owner verification.
- [ ] Next: direct `game:GetService` side analysis, file-local activation ordering, remaining M4 tests and full `scripts/check-all.sh`.

### M4 scoped values and direct service-call checkpoint
- [x] Detect literal `game:GetService(...)` calls in method bodies, field/default expressions and top-level helpers for side diagnostics without generating redundant service locals. Local/parameter `game` shadowing is respected; dynamic and escaped service names are not statically evaluated.
- [x] Value import discovery, auto-service injection and method/static-expression resolution now use file-local bindings only after their declaration. A local initializer can still refer to a same-named project class before its own binding activates. Targeted ordering, shadowing, side, unresolved-name and workspace tests plus clippy pass.
- [ ] Next: `typeof` value-expression indexing, then full acceptance and remaining edge cases.

### M4 `typeof` value-dependency checkpoint
- [x] Lexically collect unbound value references inside `typeof(...)` from annotations, method bodies and top-level type declarations; project-class references participate in import, side and cycle checks. Local/parameter shadowing and original byte offsets are covered by unit tests.
- [x] Added a client class whose only Score dependency is through `typeof(Score.new())`; the basic example remains analyzer-clean, Rojo-buildable and Lune-runnable. Rojo integration and clippy pass.
- [ ] Next: run complete M4 acceptance and address failures, then continue first unchecked milestone.

### M4 acceptance — 2026-11-03
- [x] Side checking now includes ordinary direct `RunService.RenderStepped`/`PreRender` references (including literal `game:GetService("RunService")` chains), not only `on` handlers, with lexical shadowing tests. Dynamic/aliased receivers and service names are not resolved statically.
- [x] `scripts/check-all.sh` passed: formatting, workspace clippy, 73 core unit tests, 17 CLI integration tests, 5 parser/front-end integration tests, deterministic generated data, goldens and both analyzer solvers, Rojo mapping/build, Lune runtime, registry tests, and `examples/basic` build / `mint check` / `rojo build`. Sandbox fallback versions and owner handoffs remain as documented above.
- [x] M4 milestone acceptance is met with M5 runtime copying and M6 bootstrap explicitly deferred to their own milestones. Next milestone is M5 runtime core; exact pinned-tool and Studio checks remain owner tasks.

### M5 runtime modules and closure
- Services, TableUtil, Mint/Object foundations and thin adapters over unchanged Trove/SignalPlus are bundled with their dependency closure and licenses (D015–D016). Unused Maid/Signal assets are omitted and stale outputs removed safely.
- Both vendors run in Lune with Roblox mocks. Their known solver diagnostics and Studio verification are documented in D017–D018 and S16–S17; adapter call sites are checked in both solvers.

### M5 lifecycle integration
- Every project class derives from Object, with root `super`, typed `is`/`cast`, debug/release `Destroy`, reentrancy and child-before-parent hooks. Explicit `super._destroy()` does not run the parent hook twice.
- `@ready` fields initialize in declaration order (parent before child) before asynchronously scheduled `_ready`; direct `_init` access is MINT0501 and direct yields warn MINT0420. Maid is allocated only for unshadowed use and cleaned on Destroy.
- Lifecycle Lune, dual-solver, `mint check` and Rojo tests cover inheritance, cleanup, scheduling and debug behavior; collision and lexical-shadow regressions pass. `scripts/check-all.sh` passed at the M5 boundary (fallback tool versions).

### M6 signals
- `signal` declarations now emit typed, per-instance SignalPlus objects, including inherited signals; Destroy cleans them up. Parameter type dependencies enter the project graph, and event-name/inherited collisions are diagnosed.
- A generated inheritance fixture passes Lune with the real vendor, Rojo build, `mint check`, and both solvers apart from the documented D018 vendor warnings. Handler forms, reactive fields, scheduler, tags and bootstrap remain next.

### M6 connected handlers
- Own-signal and dotted-expression `on` handlers now connect in the ready phase through Trove, including inherited handlers and signal-type inference. Function-call targets and handler-body source maps are covered.
- Targeted Lune/Rojo/dual-solver tests exercise parent/child callbacks and post-Destroy disconnection. Unsupported scheduler/startup forms fail explicitly; event-side violations use MINT0710.

### M6 reactive fields
- Reactive scalar fields synthesize typed change signals and line-preserving assignment instrumentation, with equality suppression, inherited writes, handler reentrancy guards, and debug warnings. Named bracket writes work; unsafe multi/dynamic assignments report MINT0720/MINT0722.
- Lune, Rojo, `mint check`, both solvers and source-map tests pass; opt-in `read` is enforced by the new solver (D019/S01). Enum reactive types await M7; external writes are not instrumented.

### M6 scheduler foundation
- Added deterministic per-event/side topological sorting, priority/name tie-breaking and cycle/missing/duplicate diagnostics. A real Scheduler lazily connects once per event, uses swap-removal, and isolates debug calls or release batches.
- Standalone Lune tests exercise ordering, removals during dispatch and error isolation; both analyzers pass. Generated handler registration, side schedules and bootstrap are not wired yet.

### M6 scheduled handlers
- Per-side topological schedules and a shared side selector now drive generated RunService handler registration; inherited instances join parent and child batches, and Destroy unregisters both. Event metadata supplies omitted parameter types and MINT0711 warns on direct yields.
- Lune server/client e2e verifies different ranks, one connection, inherited order and cleanup; Rojo, `mint check`, both solvers and handler source maps pass. Startup phases/bootstrap and tags remain.

**M6 incremental — startup and bootstrap:** Static phase handlers, side-aware order and diagnostics, concurrent/yield-tolerant phase runner, once-only Started state/signal/callbacks, and side-specific game-loaded bootstraps are implemented (D022). Lune verifies eager, lazy, manual bootstrap-disabled operation, warning threshold, yielding, source maps, signal connection and idempotence. Rojo, `mint check`, and both analyzer solvers pass with only narrow upstream vendor warnings; strict `.luaurc` additionally exposes documented SignalPlus errors (D021). Fixed an M6 handler-parser regression where return `typeof(...)` was mistaken for a method parameter list. Full `scripts/check-all.sh` passed after these changes. Next: M6 tags (class-level, dynamic, tracked), leak reporting and benchmarks; then M7–M12 without stopping.

**M6 incremental — scheduler benchmarks:** Added `bench/scheduler.luau` and a companion Studio script for 1k/10k/50k instances and both pcall strategies. Lune measurements and caveats are in D023; S04 contains owner verification steps. Next: tags and leak report, then remaining milestones.

**M6 incremental — leak report:** Debug scheduler classes install `Mint.leakReport()` as an on-demand deduplicated snapshot with creation traces, without a second strong registry or per-frame tracking (D024); release returns an empty snapshot. Standalone runtime and generated debug/release server/client tests verify creation, inherited multi-batch deduplication, and Destroy removal. `scripts/check-all.sh` passed. Next: M6 tags, then M7–M12.

**M6 incremental — class tags:** Static `tags` and inherited tag sets are emitted, and every generated instance has typed `HasTag`; undeclared static/tracked header names fail MINT0731 under `tagsStrict` (D025). `scripts/check-tags.sh` tests tag inheritance, independent parent/child sets, untagged objects, Rojo, both solvers and Lune; goldens were regenerated, CLI tests/clippy and full `scripts/check-all.sh` passed. Next: dynamic tags, tracked registry and strict literal-call checks; then M7–M12.

**M6 incremental — dynamic tags:** Lazy per-instance tag copies, inherited dynamic methods, add/remove isolation, and scoped MINT0730 checks for bare/self calls implemented (D026). Lune, Rojo, both solvers, CLI shadowing diagnostics, clippy, and full `scripts/check-all.sh` pass. Next: tracked tags/registry/signals, strict literal and typed-reference diagnostics, then M7–M12.

**M6 incremental — tracked tags:** Opt-in tracked membership, inherited tracking, `Mint.getTagged` snapshots, lazy `TagAdded`/`TagRemoved` signals, dynamic add/remove events, idempotent Destroy cleanup and reentrant-destruction guards implemented (D027). Tests cover initialization, inheritance, untracked/duplicate changes, snapshot isolation, destroyed-in-init and callbacks that destroy immediately; `mint check`, Rojo, both solvers, Lune and full `scripts/check-all.sh` pass. Next: M6 strict literal-call and typed-reference diagnostics, Studio instructions and remaining M6 verification, then M7–M12.

**M6 incremental — strict tag literals:** `tagsStrict` now checks simple literal tags in scoped bare/self tag API calls and `Mint.getTagged`, with MINT0731 and shadowing regression coverage (D028). Escaped/dynamic strings and typed other-instance calls remain pending. Workspace tests/clippy and full `scripts/check-all.sh` pass. Next: typed-reference diagnostics, Studio instructions and remaining M6 verification, then M7–M12.

**M6 incremental — typed tag parameters:** Direct calls on explicitly Mint-class-typed method parameters now receive MINT0730/MINT0731, respecting inheritance, shadowing and cache invalidation (D029). Escaped/dynamic strings, arbitrary typed locals/fields and aliases remain outside this targeted check. Added paste-ready tag Studio verification S18. Full `scripts/check-all.sh` and clippy passed. Next: reconcile M6 acceptance/benchmarks, then M7–M12.

## Active milestone plan — M7

Implement standalone enum/struct emission with line preservation, then integrate those files into the side-aware project index, registries, imports and build pipeline. Complete match exhaustiveness and enum reactive types; retain existing service/auto-service coverage. Add golden, Lune, Rojo, source-map and both-solver checks. M6 full suite passed at 725f1e9; owner-only verification remains in STUDIO_TODO.

**M7 incremental — data emitter foundation:** Added a line-preserving standalone enum/struct emitter with typed frozen enum values, exported union/table types, and struct constructors/clones with optional defaults. This is not wired into project builds yet; parser and emission unit tests plus clippy pass. Next: index/build integration, imports and analyzer/Lune/rojo coverage before considering it complete.

**M7 incremental — data project integration:** Enum/struct modules now join the project index, registries, class imports, side/cycle checks and build/cache pipeline; a data-only no-bootstrap build does not copy Object. Struct cross-module type/default dependencies are imported, and generated default diagnostics map to the field line (D030). Golden, Lune, Rojo, `mint check`, both solvers, cycle and full `scripts/check-all.sh` pass. Next: match exhaustiveness/debug unreachable handling, reactive enum types and further data-edge regressions, then M8–M12.

**M7 incremental — enum matches/reactive fields:** Known enum cases lower to strings with MINT0810 exhaustiveness/MINT0811 invalid-member checks, debug unreachable branches, conservative shadow protection, and cache invalidation; reactive enum fields have typed change signals (D031). Goldens, release/debug Lune mocks, both solvers, mapped lines, `mint check`, Rojo and full `scripts/check-all.sh` pass. Next: close remaining M7 data/match edge cases and acceptance; then M8–M12.

## Active milestone plan — M8

Audit analyzer mapping/JSON, add `mint explain` backed by a complete documented diagnostic catalog, ensure exit codes and warning policy, and add end-to-end regression tests for shifted columns and generated locations. The full suite passed at aeddf08. Continue with M9–M12 after acceptance.

**M8 incremental — diagnostics and CLI:** Added the complete shared MINT diagnostic catalog, generated `docs/ERRORS.md`, `mint explain`, source excerpts/carets/fix text, related locations in JSON, exit codes 1/2, `--deny-warnings` for build/check, and per-invocation `--mode` including watch (D032). Tests verify explain, invalid usage, warnings, mode cache separation, JSON, generated blame and analyzer columns after `self.` insertion. `scripts/check-all.sh` and catalog freshness passed. Next: audit remaining M8 acceptance, then M9 built-ins through M12.

## Active milestone plan — M9

Implement and test Timer, Spring and TweenHelper with Services mocks and dependency closure; integrate builtin imports only when referenced. Implement pooled classes and verify cleanup/reuse/prewarm and tracked-tag ordering, both solvers, goldens and Lune. M8 full suite passed before its final diagnostic wording update; clippy passed after. Continue to M10–M12.

**M9 incremental — runtime helpers:** Added Timer, Spring and TweenHelper runtime modules and manifest closure. Standalone Lune tests exercise timer connection sharing, cancellation/reentrancy, scalar/vector spring convergence and TweenService/maid cancellation; both Roblox analyzer solvers pass (D033). They are not yet auto-imported by generated projects; next wire minimal feature detection/imports and project e2e, then Pool and remaining milestones.

**M9 incremental — builtin imports:** Timer, Spring and TweenHelper now auto-import using scoped references, including defaults and types; manifest cleanup removes unused modules and cache keys include module paths (D034). Generated Roblox/Lune fixture, both solvers, Rojo, `mint check`, scoped-shadow/no-copy tests, clippy and full `scripts/check-all.sh` passed. Owner Studio steps are S19. Next: pooled classes, then M10–M12.

**M9 incremental — pooling:** Added `pooled [N]` with free-list prewarming, full reset and lifecycle/maid/signal/tag cleanup, inherited pooled classes, double-destroy warnings, queued handler generation guards and cancellation of suspended ready tasks (D035). Runtime test runner, deterministic helper/pool goldens, both solvers, Rojo, `mint check`, Lune release/debug, source/cache invalidation and clippy pass; `scripts/check-all.sh` passed before the final runner/golden additions, whose targeted scripts pass. Caveat: stale external references and already-running/yielding user callbacks cannot be distinguished after reuse; S20 is owner-only Studio validation. Next: final full suite and M9 acceptance, then M10–M12.

**M9 acceptance:** Full `scripts/check-all.sh` passed with release/debug pool tests and both solvers; standalone runtime test runner includes the previous core/vendor suite and new built-in tests. Goldens and owner-only Studio steps are recorded. Continue with M10 plugin infrastructure, Input and Component, then M11–M12.

## Active milestone plan — M10

Implement declarative plugin loading, validation/dependency order, schema-aware templates, annotation ownership and hook ordering, then Input and Component with generated Roblox/Lune fixtures and service mocks. Reserve replication annotations; verify both solvers and preserve the zero-cost baseline. Continue to M11–M12 without waiting for Studio.

**M10 incremental — plugin foundation:** Added a declarative plugin config loader with dependency/cycle/ownership/path validation and a deterministic schema template subset supporting nested loops and conditionals (D036). Unit tests and clippy pass. It is not yet connected to builds; next integrate schemas/annotations/hooks/provided modules and implement Input and Component, then M11–M12.

**M10 incremental — schema and hook integration:** Project plugins now add typed fields before project indexing/resolution, render nested schema templates, execute init/ready hooks in config order and destroy hooks in reverse, activate maid as needed, and affect cache/watch/schema (D037). Goldens and Roblox/Lune release/debug fixtures cover inheritance, pooling, hook order, cleanup and both solvers; full `scripts/check-all.sh` and clippy pass. Annotation and provided-module configuration is currently rejected explicitly rather than ignored; next implement those, followed by Input and Component and then M11–M12.

**M10 incremental — provided modules:** Plugin-provided side-aware Luau modules now copy/import on scoped source or hook use, reject side violations and collisions, and participate in manifest cleanup (D038). Shared helper fixture, mapped Roblox builds, Rojo, both solvers, Lune release/debug, side/shadow/cache tests, clippy and full `scripts/check-all.sh` pass. Annotation ownership/lowering and Input/Component remain next, then M11–M12.

**M10 incremental — annotations:** Plugin-owned class/field/function annotations and same-line argument lists are validated, retained in schema/templates, and removed line-preservingly from generated Luau (D039); disabled reserved annotations and wrong targets have diagnostics. Standalone `@ready` lines are also correctly removed. Schema tests, goldens, Lune, Rojo, both solvers, clippy and full `scripts/check-all.sh` pass. Next: implement Input and Component plugins, then M11–M12.

**M10 incremental — Input and Component:** Embedded client Input and shared Component plugins now provide action signals/rebinding/touch-button support and CollectionService lifecycle binding/startup registration (D040). Compiler checks component literal/constructor and input sides; generated goldens, Rojo, `mint check`, both solvers and Lune release/debug mocks cover keyboard/mouse/gamepad inputs, touch flag, rebind, pooled component cleanup and reentrant/yielding construction. Owner Studio steps S21–S22 are recorded. Next: full suite, remaining M10 acceptance/audit, then M11–M12.

**M10 acceptance:** Declarative plugin schema/annotation/template/hooks/provided modules and embedded Input/Component are implemented with the documented semantics and limitations (D036–D041). Full `scripts/check-all.sh`, goldens, both solvers and Lune release/debug pass; Studio remains owner-only (S21–S22). Continue directly to M11 extension and M12 verification/polish.

## Active milestone plan — M11

Audit extension against the plan, implement and test shared schemas, diagnostics, language features, commands and packaging; use the accepted sandbox fallbacks for unavailable pinned tooling. Then finish M12 examples, docs, corpus, benchmarks and full verification.

**M11 incremental — extension:** Added language grammar/config/snippets, shell-free build/watch tasks, JSON diagnostics with save checks, schema-driven Connect completion (blank private handler), field semantic tokens, class/data-module definitions and Roblox stack mapping (D042). Pure Node tests pass with TypeScript 7.0.2; vsce 4.1.0 packages a 15.73 KB VSIX, and `npm audit` reports zero vulnerabilities after a dev-only dependency override. `mint schema` now covers enum/struct names. VS Code GUI verification is owner-only S23. Next: full suite, M11 acceptance and M12 examples/docs/benchmarks/final verification.

**M11 acceptance:** `scripts/check-all.sh` passed including `npm ci`, Node tests and `vsce package` (15.73 KB); the generated Connect form also compiles in a Rust CLI regression. Exact GUI checks are S23 and have not been run here. Continue directly to M12.

## Active milestone plan — M12

Build `examples/combat`, write language/getting-started/architecture docs, strengthen verification and coverage, run requested Lune/Studio benchmark companions and the 100-file analyzer timing, then run full checks and document exact pinned/Studio handoff.


## Final implementation summary — M12 (2026-11-04)

- M0–M12 implementation is complete in this checkout, with the previously documented optional M3 narrowing stretch deferred. Basic and combat examples build, run through mocked Lune in debug/release, build with Rojo, and pass both standalone Luau solver modes apart from the exact unchanged vendor diagnostics in D018/D021/D043. The pooled enum default bug discovered by combat is fixed with contextual helper return types, without suppressing type checks.
- `scripts/check-all.sh` passed after the final code/tests: format, clippy `-D warnings`, 136 Rust tests, regenerated-data checks, fixture/golden tests, both-solver analyses, Rojo builds, runtime and example Lune tests, six Node tests and VSIX packaging (15.73 KB). `tests/corpus/files.txt` covers genuine vendor and runtime sources, and parser-gap tests remain separately asserted. All 48 catalog codes occur in Rust test source; this is a literal-reference audit, **not** proof that every code has an independent code/line/column fixture as envisioned by §13. More comprehensive diagnostics and golden/solver coverage remains useful follow-up.
- `scripts/measure-analyzer.sh` builds a temporary synthetic strict 100-file project and runs cold `mint check`: 3.071 seconds in the final suite on this sandbox. Measurements and methods for creation, inheritance, local calls, guarded writes, tag lookup and actual Scheduler debug/release batches are in D044 and `bench/`; matching Studio scripts and instructions are S04/S05. Timings are not performance guarantees.
- `docs/LANGUAGE.md`, `GETTING_STARTED.md`, generated `ERRORS.md` and `ARCHITECTURE.md` describe the shipped interface and constraints. `docs/STUDIO_TODO.md` is ordered with concrete steps through S24. None of the owner-only Studio/VS Code tests was run in this environment.
- **Qualification of M12 acceptance:** the end-to-end checks ran on the owner's accepted sandbox fallbacks, not a fresh unrestricted clone with every exact pin. Rust 1.99.1, Lune 0.11.1 and Rojo 7.7.1 and real Studio behavior still require the local owner verification in `STUDIO_TODO.md`; do not interpret the green sandbox run as proving those conditions. Documented parser gaps, direct shared-require replication uncertainty, vendor analyzer exceptions, pooling stale-reference caveat and optional narrowing remain open limitations.

## Session 2026-11-04 — real crates.io full-moon 3.0.0 vs sandbox reconstruction (D045)

- **Root cause of the owner-machine failure:** full-moon publishes no Git tags. The D003 sandbox reconstruction pinned commit `60f02d5`, where the manifest version first became `3.0.0`; the crates.io archive was published two commits later from `83b6f2957ed63132abcb270dd6f75e685273c02b` ("3.0.0 CHANGELOG"), after the "If local const" change. The complete diff between those trees is only that feature (new `IfConditionBinding` AST nodes in `ast/{mod,luau,parsers}.rs` + `visitors.rs`). Verified here by diffing both immutable archives and by reproducing the owner's exact failure (`known_gap_if_local` panics at `parser_gaps.rs:8`) after swapping the gitignored sandbox vendor tree to the publish commit.
- **Tolerant known-gap tests:** `known_gap_if_local` / `known_gap_integer_literal` no longer assert `is_err`. While the linked parser rejects a fixture they assert the MINT0301 gate; once it accepts, they print `gap closed on this parser` and pass. Against the real crate, if-local takes the closed branch and integer literals still take the rejection branch (both 3.0.0 trees reject `123i`).
- **Resolver support for the newly accepted syntax:** if/elseif/if-expression `local`/`const` condition bindings are now registered as branch-scoped locals (activation after the `then` token; empty branches use a zero-width scope), so member-shadowing reports MINT0311 and references inside branches resolve like plain locals. New tests: `if_condition_bindings_behave_like_branch_locals`, `if_expression_bindings_stay_in_their_branch`. The same empty-body scope hole was also fixed for numeric/generic `for` variables (`for_variables_shadow_members_even_with_empty_bodies`). End-to-end: a `.mint` class using `if local`/`elseif const`/if-expression compiled by the CLI, rewrites `hp` → `self.hp` correctly around the bound locals, and analyzes clean under both Luau solvers.
- **Sandbox-override audit (nothing committed depends on it now):** `Cargo.lock` resolves `full_moon 3.0.0` from the crates.io index (checksum verified against the index record); no `[patch]`, git dependency, or tracked `.cargo/config.toml` exists. `scripts/bootstrap-offline.py crates` now refuses without explicit `MINT_SANDBOX_OFFLINE=1`, `setup-tools.sh` fails with instructions rather than silently vendoring when the index is unreachable, the sandbox full-moon reconstruction pins the publish commit (archive SHA-256 `94874c9e…`, recorded in `scripts/vendor-sources.json`), and `check-all.sh` warns when a `.cargo/config.toml` override is active. All three opt-in paths were exercised: refusal without the variable, clean setup failure, and a from-scratch regen.
- **Docs:** `docs/parser-gaps.md` rewritten to treat conformance counts as per-parser-build snapshots and to record that published 3.0.0 scores one file higher (if-local closed); `tests/corpus` needed no change (path list + must-parse assertion only — no hardcoded counts). `docs/feasibility-report.md` gained a historical-snapshot banner pointing at parser-gaps.md/D045. New decision D045; new owner item S25.
- **Result:** `scripts/check-all.sh` passes end to end here (exit 0): fmt, clippy `-D warnings`, 139 Rust tests, deterministic data, all `check-*.sh` fixtures/goldens with both solvers, Lune runtime and example runs, extension `npm ci`/tests/VSIX (15.73 KB), analyzer timing. Verified against the real publish tree twice: once with a hand-swapped vendor copy and once with the bootstrap-regenerated vendor tree (`cargo clean -p full_moon` between). The only caveat when rerunning manually in this sandbox is that plain `cargo test` reaches a doc-test phase and fails because the offline Rust omits `rustdoc`; `check-all.sh` already scopes to `--lib --bins --tests`, and a rustup-installed toolchain has rustdoc.
- **Remaining failures / unknown, explicitly not fixed here:** (1) Executing generated `if local` code requires a Luau runtime with the feature: the sandbox's fallback Lune 0.10.5 rejects it; pinned Lune 0.11.1 and Studio execution are owner verification (S25). Compile/analyzer behavior is unaffected. (2) A genuinely cold owner-machine run (no `tools/`, rustup 1.99.1, exact Lune 0.11.1/Rojo 7.7.1, crates.io downloads) could not be executed in this sandbox — crates.io/static endpoints are blocked, so the crates.io path was verified by checksums, lockfile resolution, and the identical publish tree rather than by downloading. (3) Pre-existing owner-only items are untouched: pinned-version verification, Studio/VS Code checks (S01–S25), and the deferred M3 narrowing stretch.

## Session 2026-11-05 — Studio round 1: startup phases and the release scheduler (D046/D047)

- **BUG A (S24 + S07), root cause:** every generated bootstrap began with `if not game:IsLoaded() then game.Loaded:Wait() end`. On a server that waits for a load event it may never see, and on a client it is at best an unnecessary stall; when it did not return, no phase handler ever ran and the only output was the `Startup is still running` warning. Fixed in the emitter, not in the fixture: the **server** bootstrap no longer references `game:IsLoaded()`/`game.Loaded` at all, and the **client** checks `FindFirstChild("<mapped shared root>")` and otherwise does a bounded `WaitForChild(root, 5)`, warning explicitly if it never appears; the wait is inlined because the runtime lives under that root (`Mint.waitForRoot` remains as a public helper). Debug builds additionally emit `Mint.setStartupTrace(true)`.
- **New startup trace (config-gated):** `runPhases` prints `[mint startup]` lines for startup begin, each phase begin/end with handler count and seconds, each handler start/end with its class name, handler errors, and startup complete. Release builds contain no trace call and pay one boolean check per phase. The exact expected S07 server Output is recorded verbatim in STUDIO_TODO. The `startupWarnSeconds` warning (both modes) now names the pending handlers — `(waiting on: Beta)` — so the single line that a stuck startup prints identifies the culprit.
- **Startup fixture:** handlers now print `[startup] <marker>` (so Studio Output shows order without a debugger), the assertions cover the trace lines and their ordering, and `check-startup.sh` runs the fixture in **debug and release** × eager and lazy registries plus manual mode. Regression tests: `tests/fixtures/startup/run.luau` fails if the server waits for game load or a trace is missing, and the Rust CLI test `bootstrap_startup_contract` pins the generated text (no `game.Loaded`/`IsLoaded` on either side, bounded client `waitForRoot` with a warning, trace only in debug).
- **BUG B (S24), root cause:** release batches ran one `pcall` per class (`runBatch`), so a single failing instance aborted the whole class batch — silently, every frame, while debug's per-instance `pcall` isolated it. That is "Elapsed does not tick, release only". Fixed in `runtime/Scheduler.luau`: the healthy path is unchanged (one `pcall` per class, D023's fast path), but a failed batch switches to per-instance isolation until a complete pass succeeds; offending instances are remembered in a weak-keyed map and reported once, not per frame, and siblings keep ticking. `tests/runtime/scheduler_isolation.test.luau` fails on the previous scheduler and passes now.
- **Lune regression for BUG B without Studio:** `examples/combat/run.luau` (executed by `scripts/check-examples.sh` in debug *and* release) now drives real Heartbeat frames through the actual Scheduler and asserts `Elapsed` advances, that a second live instance ticks, that a destroyed pooled instance leaves the batch, and that a **reused** pooled instance ticks again. This would have caught the round-1 release failure headlessly.
- **Verification:** `cargo test -p mint-core --lib --bins --tests` and `-p mint-cli` green (49 CLI tests including the new bootstrap contract); `check-startup.sh` (debug/release × eager/lazy + manual), `check-examples.sh` (basic + combat, both modes, both solvers, Rojo, Lune), `check-scheduler.sh`, `check-schedule-e2e.sh`, `check-pool.sh`, `check-lifecycle.sh`, `check-signals.sh` all pass; both-solver analysis is clean after making `waitForRoot` and the isolation code type-safe for the old solver.
- **Owner re-run (Studio):** S07 with the expected output block (debug, then release), and S24's server script in **both** modes, including the reused-pooled-instance tick check. These remain the only confirmations available for real-engine signal timing; nothing else from round 1 is outstanding.

## Session 2026-11-05 (later) — Studio round 1 findings: `read`, RunService sides, Timer clock (D048/D049)

- **S01 (`read`):** Studio 0.745.0.7451137 rejects the modifier (`read keyword is illegal here`). `useReadModifier` was already `false` in the config default, every fixture and every example; it now also carries a doc comment, a LANGUAGE.md warning, and D048 declaring it permanently off for Roblox. Nothing defaults to it and `mint init` does not write it.
- **S03 (RunService sides):** `Misprediction` cannot be connected at all (capability `PluginOrOpenCloud`) and stays permanently unexposed; `Rollback` connects on both sides but was never observed firing and stays unexposed for now; `RenderStepped`/`PreRender` are client-only as documented; the other five connect on both sides. `docs/roblox-runservice-events.md` gained a Studio-verification table, and `data/sides.json` now carries the findings in generator-owned `notes` so `scripts/gen-data.py` reproduces them.
- **S06:** direct shared requires did not race in normal Play, so `clientWaitForChild` keeps its `false` default (the generated client bootstrap still bounds its own wait for the shared root, D046).
- **Marked passed in STUDIO_TODO:** S02, S07, S08, S09, S11, S12, S15, S18, S20, S24 (plus S01/S03/S06 recorded as answered), each with a one-line summary of what was observed so the entry is self-contained.
- **S19 (Timer) — BUG C, fixed:** the old Timer subtracted frame `dt` from a running total, so it trusted a delta that can disagree with elapsed time; that produced the five measured delays (0.417, 2.306, 2.244, 2.149, 2.107 s) including an impossible early fire. Timers now store an absolute due time on one monotonic clock (`os.clock`) and fire on the first frame at or after it, never before; repeating timers advance by whole intervals, keep their rate, and never burst after a hitch. Debug builds print `[mint timer] create/fire/cancel` with requested vs elapsed and lateness. New `tests/runtime/timer_clock.test.luau` (eight fake-clock cases, fails on the old Timer at the clock-vs-dt case) plus `tests/runtime/timer_fidelity.test.luau` (engine-like jitter, a 0.4 s hitch, and a frame dt scaled independently of the clock; fails 3/4 cases on the old Timer), the builtins runtime test moved to a fake clock, and the builtins fixture asserts a 0.4 s frame cannot fire a 0.5 s timer. D049 records the reasoning and what not to reintroduce.
- **Verification:** targeted `cargo test -p mint-core --lib --bins --tests`, runtime Lune suite (now including timer and scheduler isolation tests), builtins e2e, golden comparison, and both-solver analysis of the touched runtime modules. Full `scripts/check-all.sh` is reserved for the end of this session.

## Session 2026-11-05 (round 2) — Input phantom releases (S21, D050) and the MINT0420 question (S22)

**S21 — BUG D, fixed.** Studio 0.745.0.7451137 reported the Input plugin firing `Jump false` with `input = Enum.UserInputType.None` immediately after `Configure`, before any input: 16 on desktop and gamepad, 8 on the mobile emulator, plus one on each rebind and unbind/clear, so Releases ended ahead of Presses (14/29, 9/17, 8/24). Binding count, touch button and rebind all worked.

- **Root cause:** every `End` *and* every `Cancel` was treated as a release. ContextActionService also calls a bound handler for unbinding, focus changes and engine cancels carrying a `None` input; each of those became a `Fire(false, input)` with no press behind it.
- **Fix:** each action tracks whether it is currently pressed and emits a release only for a press it actually saw. `unbind`/`clear` also capture a per-action version before firing a release and skip teardown if a listener re-bound from inside it, and `clear` walks a snapshot of the action names, so listener re-entrancy cannot corrupt the table. `Cancel` on an unpressed action emits nothing; `Cancel` while pressed emits exactly one release; rebind/unbind/clear while pressed emit at most one release each; a second `Begin` while held closes the first press first; duplicate `End`/`Cancel` cannot emit twice; a release carrying no input or a `None` input reports the input of the press it ends. The plugin still registers exactly one handler per action.
- **Debug trace:** debug builds call `Input.setTrace(true)` from the first class that imports Input (same gate as the Timer trace, emitted by the same codegen branch) and print `[mint input] handler` (action, pressed, state, input type), `release` with a reason, and `ignore … reason=not-pressed`. Release builds emit neither the gate nor any trace.
- **Verification:** new `tests/runtime/input_actions.test.luau` (11 cases, mocked ContextActionService including its `Cancel`-on-unbind habit and a touch button that only exists when touch was requested) fails on the previous plugin at its first release-without-press assertion and passes now; `tests/fixtures/input/run.luau` now delivers 16 spurious cancels and asserts `Presses == Releases` throughout. `tests/fixtures/input/s21_sim.luau` replays the owner's exact Studio LocalScript — Configure, 16 engine cancels with a `None` input, three real press/release pairs, Reconfigure, one more pair, destroy/unbind/clear — and asserts no event without a press and no `None` release; it runs from `check-input.sh` in debug **and** release. Against the previous plugin the fixture fails at "spurious cancels became releases", so the guard is real. `check-input.sh` is green including the golden file and both analyzer solvers.

**S22 — the MINT0420 probe answered, and it is not a runtime warning.** The owner pressed AddTag, waited 0.015 s, removed the tag, waited 2 s and saw no warning with a correct result. That is expected: MINT0420 is a **build-time static warning** on the `.mint` source. It fires when the compiler's token scan finds a literal `task.wait(...)` or `:<X>Wait(...)` in `_init`, whether or not that line ever runs, so it appears in `mint build`/`mint check` output and never in the Studio Output window. The fixture's `_init` contains `if instance:GetAttribute("DelayInit") then task.wait(0.03) end`, which is why it is always reported for that fixture — the owner's build already printed it. Nothing a tag add/remove does can produce or suppress it.
- The runtime race itself is already handled and asserted headlessly: `RemoveTag` during a yielding `_init` leaves no live component and cleans the instance. To observe it in Studio the `DelayInit` attribute must be set **before** tagging, which S22's steps never mentioned; the steps now include that script and explain the expected `raced true true`.
- `scripts/check-component.sh` now pins the warning (`grep -q MINT0420`), and the pin was verified to fail when the fixture's `task.wait` is removed.

**Next step:** the owner re-runs S21 on desktop, gamepad and the mobile emulator (expect `Presses == Releases` on every device and no `None` release), plus the corrected S22 race script if they want the runtime race confirmed in Studio. Nothing else from this round is outstanding.

## Session 2026-11-05 (round 2 close) — S19 closed as pass; S22, S07 and S24 confirmed

**S19 — closed as Passed, no code change.** The owner's control test settled the Timer question: a plain `task.delay(0.5, …)` also fired at **1.95–2.34 s** during the first seconds of Play on the same machine, because Studio starves Heartbeat there (gaps of 1–2 s). Every frame-driven and callback-scheduled timing suffers, including Roblox's own `task.delay`. Once Play settles, the Mint Timer fires at **`0.503`–`0.549 s`, never below `0.500`** — lateness of 3–49 ms, i.e. one to three 60 Hz frames, bounded by frame pacing rather than by any timer arithmetic. So the round-1 `2.1–2.3 s` readings were mostly starved Heartbeat; only the `0.417 s` early fire was the timer's own delta arithmetic, and the rewritten clock-based timer cannot produce it.

- Adopted and recorded: **timing in the first ~3 s after Play starts is unreliable in Studio, including `task.delay`; wait before measuring.** Added to `docs/STUDIO_TODO.md` S19, to D049 as the control-test outcome, and to `docs/LANGUAGE.md` next to the timer semantics so the next reader does not diagnose a starving scheduler as a timer bug.
- The D049 rewrite is kept — it removes the early-fire class of bug outright — but **no further Timer change is needed** and nothing in the runtime was touched this round.

**S22 — Passed, all three cases.** Tagged instance before startup, added afterwards, and removal while `_init` is yielding: `attached true true`, `removed true true`, `readded true`, `destroying true`, and the race case `raced true true` (no live component, instance `Cleaned`). MINT0420 remains a build-time static warning and is pinned by `check-component.sh`.

**S07 and S24 re-runs — Passed.** Startup phases complete in order on server and client with the debug trace and still never wait on `game.Loaded`. The combat example prints `Combat is ready` once in both modes, `unit 75 fighting true 1` has `Elapsed > 0` true in **release** as well (the round-1 release-only failure stays fixed), a reused pooled instance ticks, and `cleaned 0` / `reset 100 waiting` match.

**Status at the time:** the round-1 and round-2 investigations were all closed except **S21's device re-run**, which was the only fix awaiting Studio confirmation (`Presses == Releases` on desktop, gamepad and the mobile emulator). *(Resolved — see the entry below: S21 passed on all three devices.)* Everything else still marked unrun was never claimed by a round: S04, S05, S10, S13, S14/S23 and S16/S17, plus S25's runtime note and the pinned-version check. This round changed documentation only; no code, fixtures or goldens were modified.

## Session 2026-11-05 (round 2 close) — S21, S16 and S17 passed; Studio queue drained

**S21 — Passed on all three devices.** Input now reports **`Presses == Releases`** everywhere: desktop `6/6` then `10/10`, mobile emulator `5/5` then `8/8`, gamepad `3/3`, against round 1's 14/29, 9/17 and 8/24. The spurious `Cancel(UserInputType.None)` events are suppressed, `bindings` reports `3` then `1` after the rebind, and the touch button is nil on desktop/gamepad and `ContextActionButton` on mobile. The D050 rule — a release is emitted only for a press the action actually saw — is what removed the burst; the regression guards (`tests/runtime/input_actions.test.luau`, `tests/fixtures/input/run.luau`, and the `s21_sim.luau` replay) all fail on the previous plugin.

**S16 — Passed.** Unchanged Trove shows **no errors** in Studio's analyzer, and generated Maid cleanup runs child then parent hooks before Trove cleanup with a second `Destroy` doing nothing. No vendor edits.

**S17 — Passed.** Unchanged SignalPlus shows no errors and **16 warnings, identical to the original Packages copy** of the library; Connect/Once/Fire/Destroy behave correctly. That equality is the acceptance criterion — the warnings are the library's own typing, not Mint output — and it confirms D018's expectation that Studio sees far less than luau-lsp's line-specific reports. **Vendor files stay unmodified.**

- Recorded D018's Studio outcome, so the vendored-signal diagnostics question no longer says "Studio must verify (S17)".
- Verified the vendor tree is untouched in Git (`vendor/signalplus`, `vendor/trove` unchanged since the initial commit, licenses present).

**Studio queue:** every item the rounds opened is now closed — 18 of the 25 entries are **Passed** (S01–S03, S06–S09, S11–S22, S24). What remains was never claimed by a round: S04, S05, S13, S14/S23 and S25's runtime note, plus the owner-side pinned-version check. S10 is now cross-referenced rather than outstanding — its Input half was S21 and its Component half was S22, both run on all three devices. This round changed documentation only; no code, fixtures or goldens were modified.

## Session 2026-11-05 (round 3) — S04 bench path bug fixed, S05 and S13 passed

**S04 — bench script bug, fixed.** Round 1 failed with "Infinite yield possible" at Script line 8: `bench/studio/scheduler.server.luau` waited on `ServerScriptService.ServerCode:WaitForChild("Mint")`, and **no such folder exists**. The Scheduler is *shared* code, so it lives at `ReplicatedStorage.SharedContent.Mint.Scheduler`; `ServerCode` holds only `Classes.luau`, `MintSchedule.luau` and `MintBootstrap.server.luau`. `Services` is at `ReplicatedStorage.SharedContent.Mint.Services`. The doc's S04 steps had the same wrong path, which is how the bug shipped.

- Every hop now goes through a bounded `WaitForChild` (10 s) that raises an error naming the **exact missing path**, instead of yielding forever, and the script waits 5 s after Play starts before measuring (S19: the first ~3 s of a session have 1–2 s Heartbeat gaps, so a measurement there is meaningless).
- Cleanup uses `Scheduler.remove(batch, batch.instances[1])` through the public API rather than mutating the batch table.
- **Verified headlessly, not just by reading it:** a Lune harness that emulates the DataModel loaded the real built `examples/combat` modules through the script's path-resolution code and ran `register`/`add`/dispatch/`remove` for 1k and 10k in both modes — one connection per event, batches drained to empty, release ~29–32 ns/call vs debug ~149–151 ns/call. The error path was tested separately and prints the missing path.
- **New guard:** `scripts/check-bench-paths.sh` builds `examples/combat`, reconstructs the synced Instance tree from `default.project.json`'s mounts, and checks every path each `bench/studio/*.server.luau` spells out — both dotted literals and `game:GetService(...):WaitForChild(...)` chains. It fails on the old script with `'ServerScriptService.ServerCode.Mint' is not in the built tree` and passes on the fixed one. Wired into `check-all.sh`; nothing had ever exercised these scripts before, which is why the bug reached Studio.

**S05 — Passed.** Eight medians in interpreter and `--!native` with `<native>` confirmed in the Script Profiler. Recorded in D023 (the decision that owns the benchmark): `--!native` is faster in **every** case; flattened inheritance beats chained in all three environments (47.6 vs 81.8 interpreter, 37.5 vs 72.2 native, 41.9 vs 96.4 Lune); literal construction beats assign everywhere. Lune is **not** a stand-in for either Studio mode — it is faster than Studio's interpreter in 5 of 8 cases and slower in 3 — though it reproduces the qualitative ordering the code generator depends on.

**S13 — Passed, with a scope caveat.** `GetService` succeeded on both sides for RunService, Players, UserInputService, ContextActionService, ServerStorage and ReplicatedStorage; on the client, ServerStorage exists but its children are not replicated. That verifies **lookup**, not **usability** — a client can fetch ServerStorage and still not use it — so `verified: true` was set for exactly those six, each with a note stating what was shown (`ServerStorage`'s note says lookup only), and the other **338** entries stay `verified: false`. All changes were made in `scripts/gen-data.py` and `data/sides.json` was regenerated; `verified` is documentation-only (the compiler reads only `sides`), so no behaviour changed.

**Housekeeping:** a stale local HEAD (reset to the base commit) was re-pointed at the branch tip without touching the working tree; no work was lost and the remote is intact.

## Session 2026-11-05 (round 3 close) — S04 passed; `--!native` becomes an opt-in (D051)

**S04 — Passed.** Studio 0.745.0.7451137, server, after the 5 s settle, one RunService connection on every row. Median ns/instance/call:

| Instances | interpreter (rel/dbg) | native on bench only | native on bench + Scheduler |
| ---: | ---: | ---: | ---: |
| 1,000 | 87.0 / 172.2 | 96.5 / 161.3 | 64.0 / 148.2 |
| 10,000 | 92.4 / 178.1 | 98.1 / 170.2 | 69.0 / 155.3 |
| 50,000 | 88.8 / 184.0 | 101.5 / 177.8 | 73.9 / 160.1 |

`<native>` confirmed in the Script Profiler. Recorded in D023, which now supersedes its own Lune table as the reference. Verified from the numbers rather than restated: per-instance cost is **flat** 1k→50k (spread ~5 ns); release is **1.93–2.07×** faster than debug; native on the Scheduler gives **26.4% / 25.3% / 16.8%** in release and **13.9% / 12.8% / 13.0%** in debug, while native on the bench script alone gives nothing (release actually regresses 6–14%). Two wording corrections versus the raw summary: the release gain is not a flat ~25% because it drops to 16.8% at 50k, so it is documented as "~17–26%"; and the Lune baseline is **not** a proxy for Studio — its release column is close (within 8%) but its debug column is ~3× slower (535 vs 178 at 10k). That is a host-runtime difference, not a regression: the debug path is unchanged since D023 was written (still one `pcall` + `debug.traceback` per instance) and the release healthy path still pays exactly one `pcall` per batch.

**`--!native` on the Scheduler — added as an opt-in, not a default (D051).** New `nativeScheduler = true` in `mint.config` inserts `--!native` as the first directive of `out/shared/Mint/Scheduler.luau` only, before the module's own `--!strict`; nothing else in the runtime changes and, off by default, the output is byte-identical to a build that never knew the key. Reasoned rather than reflexive: the gain is real but modest and shrinks at the largest supported size, it is one machine and one trivial workload, native code adds per-platform compile time that a steady-state median cannot show, and the evidence points at the dispatch loop rather than the driver — so it belongs to a project that has profiled its scheduler, not to every build. `runtime_assets::collect_with` isolates the change to one module, so flipping the default later is a one-line decision if representative projects agree. Tests: `native_scheduler_is_opt_in_and_parsed` and `native_scheduler_option_emits_native_only_on_the_scheduler` (off by default, exactly one line added when on, `--!native` precedes `--!strict`, other runtime modules byte-identical); both analyzer solvers accept the emitted module. Documented in `LANGUAGE.md` and in `data/default.config`, which `mint init` writes.

## Session 2026-11-06 (round 6) — S23 BUG E and BUG F: editors index the live buffer (D052)

Both reports were reproduced first and both turned out to be somewhere other than the assumption. Member order was never the problem: `mint schema` returns every member for all **5040** orderings of the seven member kinds, and the strict parser has always accepted any order — the "signals must be last" rule does not exist.

**BUG E — field colors after a `signal`.** The defect was in the extension's own token walker, not the compiler or the TextMate grammar. Its parameter scan hunted for a closing `)` that does not exist while a `func` line is being typed, so it ran to the end of the buffer and recorded every following name as a shadowed local; a shadowed name is deliberately not colored, which is exactly the symptom. An unterminated string walked the buffer the same way. Fixed by bounding the scan to the declaration line and stopping unterminated strings at the newline. Covered for **every** member kind — `var`, inferred `var`, `private var`, `reactive var`, `static var`, `signal`, `func`, `private func`, `static func`, `on` — in exhaustive pair orderings and six seeded shuffles of the full set. Reverting the fix makes the half-typed-line test fail, which is how the cause was confirmed rather than guessed.

**BUG F — `Damaged:Con` inconsistent.** Also not positional. The provider analyzed **the file on disk**: a brand-new unsaved file had no schema at all, and every other case depended on whether the last save had compiled. Because the completion is requested on a line that is by definition incomplete, `mint schema <file>` failed, the provider got no schema and returned an empty list — one mechanism for all four reported positions, including "after an `on` handler" and "at the bottom of the class". Two new opt-in flags fix the contract: `--stdin` analyzes the buffer the user is typing, and `--tolerant` answers with the members it can index when the strict parse rejects the half-written line, via a new `mint_core::salvage` module that never fails and never lets one bad line hide its neighbours. Tolerant mode also covers the project itself: an unparsable `mint.config` now falls back to shared-side indexing instead of disabling every schema-driven feature in the project, while strict mode still reports the config error. The provider now asks per document version, the superstitious "no completion on the last line" guard is gone, and the item filter matches the typed `Con` prefix. Default `mint schema`, `mint check` and `mint build` are unchanged: the compiler keeps its veto, and tolerant mode is opt-in and named (D052).

**Luau grammar dependency — answered and documented.** It is a **recommendation**, not a requirement. `package.json` now lists `JohnnyMorganz.luau-lsp` under `extensionRecommendations`; `extensionDependencies` and `extensionPack` stay empty on purpose, because a hard dependency would refuse to activate Mint entirely — no diagnostics, no completion, no commands — whenever that extension is missing or disabled. Without it, VS Code silently ignores `"include": "source.luau"` and highlighting falls back to the bundled `#luau-minimal` grammar (comments, strings, Mint keywords, numbers, core Luau types), while every schema-driven feature is unaffected. Written up in `extension/README.md` with the internals of the two flags.

**Tests:** 7 `salvage` unit tests; `schema_tolerant_stdin_indexes_incomplete_buffers` and `schema_tolerant_survives_a_broken_config` at the CLI; 4 new extension tests, taking the Node suite from 6 to 10. `S23` in `STUDIO_TODO.md` now records what passed and ends with the exact VS Code re-run steps; the round closes only when the owner rebuilds and reinstalls the VSIX and confirms BUG E and BUG F.

## Session 2026-11-06 (round 7) — S23 re-run: BUG F2 and the real BUG E (D053)

**BUG F2 — accepting the completion on the last line corrupted the file.** The owner's paste showed the handler stub landing in the middle of the callback. Both edits are expressed against the same document, and at end of file the append point and the replaced `Con` were the same offset; VS Code validates a position past the last line by clamping it back onto that line, so the two edits collided. `planConnect` now folds them into a single replacement in exactly that case and leaves them separate everywhere else. Verified for a trailing newline, no trailing newline, CRLF, a cursor inside the last member, and mid-file; each case asserts the result compiles with the real CLI, that the callback is formatted at the cursor, and that the private func is the last member. The test fails with the folding removed, which is how it was pinned.

**BUG E — the Luau Language Server was innocent.** Reading `luau-lsp` 1.70.1's manifest and `extension.ts` shows a `documentSelector` of `{language: luau}` / `{language: lua}` and no file associations, so the server cannot attach to a `.mint` document at all — and it keeps checking `out/**/*.luau` regardless. The scope the owner saw came from `source.luau` embedded by **Mint's own grammar** (a dependency grammar's rules apply inside the host language, and the Luau extension is what supplies that grammar, which is why disabling it appeared to fix things). Luau opens a `type_annotation` region on a bare `:` and closes it only at `)`, `=`, `;`, end-of-line, `return` or `end`; `signal Damaged(amount: number)` and `func Go(a: number)` are not shapes Luau knows, so the region outlived the line and every following declaration tokenized as `variable.other.readwrite.luau` — hence the "colours stop after a signal" symptom and its apparent dependence on member order.

Member declarations are now claimed as whole-line regions with a **zero-width** `begin` (a consuming `begin` hides the keyword from later rules, and `beginCaptures` is ignored on this tokenizer path), closing the pending annotation at the newline while keeping modifier, keyword, name and type scopes. Body statements still carry real Luau scopes. Generated from `data/keywords.json` by `scripts/gen-extension-grammar.py`, so the keyword list stays canonical.

**Tests:** a new `grammar.test.ts` runs `vscode-textmate` over the exact `CombatInput.mint` and `Combatant.mint` from the report with the **real** `source.luau` grammar committed as a test fixture (taken from `luau-lsp` 1.70.1), asserting every declaration keeps `keyword.control.mint` and none carries `variable.other.readwrite.luau`, plus a typed-annotation case proving body statements stay Luau. Removing the declaration patterns makes all three fail. Node suite is now 14 tests. Field colours also moved to a contributed `mintProperty` token type with an explicit `semanticTokenScopes` mapping so a theme cannot claim it, and the README documents both the dependency answer and how to collect **Developer: Inspect Editor Tokens and Scopes** output.

## Session 2026-11-06 (round 8) — Studio round 1 closeout: status, README, license, location fixtures

**Studio round 1 is closed.** `STUDIO_TODO.md` opens with a summary of the round (date, Studio 0.745.0.7451137, VS Code 1.144.1, Windows 10 22H2 + WSL) and a bug table mapping each defect to its symptom and its fix or decision: A startup bootstrap (D046), B release scheduler batch isolation (D047), C timer clock source (D049), D input phantom releases (D050), E/F/F2 the VS Code grammar and completion (D052, D053). 23 of 25 checks pass. The two open items — S25 and the local pinned-version run — are labelled optional and owner-only, because neither blocks anything shipped: S25 is a runtime question about `if local` bodies, and the pinned versions are already exercised by the sandbox fallbacks. One caveat is recorded next to it: the first ~3 seconds after Play are unreliable for timing checks, including plain `task.delay`, so S19's measurements exclude that window.

**`README.md` now explains the project instead of pointing at it.** It covers what Mint is (a source-to-source compiler producing readable Luau, with `luau-lsp` doing the type checking), install and the `~/.cargo/bin` PATH note, a quick start, the full command line, the VS Code extension, the four configuration keys worth deciding on (`useReadModifier`, `nativeScheduler`, `clientWaitForChild`, `registry`), the pinned tool versions and a documentation index. Every command and setting was verified against `main.rs`, `config.rs` and `extension/package.json` — the usage string alone is incomplete, and D054 records that.

**License.** MIT, matching the `license = "MIT"` already in the workspace manifest, with the holder as "Mint contributors" (the owner may change it). `THIRD_PARTY_NOTICES.md` records Trove 1.8.0 and SignalPlus 3.7.2 (both MIT, both byte-for-byte unmodified in `vendor/`), the luau-lsp 1.70.1 TextMate grammar that the extension tests tokenize against, the luau-lsp definitions `mint init` copies, and the build-time tools including Lune and Rojo under MPL-2.0.

**Location fixtures.** The diagnostic fixtures in `front_end.rs` previously proved only that a code appears and that its line was greater than zero. They now assert *which* line, and the table carries a descriptive tag per row. Two fixtures are multi-line on purpose, so a diagnostic that lands on the class header instead of the offending line fails. `gen-errors.py` renders the coverage into `docs/ERRORS.md`: 33 of 48 codes have a location assertion; the other 15 are listed so the gap is visible rather than assumed absent. Tracing the emitters corrected three of the author's guesses — `Span::new` computes the column from the text before the span (so an empty span at offset 0 is column 1, not 2), a repeated `@client` reports on the second annotation line, and a dangling annotation reports at end of file (D055).

**Verification.** `scripts/check-all.sh` passes end to end (exit 0, "All enabled checks passed"): `cargo fmt --check`, `cargo clippy -D warnings` across all targets, the full test suite, the generated-data and generated-reference checks, and every example and runtime harness — including the 100-file cold `mint check` at 2.8 s and both examples in both modes. The new location fixtures all passed on their first run, which is worth noting: they were written by reading the emitters while the sandbox had no usable crate cache, and every traced position turned out to be right, including the two that contradicted the author's first guess.

## Session 2026-11-07 (replication round 1)

Source of truth: `docs/MINT_REPLICATION_PLAN.md`. Design as implemented: `docs/REPLICATION.md`.

| Milestone | State |
|---|---|
| R0 Study and design doc (incl. spike) | done |
| R1 Syntax, rules, IR | done |
| R2 Validators and facade generation | done |
| R3 Runtime `Net` | done |
| R4 Cross-side auto-import and loading | done |
| R5 Diagnostics, source maps, tooling | done |
| R6 Example and end-to-end | done |
| R7 Docs and Studio pack | done |
| R8 optional (`reliable = false`, `Net.dump`) | done |

**R0 — done.** `docs/REPLICATION.md` records the design, IR shape, type/validator table, loading, security checklist and known limits. The spike ran first, as the plan requires, and passed on both solvers: client and shared callers type-check through the facade, while `Shop.Prices`, `Shop.new()` and `Shop as a type` are hard `TypeError`s in both. It also established that facade requires need a `rojo sourcemap` to resolve (D057) and that annotation arguments can use plain Luau named arguments and dotted keys, so no parser extension is needed (D056). Next: R1 — parse `@remote`, enforce rules 2.2, emit the IR file and schema entries.

**R6 — done.** `examples/shop` is a two-file game: a `@server` `Shop` with a client-to-server event (`Buy`), a request (`GetPrice`) and a server-to-client `Greet`, and a `@client` `Hud` with `ShowMessage`/`Announce` plus client-side calls back through the facade. Struct parameters (`Purchase`, `Receipt`) and a shared enum (`ItemSlot`) are resolved end to end, which is what forced `DataShape.dir` through the IR: a facade has to import `Shared.Purchase` from the folder the module actually lands in. `scripts/check-replication.sh` builds the example, analyzes every generated file under both solvers, and runs `run.luau`, which drives both halves of `Net` against one fake `ReplicatedStorage`.

R6 also found a real bug the unit tests could not: a server-to-client remote's handler lives on the client, so no server class registers it, `fireClient` looked up a remote nobody created and dropped every message. `Net.declare` now creates those instances on the server (D061), the facade calls it, and the server loader requires the facades whose handlers are all on the other side. The e2e asserts it directly: `Hud.ShowMessage` and `Hud.Announce` exist after `MintRemotes.load()`, and a fired message reaches the client handler.

**R7 — done.** `LANGUAGE.md` gained a Remotes section: the annotation, the three targets, the twelve rule codes, the facade and what it makes a hard error, loading, the runtime contract and every config key. `GETTING_STARTED.md` points at `examples/shop` for the smallest complete networked game. `STUDIO_TODO.md` S26–S36 covers the engine half — replication to two real clients, Studio's analyzer on the generated tree, violations, handler isolation, `mint map`, the editor and manual loading — with paste-ready scripts and expected output for each.

R7 also closed two gaps it found. `MINT1101` was documented in `ERRORS.md` and `data/errors.json` but never emitted, so R1's warning did not exist; `RemoteParam.limited` now records whether the author wrote a bound, and an unbounded string or array reports the default it received. And `@remote(...)` argument completion did not exist although the plan listed it: typing `@remote(` now offers `to`/`timeout`/`reliable` and `@remote(to = ` offers the three targets, which matters because a dotted limit key is rejected and the nested-table spelling is not otherwise discoverable.

**R8 — done.** Both optional items shipped. `reliable = false` was already wired through the spec and the runtime but had never been analyzed or run; it does analyze clean under both solvers and passes the harness, so the gate the plan set is met. `Net.dump()` is new: a sorted, human-readable report of every registered remote with its rate, timeout and call/reject/error counts, with `Net.stats()` staying the table form for code.

R8 also found a dead config key. `remoteFolder` was parsed, defaulted and validated — an invalid instance name was a hard error — and then read by nothing, so setting it produced a clean build that still used `MintRemotes`. The harness passed anyway because it hardcoded the same default. The generated loader now calls `Net.setFolderName` when the value differs, which is the only point early enough on both sides, and a golden test plus a harness run with a renamed folder keep it honest (D063).

## Session 2026-11-08 (Studio replication round)

Owner ran S26–S29 in Studio 0.745.0.7451137 (debug, `examples/shop`). S26 and S29 passed; S27 and S28 each surface one bug.

**BUG G (S28) — fixed.** The client logged `Cannot call task.spawn on a thread that is already 'waiting' in the task library` at `Net:366`, ~3.1 s into a 5 s request, just before the correct reply. `invokeServer` polled in `task.wait` and had a watcher thread resume the caller — the one thing that message forbids — with a `coroutine.status` guard that could not help, because a thread parked in the task library is still `suspended`. The timeout also came from `os.clock`, documented on Roblox as CPU time, which need not advance while a thread yields. Fixed by removing the cross-thread resume entirely (a `settled` flag is the only gate, so the first of reply/timeout wins) and counting timeout slices of `task.wait`; a long `task.delay` was tried first and rejected because a cancelled Lune delay still holds the process (D064).

The suite had never called `invokeServer`: the fake remote had no `InvokeServer` method, so the whole client request path was untested. It now has one with a controlled reply time, and a `strictTask` wrapper reproduces Roblox's rule and records violations, because the illegal `task.spawn` raises in a *background* thread where no assertion could see it. Verified both ways: the shipped code fails three tests with the exact reported message, the fixed code passes all 24.

**BUG H (S27) — a documentation defect, not a runtime one.** The handler does update static state: the Lune harness drives the same stub→handler path and asserts `Revenue() == 25` after a sword x2, and that a second `require` of the module sees the same table. The step was wrong twice over: `PriceOf` prices a Weapon at a flat 25, so x2 is 25 not 50 (that part of the doc was right), and the read-back used a server **Command Bar** `require`, which can return a module instance from a different VM than the bootstrap's. S27 now reads revenue from a server `Script`.

**Docs.** Every S26–S38 script is now self-contained (two used an `rs` defined only in an earlier section) and every `require` path was checked against the built `out/` tree programmatically. S26 and S29 are marked passed with observations; S27 and S28 are partial pending re-runs.

## Session 2026-11-09 (Studio replication round, second pass)

Six of the replication sections now pass on Studio 0.745.0.7451137: S26, S27, S28, S29, S32 and S35. The two bugs from the first pass are closed and re-verified rather than assumed fixed — BUG G by three clean S28 runs, BUG H by S27 reading revenue from a `Script`. The slow first call in S28 (~2.2 s at Play start, 19 ms once warm) is engine settling, matching S19, and is not a defect.

S32 exposed a real annoyance: `mint check` printed each error twice. The analyzer is what repeats it — a direct run over a full file list prints one error three times, and the count tracks how many files were analyzed. Mint now collapses byte-identical diagnostics and keeps the first (D066). The same work replaced the generic `correct the reported Luau issue` line with a specific one for the messages whose text already names both sides, and left it generic everywhere else, because a fabricated hint is worse than a vague honest one.

S32 was also rewritten as numbered steps with a clean-tree check and a `git checkout` revert, after the first version's second breakage ("rename a field in Purchase") did not reproduce as described. The replacement breaks were run here first, and the doc quotes their real output — including that assigning an undeclared field says `Cannot add property 'quantity' to table 'Receipt'`, not the `Key ... not found` shape I had assumed.

## Session 2026-11-10 (Studio replication round 2)

Round 2 passed S26, S27, S28, S29, S32, S35 and S36, and found two more bugs that turned out to be one omission. `Net`'s `debugMode` defaults to false, only `Net.setDebug` changes it, and **nothing in generated code ever called it** — the harness set it by hand and so did `run.luau`, so every debug-only behaviour was dead in a real build while the offline suite passed. That is why a debug build validated nothing at the call site (BUG I), why a handler that threw produced no output at all (BUG J), and why S33 part B had no error text to map. The generated bootstrap now emits `require(...Mint.Net).setDebug(true)` in debug, before the remotes load; `bootstrap_startup_contract` asserts the position and the absence in release, and reverting the line fails it.

BUG J had a second cause: the report used `pcall`'s message, which carries no stack, so there was nothing for `Mint: Map Roblox Error` to map. All three handler sites now use `xpcall` with `debug.traceback(..., 2)` captured inside the handler. Debug diagnoses, release stays silent, and `Net.dump()`'s `errors` count is the release-safe signal — asserted in both directions.

The "4 payloads, 3 violations" report was not a throttle bug. The throttle was modelled directly and reports 4/4 at 1.1 s spacing. The missing report is the metatable payload, and Roblox's own documentation explains it: a metatable is lost in remote serialization, so the table arrives plain and passes. The harness had been handing the metatable straight to `onServerEvent`, modelling something the engine never delivers — so the e2e was certifying a security property that does not exist. It now asserts the check where it can fire, on the sending side, and the server-side list says why the metatable case is absent (D068).

S30, S31, S33, S34, S36, S37 and S38 were rewritten as explicit numbered steps: which script kind and where it lives, what a valid payload is, which build mode, an expected-output block per check, and what to report.

## Session 2026-11-11 (Studio replication round 3)

Round 3 confirmed BUG I and BUG J fixed and passed S30, S31 and S33 alongside the eight already green — ten of thirteen replication sections now pass, and only S34, S37 and S38 remain, none of which the sandbox can run.

The real Studio warning showed a defect the Lune harness could not: the handler-error message was printed twice. `debug.traceback(msg)` puts the message in front of the first frame, so a warning read `Shop:15: boom` and then `Shop:15: boom` again before any frame. The frames are now built with `debug.traceback(nil, 2)` — frames only, starting at the throw site — and the test asserts the error text appears exactly once, because formatting may legitimately differ between Lune and Roblox but duplication is ours. The docs had also invented a `Stack Begin`/`Stack End` wrapper that `debug.traceback` never produces; S31 and S33 now quote the real block.

The other finding was about how the steps are written. `Net.isDebug()` read from the Command Bar returned `false` in a build that was demonstrably in debug mode — the same separate-VM problem as BUG H, confirmed twice. Every step that reads module state now says `Script` or `LocalScript`, the rule is stated once above S26 instead of being rediscovered per step, and S26 keeps the Command Bar for the one thing it does correctly: listing instances, which reads the DataModel rather than a module.

## Session 2026-11-12 (Studio/VS Code replication round 4)

Round 4 closed S37 and S38 and found one more bug, in the editor rather than the
compiler: `Shop.` typed inside `Hud.mint` offered Hud's remotes, not Shop's, and
went on doing it with `Shop.mint` open in another tab. `mint schema` was correct
for both files, which is what localised it to the extension. The completion
provider took the current document's schema and never looked up the identifier
before the dot — it captured `Shop` in a group, then filtered the *current*
class's methods with it. The tests passed because they handed the target schema
in as an argument, the one thing the provider never had; a test can only catch
this if it builds a project index and resolves a name.

The fix is a lookup over every `.mint` on disk under the compiled root, so an
unopened file resolves and "works when the other tab is open" never becomes the
rule. Two things fell out of writing it. Windows path spellings cannot be
compared with `node:path` — `mint schema` reports `.\examples\…\Shop.mint` while
the editor holds `C:/…`, and `path.resolve` under Linux reads a drive letter as a
relative name, which the first version of the normaliser did and its test caught.
And the side filter for facades is the *inverse* of the one for inheritance:
`visible('client','server')` is false, correctly, while a facade exists precisely
to let a client call a server class. Reusing it would have hidden the class
being asked for, which is worth a decision entry because it is the kind of
"obvious reuse" that reintroduces the bug.

Two round-4 reports were really doc bugs. S37 told the owner to
`Hud.Announce:Connect(...)` from a client `LocalScript`; on the client that is a
facade stub, a plain function, so it raised `attempt to index function with
'Connect'` — the check that mattered was the handler's own print, which was
already happening. S38 expected `rejected 1` on the server for a bad payload; in
a debug build the client validates before sending, so the server never sees it
and `rejected` correctly stays 0. `rejected 1` needs a release build. Both steps
now say what actually happens.

## Session 2026-11-12 (replication round 1 closeout)

S26–S38 all pass, on native Windows with native tooling, and the replication
round is closed. Five passes found eight bugs; the letters G–K are the ones the
project already named, and the rest are identified by decision: struct
validation accepted extra fields (D065), `remoteFolder` was dead config (D063),
and `MINT1101` could never fire because the resolved type could not distinguish
an unset limit from one written as the default (D062).

The pattern behind them is worth keeping. The offline suite was green through
every one, because the harness reproduced what the bootstrap was *supposed* to
do rather than running it — calling `setDebug` by hand, handing a metatable
straight to `onServerEvent`, hardcoding the default `remoteFolder`. Three
unrelated bugs survived for that one reason. The rule now: a test that asserts
bootstrap behaviour has to observe generated code, or it is testing the harness.

Native Windows mattered for the last bug. The compiler reports a source path the
way its host saw it, so the same project yields `.\examples\...` on Windows and
`examples/...` on POSIX; the extension's class index compared those spellings as
strings, and `node:path` made the normaliser depend on the host it ran on. Both
are gone, and a test pins all five spellings seen so far to one string.

Known limitations are written down in `REPLICATION.md` §9a rather than left to be
discovered — no replay protection, no cross-remote ordering, three failures
collapsing to `nil`, a timed-out request still running on the server, rate
limits per (remote, player) and in-process. The same section names the four
Round 2 hooks (`scope`, network ids, `@replicated`, a buffer backend) and states
what exists today for each: a build-local id never emitted, an annotation that
is accepted and inert (measured: it builds and changes nothing), and one
`Backend` implementation. Round 2 is not
started.

What is left in the whole queue is S25, `if local` runtime support, which needs
a Luau runtime newer than the sandbox's fallback — optional and owner-only, the
same as it was before this round.

## Replication R2

Round 2 adds `@replicated`: server-authoritative replication of instance fields to
read-only client replicas. Plan: `docs/MINT_REPLICATION_R2_PLAN.md`. Design as
implemented: `docs/REPLICATION_R2.md`. Milestones P0 to P8; Studio checks are S39 and
up in `STUDIO_TODO.md` and are the owner's, run once at the end.

**Resume point: P0-P8 complete and green on this host; the Studio checks (S39-S41)
are the owner's and have never run.** `scripts/check-all.sh` reports "All enabled
checks passed", which covers fmt, clippy at `-D warnings`, 244 Rust tests, the 36
extension tests, the VSIX package, both examples in debug and release under both
luau-lsp solver flags, and the 100-file cold `mint check` (2.4 s). If this session is
interrupted, read this line first; the plan is `docs/MINT_REPLICATION_R2_PLAN.md`, and
`docs/REPLICATION_R2.md` §2/§4/§7 remain design notes, not verified runs.

**Nothing has executed in Roblox or Studio.** Everything above is Rust tests, a Lune
harness against faked Roblox services, and static analysis. The three things only a
real engine can settle are listed at the end of this section.

### P0 — study, spike, design doc (done)

Read Round 1 end to end: `Net` and its registry, facade generation through the
`Backend` trait, the IR and `RemoteEventBackend`, the `reactive` write
instrumentation, Pool (D035), Scheduler ranks, startup phases and `Mint.started`.

Resolved the two naming questions the plan left open, by reading the code rather than
recalling it (D073): the replica signal is spelled by the **same function** that names
a server-side reactive signal, `reactive_signal_name` → `hp` becomes `HpChanged`, so
the plan's `HpChanged` is correct and a field that is both replicated and reactive has
one signal name on both sides. `replicate` stays a lowercase contextual intrinsic,
which is safe because it is not a reserved word: misuse is an ordinary unknown-name
error (`MINT0320`), not a silent capture.

The spike is `crates/mint-core/src/body/replication.rs`, five tests green. It proves
the write forms before any of them reaches codegen, and it found one AST fact worth
knowing: a bare statement call like `table.insert(self.loot, "gem")` is parsed as a
`VarExpression`, not a `FunctionCall`, so the mutating-call scan has to live on the
former or it silently matches nothing. That is exactly the kind of gap a spike exists
to find.

Design doc `docs/REPLICATION_R2.md` written: security statement, captured and
uncaptured write forms, lifecycle, wire format, join protocol, client API, the
thirteen diagnostics, limits and the later-round hooks.

### P3/P4 — runtime, client half (done)

`runtime/Replication.luau` now carries both halves and the debug tooling, with 36
assertions passing in `tests/runtime/replication.test.luau` against the fake service
surface. What the tests pin down: a Create carries current values rather than the
initial ones; two writes to one field coalesce into a single Update; a nil field is
omitted through `nilMask` instead of truncating the array; a Create cancelled before
the first flush is never sent; a re-registered object gets a fresh id; the client
applies a batch and fires signals after it; a debug replica rejects a write with the
caller's line; the auditor warns once per `(class, field)`.

Three bugs the tests caught, all of the same family — a construct that silently does
nothing rather than failing loudly:

- **`for x in array do` iterates nothing.** A generic-for over a table calls the table
  as an iterator, so every such loop in the runtime ran zero times. That is why the
  first Create was pure garbage: the field loop never ran, the mask stayed 0, and the
  values were never appended. Replaced with numeric-for or `ipairs`, and every
  remaining loop in the file was audited for the same shape.
- **`for _, field in fields do` binds the element, not the field.** `fields` is an
  array of names, so `field.name` was nil and every field looked absent. The names
  are now used directly.
- **A guard on the replica table only catches absent keys.** `applyValues` rawsets the
  current values in, so `enemy.hp = 1` hit an existing key and `__newindex` never
  fired. A debug replica is now a proxy with a hidden `__fields` table, and the
  accessors `readField`/`writeField` bypass the guard for the runtime's own writes.

The auditor also converges now: after warning about a desync it adopts the divergent
value as the new baseline, so the next pass is quiet instead of shouting forever.

### P5 — config surface (done)

Four keys, all optional and all defaulted to the values the plan chose:
`replicationRate` (1 to 120, default 20), `replicationSnapshotChunk` (default 50),
`replicationMaxBatchValues` (default 2000), `replicationAudit` (seconds, default 5,
`0` disables). `mint.config` parses and range-checks them; the generated bootstrap
passes all four to `Replication.start`, which is where the runtime reads them into
module state. The audit ticker runs on `RunService.Heartbeat` behind a wall-clock
accumulator rather than a frame counter, so a 20 Hz game and a 60 Hz game audit at the
same frequency, and it is connected only in debug with `replicationAudit > 0`.

`send` now splits a batch above `replicationMaxBatchValues` **on op boundaries**,
measuring each op from its own mask minus nilMask. Ops are never split: half a Create
is not a Create. So a single op larger than the limit still goes whole, which a test
asserts rather than leaving as folklore.

Two runtime bugs found while writing the tests, both pre-existing in P3/P4:

- **`chunkConfig` was declared below `chunkSize()`.** The local declared *after* the
  function was a different upvalue, so `start({ chunk = n })` assigned a variable that
  `chunkSize()` never read. Every project got the default 50 no matter what it
  configured. Replaced with one module-level `chunkSizeConfig` declared above its
  users — the same trap as the function-ordering one recorded for `Replication.luau`.
- **`filterFor`'s CREATE branch was off by one.** It read the id from `+3` (the mask)
  instead of `+2`, then read the mask from `+4` (the nilMask) and the nilMask from `+5`
  (the first value), and copied `1 .. 4 + popcount(garbage)`. A player who joined while
  the world was live therefore received a Create under the wrong id with its values
  missing, and the mis-advance truncated the rest of the batch: measured on a two
  object batch, 5 values were sent instead of 14 and the second object was dropped
  entirely, with `Mint: unknown replication op` on the far side. `apply` always read
  the layout correctly, so the two ends disagreed only for a syncing player — the one
  path the P3/P4 tests never drove. Fixed to `+2`/`+3`/`+4` and a copy from offset 0.

Both are covered by tests that fail on the old code (10 failing checks on the previous
`Replication.luau`, 0 now).

### P6 — tooling (done)

- **`replicate(...)`** is a contextual intrinsic: added to `keywords.json` and
  `scripts/gen-data.py` as a `body` keyword, recognized in codegen only when the class
  replicates, and rewritten to `do __rmark(self, i) end`. The scan is on
  `visit_function_call`, not `visit_var_expression` — a statement call is a
  `FunctionCall`, and the resolver rewrites `replicate(f)` to `replicate(self.f)`
  before codegen, so both spellings are accepted. Misuse is `MINT1208`.
- **Insertion ordering.** The reactive and replication passes both add insertions at
  interleaved offsets, and the reverse-apply loop silently corrupts text unless they
  are sorted (with a replacement ahead of anything else at the same offset). This
  produced garbled output (`edo __rmark(self, 1) end; do nd`) until `Insertion` gained
  `replace_end` and the sort was added.
- **Source maps blame the field, not line 1.** A replicated class gains a descriptor in
  the spliced prologue, whose every byte `from_offsets` maps to the top of the source —
  so a traceback through `__mint_Rep.describe` would name `--!strict`. Neither `edits`
  (a column delta) nor `generated` (lines past the end of the source) can express
  "this generated line belongs to that source line", so `SourceMap` gained a `remap`
  list consulted first by `lookup`, and `build.rs` points the `describe` line at the
  first `@replicated` field *declared in this file* (an inherited field's line belongs
  to the parent's source, which this map does not name). `skip_serializing_if` keeps
  every non-replicating map byte-identical.
- **Editor.** Grammar regenerated for `@replicated(...)` and `replicate(...)`; three
  snippets (`replicated-class`, `replicated-var`, `replicate`); `@replicated(` offers
  its two options `rate` and `chunk`, which have no other discoverable spelling.
  `ClassName.` on a client offers the replica API — `getAll`, `getById`, `count`,
  `onEach`, `Added`, `Removed`, then the replicated fields — keyed off the field
  annotations rather than `replicationId`, because `mint schema` answers for one file
  and never builds the IR (verified against real `mint schema` output). A server file
  is offered nothing: the facade does not exist there.
- **Node tests 36/36**, VSIX packages (15 files, 29.22 KB). `Mint: Map Roblox error`
  is unchanged and still resolves facade traces; the new `remap` entry is read by the
  same `lookup` the command already used.

### P7 — example (in progress, NOT verified)

Written, but **not verified**, because this session lost the Rust toolchain (see below):

- `examples/combat/src/server/Enemy.mint` — `@server @replicated`, pooled, with
  `hp`/`state`/`position`/`loot` (number, shared enum, Vector3, `{string}`), a
  comparison-form write (`hp -= amount`), a plain write, and a mutating
  `table.insert` + `replicate(loot)`.
- `examples/combat/src/server/EnemySpawner.mint` — spawns through `Enemy.new()`,
  damages on Heartbeat, destroys a defeated enemy.
- `examples/combat/src/client/EnemyView.mint` — `Enemy.onEach`, `Added`,
  `<Field>Changed`, `Destroyed`, `count`, `getById`, `getAll`.
- `examples/combat/mint.config` — `plugins = input, replication`.
- `examples/combat/run.luau` — a second client scenario appended: a fake
  ReplicatedStorage holding one RemoteEvent, two independently loaded runtime
  halves, then join → snapshot → update → create → destroy → recycle.

The scenario's *semantics* were verified against the real runtime module by driving
those six steps directly (create → replica hp 100; update → 60; second object →
`getById` finds it, count 2; destroy → count 1, `getById` nil; recycle → new id ≠ old
id, arrives as an addition). What is **not** verified is the shipped file itself: it
needs `mint build` to produce `out/`, which needs the Rust toolchain.

**Blocked, and why.** The sandbox was reset mid-session and lost `/tmp` (the pinned
Rust toolchain and the Lune binary) and the gitignored `/tools` directory. Neither can
be restored from inside the sandbox: `static.rust-lang.org` (the toolchain CDN) and
GitHub *release assets* (`release-assets.githubusercontent.com`) are both unreachable,
and there is no Rust compiler on npm or PyPI that ships a usable `rustc` for this
platform. `codeload.github.com`, `api.github.com`, `registry.npmjs.org` and
`pypi.org` do work, which is enough to build sources but not to compile them.

So the following were **not** re-run after the P5/P6 changes and must be run before
this branch is trusted:
`cargo test` (mint-core lib 104 + all integration suites, including the new
`a_replicated_descriptor_maps_to_the_first_field_line` and
`a_remapped_line_wins_over_the_column_edits`), `scripts/check-all.sh`,
`scripts/check-examples.sh` (which runs `mint check`, Rojo build and both luau-lsp
solver modes for `examples/combat`, so it covers P7), and the P7 example end to end.

What *was* re-verified in this session: the replication runtime suite (59 checks, 0
failed, run under an embedded Luau with the real module source), and the extension's
Node tests (36/36) plus VSIX packaging.

### P7 surface audit (replaces guesswork with inspection)

I audited every construct the three new `.mint` files use that no existing example
already used. Two were wrong and are now fixed:

- **`on Destroy()` was invented.** `on <Event>` connects a *signal*, and the accepted
  names come from `data/events.json`; `Destroy` is not there (it has `Heartbeat`,
  `PostSimulation`, `PreSimulation`, and the `Startup` phase). Destruction is a
  lifecycle **hook**: `func _destroy()`, checked at `codegen.rs:955` alongside `_init`
  and `_ready`, with the error text "use an instance func; `_ready` and `_destroy` take
  no parameters". `EnemyView.mint` now uses `_destroy`.
- **`on Heartbeat(dt)` was right** — confirmed against `data/events.json`
  (`kind: runservice`, `sides: [server, client]`, `params: [deltaTime: number]`) and
  already used by `Combatant.mint`.

Everything else checked out, and how:

| Construct | Evidence |
|---|---|
| `private var` | `parser.rs:89` accepts `private` in member position |
| `{ Enemy }`, `{ any }`, `{ number }` | `any` is the codegen default type (`codegen.rs:201`) |
| `Enemy?` return | `Player?` is already used in `examples/shop/src/server/Shop.mint:9` |
| `HpChanged` | `Replication.luau:866` builds `field:sub(1,1):upper() .. field:sub(2) .. "Changed"`, so `hp` → `HpChanged` |
| `Enemy.new()` on a pooled class | `codegen.rs:2710` takes from `__pool:Take()` and re-assigns initializers |
| `enemy:Destroy()` | `codegen.rs:2414` emits `Destroy` → `__runregister` (for replicated) → `__pool:Put` |
| `@replicated` + `pooled` together | `__rregister` is emitted before `_init` and is independent of `pooled` (`codegen.rs:2786`) |
| `_init` writes arrive as initial values | same site: registration precedes `_init` by design |
| `hp -= amount`, `state = ...`, `position = position + delta` | all three are on the marked-write list in plan §4.4 |
| `table.insert(loot, item)` + `replicate(loot)` | first arg of `table.insert` is a marked form; `replicate(f)` is the documented intrinsic |
| `Vector3.zero` initializer | `inline_default` (`codegen.rs:173`) special-cases `Vector3.zero` |
| `Vector3` as a replicated type | `remote.rs:632` maps it; the field gate shares the remote type set |
| `CombatState` shared enum | `examples/combat/src/shared/CombatState.mint`, a plain `enum`, so it is in the allowed set |

### Facade verification (the part that could be run)

`render_replica_facade`'s **generated Luau** was executed against stub forwarders in
the embedded Luau, and behaves: `onEach` fires once per existing replica, `count()`
agrees, `getAll()` returns the array, `getById(id)` resolves by the id alone and
returns nil for a miss. That validates the emitted text — the *Rust that emits it* is
still unverified, as is everything else compiler-side.

### What is left, and what it is waiting on

- **`count` in `RESERVED_NAMES`** — open, deliberately. Changing it turns code that
  compiles today into `MINT1210`, so it needs a test and a decision, not a one-word
  edit. Recorded in D077.
- **`examples/combat` files** — written and audited; blocked on a build to check them.
- **P8 acceptance (`scripts/check-all.sh` green)** — cannot run here.
- The editor side (`extension/src/core/schema.ts`, completion) does not know about
  `@replicated` or the replica facade; that surface was in the plan's P8 scope only as
  docs, so it is recorded here rather than silently skipped.

---

## Replication Round 2 — summary and resume point

**Done and green at HEAD.** `scripts/check-all.sh` exits 0: fmt, clippy at
`-D warnings`, 244 Rust tests, 36 extension tests, VSIX packaging, both examples under
`mint check` + Rojo + both luau-lsp solver flags + the Lune scenario (debug and
release), and the 100-file cold check in 2.4 s.

| | State |
|---|---|
| P0 parser/annotations | done, green |
| P1 IR + field/class gates | done, green — `irVersion: 2` and per-field indices read out of a real build |
| P2 codegen instrumentation | done, green — `__rregister`/`__runregister`/`__rmark` seen in generated `Enemy.luau` |
| P3 runtime | done, green (78 checks) |
| P4 client half + signals + facade | done, green |
| P5 config + batch splitting | done, green |
| P6 remap + completion contract | done, green |
| P7 example, two clients | done, executed via `check-examples.sh` |
| P8 docs + Studio pack | done; `check-all.sh` acceptance run green |

### R2 closeout — Studio results and resume point

Owner ran the Studio pack on Studio 0.745.0.7451137 (Windows). Results as reported:

- Session A, debug, 2 players: `PASS=11 MANUAL=1`.
- S47b: `PASS` (left=true tracked=1 syncing=1 dropped_while_syncing=1). The client left itself with `LocalPlayer:Kick()`; the server does not kick.
- Session B, release, 1 player: `PASS=11 SKIP=1` (S41 skipped by design in release). Release-code grep clean.
- Session C, release: S46 `loaded_ratio=1.15`, flush mean 1363 µs. S48 memory flat at ~1640–1652 MB at minute 1 and minute 10. This is **process-wide** memory, so it is coarse; it shows no large climb, not that no object leaks.

**Plan items verified in Studio:** the rows above only. Everything else in P0–P8 is green in the
harness (`check-all.sh`) and is not claimed as Studio-verified.

**S48 registry counts.** The probe prints
`REGISTRY S48 … server roster=N live_objects=M tracked_players=… syncing_players=… pooled_available=… churned=…`
at start, every minute, and at the window end, and each client prints `client replicas=N`.
`live_objects` is `roster + 1`: the `StudioProbe` singleton is itself a replicated object, so
`live_objects=11` with `roster=10` is correct. Offline harness (`ONLY=S48 CLIENTS=1 S48_WINDOW=130`):
roster 10, live 11, tracked 1, pooled_available 6 flat; churned 600/min; client replicas 10.
`check-session.sh` step 12 gates this. The owner subsequently reported a 10-minute Studio run: churned=6000, roster=10, live_objects=11 (including the replicated probe singleton), tracked_players=1, pooled_available=990 flat, and client replicas=10 flat. Process memory +8–10 MB is noise; no leak shown.

**Not covered by any R2 check:** server-initiated kick, network timeouts, same-player rejoin
(S47 is a late-join stand-in), and a `--!native` comparison (not recorded). S48 is process-wide;
the registry lines are the more precise check and were flat in the owner-reported run.

**Resume point: merge PR #3** (`arena/d81e55f3-mint-extension`) into `main`, after the PR's checks
are green on the owner's side. Nothing else is open in R2.

### Windows line endings (D083)

The owner's next Windows run got past `vertical_slice` and hit `replication_build`:
30 of 32 tests failed with `MINT0121 unsupported annotation '@remote'`. Two bugs.

**Fixture.** `replication_build.rs` edited `data/default.config` with a literal
`replace("\nplugins =\n", ...)`. On a CRLF checkout that matches nothing, so the
replication plugin is never enabled and every test in the binary reports the plugin
diagnostic. Reproduced on Linux by converting the template to CRLF — same code, same
message, same 30 failures. Fixed with `read_lf` (the helper `vertical_slice.rs`
already had for this exact bug) plus an assertion that the substitution changed the
string.

**Product.** A UTF-8 BOM broke user files outright: `unknown config key '\u{feff}src'`
and `MINT0102 unexpected character` on a `.mint` source. `paths::read_text` now strips
a BOM and normalises CRLF at every site that reads text for a parser, and the same
applies to `--stdin` buffers and the re-read `mint check` does for carets (a CRLF file
read raw shifts every span by one per line, putting the caret on the wrong character).

**Generators.** `Path.write_text` on Windows rewrites `\n` as `\r\n`, so
`gen-data.py`, `gen-errors.py` and `gen-extension-grammar.py` would have produced
files that fail `check-data.sh`'s byte comparison. All three pass `newline=""`;
regenerating produces byte-identical output.

**Coverage.** `crates/mint-core/tests/line_endings.rs` (8 tests) feeds LF, CRLF and
BOM+CRLF through the config, source and Rojo parsers and requires identical results
and byte-identical generated output with no CR; checks the assets the suite reads have
no CR or BOM and that `.gitattributes` still carries the catch-all; and builds in a
directory containing `(`, the `ThreadId(5)` shape from the report.

**`.gitattributes` already existed** (`* text=auto eol=lf`), and every tracked file is
`i/lf w/lf`. A clone made before that file was added keeps CRLF in its working tree,
so the owner should renormalise once:

```sh
git add --renormalize .
git status                      # expect only line-ending changes, or nothing
git commit -m "Renormalise line endings"
```

If `git status` is empty the clone was already correct. To check a single file:
`git ls-files --eol data/default.config` must print `i/lf w/lf`.

### Windows path display (D082)

The owner's first Windows run failed one test: `golden_build_and_schema` compared
`\\?\C:\...\src\Warrior.mint:26:5` against `C:\...\src/Warrior.mint:26:5`. Two
independent bugs.

**Product.** `std::fs::canonicalize` returns a verbatim `\\?\` path on Windows, and
`build.rs` canonicalized the project root that `src`, `out` and `cache` all derive
from — so the prefix reached every diagnostic, the `mint map` target, the source-map
lookup and the schema. `mint_core::paths` now owns the rule (strip `\\?\` and
`\\?\UNC\`, native separators, never mixed), every `canonicalize` goes through
`paths::canonical`, and `Diagnostic::file` and `schema.file` are both born through
`paths::display_path`. `crates/mint-core/tests/paths_convention.rs` fails on any new
direct `fs::canonicalize`, which is the only check that can run on Linux for a bug
that only appears on Windows.

**Test.** The expectation was built as `root.join("src/Warrior.mint")`, whose literal
`/` produces mixed separators on Windows. It now goes through the same
`display_path` the product uses, so both sides are computed by one function.

**Extension.** `normalisePath` treated `\\?\C:\proj` as a UNC path and produced
`//?/c:/proj`, which matches no other spelling of the file; a diagnostic could never
equal the open document. Fixed and tested, along with `parseTrace` on a drive-letter
`path:line:column`.

Still unverified here: the Windows run itself, and the `cfg!(windows)` assertions
that only compile there. 260 Rust tests, 39 extension tests, `check-all.sh` green.

**What the last sessions fixed, in the order the failures appeared.** The client half
was written but had never been compiled, and it did not compile: `has_facade` was not
set at index time (so a client importing a replicated class died as an
incompatible import), the facade did not import the shared types its fields use, the
client had no type for the replica, `on Startup()` needed to be static, and
`Replication.luau` carried ten analyzer errors. Then the Lune scenario failed twice on
its own bugs rather than the runtime's: a fake `FireServer` took the player from the
caller (so the runtime's identity-keyed per-player table never matched), and the
scenario joined before flushing (so `onReady`, which snapshots only sent records, had
nothing to send).

After that, the plan's own `[x]` marks were audited against the tree instead of
trusted, and four were false. MINT1209 did not exist, there was no two-client e2e, and
there was no line-preservation test; all three are now implemented, each with a
negative control that was run to confirm it fails when the behaviour is removed. The
fourth, the spike directory, is genuinely gone — its tests were promoted, which the
item itself specifies.

**Resume point.** Nothing in R2 is waiting on code. The remaining work is S39–S41 in
`docs/STUDIO_TODO.md`, which are the owner's and require Roblox Studio.

**What only Studio can settle.** (1) That `ReplicatedStorage.SharedContent` really is
where Rojo places `out/shared` in the shipped tree — the S39 script requires the facade
through that path, and every Lune run fakes the folder. (2) That a client `LocalScript`
can require the facade before the server has replicated it, i.e. the `WaitForChild`
behaviour around startup ordering. (3) That a debug write to a replica raises at the
caller's line in a real debug build, where `__rmark` and the write guard are both
present, rather than only in the faked harness.

**Do not** treat `docs/REPLICATION_R2.md` §2/§4/§7 as verified runs; the note at the top
of that file says so.

## Session 2026-11-04 — the Studio pack is a shipped harness, not a paste list

The round-2 pack asked the owner to paste one-off scripts into the Command Bar. That is
wrong twice over: it is tedious, and the Command Bar loads its own copy of
`Replication`, so `stats()` there reports an empty registry and every count reads 0 —
which looks like a broken snapshot. The pack is now three sessions against a Rojo-synced
probe (`examples/combat/studio.project.json`), and it reports on itself.

**Three real bugs, found because the probe was the first client code to use them.** All
three were documented API that silently did nothing:

- `Destroyed:Connect(fn)` returned a handle and never stored `fn`, so no handler for a
  destroy ever ran.
- `<Field>Changed` was never created, and was looked up through `readField` — which
  answers *values* from the debug proxy's `__fields` store, not signals off the replica.
  It failed only in debug builds, where a developer first tries it.
- `Destroyed` never fired at all; `apply` fired the class-wide `Removed` list and stopped.

Nine checks in `tests/runtime/replication.test.luau` (87 now). Reverting the `rawget` fix
fails exactly the `HpChanged` check, which is what distinguishes a signal test from one
that asserts nothing.

**Everything the probe asserts on is now measured.** `studio/probe.test.luau` drives
`StudioProbe.mint` against a real build under Lune — counts, ids, pooling, the
1,000-object loop, and the auditor's warning count. Removing the S41 alias write makes it
fail, so it is not a test that passes on nothing. It runs inside `check-examples.sh`,
before the `--target lune` build (which flattens `out/` into a layout no Studio client
sees), so a broken probe fails the gate instead of failing on the owner's machine.

**Claims in the pack that were wrong, and are now checked rather than believed:**

- `READY_INTERVAL` is 3, not the "1 per 2 s" the old pack stated, and it is a client-side
  send interval — not a server-side limiter, so there is no per-player quota to test.
- The desync counter moves in `audit()`, not `flush()`. Reading it after a flush reports
  the last scheduled audit, which on a quiet server is the value from before the check.
- The release grep had to be scoped to compiled *classes*: the runtime keeps the
  auditor's code in every build behind `if debug`, so a whole-tree grep reports `desync: `
  in release and looks like a leak. Scoped, debug = 6 hits and release = 0, so the check
  has teeth.
- Server and client paths are copied from a real `mint build`, not memory. The client
  reaches a `@server` class through a facade: `SharedContent.server.EnemyReplica`, not the
  `SharedContent.Shared.Enemy` the old S42 printed. The class id `1004962635` comes from
  the generated `describe(...)` call.

**Per-class replication rate is still not implemented** and now says so instead of
pretending: `classRate` was written and never read, `defaultRate` was dead code that made
the setting look wired up. The variable is gone and D084 records the gap, so S46's
numbers are not mistaken for a rate-limit test.

Full gate: `check-all.sh` EXIT=0, 273 Rust tests, 87 Lune checks, 39 extension tests,
zero non-vendor Luau diagnostics.

## Session 2026-11-04 (later) — the probe waits for clients instead of guessing

The pack's fixed waits could not be tuned into working. A client that loads in 2 s and
one that loads in 25 s need different numbers, so the probe now holds a conversation
over its own `RemoteEvent`, separate from Mint's remotes and from the Ready handshake
it is testing: `Ready` (settled) → `Prepare` → `Armed` → server acts → polls its own
state → `Collect` → `Result` → one aggregated `RESULT` line naming each client's
numbers.

**Two kinds of wait, stated once.** Clients, `Armed` and `Result` are unbounded —
paced by a human and a frame budget. Expected *states* are bounded at 60 s and report
`FAIL` carrying what they saw. No timeout can become a pass. A client that leaves
mid-check is dropped from the participant set and the check degrades to `PARTIAL` with
the reason instead of hanging.

**The engine moved out of the Script.** `studio/shared/ProbeProtocol.luau` takes an
injected clock, wait, sender and log. A `Script` cannot be required, so anything inside
one is only testable by pressing Play — the thing this rewrite exists to remove.
`protocol.test.luau` runs nine scenarios under a fake clock, including a client that
settles 25 s late, one that idles through the wait, one that disconnects mid-check, and
a straggler message from a previous step.

**Both controls are in the gate.** `check-probe-protocol.sh` mutates the protocol back
to a single fixed wait and requires the slow-client scenario to fail — it does, with
four assertions and specifically `clock=2` where 25 was needed. A second control
catches S46 stopping its load before `Collect`, which would have the clients measuring
an idle server and reporting a frame time that proves nothing. A passing test with a
passing control is the only combination that means anything.

**The type error was mine, twelve times.** `Publish` is emitted as
`(self: StudioProbe, phaseName: string) -> ()`, so a dot-call passes the string as
`self` and crashes on `self.phase` — a runtime failure at the probe's first publish,
not just a lint. `check-examples.sh` now fails on any non-vendor diagnostic in
`studio/` in both solver modes; reintroducing one dot-call reproduces the exact
reported message and exits 1.

Two races found in the same pass: the settle loop never actually checked
`Mint.started` (holding the module is not the same as the runtime having run its
startup phases), and the client called `ProbeBus.remote(false)` once and gave up if
nil — but a client's LocalScript can run before the server's Script, so it would have
bailed on frame 1. Both are fixed and both are printed in the progress lines.

`ExpectedClients` cannot ship in the project file: Rojo 7.7 rejects
`$properties.Attributes`. It is a Studio property with a default of 2 (session A) and
the pack says to set 1 for B and C; the probe prints it, so a mismatch shows up as
`WAITING: 1/2` rather than as a mysterious hang.

Gate: `check-all.sh` EXIT=0, 273 Rust, 39 extension, protocol control firing 4
assertions, zero non-vendor Luau diagnostics across `out/` and `studio/`.

## Session 2026-11-04 (later still) — session A found four bugs the offline suite could not

Studio session A ran two clients and a server on 0.745.0.7451137. It got no check
results at all: both clients looped on one warning and never sent `Ready`, so the
server waited on a check that could not start. The Lune e2e was green throughout,
because it requires the facades directly and starts the client runtime in the order
that hides every one of these.

**A client resolved no class key at all.** The generated replica facade wrapped
`onEach`/`getAll`/`getById`/`count` and never called `describe` — and `describe` is
the only thing that fills the runtime's `specs`. On the server the compiled class body
describes each class, so the server always worked; on a client the facade was the only
thing that knew the key, and it never said. The first Create of *any* class was
`unknown replication class key 1004962635`, which is `Enemy` — the main class, not an
edge case. It also never created the class signals, so `Enemy.Added` was nil and
`EnemyView:37` died at 0.000 s of the Startup phase, before `Replication.start`.

The facade now emits `describe` with fields in mask order, `Replication.signals(CLASS)`
at load time, `Added`, `Removed` and one `<Field>Changed` per field; the client
bootstrap requires every replicated facade from the IR before `start`, so the client's
known keys are the project's rather than a property of which files import which; an
unknown key is skipped instead of dropping the batch, names the classes the client
knows, and warns once per key. Two smaller ones fell out: the debug replica proxy
returned nil for signals (`rawget` on the replica fixed it), and `Replication` joined
the `Signal` closure, which the Lune target had to learn to rewrite.

**The settle rule could not be satisfied in the configuration it was tested in.** Two
throttled Studio windows reported `worst_frame_ms=31882` and `62092`; against a 0.1 s
hitch threshold the healthy streak reset forever. The rule was inline in a LocalScript,
so no test could reach it. It is now `studio/shared/ProbeSettle.luau` with the clock
injected: 0.5 s threshold, minimum measured from **(snapshot done)** rather than
script start, and the blocking criterion named every 10 s and sent to the server as a
new `Progress` message. After 60 s the server prints which criterion blocked a client,
once a minute, and keeps waiting — waiting forever for a client that never settles is
the product behaviour, not the bug.

**`build=release debug=true` was a stale `out/`, and the line could not have caught
it.** Both halves came from `Replication.isDebug()`, so the line documented the
mismatch instead of detecting it. `--mode` does win over `mint.config` (verified both
ways), and `out/` carried no record of which build wrote it. It does now:
`out/shared/MintBuildInfo.luau`, regenerated every build, compared against the runtime
flag, with `BUILD MISMATCH:` when they differ.

**The decisive test runs the generated `EnemyView` itself.** Every other test in that
file connects signals by hand, which is exactly why the offline suite was green while
Studio was not. The last case loads `out/client/client/EnemyView.luau` through the fake
tree, calls `EnemyView.__on_Startup_0()` **before** `Replication.start` — the order
`Mint.runPhases` uses — and requires it to survive and then see a batch. On the fixed
build it prints `watching 0 enemies`, then `enemy 1 has 100 hp` and `enemy 1 arrived`.
With the signals removed it raises `attempt to index nil with 'Connect'`, which is
session A's `EnemyView:37`.

**Every fix has a control that fails without it.** `check-replica-facade.sh` rebuilds
the example with the `describe` line removed, then with the signals removed, and
requires the specific assertion to fail each time — including the generated
`EnemyView` Startup failure, so the control reproduces the Studio symptom and not
just the synthetic probe. `check-probe-settle.sh` restores the
0.1 s threshold and the script-start clock and requires session A's frame trajectory
to fail — and the first version of that test *didn't*, because its frames were clean
and both thresholds tolerate clean frames; the trajectory is now two freezes plus
eight seconds of 60 fps with a 300 ms stall every second. Both controls are in
`check-all.sh`.

Gate: `check-all.sh` EXIT=0, 277 Rust (four new: facade `describe`, facade signals,
eager bootstrap, build stamp), 39 extension, the protocol and both new controls
firing, zero non-vendor diagnostics.

## Replication round 2 session A follow-up (2026-11-04)

Reproduced headlessly, then fixed, for the five open items from session A. The
reproduction is `examples/combat/studio/session.test.luau`: the real probes, the real
generated `out/`, two mock clients on a virtual clock, and a mock network that delivers
remotes one frame late. It is gated by `scripts/check-session.sh`, which also proves each
claim can fail (four controls). **Not yet run in Studio.**

**Root causes and fixes**

- **S40b / S42b, `removed=0 dangling=0`.** Two causes. (1) The probe opened its window at
  Collect, after the server had already destroyed the replicas, so it counted from after
  the events. The window now opens at Prepare. (2) In a debug build, per-replica
  `Destroyed` never fired: the DESTROY handler read the listeners with `rawget` on the
  write-guard proxy. Fixed with listeners keyed by the returned object (D090). Test P4d.
- **S43, `client_readonly=no-replica`.** No replica was on the client when S43 wrote, so
  the write never reached the guard. S43 creates its replica in a new `prepare` hook,
  clients wait for it before arming (30 s, then FAIL with the reason), and the verdict
  uses the desync delta over the check (D092). The raise is verified: it is refused in
  debug, the message says `read-only`, and the first frame outside `Replication.luau` is
  the probe line. The top frame is the guard's metamethod, which no traceback level
  avoids; the RESULT prints both.
- **BUILD MISMATCH.** The probes read `isDebug()` at script load, before the bootstrap
  sets it. The server read `false` with `Mint.started=false`. Both sides now read after
  startup and again before the first check, and a mismatch names its side (D091). After
  the fix both sides report `debug=true` and no mismatch line.
- **S46 units.** `mean_ms` and `worst_ms` are wall-clock milliseconds between Heartbeats,
  not CPU time per frame. The client now takes an idle baseline before the load starts,
  so the RESULT shows idle and loaded side by side. No per-apply timer was added, so
  per-apply time is not reported (stated, not hidden).

**Additional runtime fix found while reproducing.** `runtime/Replication.luau`'s batch
splitter read an UPDATE's mask from the id slot, so split UPDATEs were mis-sized and the
receiver walked past its batch (`bnot` on nil at `Replication.luau:946`). Fixed to read
`+2/+3`. Test P5b sweeps limit, object count and dirty fields, and fails 52 times on the
broken splitter (D093).

**Runtime additions.** `Replication.idOf(object)` lets the probe name the expected ids
before it destroys them.

**Gate.** `check-all.sh` EXIT=0: Rust, extension, runtime 596 checks (P4d and P5b new),
facade 37, the examples, the probe lint with zero non-vendor diagnostics under both
solvers, protocol and settle controls, and `check-session.sh`: baseline passes, and
controls A (window at Collect), B (rawset write), C (rawget on the debug proxy) and D
(splitter mask slot) each fail on the specific assertion. Toolchain is the sandbox
fallback, not the pinned versions (cargo 1.97.0 vs 1.99.1; lune 0.10.5 vs 0.11.1; Rojo
7.7.0 vs 7.7.1).

**Open.** The Studio run of Session A itself. Expected output is in
`docs/STUDIO_TODO.md` under "Session A follow-up". Lune's virtual clock makes every
frame 33.33 ms, so the Lune S46 numbers prove the plumbing, not performance.

## Replication round 2 session B follow-up (2026-11-04)

Session B is the release run on one client (Windows Studio, owner Bunnyis01). The owner's
result was 7 PASS, 3 FAIL (S39, S43, S46), 1 SKIP. This follow-up reproduces each failure
headlessly under Lune with `CLIENTS=1`, fixes the cause, and gates it. **Not yet run in
Studio.**

**Root causes and fixes**

- **S39 (release), `clients_fail=1`, no reason.** The client's own line read
  `readonly=LEAKED verdict=FAIL` with `client_count=3` and `distinct_seen=3`. The
  replication was correct. The release write changed the local value (`hp_after=999`),
  which the check counted as a leak, though D094 allows a local write in release. Two
  fixes: the release rule (a write that does not raise passes; the server's value is the
  criterion), and every FAIL now names its sub-criterion (D095). Negative control: the
  real probe with a forced client FAIL prints `reason=arrived observed=5 expected=5` and
  the tail on the server, and the gate fails.
- **S43 (release), `readonly=LEAKED`.** The same expectation as S39. S43 now asserts the
  owner's list: the write does not raise, the server's value is unchanged (`server_hp_before`
  and `server_hp_after` are both 100), the server logs no audit or error, and the client's
  local value is printed (999). A new S43b, which runs only in release, has the server
  change the field and checks that the client shows the server's value (93). The first
  S43b attempt read a fresh replica and tested nothing; the check now acts on the replica
  S43 wrote to.
- **S46, `server_ok=false`, wall-clock gate.** The gate was an absolute pass count and
  frame time. It is now loaded/idle: the server measures an idle window with the same
  Heartbeat method before the load, prints both side by side, and judges the loaded mean
  against idle (`RATIO_LIMIT = 3.0`). The window duration and passes are printed. The
  client prints nothing during the load. Negative control H makes the loaded window 10x
  the idle one and requires S46 to FAIL on `loaded_ratio=10`.
- **Replication flush benchmark reported 0 messages at 1000 objects.** Not a runtime drop.
  The bench replaced `remote.sent` in its loop, and the runtime's `players` table is
  weak-keyed, so an unreferenced fake player was collected and sends stopped. Four test
  sites in `replication.test.luau` passed an unreferenced `{}` as the player; each now
  holds it in a local. Those four sites did not fail, because they never checked that a
  send happened after the table was dropped; the bench is what showed it. The bench now
  counts messages from `FireClient` calls and values, not `remote.sent`.
- **Flush cost: per-player split rebuild.** `flush()` split the same ops once per player.
  The split is now computed once per flush and shared (P6 asserts the pieces are the same
  tables, and fails on the per-player version). Negative control: reverting the sharing
  fails P6.

**Measured (Lune, real `os.clock`, `tests/runtime/replication.test.luau` with `MINT_BENCH=1`)**

| objects | players | mean per flush | messages | values |
|---|---|---|---|---|
| 100 | 1 | 121–130 µs | 1 | 600 |
| 1000 | 1 | 1.63–1.76 ms | 4 | 6000 |
| 1000 | 4 | 1.68–1.69 ms (was ~3.1 ms before sharing) | 16 | 24000 |

Three runs each. The 4-player number before sharing was 3,099 µs in one run.
These are headless Lune numbers on this sandbox, not Studio numbers.

**What the Lune probe run does not measure:** S46's flush cost. The probe's `os.clock` is
the virtual clock, which does not advance inside one flush, so the S46 line reports
`flush_cost_clock=virtual_zero_see_bench` and its flush numbers read 0. Studio's `os.clock`
is real CPU time, so the owner's Studio run will report real flush cost.

**Client output budget (D096).** A release run's client output went from 65,336 lines to
124. `EnemyView` prints nothing per replica (its 61,001 `enemy N: X -> Y` lines were the
source). `ProbeLog` owns the budget and is Lune-tested with a negative control.

**Gates.** `scripts/check-session.sh` runs the baseline, controls A–H, and a release run
with S43, S43b and S46 checked against the release rules. Control E was rewritten twice:
a client-side forced PASS was not a valid control, because a client's own verdict is one
input, and the server's own state (the count) is what the judge reads. The control now
breaks the server's reading and requires S40 to FAIL. `scripts/check-replica-facade.sh`
control B depends on `EnemyView`'s `Startup` touching `Enemy`; the print was removed but
the access kept, so the control still reproduces the Session A `Startup` failure.
`scripts/check-all.sh` passes end to end on the final tree (EXIT=0).

**Known gaps, stated so they are not mistaken for passes**

- A client that lies about what it observed, while the server's state is correct, is not
  caught by the protocol. The server judges its own state and the clients' verdicts, not
  the clients' observations. This matches D094 (never trust client memory) but it means a
  client's `seen` count is evidence, not proof.
- S46's `RATIO_LIMIT = 3.0` is a judgement, not tuned on Studio data.
- S47 (rejoin) cannot be produced in a local Play session; the 520-object chunked snapshot
  is a stand-in, not a rejoin test. Recorded as a MANUAL line.
- The Studio run is not yet done for this follow-up.

### S47b: a client leaves mid-snapshot (this round)

- **Root cause (2 lines).** `awaitClients` waited for `expected` clients still in `order`, so a
  client that left before or during the wait lowered the count and the wait never ended.
  `Replication` also had no count of tracked players to check the drop against.
- **Fix.** `ProbeProtocol.expectLeave` and `hasLeft`; a declared departure counts toward the
  wait (D097). `Replication.stats()` adds `trackedPlayers`, `syncingPlayers` and
  `droppedWhileSyncing`. The client probe's leaver kicks itself with `LocalPlayer:Kick()`
  once 1 to 519 replicas are present. The server prepares 520 objects before any client
  joins (`Only=S47b` only).
- **Checks.** Runtime P7 (3 checks, negative control fails 3). Protocol S47b scenarios
  (positive ends the wait; negative stalls to the budget). Harness `ONLY=S47b CLIENTS=2`
  PASS with `left=true tracked=1 dropped_while_syncing=1`; `S47B_CONTROL=stay` gives PARTIAL
  `leaver-did-not-leave`. Real-path control: removing the wait fix gives WAITING 1/2 forever.
- **Harness fix found on the way.** The fake clients started before the server had prepared
  its world, and the snapshot was only 1 object at join. S47b's clients now start after the
  prep (3 s), and the leaver watches from start. This is a harness timing fix, not a
  product change.
- **Known gap.** A real Studio run of S47b is not yet done. In the harness the leave lands
  mid-snapshot at 49 of 520; in Studio that depends on frame timing and may report
  `leave-not-mid-snapshot`.
- **Not covered by S47b.** Server-initiated kicks, network timeouts, a same-player rejoin,
  and Ready spam during a leave. S47 is still a late-join stand-in, not a rejoin test.



## Round 3

### T0 — reconciliation complete
Remote main at 9343409 contains Round 1 R0–R8 and Round 2 P0–P8 (merged PR #3).
Recorded owner-reported S41/S44 and S48 results; see D098–D100. The first fresh-checkout gate failed: check-builtins-runtime runs the complete harness before combat is built, so its facade test cannot read generated files. Moved the build before that first invocation. The clean checkout failure is the negative control; rerunning `scripts/check-all.sh` passed, including debug/release probe harness and controls A–H. Toolchain is sandbox fallback: Rust 1.97.0, Lune 0.10.5, Rojo 7.7.0, luau-lsp 1.70.1 and Git-source Cargo vendor override, not the pinned owner toolchain.
The only tagged class named `Component` was a CLI fixture, now `TaggedEnemy`; plugin remains untouched (D098). Rechecked repo-visible examples and docs. `scripts/check-all.sh` passed with the documented fallback tools. Next: early T3 replication spike, then T1 System compiler.
### T1–T9
Not complete. T1: updated the existing MINT0601 cycle advice and added a code/line/column assertion; System support remains unimplemented. T7: drafted Windows instructions; native Windows and watch behavior remain unverified. T6: drafted `docs/REPLICATION_NEXT.md`; per-class rate and reporting remain unimplemented. T2–T5 and T8–T9 not implemented.

### Early T3 replication spike (not T3 completion)
In both debug and release, the real replication runtime sends the correct host-specific
bit when a component-like function invokes an instrumented host function, but a direct
assignment sends no update. `scripts/check-r3-component-spike.sh` removes the mark as a
negative control; it fails in both modes. This models emitted Luau; component syntax,
compiler rejection rules, reactive fields and multi-host use-site checks are not yet
implemented or tested. No name-keyed alternative has been proposed, so no performance
comparison is claimed. Next: T1 System compiler.

### T1 — started (not complete)
Added `Scheduler.registerStatic` (D102): shared connection and ranks, no instance
list, isolated errors; unit tests in both modes, dual-solver scheduler check and
negative control pass. Compiler lowering, dependency lifecycle, shutdown, static
reactivity and e2e remain. Next: design/implement System header and lowering without
changing ordinary class semantics.

### T3 — name reservation (partial)
`className Component` now reports MINT1301 at the declaration; the renamed tagged
fixture still passes. Removing the reservation makes the location test fail (negative
control). The mixin base and `@component` conflict diagnostic remain unimplemented.
Next: T1 System compiler and lifecycle.

### T1 — dependency graph building block (partial)
`ProjectIndex::dependency_layers` produces dependency-first parallel layers for a
selected side's System graph and rejects cycles with existing MINT0601. Unit fixture
covers independent peers, selected subsets and cycles; reversing the dependency
predicate fails it. Not wired to startup, codegen or build manifests. Next: select
Systems by side and integrate their dependency-aware lifecycle without weakening
existing phase semantics.

### T1 — yielding startup layers (partial)
`Mint.runSystemLayers` starts peers together, waits for each layer before the next,
reports failures and slow callbacks. Mock-clock Lune test covers a yielding dependency,
independent peer and error; skipping the wait fails its negative control. Existing
startup fixtures pass in debug/release and both solvers. This helper is not yet wired
into bootstrap; System parsing/lowering, shutdown and generated e2e remain next.

### T1 — shutdown layer runner (partial)
Added bounded reverse-layer shutdown, wall-clock deadline and per-handler error
isolation. Negative control reverses ordering and fails. The original fake scheduler
used `coroutine.running()` to identify callback waits, which also matched Lune's top
level and let the startup test yield before its assertions; replaced it with an
explicit in-job flag, then re-ran both positive and negative controls. Existing startup
debug/release and analyzer checks pass. `BindToClose`, configuration, System lowering
and integration are not implemented. Next: compiler System header and lowering.

### T3 — early component safety checks (partial)
MINT1302 rejects tagged-instance binding on a Component mixin; MINT1303 rejects
replicated fields there and suggests a host `requires func`. Both have code/line/column
fixtures and independent negative controls; reactive fields pass these checks but
advance only to the not-yet-implemented base error. `requires` parsing and replicated
required-field write checks are still missing. Next: T1 System compiler/lifecycle.

### T1 — early System diagnostics (partial)
MINT1401/1402 reject pooling and instance tags, MINT1403 rejects client/shared
Shutdown; code/line/column fixtures cover each, including ordinary-class controls.
Independent negative controls disable each check and fail. System lowering and
startup/shutdown wiring remain absent; this is not T1 acceptance. Next: integrate
System parsing, lowering and lifecycle into the build pipeline.

### Diagnostic location correction
Project declaration spans now come from declaration tokens, not the first text
match: a preceding comment naming `Component` no longer steals MINT1301's location.
Reinstating the old substring search makes the fixture fail. Next: complete T1
System lowering and connect the lifecycle helpers; T1–T9 remain open.

### Runtime control hardening
Shutdown negative controls now independently break ordering and both deadline guards;
the fake clock has a finite budget so the broken timeout cannot hang the test. Startup
and shutdown controls check their specific failure reason. Workspace Rust tests and
the Lune runtime test runner pass headlessly. Next: T1 compiler and lifecycle wiring;
T1–T9 are still incomplete.

### T1 — implicit self diagnostic (partial)
MINT1404 rejects unbound `self` in a System, while leaving unrelated `obj.self`
properties alone. Location fixture and a disabled-check negative control pass.
System compilation is still unsupported; next is its actual lowering and lifecycle
wiring. T1–T9 remain incomplete.

### Current resume point
T0 complete; T1 only foundational scheduler, graph layers, runtime lifecycle helpers
and diagnostics, not a working System compiler. T3 safety spike and early diagnostics
are partial; T2, T4–T5 and T8–T9 are not implemented; T6/T7 have draft documents
only. Next implement `extends System` lowering, connect graph layers and startup /
BindToClose in generated builds, add debug/release e2e and controls, then resume the
remaining milestones in plan order. No Round 3 Studio probes or game exist yet.

### System layer clock correction and resume
Startup warnings use wall time rather than CPU time (D103); negative control freezes
CPU time and fails when the old clock is restored. Lifecycle checks and the existing
startup suite pass headlessly. Next: actual System compiler lowering and generated
bootstrap wiring; T1–T9 remain open and no new Studio run is claimed.

### T1 — System graph indexing (partial)
After sandbox reset, restored offline tools and verified local HEAD equals the remote.
The project index now treats `System` as a built-in base, resolves System dependencies
and reports real MINT0601 cycles with locations. MINT1405 rejects subclassing Systems;
MINT1406 reserves their base name. Unit tests, clippy and three mutation controls pass.
Last finished: graph indexing and its safety diagnostics. Next: System code generation
and lifecycle integration. Open: System builds still intentionally fail rather than
emit an instance class; T1–T9 remain incomplete.

T1 resume: System-only cycle diagnostics now print the class-name path `A -> B -> A`
while ordinary cycles keep file paths; the real source fixture checks MINT0601 and
line/column. All 126 core library tests, core clippy and the cycle-format mutation
control pass. Last finished: cycle wording. Next: System code generation and lifecycle
integration. Open: System builds remain deliberately rejected; T1–T9 are incomplete.

T1 resume: MINT1407 now rejects direct cross-System references in `_init`, with
source location and lexical-shadowing control; `_ready` references remain valid.
127 core library tests, clippy, error-doc generation and a disabled-check mutation
control pass. Last finished: `_init` cross-System reference diagnostic. Next: System
code generation and lifecycle integration; open: indirect/yielding calls are not yet
checked, System builds remain rejected, T1–T9 and final gate are incomplete.

T1 resume: `MINT_SANDBOX_OFFLINE=1 bash scripts/check-all.sh` passed on the current
partial implementation (fallback tools and Git-source crate vendor override); this
is not Round 3 completion. Last finished: `_init` cross-System reference diagnostic
and full regression gate. Next: implement System module lowering, then integrate
`Mint.runSystemLayers` into the Startup phase and wire reverse shutdown from the
bootstrap, preserving ordinary phase concurrency. Open: Systems still cannot build;
replicated Systems, Component mixins, T1–T9 and Studio verification remain undone.

T1 implementation note: the existing body resolver already rewrites bare names in
`static_fields`/`static_methods` to `Class.member`; System private funcs need local
forward declarations and must not enter instance `private_methods` (which inserts
`self`). For phase wiring, keep ordinary Startup handlers concurrent and run each
System's `_ready` before its own Startup handlers. Last finished: full headless
regression gate on partial T1. Next: implement the guarded System-specific emitter.
Open: lifecycle bootstrap, singleton replication and Component mixins are not wired.

### T1 ordered sub-checklist (current run)
- [x] 1. Parser and class model for `extends System` (including implicit static semantics and instance-only diagnostics).
- [x] 2. Generate static members and run `_init` at module load; module-level signals, reactive writes, handlers, maid and benchmarks.
- [x] 3. Wire `_ready` and server `on Shutdown` into generated bootstrap, including phase semantics, ordering, error isolation and timeout; schedule static RunService handlers.
- [x] 4. Derive startup order from the import graph, print it with `mint build --verbose`, and store it in the build manifest.
- [x] 5. MINT0601 cycle path and location fixture (existing foundation; verify against completed integration).
- [x] 6. Compile fixtures with diagnostic code/line/column, analyzer-clean goldens in both solvers, Lune e2e debug and release with yielding order, shutdown and isolation.
- [x] 7. Document Systems in LANGUAGE.md and regenerate ERRORS.md.

Resume: T1 sub-step 1; last finished: foundational graph/diagnostic work. Next: complete
parser and class-model semantics. Open: System emission and lifecycle do not exist;
replicated singleton behavior is T2, not T1. Do not run the full gate until T1 accepts.

T1 resume: sub-step 1 finished: System identity and effective-static member accessors
preserve declared privacy/modifiers, reactive static syntax parses for Systems, and
MINT1408 rejects override with location (mutation control fails). System parser
fixtures passed. Next: sub-step 2, implement guarded System code generation; open:
no System module or lifecycle integration, and later acceptance tests remain.

T1 sub-step 2 in progress: added a deliberately **unwired** basic System emitter
with static field/method resolution, private-function forwards, `_init` placement,
line-preserving edits and byte source mapping. Targeted emitter fixture passes;
removing static-field resolution fails its negative control. Last finished: basic
emitter skeleton. Next: add imports/services, typed facade, signals, reactive writes
and guarded no-yield initialization before integrating it. Open: no production
System builds yet; lifecycle, generated bootstrap and e2e remain unimplemented.

T1 sub-step 2 continues: the isolated emitter now handles imports, services and a
typed public facade that excludes private members; `_init` runs in a coroutine and
rejects yields while propagating errors. `scripts/check-r3-system-emitter.sh` runs
the actual generated output in Lune and its removed-yield-guard control fails.
Last finished: basic facade/import/init behavior. Next: signals and reactive static
writes, then expand handler/maid/default support and integrate emission. Open: the
emitter is deliberately unwired, and its Lune test is not yet in check-all.

T1 sub-step 2 continues: generalized reactive-write instrumentation to an unshadowed
System receiver while preserving instance behavior, and added module-level signal
allocation and reactive local writes to the still-unwired emitter. The generated
Luau harness checks signal delivery and changed-only notifications; suppressing
notifications fails its control. Last finished: local static reactive/signal slice.
Next: cross-System writes, handler/maid/default support and build integration. Open:
System builds remain rejected; reentrancy, enum instrumentation, both build modes
and full lifecycle require additional work before sub-step 2 can be checked off.

T1 sub-step 2: isolated emitter now preserves lexical file locals and lowers default
arguments with the same optional-argument semantics as classes; it rejects bare
member captures in unrewritten local helpers (MINT0310 with line/column). Actual
emitted Luau and a mutated-default negative control pass. Last finished: locals and
defaults. Next: System handlers/maid, cross-System reactive writes, then integrate
the emitter. Open: emitter still unwired; no lifecycle or complete analyzer coverage.

T1 sub-step 2: isolated emitter connects non-phase signal/expression handlers through
a module-level maid and guards reentrant reactive callbacks, resetting the guard even
on error. Generated Lune fixture exercises the callback and errors; independent guard
and reset mutations fail. Last finished: signal-handler/maid emission slice. Next:
cross-System reactive writes and integration; open: maid shutdown cleanup and phase/
RunService handlers belong to sub-step 3, enum writes and analyzer checks remain,
and the emitter is still deliberately unwired.

T1 sub-step 2: imported System reactive metadata now reaches ordinary class codegen
and the isolated System emitter; both instrument visible named writes while respecting
parameter/file-local shadowing. Targeted class test and generated Lune cross-System
fixture pass, and removed notification controls fail. Last finished: cross-System
reactive write slice. Next: prevent shadowing of generated System receiver/private
forwards, support enum reactive writes, then wire the guarded emitter into builds.
Open: production System build remains disabled; lifecycle/maid cleanup, static event
registration, benchmark and both-solvers acceptance remain undone.

T1 sub-step 2: added resolver reserved-binding checks so System receiver names and
private function forwards cannot be shadowed by parameters or locals; diagnostics
retain exact locations. Targeted fixture and the disabled-check mutation pass/fail
as intended, and the emitter Lune harness still passes. Last finished: System binding
shadow safety. Next: validate reactive types and enum casts, then wire the emitter;
open: no production System build, lifecycle and analyzer acceptance remain.

T1 sub-step 2: isolated System emitter now checks reactive field types (MINT0721
with location) and casts enum old-values for typed signal delivery. Targeted fixture
passes and disabling validation fails its negative control; the Lune harness remains
green. Last finished: reactive type validation/enum casts. Next: fix className aliases
and connect the guarded emitter to project builds. Open: phase and scheduler wiring,
maid cleanup and complete analyzer/e2e coverage remain.

T1 sub-step 2: connected the guarded emitter to project builds. A real two-module
project with differing file/className builds and runs in debug and release, and
cross-write mutation controls fail in each. Imports, className aliases, static fields,
methods, `_init`, signals and reactive writes work in this subset. Last finished:
basic build integration. Next: finish sub-step 2 (benchmark, analyzer/diagnostic and
missing static semantics), then lifecycle. Open: `_ready`, phase handlers and maid
users deliberately error until shutdown wiring exists; full T1 is not accepted.

T1 sub-step 2: guarded System project passes both analyzer solvers in debug and
release, with known bundled SignalPlus diagnostics filtered and explicit privacy /
no-constructor negative checks. Added Lune and Studio-shaped static/System access
benchmark rows; Lune-only sample showed similar timings, not a Studio result. Last
finished: basic analyzer and benchmark coverage. Next: reject System new/Destroy
uses with MINT14xx locations and complete static member semantics. Open: maid and
phase handlers intentionally rejected until lifecycle integration; full T1 remains.

T1 sub-step 2: MINT1409 rejects named System `new`/`Destroy` declarations and
resolved dot, colon and literal-index accesses in bodies, initializers and file-local
Luau, including self-name references; lexical shadowing and dynamic keys are not
misidentified. Code/line/column tests pass; independently disabling declaration
and use checks fails. Last finished: instance-operation diagnostics. Next: finish
static emission safety and benchmark coverage, then lifecycle (sub-step 3). Open:
System phase/maid code is guarded; T1 acceptance and final full gate remain pending.

T1 sub-step 2: emitter produces a reserved internal maid-cleanup hook (not yet
connected to shutdown) and protects generated member names. System `match` now uses
visible-enum exhaustiveness with lexical shadowing; MINT0810 location fixture and
disabled-enum control pass/fail respectively. Lune tests check real cleanup with an
omitted-cleanup control. Last finished: emitter cleanup hook and enum-aware match.
Next: finish the remaining static emission safety checks, then tick sub-step 2 and
wire lifecycle in sub-step 3. Open: maid/phase builds remain guarded until wiring.

T1 sub-step 2 complete for static emission: guarded project builds cover public/private
static members, synchronous `_init`, module signals, reactive instrumentation, enum
match, source maps, imports/services, generated non-phase handlers/maid cleanup hook,
and benchmark rows. Targeted unit, Lune, debug/release project and both-solver checks
pass. Last finished: sub-step 2. Next: sub-step 3, integrate `_ready`/phase handlers,
static RunService registration and server shutdown/maid cleanup into bootstrap. Open:
handler/maid emitter output is still guarded until its lifecycle is connected; full
T1 acceptance and full gate are pending.

T1 sub-step 3 in progress: `Mint.runPhases` accepts optional System dependency
layers as one concurrent Startup participant, preserving ordinary Startup concurrency
and waiting before PostStartup. Targeted fake-clock Lune test proves Pre/Startup/Post
order, yielding peers/dependencies and isolated failure; omitting layers fails its
control. Existing layer/shutdown/static-scheduler harnesses pass; runtime Mint has no
analyzer diagnostics in either solver. Last finished: runtime phase integration.
Next: generate System lifecycle/phase and static scheduler registrations, then wire
graph layers and BindToClose in bootstrap. Open: no generated System lifecycle yet.

T1 sub-step 3: added generated server-only Shutdown phase metadata and positive,
finite `shutdownTimeout` config (default 25s); targeted schedule, side, config and
System diagnostic tests pass, with default-value mutation failing. Ordinary-class
server Shutdown is explicitly guarded until the new BindToClose path exists, so it
cannot silently register an unrun phase. Last finished: config/phase metadata. Next:
emit and wire System `_ready`/phase/static registrations and bootstrap shutdown.
Open: generated lifecycle remains guarded; T1 acceptance/gate not yet reached.

T1 sub-step 3: isolated System emitter now classifies phase/RunService handlers,
emits hidden per-phase hooks with private/public `_ready` before own Startup, and
exposes static-handler metadata; cleanup is attempted even after Shutdown errors.
Lune emitter lifecycle fixture and omitted-ready mutation pass/fail; debug/release
basic project still passes both solvers. Project builds deliberately reject these
hooks until bootstrap and scheduler wiring is ready. Last finished: isolated lifecycle
codegen. Next: connect graph layers, phases, scheduler and BindToClose in real builds;
add real integration and error-path cleanup tests. Open: hooks are not registered.

Resume point: T1 sub-step 3 (lifecycle bootstrap), sub-step 2 last completed.
Last finished: isolated lifecycle/static hook emission and Lune error-path cleanup
fixture (omitting cleanup fails control). Next: wire side-specific System graph
layers into generated bootstrap, register PreStartup/PostStartup and Scheduler
static handlers, connect server BindToClose with configured shared deadline, then
remove the project guard and add debug/release end-to-end tests. Open: indirect
graph dependencies must not violate startup ordering; client/shared maid cleanup
and ordinary-class Shutdown semantics need a deliberate safe treatment. No full
gate until all T1 acceptance is satisfied.

Resume point: T1 sub-step 3 (lifecycle bootstrap), sub-step 2 last completed.
Last finished: generated side-specific bootstrap System layers, Pre/Post phase
registration, static Scheduler registration and server BindToClose with configured
timeout; project graph layering now follows transitive imports through ordinary
classes. Debug/release generated bootstrap shape tests and indirect-dependency
mutation control pass/fail. These paths are not yet exercised end-to-end because
project lifecycle guards remain. Next: build real generated lifecycle fixtures,
fix failures and validate debug/release runtime/analyzers before lifting guards.
Open: bootstrap=false and client/shared maid safety, scheduler side metadata,
ordinary-class Shutdown; full T1 acceptance and gate remain pending.

Resume point: T1 sub-step 3 (lifecycle bootstrap); sub-step 2 last completed.
Last finished: server System lifecycle bootstrap enabled with generated graph,
phase hooks, static Scheduler, BindToClose and maid cleanup. Real generated
debug/release projects run in Lune (mock Roblox services/Signal/Maid), verify
initialization, yielding `_ready`, graph order, phases, scheduler, reverse shutdown
and disconnection; omitted-layer and omitted-registration controls fail. Generated
modules/bootstrap are analyzer-clean under both solvers except known vendor errors.
Systems needing lifecycle still require generated bootstrap; client/shared maid
remains guarded rather than silently leaking. Next: address client/shared cleanup,
ordinary-class Shutdown and bootstrap=false semantics, expand concurrency/side and
real-runtime integration checks, then finish sub-step 3. Full T1 gate is pending.

Resume point: T1 sub-step 3 lifecycle bootstrap; sub-step 2 last completed.
Last finished: server ordinary-class Shutdown is included in reverse import-graph
layers with System shutdown, and client/shared System maids are disconnected when
the generated client bootstrap script is destroyed. Bootstrap=false rejects
lifecycle/Shutdown rather than silently dropping hooks. Generated debug/release
server and client Lune tests cover phases, scheduler, ordinary+System reverse
shutdown, client destruction, signal disconnection and mutation controls; both
solver modes accept generated modules excluding known vendor diagnostics.
Next: check ordinary-only/bootstrap-disabled cases, real vendor runtime and
concurrency/error paths, and assess client destruction semantics in Studio before
considering sub-step 3 complete. Open: client Destroying delivery at disconnect
requires Studio verification; full T1 acceptance and gate remain pending.

Resume point: T1 sub-step 3 lifecycle bootstrap; sub-step 2 last completed.
Last finished: tested ordinary-only Shutdown bootstrap and explicit rejection of
bootstrap=false lifecycle; server generated lifecycle runs using the real bundled
SignalPlus/Trove as well as mocks, in debug/release. Client/server fixtures, both
solver modes, startup concurrency and reverse-shutdown timeout controls pass. Next:
check side-specific and graph/error cases, System handler parameter typing and
scheduling edge cases; address any gaps before closing lifecycle sub-step. Open:
client Destroying-on-disconnect requires Studio evidence, manual bootstrap currently
rejects lifecycle rather than wiring it; full T1 acceptance/gate remain pending.

Resume point: T1 sub-step 3 lifecycle bootstrap; sub-step 2 last completed.
Last finished: System handler parameters inherit signal and RunService event types;
omitting event inference fails its unit control. Generated debug/release fixtures
exercise bare scheduled Heartbeat alongside expression-style RunService.Heartbeat,
with real Trove and cleanup after Shutdown; both solvers and Lune controls pass.
Expression targets remain normal maid-backed connections, not static batches.
Next: verify shutdown edge cases, scheduling override and bootstrap-disabled
semantics; then finish lifecycle sub-step. Open: client Destroying-on-disconnect
needs Studio verification and manual bootstrap lifecycle remains unsupported.
Full T1 acceptance and gate remain pending.

Resume point: T1 sub-step 3 lifecycle bootstrap; sub-step 2 last completed.
Last finished: generated server integration now tests a System static Heartbeat
handler ordered after an ordinary instance handler using real scheduler ranks;
reversing emitted ranks fails the control. Debug/release, vendor-backed Lune
execution and both analyzer solvers pass. Next: cover exception/time-limit cases
through the real generated bootstrap, and decide how to support manual bootstrap
without dropping lifecycle handlers before closing sub-step 3. Open: client script
Destroying delivery needs Studio evidence; full T1 acceptance/gate remain pending.

Resume point: T1 sub-step 3 lifecycle bootstrap; sub-step 2 last completed.
Last finished: real generated server bootstrap now tests shutdown errors with
real bundled Trove/SignalPlus, proving warning isolation and maid cleanup, plus
a yielding dependent and short shared deadline proving prerequisites do not start
after timeout. Debug/release and both analyzer solvers pass. Next: address manual
bootstrap lifecycle support and remaining side/race cases; then close sub-step 3.
Open: generated client Destroying cleanup needs Studio verification; T1 acceptance
and full gate remain pending.

Resume point: T1 sub-step 3 lifecycle bootstrap; sub-step 2 last completed.
Last finished: bootstrap=false now generates side-specific idempotent
`MintLifecycle.load()` setup modules; callers load them before manual
`Mint.runPhases`, which uses registered dependency layers (D104). Server shutdown,
client cleanup, scheduler and graph ordering are exercised through real debug/release
manual and automatic builds; omitting manual layers fails control. Generated loader
and module code pass both solvers except known vendor diagnostics. Next: verify
manual loader failure/retry behavior and no-System/ordinary-only cases, add user
docs in prescribed documentation sub-step, and finish lifecycle sub-step. Open:
client Destroying delivery requires Studio confirmation; T1 full gate remains pending.

Resume point: T1 sub-step 3 lifecycle bootstrap; sub-step 2 last completed.
Last finished: manual lifecycle loader emits only for sides that need it, rejects
source-output collision, and reports failed/reentrant setup instead of falsely
succeeding on retry. Debug/release generated manual failure, idempotence and normal
server/client tests pass in Lune and both solver modes; ordinary-only collision test
passes. Next: complete lifecycle sub-step once remaining race/side review is done,
then graph startup reporting/manifest sub-step 4. Open: Studio must verify client
Destroying-on-disconnect; manual setup failure deliberately cannot be retried after
partial side effects. T1 acceptance and full gate remain pending.

Resume point: T1 sub-step 4 (graph startup reporting/manifest); sub-step 3 just
completed. Last finished: automatic and manual lifecycle integration, including
shared Systems on both sides, phase ordering, static scheduler, bounded reverse
shutdown, error isolation and maid cleanup. Debug/release Lune projects run with
real server vendor runtime, mocked client environment and both analyzer solvers;
focused lifecycle and mutation controls pass. Next: expose dependency layers in
`mint build --verbose` and manifest, then verify MINT0601 fixture in sub-step 5.
Open: client Destroying-on-disconnect requires Studio confirmation; full acceptance
fixtures/docs and T1 gate remain pending.

Resume point: T1 sub-step 5 (MINT0601 cycle fixture); sub-step 4 just completed.
Last finished: one dependency-layer computation feeds bootstrap, `mint build
--verbose` (including watch rebuilds) and `system_startup` in the existing version-1
build manifest. Debug/release graph fixture, indirect dependencies, verbose/quiet
output, old-manifest migration and reversed-layer control pass; lifecycle harness
continues to pass. Next: verify System cycle path and location against completed
build/bootstrap, then diagnostic/golden/e2e acceptance in sub-step 6. Open: Studio
client destruction needs confirmation; full T1 acceptance and gate remain pending.

Resume point: T1 sub-step 6 (diagnostic fixtures, analyzer goldens and Lune
end-to-end); sub-step 5 just completed. Last finished: real `mint build --verbose`
cycle fixture verifies MINT0601, `Alpha -> Beta -> Alpha`, Beta.mint:2:11 and
third-System/signal advice; deleting one edge compiles and reports dependency-first
layers. Next: complete diagnostic code/line/column fixtures, analyzer-clean
goldens in both solvers and end-to-end debug/release acceptance, including maps.
Open: client Destroying at disconnect requires Studio confirmation; full T1 gate
remains prohibited until all acceptance criteria, including docs, are met.

Resume point: T1 sub-step 6 diagnostics, goldens and e2e; sub-step 5 last completed.
Last finished: committed debug/release project goldens for server/client/shared
Systems, ordinary handlers and enum data, covering private `_ready`, signals,
reactive writes, expression/RunService/phase handlers, service and match. Both
Luau solvers accept emitted files apart from known vendor diagnostics; `mint map`
checks reactive, match and handler lines, and altered generated assignment fails
the golden comparison. Next: real build diagnostic fixtures for MINT1401–1409
with code/line/column and tracebacks, then finish T1 acceptance e2e. Open: Studio
client destruction is unverified; full T1 gate remains pending.

Resume point: T1 sub-step 6 diagnostics/goldens/e2e; sub-step 5 last completed.
Last finished: real project builds now assert MINT1401–1409 and MINT0721 codes,
source files, lines and columns; replacing MINT1408 with another code fails the
control. Debug/release generated System runtime tests verify a thrown method
traceback names module First and function Explode; source maps remain checked
by golden harness. Next: close remaining acceptance gaps, particularly real
project reactive cross-writes/side errors and full targeted fixture coverage,
then tick sub-step 6 and document sub-step 7. Open: client Destroying on actual
disconnect still requires Studio; full T1 gate remains pending.

Resume point: T1 sub-step 6 diagnostics/goldens/e2e; sub-step 5 last completed.
Last finished: added all T1-targeted scripts to the future full gate; moved the
environment-dependent Lune programs to `.fixture.luau` so the generic runtime test
runner cannot execute them without their generated projects. Standalone phase test
returns true for the generic runner. Targeted emitter/basic/phase/bootstrap checks
all pass after the move. Next: verify remaining acceptance and full diagnostic
coverage; then tick sub-step 6 and document sub-step 7. Open: client disconnect
Destroying requires Studio verification; the full gate has not been run.

Resume point: T1 sub-step 7 (LANGUAGE.md and regenerated ERRORS.md); sub-step 6
just completed. Last finished: real-build diagnostic fixtures now include cross-side
System access and client-only event rejection with precise code/line/column; T1
focused basic reactive cross-write, cycle, verbose/manifest, debug/release goldens,
both solvers, source maps, automatic/manual Lune lifecycle and mutation controls
all pass. Next: document System syntax, lifecycle/manual setup, side rules,
Shutdown bounds and diagnostics; regenerate ERRORS.md, then assess all T1 acceptance
before a single full gate. Open: client Destroying at disconnect and Studio timing
are explicitly unverified, not silently counted as Studio results.

Resume point: T1 acceptance targeted checks complete; sub-step 7 just completed.
Last finished: LANGUAGE documents System syntax, all-static semantics, startup,
side rules, explicit manual setup, static scheduler, bounded Shutdown, diagnostics,
reactive writes and unimplemented T2 replication; ERRORS regenerated and Studio
lifecycle recipe marked unrun. Targeted debug/release goldens/e2e, both solvers,
cycle, manifest, source maps, diagnostics and controls passed. Next: run the full
T1 gate once, fix any gate failures and rerun as needed; immediately begin T2 on
success. Open: client Destroying delivery and timing require Studio confirmation;
no owner Studio result is claimed.

Resume point: T2 Replicated Systems; T1 completed. Last finished: T1 full headless
gate passed after fixing one clippy type-complexity warning (initial gate stopped
at clippy; rerun passed all enabled checks). The fallback offline Rust/tool suite
was used. Next: read T2 singleton rules and replication runtime/IR/facade, write
a focused T2 implementation checklist, then implement fixed singleton ids and
snapshots before facade/readiness and two-client debug/release acceptance. Open:
T1 client Destroying-on-disconnect and real Studio timing remain unverified; T2
replicated singleton support is not implemented. No T2 full gate before acceptance.

### T2 focused checklist (in progress)
- [x] 1. Version replication IR and add collision-safe singleton metadata/reserved ids without changing ordinary class semantics.
- [x] 2. Runtime singleton registration, unique ids, singleton-first snapshots, pre-flush and multi-client race controls.
- [x] 3. Server System registration and static write instrumentation, including cross-class writes and debug auditing.
- [x] 4. Client singleton facade at require time, defaults, readiness/signals, debug read/write protection and MINT1209.
- [x] 5. Generated debug/release server + two-client/late-join e2e, both analyzer solvers, goldens, docs and mutation controls.

Resume point: T2 sub-step 1, T1 last completed. Next: inspect IR construction and
existing replication tests, then add IR v3 singleton metadata and stable reserved
id with focused tests. Open: runtime, server instrumentation and client facade are
not yet implemented; no T2 gate before all acceptance criteria.

Resume point: T2 sub-step 2 (singleton runtime and snapshots); sub-step 1 last
completed. Replication IR v3 now marks Systems with `singleton: true` and an
exact u64 `singletonId = 2^32 + classKey`; ordinary entries are false/no id.
Runtime advertises matching IR_VERSION=3. Unit tests pin both bounds, IR JSON,
ordinary distinction and an actual FNV collision rejected by MINT1213; changing
the reserved base fails its control. System replication emission remains guarded.
Next: add runtime singleton registration and enforce ordinary id bound, then
implement singleton-first join snapshots with pre-flush/multi-client controls.
Open: runtime, server instrumentation and client facade are incomplete; no T2 gate.

Resume point: T2 sub-step 2 in progress; sub-step 1 last completed. Added runtime
`registerSingleton(classKey, object)` with fixed reserved id, idempotence, collision
and unregister guards, normal instance id bound, and reset support. Targeted Lune
runtime suite passes 630 checks in debug/release, including registration controls.
Next: implement singleton-first snapshots and per-player duplicate suppression;
pre-flush singleton Create must not globally clear isNew when one player snapshots,
and broadcast Create must not duplicate a snapshot or overtake a pending singleton
chunk. Add two-client/chunk/pre-flush race controls before ticking sub-step 2.
Open: snapshot behavior, server instrumentation and client facade are incomplete;
no T2 full gate until milestone acceptance.

Resume point: T2 sub-step 2 still in progress; sub-step 1 last completed. Added
singleton-first snapshot queues, heartbeat chunk advancement (previously only the
first chunk was sent), singleton pre-flush Create-to-Update conversion per synced
player, deferral for pending singleton chunks, and idempotent Ready even with no
instance id 1. Targeted Lune suite passes 660 checks, including two-player,
chunk=1 pre-flush/intervening-write tests in debug and release. Next: add actual
client-runtime late-join/apply and mutation controls for these snapshot changes,
check both Luau analyzers and assess fast-path/performance; then tick sub-step 2.
Open: server instrumentation and client facade remain incomplete. Do not run full
gate before all T2 acceptance criteria.

Resume point: T2 sub-step 2 verification in progress; sub-step 1 last complete.
Actual independent debug/release client runtimes now apply pre-flush snapshots,
updates and late joins (682 runtime checks), with isolated negative mutations for
singleton ordering, pre-flush update, id, heartbeat chunks and duplicate Ready.
Restored shared split fast path when no singleton Create is queued; benchmark
samples are noisy sandbox timings, not Studio measurements. Standalone both-solver
analysis found and fixed nullable shared-batch typing; standalone lacks a Roblox
sourcemap, so module require diagnostics are expected. Next: run mapped runtime
analysis in a built project and retain targeted mutation script, then tick sub-step
2; begin server System registration/static write instrumentation (sub-step 3).
Open: facade and compiler integration incomplete; no T2 gate before acceptance.
Toolchain restored via offline bootstrap, Lune 0.10.5/Rojo 7.7.0 fallback and
luau-lsp 1.70.1 source build; cargo target /tmp/mint-target, jobs=1.

T2 sub-step 2 completed: mapped combat Replication runtime analyzed clean with
both Luau solvers, independent client and late-join tests pass in both modes,
mutation controls detect id/order/pre-flush/Ready/chunk regressions, and shared
batch fast path remains for ordinary steady-state updates. Starting sub-step 3:
server System registration and lexically scoped static write instrumentation.

Resume point: T2 sub-step 4 (client singleton facade); sub-step 3 last complete.
Generated server Systems describe/register before _init and instrument scalar,
indexed table and mutating-call writes, including writes from ordinary classes
and other Systems, lexical shadow controls, reactive combination, explicit
replicate(items), and debug alias auditing. Debug/release actual generated server
+ actual runtime/client tests pass (696 checks); own/cross/explicit/System marker
mutations fail; generated Roblox server modules analyze in both solvers excluding
known SignalPlus diagnostics. Targeted core System/replication tests pass.
Next: implement eager singleton facade/spec/signals/readiness/defaults/debug proxy,
Startup-before-runtime tests, and client direct-write MINT1209. Open: generic
instance facade is still emitted for singleton; T2 acceptance and full gate pending.

Resume point: T2 sub-step 5 (full generated two-client/late-join e2e, goldens,
docs and acceptance); sub-step 4 last complete. Singleton facade eagerly
describes, allocates per-field signals/readiness at require and uses literal/enum
defaults, snapshot-complete readiness and a debug caller-line proxy/release local
write policy. Generated Hud Startup connects before actual Replication.start;
corrected bootstrap to start replication after phases and initialize debug before
registry. Debug/release generated startup and real-bootstrap ordering controls,
server/client runtime controls, both-solver mapped analyzers, default/reserved
names, and MINT1209 real-build line/column tests pass; a MINT1209 mutation fails.
Added debug auditor baseline on late setDebug and pre-registration debug setup.
T1 lifecycle regression harness passes. Next: connect generated server + two
independent generated client facades/Huds in one Lune transport (including late
join, signal order, debug/release), generate/check goldens and maps, document T2
and add targeted scripts to gate. No full gate until all T2 acceptance is met.

Resume point: T2 sub-step 5 acceptance passed; full T2 gate is next. The generated
server and two independent generated client facades/Huds communicate over one
Lune transport in debug/release; client B joins late and receives current state,
each receives one Create, and ready/Changed ordering is asserted. Unchanged
pre-flush Create-to-Update no longer spuriously fires scalar Changed. Both e2e
cross-write and redundant-Changed mutations fail. Checked-in debug/release
server/client/facade goldens and source maps pass, mapped analyzer covers both
solvers (known vendor diagnostics only), Startup-before-start real generated
bootstrap mutation fails, and debug/release facade/server controls pass. T2 docs,
D105 and unrun Studio recipe added; ERRORS regenerated; singleton scripts are in
check-all. Next: run the single T2 full gate with MINT_SANDBOX_OFFLINE=1, fix any
failures and rerun, then mark T2 complete and immediately start T3. Open: actual
Studio network timing and disconnect behavior remain unverified.

Resume point: T3 Components and `use`; T2 complete. T2 full offline headless gate
`MINT_SANDBOX_OFFLINE=1 bash scripts/check-all.sh` exited 0 after all milestone
acceptance tests, including debug/release generated two-client Lune e2e, late join,
both analyzers, goldens, source maps and mutation controls. Next: read only the T3
plan section and dependent decisions, write a focused T3 checklist, then implement
component parser/model before runtime/codegen. Open: T1 client-disconnect cleanup
and T2 real Studio network/timing probes remain unverified; no T3 full gate before
T3 acceptance.

### T3 focused checklist (in progress)
- [x] 1. Parse/model `use` (names and paths) and `requires var/func`, preserving declaration spans and line mapping; distinguish Component mixins from tagged binding.
- [x] 2. Resolve component graph (depth/cycles), host/parent/component collisions and typed requirements; reject construction, replication and writes to host-replicated requirements per D099.
- [x] 3. Component module emitter with scoped defaults, private mangling, reactive/signals, hooks and own source maps.
- [x] 4. `Mint.use` runtime flattening and host constructor/scheduler/lifecycle integration, ordered hooks and intersection types.
- [x] 5. Debug/release Lune e2e, mapped tracebacks, both analyzers and goldens; diagnostic fixtures, mutation controls, docs.

Resume point: T3 sub-step 1; T2 completed with full gate. Last finished: read T3
section 5.1 and D098/D099. Next: inspect header/skeleton/schema parser and build
focused parser/model with targeted tests. Open: Component implementation absent,
T1/T2 Studio probes unrun; no T3 full gate before acceptance.

Resume point: T3 sub-step 2 (component graph and use-site validation); sub-step 1
last complete. Header parser records ordered component name/relative-path uses
with source line/column; Component requirements preserve typed var/function
signatures and exact source ranges without becoming own fields or methods.
Malformed declarations and serialization controls pass; path and requirement-type
mutations fail. This is parsing/model only: no component graph resolution or
emission exists yet, and `requires` context validation belongs to sub-step 2.
Next: resolve name/path use edges and depth/cycles, validate typed requirements,
collisions, construction and host-replicated writes under D099. No T3 full gate
until its acceptance criteria are met.

Resume point: T3 sub-step 2 is IN PROGRESS (last complete sub-step 1).
The ordered name/path Component use graph now resolves visible Component targets,
rejects wrong targets, non-component requirements, subclassing mixins, cycles
and nesting beyond depth two with source locations. Targeted graph tests pass;
a depth mutation fails. Components and hosts using them are deliberately blocked
from codegen until emission is implemented. Diagnostics generated in ERRORS.md.
NEXT: complete sub-step 2: check requirement types and collisions (including
nested components), direct Component construction, and D099 writes to required
host-replicated fields, with targeted tests/negative controls; then implement
Component module lowering, runtime composition and lifecycle in checklist order.
Open problem: no runtime Component emitter or type merging yet; no T3 gate run.

Resume point: T3 sub-step 2 remains IN PROGRESS; last fully complete is sub-step
1. Graph checks and direct Component.new/Destroy checks inside method bodies now
have targeted tests (including lexical-shadowing control). NEXT: cover direct
construction in initializer/passthrough contexts, typed requirements, public
collisions and D099 host-replicated required-field writes; then implement module
emission, runtime composition, lifecycle and type intersections. Component and
host codegen remains deliberately blocked until implemented. T3 acceptance and
full gate have not been run; Studio timing/disconnect remains unverified.

### T2 acceptance clarification
The explicit T2 acceptance criterion (Lune server plus two clients green) is
met: debug/release generated end-to-end, late join, signal order, Startup timing,
and the full headless gate passed. Real Roblox Studio network delivery/timing
has not been verified and is not claimed as covered by the headless acceptance.
Per owner instruction, all Studio sessions wait until Round 3 is finished.

Resume point: T3 sub-step 2 in progress; sub-step 1 last complete. Name/path
graph, depth/cycles, member collisions and exact typed requirements across host,
parent and nested/sibling components are checked at use sites, and direct
construction is rejected in methods and initializers. Targeted tests and a
requirement mutation control pass. NEXT: finish D099 replicated-required-field
write validation, passthrough construction and negative controls; then proceed
to the emitter/runtime integration, types, tests and T3 acceptance. No T3 gate.
Toolchain: offline Rust restored to /tmp/mint-rust/prefix, cargo target
/tmp/mint-target. T2's explicit Lune acceptance is met; Studio is deferred.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
D099 use-site checks now reject direct and bare writes to required replicated
fields, with read-only positive control and failing mutation; collision and
typed requirement tests passed. NEXT: extend D099 tests to in-place/table writes
and nested requirements; validate passthrough construction and finish remaining
sub-step 2 cases, then component emitter and runtime. No T3 gate before full
acceptance. Offline Rust /tmp/mint-rust/prefix, cargo target /tmp/mint-target.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
D099 coverage now includes nested component table mutations and bare/indexed/
self writes with reads allowed. Direct construction in passthrough, field
initializer and methods is rejected; targeted tests pass. NEXT: finish
sub-step 2 remaining edge cases and move to Component emitter/runtime, using
existing Mint.class, Object lifecycle and constructor hooks; the codegen guard
remains in place until those are sound. No T3 acceptance or full gate yet.

Resume point: T3 sub-step 2 not yet complete (last complete sub-step 1);
reordered the upstream runtime descriptor primitives ahead of emitter integration.
`Mint.use` now flattens nested descriptor methods, applies module-scoped per-object
field closures, and exposes ordered init/ready and reverse destroy helpers. A
standalone Lune harness passes and its reverse-destroy mutation fails. These
helpers are NOT wired into emitted hosts yet. NEXT: complete remaining validation
edge cases, build a real source-mapped Component descriptor emitter, import it
through the project graph, wire constructors/lifecycle and types, then full T3
acceptance. T3 full gate not run. Tool restoration is running in background;
Lune 0.10.5 mirror verified, Rust /tmp/mint-rust/prefix.

Resume point: T3 sub-step 2 is still in progress (last complete sub-step 1);
component runtime and descriptor emitter have been started ahead of final
validation as internal dependencies. Standalone emitter rewrites methods and
required members, preserves source maps, emits scoped defaults/signals and
mangles private fields; targeted test passes and mangling mutation fails. It is
NOT connected to build, deliberately rejects reactive/handlers/static and has
not yet implemented imports, nested descriptors, defaults and type exports.
NEXT: finish emitter support and actual host/build integration, then complete
validation, analyzer/e2e/traceback acceptance. Do not remove build guard until
all supported forms are safe; no T3 full gate yet. Toolchain restored via setup.

Resume point: T3 sub-step 2 in progress, last completed sub-step 1; emitter and
runtime primitives are underway upstream. Fixed project import discovery so
composed members/requirements are not mistaken for same-named project classes,
with targeted regression test. Incremental descriptor emitter now handles
require imports, services and default-argument lowering; it remains disconnected
from build and does not yet support reactive fields, handlers, exported types,
nested imports, or private-field references inside default expressions. NEXT:
finish these safely, wire descriptors into host constructor/lifecycle, then T3
end-to-end acceptance. Do not run full gate or lift build guard prematurely.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
D099 now catches string-indexed and computed `self` writes (including nested
table mutators), while named reads remain valid; targeted regression and
computed-write mutation control pass. D107 records the conservative computed
write rule. Standalone descriptor emitter now mangles private fields in body,
literal indices, initializer and parameter-default expressions; tests pass.
NEXT: audit alias mutations, finish reactive/handler support and exports, wire
component modules and host lifecycle into build, then T3 acceptance. The build
guard still prevents incomplete component output; no T3 full gate has run.

Resume point: T3 sub-step 2 remains in progress (last complete sub-step 1);
source-mapped standalone descriptor emitter now instruments reactive fields and
allocates their signals; focused test passes and a removed-instrumentation
mutation fails. Private reads in default expressions and literal indices are
mangled. This emitter is not wired to build and must not be treated as T3
acceptance. NEXT: add Component handlers, type exports and nested descriptor
imports, audit D099 alias writes, wire runtime/host lifecycle and source maps,
then run targeted e2e and analyzers before any full T3 gate.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
Standalone Component descriptors now emit signal/event handler connection code;
Mint.componentReady connects in component order before each ready hook. Targeted
Rust and Lune tests pass (reverse-destroy control still fails). Scheduled and
phase handlers, lifecycle wiring, inheritance, type exports and build imports
remain incomplete; emitter remains behind the build guard. NEXT: implement
scheduled handler integration and full host/build wiring; audit D099 alias
writes, then debug/release e2e and analyzers. No T3 gate before acceptance.

Resume point: T3 sub-step 2 still in progress; sub-step 1 last complete.
Targeted `cargo test -p mint-core component_` and core-only clippy now pass;
clippy issues in the new incremental emitter and dynamic-write scanner were
fixed. NEXT: scheduled handlers, descriptor type exports, nested/host imports
and constructor/lifecycle integration, D099 alias safety, e2e and analyzers.
The generated-build guard remains until complete; no T3 full gate yet.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
Standalone descriptor emitter now exports a public structural type with fields,
signals and method signatures, excludes private members, and supports imported
type aliases. Targeted test and core clippy pass; deleting signal types fails
the mutation control. Host type intersection and actual analyzer validation are
not yet wired. NEXT: scheduler handlers, nested component module imports, build
return path and host constructors/lifecycle, D099 alias audit, then T3 e2e.
No T3 full gate until milestone acceptance.

Resume point: T3 sub-step 2 still in progress; sub-step 1 last complete.
Standalone emitter accepts ordered nested descriptor imports, includes nested
types in its exported intersection and resolves direct child public members.
Targeted descriptor tests and core clippy pass. An initial new test assertion
wrongly assumed the type contained no methods; corrected it and reran green.
NEXT: build wiring for nested descriptors and concrete hosts, scheduler/phase
handlers, lifecycle integration, D099 alias audit and T3 e2e/analyzer checks.
No T3 full gate and no removal of the host build guard until safe.

Resume point: T3 sub-step 2 still in progress; sub-step 1 last complete.
Component source modules are now emitted through the real build (including
ordered nested require paths and maps), while concrete host `use` remains
explicitly guarded until constructor/lifecycle integration. Generated Inner and
Outer descriptors build debug/release, run with real Mint.use in Lune, preserve
separate instance state/reactive signal order, and map to original source;
reactive mutation fails. Core clippy passes. NEXT: wire hosts and type
intersections, scheduled/phase handlers and inherited composition; audit D099
alias safety, then full T3 acceptance. No full T3 gate yet.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
For upcoming host wiring, builds now compute flattened component schemas and
include Mint runtime for `use` hosts; descriptors expose signal names and the
new `Mint.componentSignals` puts their signals on Object's cleanup list.
Generated debug/release descriptor Lune tests, mutation control and core clippy
pass. NEXT: connect host resolver/type intersection/constructor and lifecycle,
implement scheduler/phase support and inherited composition, audit D099 alias
writes, then full T3 acceptance. Host build guard remains; no full gate yet.

Resume point: T3 sub-step 2 in progress; sub-step 1 last complete. Host
lowering now collects flattened Component fields/signals/methods and reactive
metadata for lexical rewrite and instrumentation, emits ordered descriptor
requires and intersection type text. The host guard still prevents this path
from being used until constructor/lifecycle and cleanup wiring are tested.
Core clippy, existing System regression and generated descriptor tests pass.
NEXT: connect host Mint.use, field/signal cleanup, init/ready/destroy hooks,
then scheduled handlers/inheritance and D099 alias safety; run T3 acceptance
before full gate.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
Plain non-inherited, non-pooled host construction now emits Mint.use, nested
field and signal initialization/cleanup, component-first init/ready and
host-first reverse destroy; host reactive writes are instrumented and types
intersect. Real compiler-generated Host + nested Components pass debug/release
Lune lifecycle, signal and source-map tests; lifecycle and reactive mutations
fail. Corrected a generated Luau ambiguous-syntax semicolon exposed by Lune.
NEXT: remove the *temporary* guard for parent/pooled hosts by implementing and
testing those lifecycle paths; add scheduled/phase handlers, D099 alias audit,
Roblox build/analyzers and T3 acceptance. No full T3 gate yet.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
Inherited composition (child inherits parent's components) and pooled reuse now
run against actual debug/release generated modules in Lune: field reset, fresh
signals, cleanup and lifecycle ordering pass; core clippy and mutations pass.
Component callbacks capture pool generation. A temporary guard still rejects a
subclass that also declares its own `use`: parent host-destroy versus child and
parent component-destroy ordering needs correct coordinated chaining, not a
silent order change. NEXT: implement that chain and remove the guard; add
scheduler/phase handlers and D099 alias audit, analyzer/e2e acceptance, then
full T3 gate. T3 remains incomplete.

Resume point: T3 sub-step 2 still in progress; sub-step 1 last complete.
Removed the temporary subclass-with-own-use guard: coordinated destruction now
runs host hooks first, then descendant-to-ancestor component hooks in reverse
order. Actual generated Hero -> Knight with nested Outer/Inner plus Knight's
Armor passes debug/release lifecycle, cleanup and pooled reuse tests; deleting
inherited component destruction fails a new mutation. Core clippy passes.
NEXT: audit explicit super destruction and multi-level inheritance, implement
scheduler/phase handlers and D099 alias safety, then Roblox analyzer/e2e T3
acceptance. No full T3 gate yet.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
Added actual generated subclass override with explicit `super._destroy()` to the
debug/release Lune host fixture; host and descendant/ancestor component hooks
fire exactly once in the required order. Existing reactive, lifecycle and
inherited-cleanup mutations still fail. NEXT: component RunService/phase
handler scheduling, D099 alias safety and multi-level inheritance audit, then
Roblox analyzer/e2e T3 acceptance. No full T3 gate yet.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
Started the upstream RunService integration: runtime can combine component
callbacks in use order followed by the host callback into one Scheduler batch
per host/event and join instances once. Lune primitive tests pass; both reverse
destroy and scheduler-order mutations fail. This is not yet emitted or wired
into the project schedule graph. NEXT: build a composition-aware host schedule
graph, emit/attach scheduler callbacks, handle phase events, audit D099 aliases
and run T3 e2e/analyzers before its full gate.

Resume point: T3 sub-step 2 remains in progress; sub-step 1 last complete.
The project scheduler now groups component handler constraints under the concrete
host identity, merges before/after edges and rejects conflicting explicit
priorities (D108). Targeted schedule tests pass and a removed-edge mutation
fails. Component RunService emitter/host wiring is still guarded/incomplete.
NEXT: emit scheduled descriptor callbacks, connect one combined Scheduler batch
per host/event and join/remove, cover real generated host behavior, then phase
handlers, D099 alias safety, Roblox analyzers and T3 acceptance before full gate.

Resume point: T3 sub-step 2 still in progress; sub-step 1 last complete.
RunService handlers now emit in component descriptors and are combined with host
handlers into one actual Scheduler batch per host/event. Real generated nested
components + host, inherited child and pooled reuse pass debug/release Heartbeat
ordering, join/removal and lifecycle tests; scheduler-join mutation fails, as do
prior controls. Composition-aware rank tests and core clippy pass. Component
phase handlers remain guarded, D099 alias safety and both Roblox analyzers remain
open. NEXT: implement phase handling, audit aliases and multilevel/super cases,
run T3 acceptance then full gate.

Resume point: T3 sub-step 2 in progress; sub-step 1 last complete. Phase
handler implementation is experimental and NOT accepted: descriptors emit
module-level phase functions; host registration combines component then host
callbacks, and the runtime primitive passes. Build lifecycle selection has only
preliminary changes and currently checks any phase rather than specifically
Shutdown; refine it. NEXT: add real generated phase debug/release tests (including
manual lifecycle, ordering, static-context diagnostics and mutation controls),
fix lifecycle selection and inheritance semantics, then D099 alias safety,
analyzers and T3 acceptance before the milestone full gate. Existing targeted
component runtime/descriptor tests, schedule tests and core clippy passed.

Resume point: T3 sub-step 2 in progress; sub-step 1 last complete. Generated
nested Component and host PreStartup callbacks execute in order in debug and
release, with a failing registration mutation. Lifecycle selection now checks
actual component Shutdown rather than any phase, and excludes component modules
from shutdown graph. Core clippy and targeted descriptor tests pass. NEXT: add
real generated server Shutdown/manual lifecycle integration and negative static
context tests; audit inherited phase and multi-level cases, D099 aliases, both
analyzers and T3 acceptance before full gate.

Resume point: T3 sub-step 2 in progress; sub-step 1 last complete. Real
generated server manual lifecycle now executes component then host Shutdown in
debug/release and detects a removed shutdown lookup mutation. Static phase
instance access correctly fails MINT0313. Targeted descriptor/runtime harnesses
and core test clippy pass. NEXT: audit/fix multilevel inherited scheduling and
phase cases, D099 aliases, both analyzers and T3 acceptance before full gate.

Resume point: T3 sub-step 2 still in progress; sub-step 1 last complete. D099
alias audit added MINT1309 conservative self/table escape guard (D109); direct
scalar reads still pass, tested self and table aliases fail, and deleting guard
is detected. This is intentionally simplified and recorded below. NEXT: audit
multilevel inherited scheduler/phase behavior, analyzers and component traceback
acceptance; run T3 full gate only once all criteria met.

Resume point: T3 sub-step 2 still in progress; sub-step 1 last complete.
Real Roblox-generated nested/plain/inherited/pooled component fixtures pass both
luau-lsp solvers in debug/release with Rojo sourcemap, filtering only existing
SignalPlus vendor diagnostics. Fixed Mint runtime typing and duplicate destroy
function lint. Actual component traceback identifies generated Inner.luau and
its generated error location maps back to Inner.mint line 12. Targeted runtime,
descriptor, mutation tests and core test clippy pass. A third inheritance level
is already rejected MINT0201 by existing language rules. NEXT: finish T3
acceptance checklist (include generated traceback-map control and documentation),
run full milestone gate only after criteria met, and immediately start T4.

Resume point: T3 sub-step 2 in progress; sub-step 1 last complete. Static
component tags now merge onto hosts (including nested components) and survive
inheritance safely; generated debug/release tests and tag-deletion control pass
along with both analyzers. Unsupported dynamic/tracked component tags are now
rejected rather than silently ignored (D110); static/ready fields and static
methods remain explicitly guarded. Component checks added to check-all, not yet
run as T3 acceptance remains incomplete. NEXT: add goldens and arena replicated
host/function example; check guarded forms and inheritance/phase behavior, then
close T3 checklist and full gate before starting T4.

Resume point: T3 sub-step 2 in progress; sub-step 1 last complete. Generated
debug/release component host/descriptor goldens are now compared in the targeted
harness. Added examples/arena: replicated Enemy hp is read by Health and written
through host SetHp; generated debug/release runtime tests verify the real host
mark, unchanged value, cleanup, and removed-mark/direct-write controls. Added
arena check to check-all. NEXT: verify remaining T3 acceptance, in particular
guarded forms/inherited phases and map control, then run full milestone gate and
immediately begin T4. No full T3 gate has run yet.

Resume point: T3 targeted acceptance is met for the supported implementation,
with the explicitly recorded D109/D110 simplifications below. Both analyzer
solvers, real generated debug/release e2e, mapped component traceback, goldens,
negative controls, arena replicated host and guarded unsupported forms pass;
traceback map wrong-line mutation was detected. T3 full gate has NOT run yet.
NEXT: run full offline scripts/check-all.sh, fix any regression and rerun; once
green, mark T3 complete and immediately start T4 (read only its plan section).

T3 COMPLETE: full offline scripts/check-all.sh passed after all supported
targeted acceptance, including component goldens, debug/release e2e, both
analyzers, mapped traceback, arena replication and negative controls. First
gate failed stale generated errors reference; updated the catalog and
regenerated. Second failed because fixture-only scripts matched the standalone
test glob; renamed them .fixture and updated targeted scripts. Third gate passed.
Resume point: T4 next; last completed T3 full gate. NEXT: read T4 and its
dependent decision, plan substeps and implement; no T4 full gate until T4
acceptance. Deferred/simplified list remains below; Studio only after T9.

### T4 focused checklist (complete)
- [x] 1. Parse/model `has`, `delegates`, interfaces and `implements` with source sites.
- [x] 2. Resolve owned initializers and signatures; validate collisions/types and interface conformance including inheritance/components.
- [x] 3. Emit owned fields, typed forwarding, destruction ordering, interface types, runtime is/cast and inherited markers.
- [x] 4. Diagnostic fixtures, debug/release goldens and e2e; then full gate.

Resume point: T4 sub-step 1 in progress; T3 full gate complete. `implements`
header references now parse into schema with accurate spans, malformed lists
fail, and ordinary `implements =` stays contextual. A temporary MINT0101 guard
prevents builds silently ignoring interface contracts. Parser test and core test
clippy pass. NEXT: parse `has`/delegates and interface module declarations,
replace guard with conformance validation, then integrate emit/runtime.

Resume point: T4 sub-step 1 in progress; T3 full gate complete. `has name :=
expression delegates A, B` and no-delegate form now parse into owned-field schema
and ordinary field metadata with line/column; balanced nested expressions and
contextual `delegates` member access are tested. Duplicate/malformed declarations
fail, and deleting duplicate check is caught. Builds still reject owned fields
with a temporary MINT0101 guard so ownership is never silently lost. Core test
clippy passes. NEXT: parse interface module declarations; then resolve owned
initializer/delegate type signatures and interface conformance, replace guards,
emit destroy/delegation/is/cast, test T4 acceptance before full gate.

Resume point: T4 sub-step 1 has a standalone interface parser and owned/header
models; T3 full gate complete. `interface Name` files parse typed function/signal
signatures with spans and reject fields, bodies, duplicate members, missing end,
invalid types and defaults. The project loader validates then deliberately
rejects interface modules until codegen/conformance is wired; `has` and
`implements` remain guarded too. Targeted parser tests and core test clippy pass.
NEXT: add interface schemas to the project index, resolve and validate contracts
against own/parent/component members, then codegen/runtime; independently resolve
owned delegate signatures and lifecycle. Do not run full gate until T4 acceptance.

Resume point: T4 sub-step 1 ongoing, T3 full gate complete. Interface file parser
is now also tested through `parse_file`; project index explicitly rejects valid
interface modules until wiring is ready. Duplicate interface member mutation was
detected. NEXT: integrate interface schemas into index and implement contract
validation for host/parent/composed members, then interface emission/runtime;
owned `has` models remain guarded pending signature resolution/cleanup.

Resume point: T4 sub-step 1 substantially parsed, sub-step 2 started; T3 full
gate complete. Interfaces are now represented in the project index with their
typed method/signal schemas and name sites. Parser/index tests and core test
clippy pass. Build still deliberately refuses interface emission, and the
`implements` and `has` guards remain; no contract can be silently ignored.
NEXT: implement side-aware interface conformance against own/parent/component
members and dependency edges, with diagnostics/mutations; then emit interface
modules and host type/runtime markers, and implement owned delegation/cleanup.

Resume point: T4 sub-step 2 in progress; T3 gate complete. Interface references
now resolve in the project index and validate public own/parent/component method
and signal signatures, normalized types and return types, with dependency edges
and MINT1313/1314 source locations and catalog entries. Targeted positive and
negative tests pass; removing method signature checking is detected; core test
clippy passes. Build still rejects interface emission, and `has` remains guarded.
NEXT: implement interface module output and host type intersections/markers,
then owned delegation and cleanup, real debug/release e2e/goldens and T4 gate.

Resume point: T4 sub-step 2 in progress; T3 gate complete. An isolated interface
module emitter now produces typed function/signal contracts plus metatable-based
is/cast functions; source parser/emitter tests and core test clippy pass. It is
NOT wired into builds; the build guard remains. NEXT: wire interface module
emission, signature type imports and host intersections/merged __implements;
exercise actual generated debug/release is/cast, analyzers, mutation controls;
then implement owned delegate resolution and destruction before T4 gate.

Resume point: T4 sub-step 2 still in progress, T3 full gate complete. Runtime
`Mint.implement` now clones/merges parent and component interface markers without
mutating ancestor tables. Primitive tests pass, and deleting the clone fails the
isolation control. Existing T3 descriptor analyzers/e2e still pass. Interface
emitter and marker helper are NOT wired into build/codegen; guards remain. NEXT:
wire interface output, signature imports and host type intersections/markers,
then owned delegate resolution/destruction and T4 acceptance.

Resume point: T4 sub-step 2/3 in progress; T3 full gate complete. Host codegen
now has preliminary interface requires/intersection types and marker emission
for direct declarations and direct parent; build gathers their dependencies and
Mint runtime. These paths remain untested in real builds because interface module
emission is still guarded. T3 descriptor/analyzer regression and conformance
tests, core test clippy pass. NEXT: implement interface module build dispatch,
resolve signature-type imports and component-provided interface propagation,
then run real debug/release e2e/is/cast and both analyzers; implement has.

Resume point: T4 sub-step 2/3 in progress; T3 full gate complete. Interface
build dispatch and typed imported signature dependencies are implemented behind
the existing interface build guard. An index test confirms project types used
in interface method/signal signatures create imports; core test clippy passes.
NEXT: cover component-provided interface propagation and move/remove the guard,
then run actual generated interface is/cast debug/release and analyzer tests;
complete `has` resolution/forwarders/destruction before T4 acceptance/full gate.

Resume point: T4 sub-step 2/3 ongoing; T3 full gate complete. Interface module
build guard removed for ordinary hosts: real debug/release generated interface,
host and subclass execute is/cast, inherited markers, and marker-removal control;
both Roblox analyzers pass with the normal SignalPlus vendor filter. Components
that declare implements are still explicitly guarded pending propagation; `has`
is still guarded. NEXT: implement component-provided interface propagation and
contract validation, test signature imports/marker isolation, then implement has
forwarders and destruction, T4 goldens/e2e before full gate.

Resume point: T4 sub-steps 2/3 remain in progress; T3 full offline gate passed.
Last finished: real generated interface modules and ordinary host/subclass marker
propagation pass debug/release Lune, both Roblox analyzers, conformance parser
tests and marker mutation. Component `implements` and all `has` uses are still
explicitly guarded, not completed or deferred. NEXT: remove component guard only
after collecting nested component interface requirements onto concrete hosts,
validating their signatures against the full host, propagating interface types
and marker inheritance, and testing generated output. Then implement owned
field resolution, typed delegates and destroy ordering; T4 acceptance/full gate
remain unrun. Studio tests remain deferred until after T9.

Resume point: T4 sub-steps 2/3 remain in progress; T3 full gate passed.
Component `implements` guard removed: nested component contracts resolve and
are checked against concrete host/parent/composed members; host intersections
and marker inheritance include nested component interfaces. Generated debug/
release host and child tests, both Roblox analyzers, missing-member rejection,
and marker mutation pass. Fresh sandbox restored tools via offline bootstrap
and setup-tools; core test clippy passes. NEXT: audit cross-side/duplicate and
inherited override interface cases, implement owned `has` resolution, typed
forwarders and cleanup. No T4 full gate before acceptance.

Resume point: T4 sub-step 2/3 ongoing; T3 full gate complete. Added owned-field
resolver before component/interface validation: named delegate signatures are
copied into host schema, visible classes and signature types imported, private/
missing methods and inherited collisions reject MINT1315. Targeted resolver
tests and clippy pass; signature-removal mutation is detected. Builds still
explicitly reject owned fields until codegen/lifecycle exists. NEXT: emit typed
forwarders and per-instance owned initializer/destruction (host hook first,
owned before maid), handle inheritance/pooling/components, add real generated
debug/release e2e and analyzer tests; only then T4 full gate.

Resume point: T4 sub-steps 2/3 in progress; T3 full offline gate complete.
Owned field build guard removed for ordinary classes. Typed delegate forwarders
are emitted from resolved schemas, owned values are destroyed after all host
hooks and before signal/maid cleanup, derived objects clean child then parent
owned fields, and nested delegates resolve independent of file order; direct
ownership cycles fail MINT1315. Generated debug/release host/subclass Lune tests,
default parameters, cleanup mutation and both Roblox analyzers pass; interface
and component runtime regressions pass. NEXT: test pooled+component composition,
unknown signature aliases and cross-side errors, nested/default owner cases,
error fixtures/goldens/docs, then T4 acceptance/full gate. `has` on Component or
System still rejected; D111 records the delegated initializer restriction.

Resume point: T4 sub-steps 2/3 ongoing; T3 full gate complete. Owned fields now
pass generated pooled+component host reuse in both modes: fresh owned objects,
host/component/owned hook order and both analyzers, plus cleanup mutation.
Unimportable delegate signature types now fail MINT1315 with the type named;
recognized Roblox and project types pass/import. Existing interface and T3
component regressions and core test clippy pass. NEXT: audit delegated inheritance
ordering and ownership errors, add T4 goldens/error fixtures/docs and full gate
only after milestone acceptance.

Resume point: T4 acceptance still in progress; T3 full gate passed. Committed
and wired debug/release owned/interface golden comparisons into their targeted
scripts and the full gate; both targeted scripts pass runtime mutation controls
and both analyzers. Added language reference, reserved generated machinery names,
rejects reserved delegated methods (MINT1315), checks literal-sensitive interface
types and inherited component contract overrides; targeted tests and clippy pass.
NEXT: finish ownership/inheritance and interface error-fixture audit (including
negative controls for the new golden comparisons), establish T4 acceptance,
then run full gate and immediately begin T5. No T4 full gate before acceptance.

Resume point: T4 acceptance remains open; T3 gate passed. Ownership audit found
file-order-dependent delegation through an inherited provider: resolver now waits
for provider ancestors and owned parents, guards ancestry cycles, and has a
regression test; owned unit tests and core clippy pass. Last finished sub-step:
inherited delegate provider ordering. NEXT: test inherited ownership cycles and
collisions, run golden negative controls and diagnostic fixture audit; then
establish T4 acceptance before running its full gate and immediately start T5.

Resume point: T4 acceptance still open. Last finished: inherited ownership cycle
and inherited delegate collision MINT1315 regression tests pass; debug golden
mutation controls for both interface and owned comparisons fail as intended;
core clippy passes. NEXT: complete diagnostic fixture/acceptance audit, then run
T4 full gate only once acceptance is met and start T5 immediately.

Resume point: T4 acceptance met headlessly: debug/release goldens and generated
runtime e2e, both analyzers, ownership/inheritance audit and golden/runtime
negative controls passed; separate source error fixtures pin MINT1313/1314/1315
codes and locations, docs updated, core clippy clean. T4 full gate has NOT yet
run. NEXT: run offline scripts/check-all.sh, fix failures and rerun as necessary;
once it passes mark T4 complete and immediately begin T5. Studio remains
post-T9 per owner instruction.

Resume point: T4 full gate attempted after acceptance, timed out while the
existing parent-cycle test hung in new interface ancestor traversal. Stopped
orphaned gate processes; added visited guards to interface traversal and owned
delegate lookup. The existing parent-cycle regression now passes and core clippy
is clean. NEXT: rerun full offline T4 gate (prior attempt did not pass); once
passing mark complete and immediately start T5. No Studio tests before T9.

T4 complete: full offline `scripts/check-all.sh` passed at 487e748 (all enabled
checks passed, including owned/interface debug/release goldens, e2e, analyzers,
error fixtures and controls). Studio/network timing remains deferred.

### T5 focused checklist (complete)
- [x] Parse/validate replication plugin `@bind`, protected typed target and constructor constraints.
- [x] Generate binding constructor/registration, startup ordering and manual bootstrap integration.
- [x] Runtime Binding lifecycle, constructor isolation, cleanup and debug leak reporting.
- [x] Debug/release two-client + late-join e2e, Startup ordering, signals, errors and controls; full gate only after acceptance.

Resume point: T5 sub-step 1 in progress. Read plan §6 and D037. Embedded
replication plugin recognizes class `@bind` and retains arguments; project
index currently fails it explicitly with temporary MINT0120 guard until runtime
and validation are ready. Parser/guard targeted test and core clippy pass.
NEXT: validate target and sides, inject protected target before resolution, design
constructor and lifecycle integration, remove guard only after implementation.
No T5 full gate before all acceptance criteria are met.

Resume point: T5 sub-step 1 ongoing; T4 full gate passed. `@bind` is reserved
to replication and disabled-plugin use reports MINT0121, with targeted test and
core clippy passing; enabled use remains explicitly blocked by temporary MINT0120.
NEXT: add target/side/constructor validation and inject protected replica field
before resolution; implement generated registration and runtime before removing
the temporary guard. T5 acceptance and full gate remain outstanding.

Resume point: T5 sub-step 1 ongoing; T4 full gate passed. Last finished: enabled
replication recognizes @bind and preserves its argument while a temporary guard
prevents incomplete builds; disabled plugin reports MINT0121. Inspected D037,
plugin field injection and annotation parser. NEXT: implement MINT15xx validation
for one class argument, client Object/non-pooled host and parameterless _init;
resolve replicated target and inject protected typed `target` before lexical
resolution, with tests. Then constructor/registration and Binding runtime.
T5 acceptance/full gate not yet met; no Studio until after T9.

Resume point: T5 sub-step 1 ongoing; T4 full gate passed. Reconciled restored
workspace against remote b9da554 and rebuilt offline toolchain. Added MINT1501
and tests rejecting invalid @bind argument, non-client side, Component, pooled
view, parameterized _init and target member collision; valid declarations still
hit the explicit temporary guard. Targeted tests and core clippy pass.
NEXT: resolve that target to a replicated server class with side-safe facade,
inject protected typed target before resolution, validate writes and inherited
collisions; then implement constructor/registration and runtime before removing
the guard. T5 acceptance/full gate outstanding; Studio postponed until T9.

Resume point: T5 sub-step 1 in progress; T4 full gate passed. @bind now resolves
forward references against the complete project index and rejects unknown,
non-replicated, client-side and System targets with MINT1501; a valid replicated
server target still reaches the temporary MINT0120 guard. Targeted binding and
annotation tests and core clippy pass. NEXT: inject typed protected target and
facade dependency, reject target writes and inherited conflicts, test them before
implementing constructors, registration, lifecycle and removing guard. T5
acceptance/full gate remain outstanding.

Resume point: T5 sub-step 1 ongoing; T4 full gate passed. Plugin field mechanism
now injects a synthetic public `target` with the selected replica class type in
both indexing and codegen parse paths; isolated field-injection test, binding
validation tests and clippy pass. Temporary valid-bind guard remains in project
index, so no incomplete view can build. NEXT: add facade value dependency,
protected target write/inherited collision checks and constructor initialization,
then registration and Binding runtime; only remove guard after integration.
T5 acceptance and full gate remain outstanding.

Resume point: T5 sub-steps 1/3 in progress; T4 full gate passed. Added isolated
Binding runtime to bundled manifest: idempotent register/start, existing and
future replicas, one view per pair, per-replica Destroyed cleanup, constructor
and destroy error isolation, race when removal occurs during construction, and
liveViews enumeration. Focused Lune lifecycle test passes; cleanup-removal
mutation fails as intended; core clippy passes. This runtime is NOT wired into
generated projects yet, and valid @bind remains guarded. NEXT: target write and
inherited collision protection, facade import and constructor integration; wire
registration, startup/manual bootstrap, leak reporting and full e2e. T5 gate is
not eligible until acceptance.

Resume point: T5 sub-steps 1/2/3 in progress; T4 full gate passed. Prepared
binding constructor codegen: typed replica argument assigned to target before
component and user initialization, no change to _init arguments. Direct generated
code test verifies replica alias and ordering; core clippy passes. Project index
still guards valid @bind, so no partial output escapes. NEXT: implement facade
value dependency, protected-write/inherited checks, registration and startup
including manual MintRemotes.load, leak report; generated debug/release e2e and
negative controls before T5 full gate.

Resume point: T5 sub-steps 1/2/3 ongoing; T4 gate passed. Prepared codegen
rejects direct/bare/bracket assignment to protected target, replica-field writes,
and computed self writes (MINT1501); generated constructor/write regression and
core clippy pass. D112 records conservative computed-write restriction. NEXT:
audit alias escapes and inherited/component target writes/collisions, add facade
dependency, registration and startup/manual bootstrap, leak report and real e2e;
valid @bind remains guarded. T5 full gate only after acceptance.

Resume point: T5 integration ongoing. Prepared binding target validation to add
a value import edge to the replicated server facade (forward targets supported);
valid bindings remain behind the temporary guard, so import behavior still needs
a generated project test when guard is lifted. Binding-target tests and clippy
pass. NEXT: wire Binding runtime require and class epilogue, bootstrap and manual
load, then protect inherited/component/alias cases and run full T5 e2e before
gate.

Resume point: T5 integration ongoing; T4 gate passed. Prepared build closure and
side-correct Binding runtime require for views, plus class epilogue registration
with the replica facade. Direct codegen test verifies registration and constructor;
core clippy passes. Valid bindings remain behind temporary index guard, so these
paths have not yet run as generated projects. NEXT: wire auto/manual loading and
startup before Ready, leak reporting, protection for aliases and inheritance;
then remove guard with generated debug/release e2e and mutation controls.

Resume point: T5 integration ongoing; T4 gate passed. Prepared an idempotent
client MintRemotes loader that explicitly requires views and starts Binding,
including projects without remote handlers, and automatic bootstrap loads it
before phases/Replication.start. Debug loader attaches Binding.leakReport without
overwriting scheduler leak reporting. Isolated Lune lifecycle and clippy pass;
temporarily lifting the index guard in a scratch test verified generated manual
and automatic debug/release loader order, registration and debug-only leak wiring;
guard restored and temporary probe removed. NEXT: permanent project/e2e tests,
existing remote-loader integration and Roblox analyzers; audit protected target
alias, parent/component collisions/writes and initialization, remove guard only
once safe. T5 acceptance/full gate remain unmet.

Resume point: T5 integration ongoing; T4 full gate passed. Root binding views
now reject escaping self, subclasses and component use (MINT1501), avoiding
unvalidated inherited/composed target mutation; D113 records the temporary
restriction and after-T9 work. Targeted binding tests and core clippy pass.
NEXT: create permanent generated runtime/analyzer tests, cover existing remote
loader and two-client/late join behavior, remove valid-bind guard only after
safe startup integration; T5 full gate after acceptance.

Resume point: T5 integration ongoing; T4 gate passed. Removed valid-bind guard
now that constructor, registration and startup wiring exist; permanent generated
build test passes for Lune/Roblox, debug/release and automatic/manual bootstrap,
including loader-before-phases/Ready ordering. Added Destroyed and typed Changed
signals to per-object exported replica types (previously missing). Root Object,
no-component and protected write restrictions remain explicit (D112/D113).
NEXT: generated runtime e2e with real Replication (two clients and late join),
per-replica debug Destroyed, handler disconnect, existing remote-loader coexistence,
both Roblox analyzers, leak and negative controls. T5 acceptance/gate still open.

Resume point: T5 integration ongoing; T4 gate passed. Generated Lune view,
facade and loader are exercised with three isolated real client Replication
runtimes (two clients and a pre-existing replica for late join), debug/release;
verifies Startup-before-start registration, exactly-once creation/destruction,
per-replica Destroyed, Changed and post-destroy disconnect, debug leak report.
This is deterministic headless apply-level coverage, not yet full server wire or
actual Ready handshake e2e. Found/fixed debug Changed proxy rawget bug; a mutation
restoring rawget fails the new test, existing Replication test reports 715 checks
0 failed. Fixed binding/runtime loader analyzer errors; both solvers pass these
files with known vendor diagnostics excluded. Core clippy passes. NEXT: wire
repeatable script/controls and actual server two-client/late join Ready e2e,
remote-loader coexistence, analyzer both modes, diagnostics/docs; T5 gate only
after acceptance.

Resume point: T5 acceptance audit in progress. Added repeatable T5 check script,
source fixture for MINT1501, language docs and check-all wiring. The generated
Lune fixture now uses a server Replication runtime and two client runtimes plus
late joiner over a mocked RemoteEvent: client Startup registration precedes
actual start/Ready, CREATE/UPDATE/DESTROY and snapshot work in debug/release,
per-replica debug Destroyed fires, Changed handlers disconnect, live debug views
appear in leak report. It also runs a real Mint Startup handler creating a view
for a pre-existing replica. Ready, cleanup and debug Changed mutations fail.
Existing remote loader coexistence is covered, as are both Roblox analyzers in
both modes and constructor failure isolation; targeted checks/clippy pass.
NEXT: final T5 acceptance audit (including goldens/remaining error and cleanup
edge cases); only then full offline gate, immediately start T6 after pass.
D112/D113 simplifications are listed below for post-T9 completion.

Resume point: T5 acceptance met headlessly, subject to D112/D113 simplifications
listed below for after T9. Debug/release generated goldens (View, facade, loader)
match with negative mutation, binding runtime/error fixture and mock server plus
two clients/late join Ready e2e, Startup creation, debug per-replica Destroyed,
Changed disconnect and leak report, constructor failure isolation, remote loader
coexistence, both Roblox solvers, three runtime mutations, and core clippy pass.
No Studio verification attempted per owner. NEXT: run full offline T5 gate, fix
failures and rerun; on pass mark T5 complete and immediately start T6.

T5 complete: full offline `scripts/check-all.sh` passed at c5e58b2, including
binding generated wire/Ready tests and both analyzers. Studio remains deferred.

### T6 focused checklist (in progress)
- [ ] Per-class Heartbeat accumulators, coalescing, snapshot/destroy and mixed-rate tests.
- [ ] Per-class per-second traffic/cost stats and printable report, config/debug timer.
- [ ] Studio measurement probe/recipe and `docs/REPLICATION_NEXT.md` decision update.
- [ ] T6 e2e/controls/analyzers and MINT1205 docs; then full gate.

Resume point: T6 sub-step 1 in progress. Read plan §7, Round 2 §3.8 and D084.
Added Heartbeat-delta per-class accumulators with a single due-class batch and
immediate explicit flush, preserving queue order and deferred changes. Two-class
rate/coalescing test passes (723 replication checks); mutation removing due filter
fails as intended, binding regression and core clippy pass. NEXT: audit cadence
phase, snapshot, duplicate/destroy and no-dirty behavior and analyze runtime;
then per-class counters/report/config, Studio probe/docs, acceptance before gate.

Resume point: T6 sub-step 1 ongoing; T5 full gate passed. Audited rate cadence:
fixed floating epsilon rollover and avoid flush work when no queued class is due;
added slow-class repeated-write coalescing and destroy-before-due-create tests.
727 replication checks pass, full singleton targeted mutation suite and T5
binding regression pass, core clippy clean. NEXT: further snapshot/destroy/rate
edge audit and persistent rate mutation control, then implement per-class
measurement/report and config, Studio probe/docs. T6 full gate remains ineligible.

Resume point: T6 sub-step 1 near completion. The per-class rate mutation is now
part of the permanent singleton runtime control script and is detected; cadence,
coalescing and destroyed-before-create tests pass. NEXT: implement per-class
measurement counters and printable report (actual per-player sends and snapshot,
flush/apply costs, documented byte estimates), wall-time rates, config-driven
debug reporting and tests; then Studio probe and docs before T6 acceptance/gate.

Resume point: T6 sub-step 2 in progress; T5 gate passed. Added Replication.stats
per-class object gauges and wall-time average ops/values/estimated bytes per
second, accounting per-player actual sends including snapshots and client applies;
report returns those class rows, with separately measured class encoding and
client apply CPU micros. Byte estimator covers scalars, strings, Roblox values and
bounded nested tables; documentation and report timer still missing. Targeted
measurement test verifies 2-player multiplication and client application,
737 replication checks pass, T5 binding check passes both analyzers, clippy clean.
NEXT: test mixed/snapshot/destroy/report-clock edges and costs, implement validated
replicationReport config and debug timer, document approximation, Studio probe;
T6 acceptance/full gate remain outstanding.

Resume point: T6 sub-step 2 ongoing. Added validated `replicationReport` config
(default 0), generated bootstrap option only in debug when enabled, and a debug
Heartbeat report printer. Config invalid-value/default test, generated debug vs
release bootstrap test, timer off/release/debug tests and 742 replication checks
pass. Both Roblox analyzer solvers pass T5 fixture after resolving a Luau
`string.format` type issue; core clippy clean. NEXT: verify report snapshot and
multiple-player counts, cost accounting accuracy and mutation controls, document
estimator/rate semantics and build Studio measurement probe; T6 full gate only
when acceptance is met.

Resume point: T6 measurement/probe work ongoing. Added resetReport windows,
per-second CPU-cost rates, late snapshot/destroy/string byte accounting tests
(749 replication checks); permanent byte-counter and timer mutations detected.
Updated replication decision/language docs with approximations, wall time and
cost limits. Added standalone Rojo-synced S49 N-object/M-field measurement
project with two clients, acknowledged phase barriers and replica-count settling;
server/client scripts build and pass both Roblox analyzers headlessly. No Studio
session run. NEXT: add repeatable S49 build/analyzer script and protocol/runtime
negative controls, audit class-rate inheritance/config and generated two-class
test, verify report interval and edge accounting, then T6 acceptance/full gate.

T6 headless acceptance met: independent heartbeat rates/batch and coalescing,
config defaults and class override generated on both sides, reports and interval,
traffic snapshots/destroy, cost windows and documented approximation tested;
permanent rate/report negative controls pass. S49 standalone project builds in
debug/release and both probe halves pass both Roblox analyzers; real Studio
measurement intentionally deferred until after T9, per owner. T6 full gate is
NEXT; if it passes immediately start T7. Fixed pre-existing config default rate
being ignored in replication IR and a flush-window overcount of deferred records.

T6 full offline `scripts/check-all.sh` passed (log `/tmp/mint-t6-gate.log`),
including S49 debug/release builds/analyzers, class-rate config regression,
replication tests and mutations. T7 started: plan §8 and main plan §7.6 read;
`body/prepass.rs` lowers `is` before full-moon parsing and MINT0331 does not
exist yet. NEXT T7 sub-step 1: design same-line if/elseif narrowing with safe
assignment detection and diagnostics, classes/interfaces, replica exclusions,
source map shadows, analyzer/golden/line tests. T7 acceptance and gate pending.

Exact resume: T7 narrowing rewrite, no implementation yet. T6 accepted and full
headless gate passed at 7652e84. Research: `body/prepass.rs` first lowers `is`,
`codegen.rs` calls it twice before lexical resolver; warnings currently come via
`initialization_warnings`, while `sourcemap::SourceMap::from_offsets` maps
synthetic edits. full-moon `If`/`ElseIf` expose condition, then token and block;
assignment and compound-assignment visitors are demonstrated in
`body/replication.rs`. NEXT implement branch-aware conservative assignment scan,
only simple bound locals/parameters and visible class/interface targets (never
replicas), same-line insertion as mapped prepass stage, MINT0331 warning path,
then targeted debug/release two-solver, goldens, warning position and source-map
tests. No open analyzer failures; T7 remains wholly unfinished and no T7 gate
has run. Afterwards perform remaining T7 sections and proceed through T9; Studio
remains deferred by explicit owner instruction.

T7 narrowing sub-step substantially implemented (uncommitted at time of this
note): same-line mapped class/interface shadows for if/elseif in class, System
and component emitters; conservative branch and nested closure assignment scan,
MINT0331 warning/catalog, source-map and position tests, debug/release goldens,
both Roblox solvers and analyzer mutation control. Replica/system/component
*targets* excluded. Targeted interface/binding suites and clippy pass. NEXT:
finish narrowing safety review (file-scope type shadowing and replica generated
negative fixture), rerun targeted tests, then T7 error-code catalog audit, Windows,
extension and docs; do not run full gate until all T7 acceptance is met.

T7 narrowing: file-scope local/type alias and class-member name shadowing now
exclude a target; generated client-replica target exclusion tested. Class,
System and Component generated branches pass debug/release both analyzers and
analyzer mutation, source-map and MINT0331 position tests; clippy clean. NEXT:
audit catalog code/line/column coverage. Initial scan: 100 catalog codes, 32 not
named in integration tests (many covered by module tests), and MINT1206/MINT1214
are documented but have no compiler implementation anywhere. This is an upstream
dependency of the catalog-fixture criterion: investigate and implement safe
external-write diagnostics before claiming its coverage. T7 gate not run.

T7 catalog prerequisite: implemented previously missing MINT1206 typed external
replicated-field assignment error and MINT1214 unknown/union receiver warning,
with AST binding-aware parameter/local and lexical-shadow handling, bracket and
compound assignment support. Added code/line/column fixtures, documented limits;
replication build 37 tests, binding analyzers/controls and clippy pass. NEXT:
complete catalog-wide code/line/column fixtures and a real coverage enforcement
(no synthetic/fabricated fixtures), then Windows, extension and docs. T7 gate
still not eligible. Narrowing follow-up was committed at 10f5076.

T7 progress: Windows docs expanded, S50 native watch/path verification queued;
existing full-tree LF tests pass, plus new case-folded output collision rejection
and regression. Extension grammar/snippets updated; schema-based nested component
members now feed semantic tokens and self/typed-parameter member completion;
`mint schema` now exposes interface signatures, and component trace path unit
coverage added. 42 Node tests and VSIX packaging pass; interface CLI, line-ending
and workspace clippy tests pass. NEXT: harden path-based component resolution,
validate extension completion on actual interface schemas and Roblox mapping,
finish T7 docs, then complete catalog-wide diagnostic fixtures/coverage. T7
acceptance/full gate not met; Windows and Studio runs remain pending.

T7 docs and extension follow-up: `LANGUAGE` now describes actual mapped `is`
narrowing and limitations; getting-started arena flow and architecture/security
updated. Component relative paths now resolve against the containing file (including
omitted .mint) instead of an ambiguous basename; Node tests pass. D114 records a
pre-existing per-class snapshot chunk limitation, to revisit after T9. NEXT:
T7 catalog-wide code/line/column fixture coverage and enforcement; no full gate
until that acceptance is met. Native Windows and all Studio runs remain unverified.

### Deferred / simplified
- Deferred: class `@replicated(chunk=N)` is stored but not enforced (D114);
  project-wide `replicationSnapshotChunk` is honored. Implement per-class snapshot
  budgets with mixed-class/late-join/Ready/disconnect tests after T9.
- Deferred: Studio T1 disconnect cleanup and T2 actual replication/network timing.
  Reason: owner requires no Studio tests until all Round 3 work is finished.
  Complete with the documented Studio recipes after T9; headless results are not
  a substitute for actual client disconnect and network timing.
- Simplified: Component reads of non-scalar required replicated fields are
  rejected to prevent undetected mutation via aliases (D109). Implement sound
  alias/escape analysis and allow provably read-only table access after T9.
- Deferred: component dynamic/tracked tags, static methods, static/ready fields
  are explicitly rejected (D110); implement descriptor and host lifecycle/type
  integration with tests after T9. Static tags already work.
- Simplified: delegated `has` initializers must infer a visible `Class.new(...)`
  result (D111); add general return-type inference or explicit typed owned
  declarations after T9. `has` without delegates accepts other initializers.
- Simplified: binding views reject computed `self[key]` writes to protect
  `target` (D112). Add sound key and alias analysis after T9, with tests.
- Simplified: binding views currently must be root Objects without components
  (D113); validate inherited/composed target safety and constructor contracts,
  add inheritance/component runtime and analyzer tests, then lift after T9.

### Round 3 T7 diagnostic audit — resume checkpoint
- Last completed sub-step: added genuine project-graph, component/System, parser/body and replication-spec fixtures with exact code/file/line/column assertions in `crates/mint-core/tests/round3_diagnostic_matrix.rs`; strengthened remote fixture column checks. Corrected empty-function parameter shadow detection, mixed annotation parsing, and diagnostic locations for duplicate remotes, remote limit warnings and synthetic runtime/I/O failures.
- Targeted checks passed: diagnostic matrix (5 tests), replication (23), front_end (5), and core clippy. No T7 full gate has been run; acceptance remains incomplete.
- Next sub-step: finish actual code/line/column fixtures for all remaining catalog entries (especially build-only, remote edge cases, warnings and synthetic errors), add a truthful catalog coverage enforcement mechanism tied to exercised fixtures, review narrowing edge cases, then run T7 acceptance and only afterward the full gate. T8/T9 and the deferred list follow. Studio remains deferred.
- Open problem: catalog coverage is not yet established; existing tests that merely mention a code or assert only a line do not satisfy the requirement. Mixed-annotation change should receive additional parser regression coverage.
- Follow-up: added exact location assertions for MINT0001, MINT0002, MINT0905 and MINT9001; fixed missing-config MINT0002 to use 1:1 rather than 0:0. `cargo test -q -p mint-core --test diagnostic_regressions` (3 tests) and core clippy pass. Next remains catalog-wide real fixture completion and enforced coverage; T7 acceptance is not met.
- Resumed from remote `500995f`; sandbox checkout metadata was at base while the working tree matched the pushed state, so fetched and reset the index/HEAD to the remote without discarding files. Restored offline Rust/crate bootstrap; analyzer/tool setup is running.
- Completed genuine exercised code/line/column fixtures for all 100 catalog entries in `round3_diagnostic_matrix.rs`. One driver records a code only after asserting a real emitted diagnostic and location, then compares the recorded set to `data/errors.json`; a negative control omitting remote fixtures failed as intended. Added mixed annotation/class annotation parser regressions. Targeted matrix, front-end and core clippy pass.
- Next: finish tool setup, rerun T7 narrowing analyzer/negative controls and other acceptance checks; once all T7 acceptance is met, run the full gate and immediately start T8. No full gate run yet. Studio/Windows remain owner-only.
- T7 headless acceptance is now met: all 100 catalog codes exercised with exact locations and catalog-set enforcement (omission mutation failed); narrowing debug/release goldens and both analyzers pass with negative control; Windows review/LF tests pass (native Windows S50 remains unverified); extension 42 Node tests and VSIX packaging pass; updated docs and generated diagnostics. `mint schema` interface regression and workspace clippy pass.
- Fixed canonical keyword data/generator to include Round 3 syntax and `@bind`, eliminating previously stale grammar generation without dropping editor highlighting; updated diagnostic generator to describe the real runtime coverage test rather than unreliable source-text scanning. Next: run T7 full offline gate, fix any regressions, then immediately begin T8 dogfood. Studio remains deferred.

### Round 3 T8 dogfood checkpoint
- T7 full offline gate passed (`/tmp/mint-t7-gate.log`, `53a4384`, headless). T8 started immediately.
- Implemented arena lobby, wave and replicated score Systems, pooled composed/tagged Enemy implementing Damageable, pooled Projectile, shared phase enum/shot struct, bounded Shoot and Respawn remotes, `@bind` EnemyView, Hud and Input System. Fixed Input lifetime by registering its callbacks from the System Startup rather than leaving an uninstantiated class.
- `scripts/check-r8-arena.sh` passes debug/release two-client plus late-join generated-module e2e, mocked generated remote validation/rate checks, Rojo build and both solvers; scoring negative control detected. Existing component/replication fixture passes. Actual Net runtime is tested separately; no Studio execution occurred.
- T8 headless acceptance is ready for its full gate. Next run `scripts/check-all.sh`, fix regressions, then immediately begin T9. Open simplification: D115 describes non-spatial targeting and missing visual/UI; after T9 implement authoritative spatial targeting and world/UI assets with tests.

### Deferred / simplified (T8 addition)
- Simplified: arena uses first-live-enemy hit selection and nonvisual projectiles/views (D115); after T9 add authoritative range/geometry validation, world visuals and UI, with positive/negative tests and owner Studio verification.

### Round 3 T9 studio pack — active resume point
- T8 full offline gate passed (`/tmp/mint-t8-gate.log`, `657c224`); immediately started T9. No Studio runs performed.
- First T9 sub-step: created Rojo-synced arena S51 scripts reusing `ProbeProtocol`, `ProbeBus` and `ProbeSettle`; they lockstep a compiled singleton update and compare replica/view counts, report build flags and a server summary. Rojo build and both solver runs yielded only known vendor diagnostics. S51 is not yet harness-gated, not yet Studio-verified, and does not cover late join/removal.
- Next sub-step: add a Lune harness that runs the actual S51 scripts with early/slow/leaving mock clients and a mutation control, gate its Rojo and analyzer checks, then add remaining T9 probes for lifecycle/yield/shutdown, late join and signal order, component tracebacks, ownership/interface, two-class rates, narrowing and arena performance, and write exact session A/B/C recipes. Do not mark T9 acceptance or run its full gate until all required probes are covered or a documented safe simplification is implemented. After T9 revisit deferred/simplified items including D115; Studio and native Windows remain owner-only.
- S51 harness now runs the actual Rojo-synced server/client scripts and generated output in debug/release with normal, slow and leaving clients, both analyzer solvers and Rojo build; score and missing-Once negative controls fail S51 as intended. One real integration bug surfaced: replica signals lacked `Once`, which real Trove requires; fixed in `runtime/Replication.luau` with cancellable one-shot signals and debug/release runtime regression (D116). Rebuilt CLI; singleton runtime suite passed.
- Next T9 sub-step: add remaining self-reporting probes for yielding System lifecycle/shutdown, late join and signal ordering, component tracebacks/ownership/interface, per-class rates, narrowing and arena performance, plus exact A/B/C recipes; then T9 acceptance and full gate. Do not claim S51 is Studio verified. Revisit D115 and prior deferred items after T9.
- Exact push resume point: T9 remains active; last finished sub-step S51's real-script/mutation harness and Trove compatibility fix; next implement remaining probes and session recipes. Open problem: most required T9 coverage and all actual Studio/Windows verification are still outstanding; T9 acceptance has not been met and no T9 full gate has run.
- T9 next probe sub-step: S52 now tests real compiled enemy removal and bound-view cleanup with lockstep client observations. Both debug/release modes pass the real-script harness and solvers; mutation suppressing Destroy fails S52, slow/leaving cases retain correct PASS/PARTIAL. `Only=S51` and `Only=S52` are independently selectable. Remaining T9 coverage is still open (especially lifecycle/shutdown, real late join, owned/interface, rate and performance).
- Exact resume: T9 active, S51/S52 completed headlessly with real-script harness and mutation controls; next add late-join/signal-order and lifecycle/ownership/rate/performance probes and session recipes. T9 acceptance/full gate remain pending; Studio and Windows are unverified.
- T9 S53 added: opt-in staged late join after compiled singleton mutation; each client checks onReady exactly once, initial snapshot, subsequent Changed old/new ordering and bound view counts. Real-script virtual harness adds second client after the server's staged update; debug/release, both solvers, Rojo and no-score negative control pass. Native Studio late join remains unverified.
- Exact next sub-step: T9 still needs lifecycle/shutdown, ownership/interface/component traceback, per-class rate, narrowing and performance probe coverage plus A/B/C recipes and eventual full gate. No T9 gate until acceptance. Deferred items still to revisit after T9.
- S53 late-join negative control now rejects an already-connected second client before the staged write, preventing an early-join false PASS; the real-script harness detects that control in both modes along with no-score. Next T9 sub-step remains lifecycle/shutdown, ownership/interface/component traceback, per-class rate, narrowing and performance probes, followed by session recipes; acceptance/full gate remain pending.
- T9 S54 now exercises a yielding `_ready` and dependency-derived startup order plus reverse shutdown: compiled probe Systems report readiness into `PROBE SUMMARY`, and a separate BindToClose result reports shutdown order. The real-script Lune harness runs generated bootstrap and simulated close, debug/release and both solvers; no-ready and wrong-shutdown mutations fail. Actual Studio shutdown timing remains unverified.
- Exact next sub-step: add T9 ownership/interface/component traceback, two-class rate and narrowing/performance probes plus A/B/C recipes. T9 acceptance/full gate not met; after T9 revisit deferred list. No Studio tests performed.
- T9 S55 adds compiled host/mixin/owned/interface probe objects, verifying component-first init/ready, host-first/reverse component/owned destroy, delegate result, interface `is/cast`, real component traceback and `mint map` to `ProbeMixin.mint:14:5`. Debug/release real-script harness, both solvers and mutations for owned cleanup/traceback pass; actual Studio traceback formatting remains unverified.
- Exact next T9 sub-step: two-class rate and narrowing/performance probes, session A/B/C recipes and T9 acceptance, then full gate; after T9 revisit the deferred list. No Studio tests performed.
- T9 S56 measures two compiled replicated classes (20/5 Hz) during the same four-second client window; headless one/two-client and slow/leaving runs pass and disabled due-filtering fails specifically. S57 adds a strict interface-or-nil narrowing probe; both analyzers accept the shadow (apart from the known LocalShadow), removing it causes TypeError under both solvers, and a runtime mutation fails S57. Real Studio/network timing remains unverified.
- Exact next sub-step: finish the full arena/performance Studio pack and A/B/C session recipes, audit remaining coverage and run T9 acceptance followed by full gate; then revisit deferred items. No T9 full gate yet; no Studio run.
- S57 introduced the expected generated LocalShadow lint into the T8 all-module analysis; narrowed the T8 whitelist to that exact file/line and reran both T8 and T9 targeted scripts successfully. Next remains T9 arena/performance probes and A/B/C recipes; acceptance/full gate not yet met.
- T9 S58 added bounded 40-enemy compiled load with a four-second lockstep window, view/replica correctness and server/client frame plus replication report numbers. The S58 count PASS is not a performance-budget assertion. Headless debug/release real-script harness and 39-population negative control pass; actual Studio measurement and D115 playable-wave / 10-minute churn remain unverified and unfinished.
- Exact next sub-step: complete S58 idle-vs-load comparison and long churn with post-cleanup registry counts, account for D115 full-game deferral, write exact session A/B/C recipes, audit T9 requirements before running its full gate. Then revisit deferred items. No Studio test performed.
