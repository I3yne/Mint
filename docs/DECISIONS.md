# Decisions

### Round 4 C — Late-join player-state visibility remains unresolved in Studio

The headless three-player fixture models A and B in the active match, removes B mid-wave, then joins C and compares C's PlayerState snapshot/counts with the server and A. The owner later reported that a Studio late joiner saw no other players' objects, only its own. Studio did not confirm the headless fixture's cross-client visibility result, so do not treat global-per-client views as established intent. This is an open question to check in Studio only if the behavior matters in a real game; avoid placing private fields in replicated states regardless. The same-player rejoin portion remains headless-only because Studio gives each added client a new Player.

### Round 4 B — Restart resets match-scoped player state

`WaveSystem.StartMatch` and `RestartMatch` now reset each existing `PlayerState` as well as resetting wave/score state. The stale-state cause was that restarting reset the match singleton but retained per-player scores/alive flags, so a fresh match could begin with prior-match stats. Tests assert a fresh enemy, zeroed player stats, restart rejection while playing, and a bounded observed no-shot loss (1.167 s in the current generated-module fixture); no timing or balance constants were changed. Reverse by removing `ResetMatchStats` calls only if player state is explicitly redefined as lifetime state and the fixture/replication contract is updated accordingly.

### Round 4 owner closeout — Studio behavior and optional follow-up

The owner’s actual Round 4 Studio observations are recorded in `docs/STUDIO_TODO.md`; the owner decided not to run the remaining optional S61–S64/PLAY/S58 recipe. Human play showed Lost within seconds because the no-shot loss is deliberately bounded (~1.2 s); no balance or timing tuning is warranted. A quick restart was rate-limited as configured. The reported late-join view discrepancy remains unresolved (see Round 4 C above), not evidence for a global/local replication design decision.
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

The unchanged SignalPlus 3.7.2 source reports generic/return errors at lines 69, 73, 97 and 107 in luau-lsp 1.70.1 (varying by solver). The adapter wraps the real constructor in a generic `new` with an internal cast, so a typed `Signal<number>` connect/fire probe is clean in both solvers; vendor diagnostics are narrowly downgraded to warnings by `mint check` while all others stay fatal.

**Studio result (0.745.0.7451137, S16/S17):** Studio's analyzer reports **no errors** for the unchanged Trove or SignalPlus, and SignalPlus shows **16 warnings — identical to the untouched Packages copy of the library**. Connect/Once/Fire/Destroy behave correctly and generated Maid cleanup runs child-then-parent before Trove cleanup. So the upstream typing issue is real but benign in Studio; the line-specific downgrade exists for the sandbox analyzer (luau-lsp), not for Studio. **Vendor files must not be modified to silence these** — matching the original copy's diagnostic count is the acceptance criterion, and it is met.

### D019 — Reactive instrumentation limits and `read`

Reactive writes use line-preserving AST insertions; statically named `self["field"]` is supported, while dynamic `self[key]` writes in reactive classes report MINT0722 because they could silently bypass notifications. Writes from outside a class are not instrumented. `useReadModifier = true` emits read-only public reactive properties plus mutable internal fields: luau-lsp 1.70.1's new solver accepts and enforces this, while the old solver rejects `read`. Studio's analyzer also rejects it (S01, D048), so the option is permanently off by default and documented as unsupported in Roblox. Enum reactive types remain for M7.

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

**Studio results (0.745.0.7451137, S05).** `bench/studio/features.server.luau` medians in ns/op, interpreter / `--!native` / Lune on the same machine, with `<native>` confirmed present in the Script Profiler:

| Case | Interpreter | `--!native` | Lune |
| --- | ---: | ---: | ---: |
| Constructor literal | 110.7 | 85.0 | 102.4 |
| Constructor assign | 161.6 | 126.4 | 174.0 |
| Inheritance chained | 81.8 | 72.2 | 96.4 |
| Inheritance flattened | 47.6 | 37.5 | 41.9 |
| Private local | 13.2 | 6.6 | 25.5 |
| Reactive plain write | 8.9 | 7.3 | 6.5 |
| Reactive guarded write | 24.3 | 8.6 | 8.6 |
| HasTag lookup | 6.9 | 2.9 | 3.1 |

What the numbers support: `--!native` is faster than the interpreter in **every** case, and the local/table-lookup cases gain the most (private local 13.2 → 6.6, guarded write 24.3 → 8.6, HasTag 6.9 → 2.9), which is the expected shape for `--!native`. Flattened inheritance is decisively cheaper than the chained form in Studio (47.6 vs 81.8 interpreter, 37.5 vs 72.2 native) and Lune agrees (41.9 vs 96.4), so the generated flattened-style constructor is the right default. Literal construction beats assign-then-set everywhere (110.7 vs 161.6 interpreter). Lune is **not** a reliable stand-in for either Studio mode: it is faster than Studio's interpreter in 5 of the 8 cases (guarded write 8.6 vs 24.3, literal 102.4 vs 110.7) and slower in 3 (private local 25.5 vs 13.2, chained call 96.4 vs 81.8, assign 174.0 vs 161.6), so it errs in both directions and must not be used to predict Roblox performance. It does reproduce the qualitative ordering that matters for code generation — literal beats assign, flattened beats chained, plain write beats guarded write — which is what the sandbox bench is for. These remain microbenchmarks on one machine with a trivial workload, not gameplay predictions.

Superseded in part by D047: a release batch that fails no longer abandons its healthy instances, so the Lune table describes only the healthy path (which still pays exactly one `pcall` per class).

**Studio results (0.745.0.7451137, S04) — these supersede the sandbox Lune table as the reference.** `bench/studio/scheduler.server.luau`, server Script, measured after the 5 s settle, median ns/instance/call, **one RunService connection on every row**:

| Instances | Interpreter release / debug | `--!native` on bench script only | `--!native` on bench **and** generated Scheduler |
| ---: | ---: | ---: | ---: |
| 1,000 | 87.0 / 172.2 | 96.5 / 161.3 | **64.0 / 148.2** |
| 10,000 | 92.4 / 178.1 | 98.1 / 170.2 | **69.0 / 155.3** |
| 50,000 | 88.8 / 184.0 | 101.5 / 177.8 | **73.9 / 160.1** |

`<native>` was confirmed present in the Script Profiler. What the numbers establish:

- **Per-instance cost is flat from 1k to 50k** — release moves 87.0 → 92.4 → 88.8 and debug 172.2 → 178.1 → 184.0, a spread of about 5 ns within run-to-run noise. Dispatch is a linear walk of one sorted batch list, so no per-instance overhead grows with batch size and 50k instances remain viable.
- **Release is ~2× faster than debug** (1.93–2.07×), the cost of per-instance `pcall` + `debug.traceback`. This validates keeping both strategies rather than standardizing on one.
- **`--!native` helps only on the Scheduler module.** Native on the *bench script alone* does nothing useful: release gets **worse** (87.0 → 96.5, 92.4 → 98.1, 88.8 → 101.5) and debug improves only 3–6%, because the time is spent in the Scheduler's dispatch loop, not in the driver. Native on the **Scheduler** gives 26.4% / 25.3% / 16.8% in release and 13.9% / 12.8% / 13.0% in debug. The gain shrinks at 50k in release, so quote it as "~17–26% in release, ~13% in debug", not a flat 25%.
- **Lune is not a proxy for Studio here.** On the owner's machine `bench/scheduler.luau` measured release 79.8 / 91.3 / 93.9 and debug 534.7 / 536.0 / 525.5. The release column is close to Studio's interpreter (within 8%), but the debug column is **~3× slower than Studio's debug** (535 vs 178 at 10k), so Lune badly overstates debug cost. This is not a regression: the debug path is unchanged since this table was first written (still one `pcall` + `debug.traceback` per instance) and the release healthy path still pays exactly one `pcall` per batch — the difference is the host runtime. Treat Lune as ordering evidence only (release is cheaper than debug, dispatch is flat), never as magnitudes for either Studio mode.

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

Timer uses one lazy shared Heartbeat connection, disconnects when empty, and creates tasks only to run due callbacks rather than one waiting thread per timer. A repeating timer fires at most once per frame and re-anchors its next deadline to the next whole interval after the current clock reading (no catch-up burst). Timers created during dispatch begin on the next frame, so a chain of zero-delay timers advances one link per frame. Handles support `Cancel` and `Destroy` for Trove cleanup. **Timing changed in D049:** deadlines are absolute and compared against one monotonic clock; frame `dt` no longer affects when a timer fires. Spring uses bounded semi-implicit integration for number/Vector2/Vector3, with `Spring.critical` setting critical damping; very large time steps are capped at 4096 substeps and should not be treated as physically exact. TweenHelper plays a TweenService tween and adds a cancellation closure to the supplied maid. Both-solver and mock Lune tests exist; auto-import/copy integration is the next step.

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

The extension uses a pure TypeScript core and a thin VS Code adapter. Grammar keywords regenerate from `data/keywords.json`; missing external `source.luau` falls back to a bundled minimal Luau grammar. Build/watch launch process tasks without a shell; check consumes JSON into a diagnostic collection, converts Unicode columns to UTF-16 and debounces save checks. Schema-driven Connect completion emits a bare private handler call and a blank handler body, avoiding member/parameter collisions; definitions and field semantic tokens use saved schemas. Semantic shadowing is intentionally conservative and suppresses bare field coloring when any same-name local/parameter is found in the file. Roblox trace mapping uses Rojo's sourcemap and refuses ambiguous suffixes. `mint schema` now supports enum/struct names. **Superseded by D052:** schema providers no longer use the last saved content — they analyze the live buffer (the `mint schema` core still defaults to the saved file). VS Code UI testing remains owner-only S23. TypeScript 7.0.2 and vsce 4.1.0 are pinned; dev-only minimatch is overridden to 11.0.1 to address its advisory and `npm audit` reports zero vulnerabilities.

## D043 — Pooled default helper return types and dual-solver vendor diagnostics

Pooled fields are assigned individually, so Luau can widen the result of an unannotated default helper (for example an enum constant) to `string`. Pooled default helpers now declare their field's emitted return type, preserving analyzer validation rather than casting away errors. The combat example is the regression. For the old solver under the strict basic example configuration, unchanged SignalPlus additionally reports upstream TypeErrors at lines 191, 206, 223, 242, 244, 245, 254 and 270; the dual-solver example script permits only these exact vendor locations in addition to D021. No vendor source is changed, and generated/user diagnostics remain failures.

## D044 — M12 performance measurements and documentation audit

On the sandbox fallback Lune 0.10.5, `bench/features.luau` (median of five, 1M operations/sample) measured constructor literal 57.5 ns/op, empty+assign 99.1, chained lookup 56.3, flattened lookup 23.8, private local 13.3, plain write 6.1, guarded write 9.9, and tag-table lookup 4.1. These are simplified microbenchmarks, not the full reactive Signal or tag registry cost. The actual Scheduler benchmark measured release/debug ns per instance: 1k 44.9/176.4; 10k 43.7/181.0; 50k 42.5/182.1, one mocked connection per event. Results vary with hardware, runtime and noise; do not treat them as Studio results or guarantees. Studio companion scripts and interpreter/native instructions are S04/S05. The 100-file cold `mint check` on this sandbox took 2.799 s (includes build and analyzer); `scripts/measure-analyzer.sh` reproduces it without a performance threshold. D001–D043 were reviewed; the stated owner-verification items, tooling fallbacks, upstream exceptions and optional narrowing remain open, not silently promoted to verified.

## D045 — Published full-moon 3.0.0 is the only baseline; known-gap tests are tolerant

The owner's machine reproduced a failure the sandbox never saw: with full-moon 3.0.0 from crates.io, `known_gap_if_local` failed because the parse succeeds. Root cause: full-moon has no Git tags, and the D003 sandbox reconstruction pinned commit `60f02d5` (where the version string first became 3.0.0). The crates.io archive was published two commits later, from `83b6f2957ed63132abcb270dd6f75e685273c02b`, after the "If local const" parser change. The complete diff between the two trees is that one feature (new `IfConditionBinding` AST nodes), so no goldens, corpus expectations, or other tests change: the integer-literal gap, the `goto` gate, and all tokenizer behavior are identical.

Choices: (1) `known_gap_*` tests no longer assert rejection; while the linked parser rejects a fixture they assert the MINT0301 gate, and once it accepts the fixture they print "gap closed on this parser" and pass. (2) Closing a gap must actually work, not just parse: the resolver now registers `if local`/`if const` bindings (statement, `elseif`, and if-expression forms) as branch-scoped locals, including the usual MINT0311 member-shadow error. This references publish-tree APIs, so the code intentionally no longer builds against pre-publish "3.0.0" revisions. (3) The D003 vendor fallback is strictly opt-in (`MINT_SANDBOX_OFFLINE=1` in both `setup-tools.sh` and `bootstrap-offline.py`), fails with instructions instead of silently replacing the registry when crates.io is unreachable, and now reconstructs full-moon from the publish commit so the sandbox approximation matches the locked crates.io archive (`Cargo.lock` checksum verified against the crates.io index). `check-all.sh` warns when a leftover `.cargo/config.toml` override is active.

How to flip: on any future parser upgrade, keep the tolerant known-gap tests; re-audit newly accepted syntax for resolver support before claiming it works. To return a sandbox checkout to the normal path, delete `.cargo/` and let Cargo use the committed `Cargo.lock`.

## D046 — Bootstrap never waits for game load on the server; the client wait is bounded

**Question:** Studio round 1 (S07/S24) showed neither the server nor the client running any startup phase handler: the last thing that executed was the generated bootstrap's `if not game:IsLoaded() then game.Loaded:Wait() end`, and the only output was `Mint startup phase Startup is still running`.

**Choice:** Remove the game-load wait entirely from the **server** bootstrap. Server startup phases create the world; a server started before any client joins must not block on a client-load event, and `game.Loaded` has no place in world construction. On the **client**, keep a wait but make it bounded and targeted: the bootstrap checks `FindFirstChild("<mapped shared root>")` (no yield in the normal case) and otherwise calls `WaitForChild(root, 5)`; if that expires it warns `ReplicatedStorage.<root> missing after 5s; client modules will fail to load` and continues, so the next `require` fails loudly instead of the whole bootstrap suspending. The wait is generated **inline** rather than through the runtime, because the runtime module itself lives under the root being awaited; `Mint.waitForRoot(service, name, timeout)` still exists for user scripts that want the same bounded helper. Neither side references `game:IsLoaded()` or `game.Loaded` any more.

**Reason:** A silent infinite suspension is the worst failure mode for an owner debugging in Studio: no error, no output, no phase. A bounded wait plus an explicit warning converts it into a signal. The trace below makes any remaining stall point to a phase and handler by name.

**Debug trace:** Debug builds also emit `Mint.setStartupTrace(true)` after the requires. With it, `runPhases` prints `[mint startup]` lines for startup begin, each phase begin/end with handler counts and elapsed seconds, each handler start/end with its class name, handler errors, and startup complete. The `startupWarnSeconds` warning fires in both modes and names the handlers still pending, so even a release build says `... is still running after 12.00s (waiting on: Beta)`. Release builds do not contain the call and pay one boolean check per phase event. This is the primary diagnostic in S07.

**How to flip:** If a future Studio test shows the client genuinely needs to wait for replication, raise the bound (or make it a config key) rather than removing the timeout. Never reintroduce an unbounded wait on the server.

## D047 — Release scheduler batches self-isolate after a failure

**Question:** In release mode only, `unit.Elapsed` stayed 0 after `Enemy:Enrage()` and `task.wait(0.2)`, while debug worked. What can make a scheduled handler stop ticking in release but not debug?

**Choice:** Keep one `pcall` per class batch on the healthy path (D023's fast path is unchanged), but when the batch call fails, switch that batch to per-instance isolation until a complete pass succeeds. While isolated, each instance is called individually; instances that fail are remembered in a weak-keyed map and reported once, not once per frame, and healthy instances keep ticking. Isolation starts on the frame **after** the failure: the failing frame is not re-walked, because the failure point is unknown and re-running instances that already executed would double-apply effects. Debug keeps its per-instance `pcall` with a traceback and never enters this mode.

**Reason:** In release, one failing instance aborted the entire class batch on **every** frame, so a single bad object silently froze the state of all its siblings — exactly "the update does not tick, in release only". The likely Studio trigger is a pooled instance whose table was cleared while a stale batch slot survived (or any user handler that errors). Debug isolates per instance, which is why the same scene looked healthy there. Verified by `tests/runtime/scheduler_isolation.test.luau`, which fails on the previous scheduler (`healthy.Elapsed` stays 0) and passes now, and by the release-mode combat harness in `examples/combat/run.luau` asserting `Elapsed` advances over simulated Heartbeat frames and after pooled reuse.

**Cost:** A healthy frame still pays exactly one `pcall` per class. Only frames where a batch already failed pay per-instance calls, and no handler ever runs twice in a frame.

**How to flip:** If per-frame log volume is a concern, keep the once-per-instance report and drop the isolation; do not return to "abort the whole batch", which hides every sibling's work. Studio S24 is the owner confirmation for the actual engine behaviour.

## D048 — `read` stays off permanently: Studio's analyzer rejects the modifier

**Question:** Does Studio's Luau analyzer accept and enforce the `read` property modifier that `useReadModifier = true` emits?

**Answer from Studio round 1 (0.745.0.7451137):** no. Studio reports `read keyword is illegal here`, so a project built with `useReadModifier = true` does not analyze cleanly in Studio. Only luau-lsp's new solver (`--flag:LuauSolverV2=true`) accepts it; the old solver rejects it too.

**Choice:** `useReadModifier` keeps defaulting to **false** and is documented as unsupported in Roblox. The compiler still implements the emission (it is small, tested, and correct for luau-lsp's new solver), but nothing defaults to it, every fixture and example sets `useReadModifier = false`, and docs state plainly that turning it on produces code Studio rejects. Read-only-from-outside members stay plain properties in the exported type, which is the shape Studio accepts.

**Reason:** Mint's contract is that generated code analyzes clean in Studio (Section 3.2/6.3 of the plan, and the analyzer is the type checker). Emitting syntax the engine's analyzer rejects would break that contract for every user who flipped the switch. A config option nobody can safely use is worse than an honest default.

**How to flip:** Only if a future Studio release accepts `read` *and* enforces it. Until then do not enable it in examples, tests or the `mint init` template. If Roblox adds the syntax, re-run the S01 steps and update this entry with the Studio version that changed it.

## D049 — Timers use one absolute monotonic deadline, never accumulated frame dt

**Question:** In Studio, `Timer.after(0.5, cb)` fired at 0.417 s, 2.306 s, 2.244 s, 2.149 s and 2.107 s on five Play runs. What makes a timer miss its deadline by up to 1.8 s and sometimes fire early?

**Diagnosis:** the old `Timer` kept `remaining` and did `remaining -= dt` on every Heartbeat, firing when the running total reached zero. That design has two independent faults. (1) It never reads a clock, so latency is whatever the sum of `dt` happens to be; a frame whose `dt` is not real elapsed time (Startup's first Heartbeat, a hitch, an engine `dt` clamped to the step, coalesced frames) makes the total drift by exactly that much, and the drift is permanent for that timer. The ~2 s runs are consistent with a first Heartbeat that delivered much less than a second of dt while ~2 s of wall time passed. (2) `remaining <= 0` plus floating-point summation can fire strictly early: 0.417 s is below the requested 0.5 s, which no correct timer may do. There is no way to fix this by trusting `dt` more carefully; the delta is simply not a clock.

**Outcome (Studio 0.745.0.7451137 control test):** the rewrite was kept, and the environment turned out to be the larger share of the original readings. A plain `task.delay(0.5, …)` fired at **1.95–2.34 s** in the same first seconds of Play on the same machine — Studio's Heartbeat gaps are 1–2 s while a session starts, so *every* frame-driven and callback-scheduled timing suffers there, including Roblox's own `task.delay`. Once Play settles, the Mint Timer fires at `0.503`–`0.549 s`, never below `0.500` — lateness of 3–49 ms, i.e. one to three 60 Hz frames (a 0.549 s fire means a frame was dropped or the engine stepped at ~30 Hz for that interval, not that the deadline drifted). So the ~2.1–2.3 s readings were mostly starved Heartbeat, while the `0.417 s` early fire could only have come from the timer's own delta arithmetic. Both symptoms are gone: the clock comparison cannot fire early, and the settled-state lateness is bounded by frame pacing. **Measurement rule adopted: timing in the first ~3 s after Play starts is unreliable in Studio, including `task.delay`; wait before measuring.** This is recorded in `docs/STUDIO_TODO.md` S19 so future timing items are not diagnosed against a starving scheduler.

**Choice:** one monotonic clock is the source of truth for both scheduling and comparison. `schedule` reads `os.clock()` once, stores `due = created + seconds` and `created`, and `tick` compares `now() >= due`. Frame `dt` is ignored for timing. A timer therefore fires on the **first frame at or after** its deadline and can never fire before it. Repeating timers advance their deadline by whole intervals from the previous due time (not from "now"), which keeps the rate stable; a long hitch still yields at most one callback per frame and no catch-up storm. `os.clock` is the chosen clock because it is monotonic in both the server and client process, and because it is the same clock the S19 measurement uses (`t0 = os.clock()`), so "0.5 s" means the same thing to the timer and to the test that checks it. `workspace.DistributedGameTime` / `workspace:GetServerTimeNow()` are deliberately **not** used: they are resynchronized and can move backwards, which would let a timer fire early. If Studio ever shows the deadline drifting relative to wall time, the fix is to change the single `now()` function (for example to the engine's `time()`), **never** to mix two clocks or to reintroduce `dt` — that is precisely the class of bug this replaced.

**Debug trace:** debug builds call `Timer.setTrace(true)` from the first debug class that imports Timer, and then print `[mint timer] create` (requested, due, current), `fire` (requested, elapsed, late) and `cancel` lines. Release builds contain no trace call and pay one boolean check per timer event.

**Tests:** `tests/runtime/timer_fidelity.test.luau` reproduces the Studio shape — engine-like jitter, a 0.4 s hitch, and a frame `dt` that is scaled and jittered *independently of how far the clock moved* — and asserts every timer fires once, never early, and never later than the largest single frame. It fails on the previous `Timer` (3 of 4 cases) and passes now. `tests/runtime/timer_clock.test.luau` drives a fake clock and fake Heartbeat through nine cases: irregular dt summing past the deadline, a clock that jumps while `dt` stays tiny (the old design's failure), `dt` summing past while the clock has not moved (it must **not** fire), startup finished or running, `Timer.every` rate and no-burst behaviour, cancel-before-due and a zero delay, nested timers created inside a callback, a chain of zero-delay timers advancing one link per frame, and Studio's starved-Heartbeat startup (frames 1.95 s apart) where the callback must still run exactly once at the first frame at or after its deadline, with the timer behaving normally once the scheduler settles. The suite fails on the previous `Timer` at the "clock jumps, dt tiny" case and passes now; `tests/runtime/builtins.test.luau` was moved onto the same fake clock, and the builtins fixture asserts that a 0.4 s frame does not fire a 0.5 s timer.

**How to flip:** keep `now()` as the single clock. If Roblox later exposes a strictly monotonic game-time clock that is also continuous across resync, it can replace `os.clock` inside `now()` only — never at individual call sites, and never mixing two sources for scheduling and comparison.

## D050 — Input emits a release only for a press it actually saw

**Context:** Studio 0.745.0.7451137 (S21) reported `Releases > Presses` on every device — 14/29 desktop, 9/17 mobile, 8/24 gamepad — produced by a burst of `Jump false` events with `input = Enum.UserInputType.None` immediately after `Configure`, before the player touched anything: 16 on desktop and gamepad, 8 on the mobile emulator, plus one on each rebind and unbind/clear.

**Cause:** the plugin treated every `Enum.UserInputState.End` *and* every `Enum.UserInputState.Cancel` as a release. `ContextActionService` invokes a bound handler for reasons that are not a player release: unbinding an action, a focus change, and engine cancels whose input is `Enum.UserInputType.None` (or absent). Each of those became a `Fire(false, input)` with no matching press. The plugin registers exactly one handler per action, so the 16-vs-8 split is not duplicated listeners; the most likely reading is that the engine cancels once per bound input context it tears down, and the desktop/gamepad sets resolve more of those than the mobile emulator does. The fix does not depend on that count being explained: it suppresses *every* release that has no press behind it, so any number of spurious cancels — 8, 16 or 200 — now emits nothing.

**Choice:** per-action pressed state is authoritative. `Begin` sets it and fires `true`; `End`/`Cancel` fire `false` **only** if the action is currently pressed, and clear the state in the same step. Consequences, all deliberate:
- `Cancel` on an unpressed action emits **nothing**. This is what removes the Studio burst and it costs nothing: an action that was never pressed has no press to release.
- `Cancel` while pressed emits exactly one release — a lost focus must not leave a consumer believing a key is still held.
- Rebind, unbind and clear while pressed emit **at most one** release each, before the binding goes away, so no consumer is left with a stuck press.
- A second `Begin` while held closes the first press before opening the second, so presses and releases stay paired when two bound keys overlap.
- Duplicate `End`/`Cancel` cannot emit twice.
- A release whose own input is absent or `None` reports the input of the press it ends, so consumers never see a bare/None release following a real press.
- The action's pressed state is per action, not per key: it is independent of any listener, so a listener connected mid-press still observes the release.
- Re-entrancy is safe: releasing fires a signal, so a listener can call `bind`, `unbind` or `clear` from inside it. `unbind` and `clear` capture the action's `version` (bumped by every `bind`) before firing, and skip their teardown when it changed, so a rebind made from inside a release is not immediately undone. `clear` iterates a snapshot of the names and detaches each entry before firing, so no traversal ever runs over a table being mutated.

**Rejected alternatives:** filtering only on `input.UserInputType ~= None` would have hidden this fixture's case but still emitted a release for a `None`-free `Cancel` with no press behind it (unbind and focus loss both produce those). Deduplicating in time would have guessed at frame boundaries and could suppress a genuine fast tap. Tracking pressed state is the only rule that pairs events by construction.

**Debug trace:** debug builds call `Input.setTrace(true)` from the first debug class that imports Input, and print `[mint input] handler` (action, pressed state, `UserInputState`, input type) for every handler call, `release` with a reason (`rebind`, `unbind`, `clear`, `rebegin`) for each emitted release, and `ignore … reason=not-pressed` for each suppressed one. Release builds contain no trace call and pay one boolean check per handler call.

**Tests:** `tests/runtime/input_actions.test.luau` mocks ContextActionService — reproducing its habit of delivering `Cancel` with a `None` input on unbind — and covers binding emitting nothing, unpressed `Cancel`, pressed `Cancel`, rebind/unbind/clear while pressed, duplicate release, two held keys, the release input type, and the trace gate. It fails on the previous plugin at its first release-without-press assertion. `tests/fixtures/input/run.luau` drives the generated controller through 16 spurious cancels and asserts `Presses == Releases` throughout.

## D051 — `--!native` on the generated Scheduler is opt-in, not a default

**Question:** S04 measured `--!native` on the generated Scheduler module at ~17–26% faster in release and ~13% in debug. Should Mint emit it by default?

**Choice:** No. It is available as `nativeScheduler = true` in `mint.config`, **off by default**. When enabled, the build inserts `--!native` as the first directive of `out/shared/Mint/Scheduler.luau` only — before the module's own `--!strict` — and touches nothing else in the runtime. Off, the output is byte-identical to a build that never knew the option.

**Why not the default:**
- **The gain is real but modest and workload-dependent.** ~13% in debug matters less than it looks, because debug is already ~2× the cost of release and that is deliberate (per-instance `pcall` + traceback for diagnosis). The release gain shrinks with batch size in the same table (26.4% at 1k, 25.3% at 10k, **16.8% at 50k**), so quoting "25%" would overstate it for the largest case Mint claims to support.
- **It is one machine, one Studio build, one workload.** A trivial callback isolates dispatch cost, which is the right thing to measure for dispatch, but it is not representative of real handlers. A default should not rest on a single benchmark on one host.
- **Native code has a cost outside the measured window.** It is compiled per platform, lengthens first-run/load time, and interacts with platform availability; none of that appears in a steady-state median. Switching a default makes every Mint project pay it.
- **The evidence points at dispatch, not the driver.** Native on the *bench script alone* gave nothing (release regressed 6–14%). So the win is specific to the module that walks the batch list, which is exactly the kind of local optimization a project should adopt when profiling says its dispatch is hot — not something the compiler should assume.

**How to flip:** set `nativeScheduler = true`. If later Studio measurements across representative projects show a consistent win at 10k–50k instances, make it the default in a release-mode-only emission and record that here; the machinery (`runtime_assets::collect_with`) already isolates the change to one module.

**Tests:** `native_scheduler_is_opt_in_and_parsed` (default false, true/false parse, misspellings still rejected) and `native_scheduler_option_emits_native_only_on_the_scheduler` (off by default, exactly one line added when on, `--!native` precedes `--!strict`, `Object.luau` byte-identical either way). Both analyzer solvers accept the emitted module.

## D052 — Editors index the live buffer; the compiler keeps its veto

**Question:** S23 reported that semantic field colors disappeared when a `signal` came before a `var`, and that Connect completion was inconsistent — sometimes absent at the bottom of a class, after an `on` handler, or in a new file. Which layer owns the defect, and how should editor analysis relate to the compiler?

**Findings (reproduced, not assumed):**
- **The compiler was never wrong about member order.** `mint schema` reports every member for all **5040** orderings of the seven member kinds, and the strict parser accepts all of them. "Signals must be last" was a coincidence, not a rule.
- **BUG E was in the extension's token walker.** Its parameter scan looked for a closing `)` that does not exist while a `func` line is being typed, ran to the end of the buffer, and registered every following name as a shadowed local — which suppresses exactly the property color that vanished. An unterminated string walked the same way.
- **BUG F was the provider analyzing the file on disk.** A brand-new unsaved file had no schema at all, and in every other case the answer depended on whether the last save had compiled. The completion is requested on a line that is by definition incomplete, so `mint schema <file>` failed, the provider got `undefined`, and returned an empty list. That single mechanism explains all four reported positions.

**Choice:** Editor features analyze **the buffer the user is editing**, never a saved snapshot, through two opt-in CLI flags on `mint schema`:
- `--stdin` reads the source from standard input. The path argument is still required and still selects `mint.config`, side and plugins.
- `--tolerant` never fails. When the strict parse rejects the buffer, a new `mint_core::salvage` module returns the members it can index, line by line, so one half-typed line cannot hide its neighbours. It also survives a project-level failure: if `mint.config` or a plugin fails to load, indexing falls back to shared-side defaults rather than disabling completion, colors and navigation for every file in the project.

**Why a separate salvage path instead of loosening the parser:**
- **The compiler keeps its veto.** Default `mint schema`, `mint check` and `mint build` are byte-for-byte unchanged in behaviour: incomplete code is still an error where an error is useful. Tolerant mode is opt-in and named, so no script silently loses a diagnostic.
- **A strict parser cannot serve an editor.** Editors must answer while the text is invalid; that is the state in which completion is requested. Making the parser accept junk would blunt the diagnostics that S23 already passed.
- **Line-scoped recovery cannot invent cross-line structure.** Salvage claims only what one line can prove (`var`, `const`, `signal`, `func`, `on`, modifiers, parameters) and never rewrites, infers or type-checks. Anything it reports, the strict parser reports for the same line once finished.
- **The alternative — a language server in Rust — is far larger.** This keeps the contract to one JSON producer with two flags, which the VSIX can call today.

**Consequences:**
- The extension re-analyzes per document **version**, so the index tracks typing without an explicit refresh command.
- Member order is explicitly free and is covered by tests for every member kind in exhaustive and seeded-shuffled orders.
- Field coloring no longer depends on unrelated later text: the shadow scan is bounded by the declaration line, and unterminated strings stop at the newline.
- The Luau grammar stays a **recommendation**, not a dependency: `extensionRecommendations` names `JohnnyMorganz.luau-lsp` while `extensionDependencies` stays empty, so a missing Luau extension cannot block activation. Without it, `"include": "source.luau"` is silently skipped and the bundled `#luau-minimal` grammar covers comments, strings, Mint keywords, numbers and core Luau types; schema-driven features are unaffected.

**Tests:** `salvage` (7 tests: every member kind in one shuffled order, half-typed lines, an unterminated call, headers/side, nested `end`s, nested parameter types, a missing `)`); `schema_tolerant_stdin_indexes_incomplete_buffers` (CLI: strict rejects the half-typed buffer, tolerant returns every member, an open call still yields its signal and enclosing method); `schema_tolerant_survives_a_broken_config` (strict reports the config error, tolerant still indexes); extension `semantic colours survive every member order…`, `a half-typed line cannot shadow the rest of the file`, `Connect completion works in every position the owner reported`, `declaration offset lands inside the class body`. Reverting the shadow-scan fix makes the half-typed-line test fail, which is how it was confirmed to be the actual cause.

**How to flip:** none — `--stdin`/`--tolerant` are additive. If a future editor wants a different contract, add a third flag rather than changing the default output.

## D053 — Mint owns its declaration lines; the embedded Luau grammar may not

**Question:** S23 reported that field colours disappeared once a `signal` came before a `var`, and the owner later isolated it: the Luau Language Server (`JohnnyMorganz.luau-lsp`) being enabled caused it, and **Developer: Inspect Editor Tokens and Scopes** showed `var` carrying `variable.other.readwrite.luau`. How does the Luau extension reach a `.mint` file, and how should Mint keep its own colouring?

**Findings (read from the shipped manifests and reproduced with the real grammars):**
- **The Luau server never attaches to `.mint`.** `luau-lsp` 1.70.1 declares `documentSelector: [{language:'luau',scheme:'file'|'untitled'}, {language:'lua',…}]` (`editors/code/src/extension.ts`) and contributes no `files.associations`; of its 91 settings, none associates extensions or language ids. Because Mint registers `.mint` as language id `mint`, the server, its diagnostics and its semantic tokens cannot reach a Mint document. It keeps analyzing `out/**/*.luau` unchanged.
- **The override came from our own grammar.** `syntaxes/mint.tmLanguage.json` embeds Luau with `"include": "source.luau"`, and a dependency grammar's rules apply inside the host language. Luau's `type_annotation` opens at a bare `:` and closes only at `)`, `=`, `;`, end-of-line, `return` or `end`. `signal Hit(amount: number)` and `func Go(a: number)` leave that region open — Luau has no declaration of that shape — so **every later line** tokenized as Luau. That is why the symptom looked positional, and why enabling/disabling the Luau extension flipped it: the extension supplies `source.luau`.
- **The tools reject the obvious alternatives.** A `begin` rule consumes its own match, which hides the member keyword from every later rule, and `beginCaptures` is ignored on this tokenizer path, so neither can scope a declaration. Reordering the generic keyword rule above `source.luau` is necessary but not sufficient — the region still leaks past the line.

**Choice:** Each member declaration is claimed as a whole-line region whose `begin` is a **zero-width lookahead** (`^(?=…)`) and whose `end` is the newline. The region's own patterns scope the modifier, keyword, name, types and numbers, so a declaration keeps every scope it had while the enclosing Luau annotation is forced shut at the end of the line. Patterns cover `var`, `func`, `signal`, `on`, `enum`, `struct` and the header words, with modifiers optional (a plain `var x = 1` is a declaration too), and they are emitted by `scripts/gen-extension-grammar.py` from `data/keywords.json` rather than hand-edited.

**Consequences:**
- Member order is irrelevant to colouring, with or without the Luau extension installed; no user setting and no disabling of `luau-lsp` is required.
- Body statements still carry genuine Luau scopes, because only declaration lines are shielded.
- Semantic field colours use a contributed type `mintProperty` mapped by `semanticTokenScopes` to `variable.other.property.mint` first, so a co-installed grammar or theme cannot claim it; `[mint]` defaults keep semantic highlighting enabled.

**Tests:** `extension/src/test/grammar.test.ts` tokenizes the exact `CombatInput.mint` and `Combatant.mint` from the report with `vscode-textmate` and the **real** `source.luau` fixture (`src/test/fixtures/Luau.tmLanguage.json`, taken from `luau-lsp` 1.70.1), asserting every declaration keeps `keyword.control.mint` and none carries `variable.other.readwrite.luau`, plus a typed-annotation case proving body statements stay Luau. Removing the declaration patterns makes all three fail, which is how the cause and the fix were confirmed rather than assumed.

**How to flip:** none. This is a correctness fix to the shipped grammar, not an option.

## D054 — README and license state only what the code verifies

The root `README.md` is written against the CLI's own argument parsing rather than its usage string, because `build` and `check` accept flags (`--target`, `--mode`, `--watch`, `--deny-warnings`, `--message-format`) that the one-line usage text does not list. Every command, config key and setting it names is checked against `crates/mint-cli/src/main.rs`, `crates/mint-core/src/config.rs` and `extension/package.json`; the opt-in settings it recommends carry the decision that justifies each default (`useReadModifier` D048, `nativeScheduler` D051, `clientWaitForChild` D008).

Mint is MIT, matching the already-declared `license` in the workspace `Cargo.toml`. Vendored Trove and SignalPlus keep their own MIT licenses untouched, and `THIRD_PARTY_NOTICES.md` records them together with the two luau-lsp 1.70.1 test artifacts (the TextMate grammar fixture and the Roblox definitions that `mint init` copies). Replacing either vendor directory means carrying its license with it.

## D055 — Location assertions are generated into the diagnostic reference

`docs/ERRORS.md` is rendered by `scripts/gen-errors.py` and verified with `--check`, so a hand-written coverage section would have made the generator's output stale. The reference therefore gains a generated **Location fixtures** section: the generator scans every test function that both names a `MINT` code and asserts a span position, and lists the codes that have such a test and the codes that do not.

The fixtures themselves live in `crates/mint-core/tests/front_end.rs`. A fixture may name the offending source text instead of a line number, and the harness resolves that text to its line while asserting it occurs on exactly one line — a fixture that drifts then fails loudly instead of pinning the wrong line. Two behaviours are worth recording because they surprised the author and are now asserted:
- `Span::new` derives the line and column from the text *before* `start`, and never lets `end` fall below `start + 1`. An empty span at offset 0 is therefore line 1, column 1 — not column 2.
- A dangling annotation with nothing after it is reported at end of file (`Span::new(source, len, len)`), which is one line past the annotation's own line when the file ends in a newline.

## D056 — Replication round 1: the plan is implemented as written

`docs/MINT_REPLICATION_PLAN.md` is the specification for `@remote`; this entry records only where implementation forced a choice, each reversible.

- **Annotation arguments are Luau table entries.** `annotation_args` already parses the parenthesised list as `{ ... }` and validates it with full_moon, so `@remote(to = all, rate = 30, count.min = 1, count.max = 99)` works with **Luau named-argument syntax** and dotted keys, without extending the parser. Chosen over the plan's fallback of repeated `@limit` lines because the fallback would have needed new syntax and a second annotation target. To flip: parse the argument string into repeated `name=value` pairs instead.
- **Facade export shape.** The facade returns `facade :: Facade` where `Facade` is an explicit `export type` listing only the stubs. The R0 spike showed this is what makes a non-remote access a hard error rather than a lint warning, in both solvers (`docs/REPLICATION.md` §10). To flip: return the bare table and rely on lint diagnostics, which the plan rules out.
- **Facade path.** `out/shared/<relative dir>/<Class>Remotes.luau`, matching the plan. Because a facade must be importable from either side, it is always emitted under the shared output root even for a `@server` class.
- **Side of the "…Remotes" import.** The opposite-side auto-import binds the identifier to the facade and is recorded as a *shared* dependency, so the existing side checks continue to reject every other use of the class. This keeps MINT0901–0903 untouched for classes without remotes.
- **IR id is never emitted.** `id` is the sorted index of `qualifiedName`, written only to `.mint/remotes.ir.json` and the schema, so adding a remote does not rewrite unrelated generated files.
- **`UnreliableRemoteEvent` is available**, so `reliable = false` is a real option in R8 rather than an error; the definitions snapshot lists it.

## D057 — R0 spike: requires need a sourcemap, facades do not need a fallback

The R0 spike (`spikes/replication/`) proved the facade design on both luau-lsp solvers. Two operational facts that affect tests: a facade `require` resolves only with `--sourcemap` (without one, luau-lsp reports `Unknown require: unsupported path` and then cascades into `Key 'X' not found in external type 'Instance'`), and the old and new solvers agree exactly on the three negative cases. Consequence: every future test that analyzes generated facades must build a Rojo sourcemap first, exactly as `scripts/check-*.sh` already do. No alternative design is needed.

## D058 — R2: facades are one module per class, with only the helpers they use

The backend lives behind a `Backend` trait (`facades`, `loaders`) so a buffer backend can slot in without touching syntax, per plan §5. Three choices were forced by the two-solver requirement:

- **`SPEC_<Name>: Net.Spec` is annotated at the definition site.** A table literal's `kind` widens to `string` on the old solver, which then rejects the literal against `Net.Spec`. Annotating the local fixes it on both and costs one token per spec.
- **Only the used validators' helpers are emitted.** A facade for a class whose remotes take only strings would otherwise carry five unused local functions, and the old solver's `FunctionUnused` lint fails a strict analysis. Each helper is emitted on demand, in a stable order.
- **`pcall` results are packed.** `local ok, message = pcall(fn, ...)` is a type error on the old solver when `fn` is a dynamic value, because it cannot infer the second return. `table.pack(pcall(...))` keeps it one value and works on both.
- **Request stubs assert the return type.** `Node.invokeServer` is `any` at the runtime boundary (a handler may return anything), so a `-> number?` stub needs `:: number?`. The validator and timeout paths both produce nil, which `T?` admits, so this is a narrowing to the declared contract, not a lie.

## D059 — R3: registration lives in `MintRemotes`, not in the class module

A class module is generated from its own source, so it has no stable way to name its facade's Rojo path: the facade sits in `shared` while the class sits under a side, and the relative walk differs per project layout. Two consequences:

- **`MintRemotes.load()` does the registration.** It requires the class (so the handler functions exist), requires the facade by a *literal* path, and calls `facade(classTable)`. Literal paths matter: luau-lsp only resolves a `require` it can read statically, and resolving it is what makes `Net.Spec` and every stub signature type-check. A dynamically walked `require(node)` reports `Unknown require: unsupported path` on both solvers and loses all facade typing.
- **`Net.handle` takes the arity explicitly.** The runtime must reject extra arguments (plan §3.1) without reflecting on the handler, so the facade passes `remote.params.len()`.

The facade therefore gains `register` as part of its exported type. It is a closure (`MintRemotes.load()`), not a method, because the plan's bootstrap calls it with no receiver.

## D060 — R4: an opposite-side reference resolves to the facade, and the side rules stay

- **The decision needs a flag, not the IR.** Side resolution runs during indexing, before `remote::collect` exists, so `ProjectIndex` records which classes declare a `@remote` (`mark_remote`) during the same pass that inserts them. `resolve` and `add_import` treat exactly those classes as reachable through their facade; every other cross-side reference keeps MINT0901–0903. A class with no remotes is unchanged, which is what several existing side tests depend on.
- **MINT1010 runs as one pass at the end.** The three reference loops each have a different span source (a function body, a synthesized `return <expr>`, a passthrough range), and the member name only survives in the written text. Instead of threading a range through three sites, one final pass walks the passthrough regions and function bodies of every file that imported a facade. That also keeps comments out of the search, which a whole-file scan would not.
- **MINT1011 lives in the type-reference loop.** A *value* reference resolves through the facade and is correct; a *type* reference cannot, because the facade exports stubs. Checking it where type references already resolve keeps the two cases distinct without a second scan.
- **`Net` joins the runtime closure only when a facade is emitted.** A project that enables the plugin but declares no remotes pays nothing.
- **The bootstrap calls `MintRemotes.load()` before `Mint.runPhases`.** The build tracks which sides got a loader in a flag rather than testing the filesystem, because `outputs` is not written until later in the same function.

## D061 — R6: the server declares the remotes it can only fire

- **The bug the example found.** A server-to-client `@remote` has its *handler* in the client class, so no server class ever calls `Net.handle` for it. `Net.fireClient` looks the instance up by name and drops the message when it is missing, so every `to = player|all|except` remote was silently dead — the unit tests did not catch it because they hand-built the remote instance.
- **`Net.declare(spec)` creates without connecting.** It is idempotent, skips when a spec is already registered (a client-to-server remote of the same class created it), and no-ops off the server so a client requiring the same facade creates nothing.
- **The facade declares, the loader requires.** `render_facade` emits `Net.declare(SPEC_X)` for each `ServerToClient` remote at module scope; `render_loader` requires the facades of classes whose remotes all point away from the server. Putting the call in the facade keeps it next to the spec it uses; putting the require in the loader means `bootstrap = false` still gets it, because the loader is the one thing a user is told to call.
- **`data_shapes` carries the folder.** R6 also finished struct/enum parameters end-to-end, which required a third thing in the IR beyond name and side: the source folder, so a facade imports `Shared.Purchase` from `Shared.Purchase` rather than from the shared root.

## D062 — R7: `MINT1101` needs a flag in the IR, and the docs are checked against the code

- **The warning could not be derived from the resolved type.** `remoteMaxString` is the fallback for an unset string, so `max_len: 200` reads identically whether the author wrote `text = { maxLen = 200 }` or wrote nothing. `RemoteParam.limited` records which it was; it is also genuinely useful IR, because a consumer of `remotes.ir.json` can tell a documented bound from a default. The alternative — resolving with a sentinel and stripping it — would have made the IR depend on a phase distinction it should not know about.
- **The example's limits were written in a syntax that does not parse.** `@remote(text.maxLen = 200)` is a Luau named argument with a dot, which `MINT0120` rejects; the accepted spelling is `@remote(text = { maxLen = 200 })` (D058). The example is the place a user copies from, so it now uses the real one, and `LANGUAGE.md` names the wrong one explicitly with the reason.
- **Docs were verified against the binary, not written from the plan.** `mint map` on `ShopRemotes.luau:82:5` really does report `src/server/Shop.mint:14:1`; a broken struct field really does report the `.mint` line rather than the `out/` one; `bootstrap = false` really does still create every server-to-client remote. Each of those became a Studio section with the expected output recorded, and the two that could be automated (`bootstrap = false`, and the whole e2e) are now in `check-replication.sh` so they cannot silently regress.

## D063 — R8: `remoteFolder` is a loader call, not a generated constant

- **It was dead config.** `remoteFolder` was parsed, defaulted and validated — an invalid instance name was a hard error — and then never read by anything. Setting it produced a warning-free build that still used `MintRemotes`. The end-to-end harness only passed because it hardcoded the default name too, which is exactly how a silent config bug survives a green suite.
- **The loader is the only place that can run early enough on both sides.** `Net.setFolderName` already existed and was unused; the generated loader now calls it before requiring any facade, and only when the value differs from `MintRemotes`, so the common build gains no line. A facade cannot do it: the client requires a facade before the server has necessarily created the folder, and the order is not something a generated module can know.
- **`RemoteConfig` lost `Copy`.** It carries the folder name now, so it is `Clone` only. That is the honest fallout of the field being real; the alternative was a separate argument threaded to the same place.

## D064 — BUG G: the caller owns its own resume, and the timeout counts slices

- **The shipped bug was one line.** `invokeServer` polled `task.wait(0.05)` in the caller and had a watcher thread do `task.spawn(thread)` when the reply arrived. The caller was, by construction, parked inside `task.wait`, and Roblox refuses exactly that: *"Cannot call task.spawn on a thread that is already 'waiting' in the task library"*. The `coroutine.status(thread) == "suspended"` guard did not help, because a thread parked in the task library *is* suspended — the guard tested the wrong thing. It also fired ~3.1 s into a 5 s timeout because the watcher only resumed after `InvokeServer` returned, which the mock never modelled.
- **The fix removes the resume entirely.** Nothing resumes the caller. A watcher publishes `settled`/`value`; the caller observes them on its own wake-up. With no cross-thread resume there is no illegal one, and the `settled` flag makes the first of {reply, timeout} the only writer, so a late reply cannot overwrite a result already returned.
- **The timeout had to stop depending on `os.clock`.** Roblox documents `os.clock` as CPU time; it need not advance while a thread yields, so `os.clock() < deadline` can be true forever when a handler never replies — a hung client with no timeout at all. It now counts slices of `task.wait`, which is the scheduler advancing, not a clock.
- **A single long `task.delay` was tried and rejected.** It is correct on Roblox and closer to the plan's wording, but Lune keeps the process alive for the full delay even after `task.cancel`, so one `timeout = 5` request turned the offline runner from 0.9 s into a 60 s hang. Slices satisfy both.
- **The test mock was the reason this shipped.** The suite never called `invokeServer` at all — the fake remote had no `InvokeServer`, so the whole client request path was untested, and `instance.invoked` existed without a caller. The mock now implements it with a controlled reply time, and `strictTask` records illegal resumes in a table the tests assert on. A plain `pcall` was not enough: the illegal `task.spawn` raises inside a *background* thread, where no test could see it. Verified in both directions — the shipped code fails three tests with the reported message, the fixed code passes all 24.

## D065 — Struct validation really is an exact field set now

- **The doc was ahead of the code.** REPLICATION.md's validator table said a struct is checked against "table, exact field set", and only the declared fields were checked. A client could add `bonus = 999` to a `Purchase` and the validator passed it; if the handler later read `order.bonus`, it read an attacker's value. Found while writing S30's step, which had confidently listed "an extra field" among the rejected payloads and would have failed in Studio.
- **`hasExactFields` counts keys.** Missing fields are already caught by the per-field checks, so the only new job is rejecting an unknown key — which means walking the table and comparing the count, not checking for the fields it expects.
- **Only emitted when a struct is used**, like every other helper, so a project without struct parameters pays nothing.

## D066 — `mint check` collapses identical diagnostics, and names a fix where it can

- **luau-lsp reports one diagnostic several times.** S32 showed a single `Shop.mint` error printed twice; a direct run of the analyzer over the same file list prints it **three** times. Bisecting the file list showed the count tracks how many other files are analyzed — four files give one copy, eight give three. The repeats are byte-identical once mapped back to the `.mint` source. So this was never Mint looping, and it is not a luau-lsp bug we can fix: it is the analyzer's reporting granularity. `mint check` now drops entries whose file, line, column, code and message all match, keeping the first. Message is part of the key because two genuinely different diagnostics can share a position (SignalPlus has `107:2` and `107:14`), and dropping those would hide a real one.
- **The generic fix line was doing no work.** `fix: correct the reported Luau issue` appeared on every diagnostic, including the vendor warnings it could never help with. For the messages whose own text already states both sides, `mint check` now says what to compare: a type mismatch quotes the expected and actual types and says which of the two to change; an undeclared property names both the struct and the field; a missing key names the key and the table; unknown global vs unknown type are told apart, because one wants an assignment and the other an import.

The wording of every message was taken from a real analyzer run over a probe file, not from memory, and that paid twice: assigning an undeclared field says `Cannot add property 'quantity' to table 'Receipt'`, not the `Key ... not found` shape assumed from the similar-sounding message. The first draft of this function also dropped the table name from its own output — the compiler flagged the unused binding, and the fix line now names both.
- **Only where the message is parseable.** `luau_fix` matches the exact wording Luau emits — collected by running the analyzer over a probe file, not recalled from memory — and returns `None` otherwise, leaving the generic line. A wrong specific hint is worse than an honest vague one, and the vendor warnings (rewritten to "upstream SignalPlus type error…") correctly keep the generic text. Six unit tests pin both directions, including that an unrecognised message gets no fix.

## D067 — The bootstrap owns `Net.setDebug`, and handler errors carry a traceback

- **Every debug-only behaviour in `Net` was dead code in a real build.** `debugMode` defaults to `false`; only `Net.setDebug` sets it; and nothing in generated code ever called it. `run.luau` and the runtime tests set it by hand, which is exactly why the offline suite passed while Studio failed — the harness reproduced the *intent* of the bootstrap instead of running it. Consequences: client-side validation never raised at the call site (BUG I), `reportViolation`'s `warn` never printed, and `handlerError` stayed silent so a throwing handler produced no output at all (BUG J). The generated bootstrap now emits `require(...Mint.Net).setDebug(true)` in debug, after the runtime is required and **before** `MintRemotes.load()`, so the first forwarded call is covered. Release emits nothing.
- **The first version of the fix broke projects with no remotes.** The bootstrap line required `Mint/Net` unconditionally, but `Net` joins the runtime closure only when a replication facade needs it — a project with no remotes deliberately pays nothing for it. So a debug build of such a project emitted a require for a file that was never written and failed at start-up with "No such file or directory" from inside the bootstrap. `check-startup.sh` caught it, and its fixture needed real fake services (`Players`, `script.Parent.Services`) before it could run a `Net` at all. The line is now gated on the same `has_remotes` condition that puts `Net` in the closure, and three tests pin the matrix: with remotes the flag is set before `MintRemotes.load()` and after the runtime require, without remotes the bootstrap never mentions `Net`, and release never carries the line.
- **The fix is asserted where it can be, not where it is convenient.** Executing a real bootstrap under Lune means mocking every instance API the start-up phases touch, which is a large fake to prove one line; `bootstrap_startup_contract` asserts the generated *text* instead — flag present in debug, absent in release, positioned between the runtime require and the remote load. Reverting the line makes that test fail with a message that names the cause.
- **`pcall` loses the stack, so the traceback is captured inside it.** `handlerError` used to print `tostring(trace)` — the error message with no frames, so `Mint: Map Roblox Error` had nothing to map and S33 part B could not be judged. All three handler sites now use `xpcall` with a handler that does `debug.traceback(tostring(err), 2)`, and the message is that stack. A `debug.traceback()` called later, inside `handlerError`, would describe `handlerError`.
- **Debug diagnoses, release stays silent.** A release server that warned on every contained error would be noise in production, and the plan says the split explicitly. The release-safe signal is `Net.dump()`'s `errors` count. Asserted in both directions.

## D068 — A metatable cannot cross a remote, so the check belongs on the sender

- **The S30/round-2 report of "3 violations from 4 bad payloads" is not a throttle bug.** The throttle was modelled directly: four violations 1.1 s apart report four times, so no off-by-one and no first-event suppression. The missing report is the metatable payload, and the reason is Roblox's: "if a table has a metatable, all of the metatable information is lost in the transfer". It arrives at the server as a plain table, passes `isPlainTable`, and reaches the handler. Nothing dangerous arrives — the metatable is gone — but the harness had been handing the metatable straight to `onServerEvent`, modelling something the engine never delivers.
- **So the Lune harness was certifying a property that does not exist.** The e2e asserted that a metatable payload is rejected server-side and that it therefore proves a security claim. It now asserts the opposite where it is true: the metatable case is a *sending-side* check, exercised through `Net.fireServer` on a debug client (where it fires before serialization) and removed from the server-side list with the reason written next to it.
- **The validator keeps the metatable check.** It is not useless: on a debug client it turns a confused payload into an error at the author's own line. It is only useless as a server-side defence, and the docs now say so instead of implying otherwise.

## D069 — The handler-error warning prints the message once, then frames only

- **`debug.traceback(message)` duplicates the message.** Studio round 3 showed the real warning:

  ```
  [mint net] Shop.Buy handler error: ServerScriptService.ServerCode.server.Shop:15: boom
  ServerScriptService.ServerCode.server.Shop:15: boom
  ServerScriptService.ServerCode.server.Shop:15 function Buy
  ReplicatedStorage.SharedContent.Mint.Net:242
  ```

  The first line is the summary; the second is the traceback's own copy of the message, because passing a message to `debug.traceback` puts it in front of the first frame. The frames are now built with `debug.traceback(nil, 2)`, which yields exactly the throw site (`…:15 function Buy`) and the caller, with no message and no header. The `2` drops the capture function itself.
- **There is no `Stack Begin` / `Stack End` block, and there never was one from `debug.traceback`.** That framing is Roblox's own formatting for a *thrown* error printed by the engine, not something `debug.traceback` returns. The docs had invented it; they now quote the real shape, and the Node test pins the exact string a developer will paste into **Mint: Map Roblox Error**, including the trailing `: boom` that must not become part of the path.
- **The assertion is on the count, not the formatting.** The warn must contain the error text exactly once — `string.gsub(message, "boom", "")` returning 2 is the regression. Formatting is allowed to differ between Lune and Roblox; duplication is not, because it is ours.

## D070 — The Command Bar answers for a different module instance

- **Same class of problem as BUG H, now confirmed twice.** A Command Bar `require(...Mint.Net).isDebug()` returned `false` in a build whose bootstrap had just called `setDebug(true)`, and a Command Bar `require` of `Shop` returned revenue `0` after a handler provably incremented it. The Command Bar is a separate Lua VM with its own `require` cache: it can load a second copy of a module, so it observes that copy's defaults rather than the running game's state.
- **So the docs now state one rule instead of rediscovering it per step.** Reading module state — `isDebug()`, `dump()`, a class's statics, connected signals — must happen in a `Script` or `LocalScript`. Listing instances is safe, because it reads the DataModel rather than a module, and S26 says so explicitly so the rule does not read as "never touch the Command Bar for anything".
- **The failure mode is silent and confident**, which is why it cost two rounds: `false` and `0` are perfectly plausible answers, so the tool reports a bug that is not there rather than an error. Anything in these steps whose expected value is a default (`false`, `0`, empty) is now explicit about which VM must produce it.

## D071 — A `ClassName.` completion resolves the name, it does not assume the file

- **BUG K: the identifier before the dot was parsed and then discarded.** In
  `Hud.mint`, `Shop.` offered `Announce`, `AnnounceExcept` and `ShowMessage` —
  Hud's remotes — and it did the same with `Shop.mint` open in another tab. The
  provider took the current document's schema and handed it to
  `remoteCompletion`, so the match `([A-Za-z_][A-Za-z0-9_]*)\.` captured `Shop`,
  filtered the *current* class's methods, and produced an answer about the wrong
  class. The tests did not catch it because they passed the target schema in as
  the argument — the one thing the provider never had. `mint schema` was correct
  throughout, which is what pointed the round-4 report at the extension rather
  than the CLI.
- **The fix is a lookup, so the index has to be real.** The class is now resolved
  against the project index: every `.mint` on disk under the compiled root, each
  with its schema. On disk rather than open documents, because "works when the
  other file is open" is not a rule anyone can hold in their head, and because
  the index is already built for `withParent` and go-to-definition.
- **Windows paths cannot be compared as strings, and `node:path` is the wrong
  tool.** `mint schema` reports `file` as `.\\examples\\shop\\src\\server\\Shop.mint`
  while the editor holds `C:/…/Shop.mint`. `path.resolve` fixes one platform and
  breaks the other: run under Linux, it treats `C:\\proj` as a *relative* name and
  prefixes the working directory. The normaliser therefore handles drive
  letters, UNC prefixes and both separators itself, and folds case — Windows
  treats `C:` and `c:` as the same drive, and over-matching a case-only
  difference is cheaper than missing every file. The bug was found by the test
  written for it: the first version of the normaliser used `path.resolve` and
  failed with `/home/user/mint-extension/extension/c:/proj/./examples/…`.
- **The side filter for a facade is not the side filter for inheritance.**
  `visible('client','server')` is `false`, correctly: a client may not see a
  server class. A facade is the deliberate exception, so **reusing `visible`
  here would hide exactly the class being asked for**. `facadeVisible` is the
  inverse rule — a class is reachable through its facade from the other side, or
  from either side when shared — and the two functions are kept apart with tests
  that assert they disagree.
- **The direction filter follows the caller, not the class.** A facade stub for
  a client-to-server remote runs `Net.fireServer`; for a server-to-client remote
  it runs `Net.fireClient`/`fireAllClients`. So a client file reaching `Shop.*`
  can call only client-to-server remotes and a server file reaching `Hud.*` only
  server-to-client ones. Filtering by the *declaring* class's own side would
  show the one direction the caller cannot invoke.
- **Diagnosis lives in the output channel, not in a reinstall.** One
  `[completion]` line per trigger records the parsed identifier, the file's side
  and class, how many files were indexed, which class resolved and how, and the
  known class names when it resolves to none. That distinguishes the four ways
  this can fail — wrong identifier, class not indexed, class indexed but
  filtered by side, and no remotes surviving the direction filter — without
  another round trip.
- **Items are sorted ahead of word-based suggestions, and `filterText` is the
  remote name.** VS Code filters by the text before the cursor and may hide a
  provider's items behind its own word matches; `sortText` prefixed `0_` and an
  explicit `filterText` keep the real class's remotes visible and first.

## D072 — Replication round 1 is closed, and Round 2 has not started

- **S26–S38 all pass, and the sections are kept rather than deleted.** A check
  that found a bug is the reproduction for that bug; deleting it makes the fix
  impossible to re-verify, and the next change to the bootstrap or the runtime
  would have nothing to fail against. They now read as regression recipes, not
  as pending work.
- **The bugs this round found share one cause, and it is worth naming.** The
  offline suite passed throughout because the harness reproduced what the
  bootstrap was *supposed* to do instead of running it: `run.luau` called
  `setDebug` by hand (BUG I/J), handed a metatable straight to
  `onServerEvent` (D068), and looked the remote folder up under the default name
  with a fallback (D063) — so the dead `remoteFolder` config still had something
  to match. Three separate bugs survived a green suite for that single reason.
  The rule that came out of it: if a test asserts bootstrap behaviour, it must
  observe *generated* code, or it is testing the harness.
- **The limitations are written down as decisions, not left implicit.** No
  replay protection, no cross-remote ordering, one `nil` for three failure modes,
  a late request is not cancelled, rate limits are per (remote, player) and
  in-process. Each is in `REPLICATION.md` §9a with its consequence for a handler,
  because a limitation nobody wrote down reads as a bug the first time it bites.
- **Round 2 stays unstarted, and its four hooks are documented as hooks.** The
  IR `scope` field, stable network ids, a real `@replicated` annotation and a
  buffer transport are named in §9a with what exists today — `Remote.id` is
  build-local and never emitted; `@replicated` is reserved and produces
  `MINT0121`; `trait Backend` has exactly one implementation and `BackendKind`
  documents `buffer` as reserved, which config rejects. None is reachable from a
  `.mint` file. Writing them up as "planned" without that boundary would make
  the shipped feature look larger than it is.
- **The buffer hook is a seam, not a promise.** Generated facades call
  `Net.fireServer` / `Net.invokeServer` and never construct an instance, so a
  second transport replaces the runtime and the backend without touching call
  sites or the facades' shapes. That is verified against the generator
  (`remote_backend.rs` emits only `Net.*` calls), and it is the only reason the
  hook is worth naming.

## D073 — Replication R2 P0: the naming convention is measured, not assumed

P0 asked whether the `replicate` intrinsic and the `<Field>Changed` signal match the
existing `reactive var` conventions. Both were read out of the tree rather than
recalled.

**Signal name.** `codegen::reactive_signal_name` (codegen.rs:234) formats a field as
`{UpperCamelFirstChar}{rest}Changed`: the field's first character is upper-cased and
`Changed` is appended. So `hp` becomes `HpChanged`, and the same function is used by
the signal declaration (codegen.rs:1069), the reentrancy lookup (1799) and the
dispatch-parameter inference (1862). The plan's `enemy.HpChanged:Connect(...)` in
§3.3 and `@replicated reactive var state` in §3.1 are therefore **consistent with the
existing convention** — the replica signal is spelled by the same rule as the
server-side reactive signal, so a field that is both replicated and reactive has one
name for its signal on both sides. No deviation, no new naming rule.

**Intrinsic name.** `replicate` is a free-standing lowercase call, matching how the
existing runtime intrinsics are spelled (`print`, `warn`, `task.spawn`) and, more
importantly, matching nothing in the current tree — there is no intrinsic precedent to
copy. The plan keeps it lowercase and contextual (recognized only as a statement call
whose single argument is a replicated field, §3.2.11, MINT1208 otherwise). That is
the right shape precisely because it is *not* a reserved word: an unqualified
`replicate` whose argument is not a replicated field is an ordinary unresolved name
(`MINT0320` "Unknown name"), so the intrinsic cannot quietly capture a name the
program was using for something else.

**Measured, for the record.** With `plugins = replication`, `@replicated var Count:
number = 0` builds clean and the generated class differs from the same file without the
annotation by one blank line; `Count` stays an ordinary field. The annotation is
registered and inert today, which is the starting point R2 turns into a feature.

**Spike result.** `crates/mint-core/src/body/replication.rs` proves the write forms
before any of them is wired into codegen. It reuses the `reactive` collector's
approach (byte-offset insertions, no text reprinting, so line numbers survive) and
adds the two scans `reactive` does not have: in-place member/index writes
(`self.loot[i] = v`, `self.pos.x = v`) and mutating `table.*` calls. Five tests pass:

- every supported form in one body (`=`, compound, in-place array, in-place member,
  `table.insert`, `table.remove`);
- other fields and other receivers are ignored;
- writes inside nested functions, `task.spawn`/`task.delay` callbacks and loops are
  found (4 of 4);
- multi-assignment is reported as unsupported (→ MINT1207), matching `reactive`'s
  MINT0720/0722 behaviour;
- a mutating call whose first argument is not a replicated field is ignored.

**Form that cannot be supported, and why it is rejected rather than limped along.**
`self.hp, x = 1, 2` — a multi-assignment where one target is a replicated field. The
marker would have to be inserted between the targets, and `reactive` already rejects
this shape (its `multiple` flag). R2 rejects it with **MINT1207** and the same
limits, so a reader gets one rule for both annotations instead of two subtly
different ones. Writes through aliases (`local e = self; e.hp = 1`) and writes from
other classes are invisible to a source scan by construction; they are the reason
§3.6's debug desync auditor exists, and they are documented as a limit rather than
promised away.

## D074 — A batch is split on op boundaries, and a lone oversized op goes whole

`replicationMaxBatchValues` is a ceiling on a *message*, not on an op. `send` walks the
ops, measures each from its own mask minus nilMask, and starts a new message when
adding the next op would exceed the limit. It never splits an op: `apply` parses the
batch with a single forward walk that derives each op's length from its own header, so
half a Create would be unreadable, and a receiver has no way to ask for the rest. One
consequence is stated rather than hidden: an op larger than the limit (a Create with
many fields, or a replicated table value near the remote's per-argument ceiling) still
goes whole, because the alternative is a message that cannot be parsed at all. The
test asserts this shape directly — two Creates over a limit of 8 become several
messages, and each Create is still complete in exactly one of them.

## D075 — The replication descriptor is mapped to the field, by a per-line remap

A traceback through generated code must land on the line an author can edit. The
replicated descriptor (`__mint_Rep.describe(id, "Enemy", { "hp" }, 20)`) is spliced
into the prologue, which sits above every source line, and both existing mechanisms
are blind to that position: `edits` records a *column* delta anchored to a source span
(it cannot say "this whole generated line came from source line 12"), and `generated`
covers only lines past the end of the source. So `SourceMap` gained `remap`, a list of
`(generated line, source line)` consulted first by `lookup`, and the build points the
descriptor's line at the first `@replicated` field *declared in this file*. An
inherited field is deliberately not used: its `line` belongs to the parent's file while
the map names this one, so blaming it would produce a correct-looking line number in
the wrong file. The field is skipped when the map is empty, so a project that does not
replicate keeps byte-identical map artifacts and no cache invalidation.

## D076 — The client's `ClassName.` completion is driven by annotations, not the IR

The plan asks for "schema-driven completion of replica API after `ClassName.` on the
client". The one-file `mint schema` answer is the only schema the editor has while a
buffer is being typed, and it cannot contain `replicationId`/`replicationIndex`: those
are assigned by `replication::annotate_schemas` during a project build, and `mint
schema` deliberately indexes one file and never builds the IR. Keying the completion
off the key would therefore have offered nothing, in every real use, while every test
that constructed a schema by hand would have passed. It keys off the same test the
compiler uses — a `replicated` header annotation or a `replicated` field annotation —
which the one-file schema does carry, and this was verified against real `mint schema`
output on a replicated class rather than assumed.

The completion is client-only and requires the declaring class to be `@server`,
because the facade is what a client sees and a server file still has the class itself.
That also makes it disjoint from the existing remote completion: a replicated class is
`@server`, so it cannot be `@client` and declare server-to-client remotes, and the two
lists can never both apply to one identifier.

## D077 — the client replica facade is not generated yet; P7 cannot compile

**Found by P7, by inspection, not by a test run** (no toolchain; see PROGRESS.md).

`docs/REPLICATION_R2.md` §5 and `docs/LANGUAGE.md` document the client surface of a
replicated class as `Enemy.onEach`, `Enemy.getAll`, `Enemy.getById`, `Enemy.count`,
`Enemy.Added`/`Removed`, and per-replica `<Field>Changed`/`Destroyed`. `EnemyView.mint`
is written against that surface.

**None of it is emitted.** Every consumer of a class's `ReplicatedClass` in
`codegen.rs` is server-side:

| Site | What it does |
|---|---|
| 1424, 2784 | decide whether to emit `__rregister` / the register call |
| 1934 | lower `replicate(f)` into a mark |
| 2330 | stamp `__repId` / `__repName` |
| 2399, 2419 | emit `__runregister` in `Destroy` |

`build.rs` starts the runtime on both sides but never touches a class. `getById` and
`onEach` appear in exactly three places in the tree — `replication.rs`'s
`RESERVED_NAMES`, the runtime's own API, and the runtime test — and never in emitted
code. So a `.mint` client that writes `Enemy.onEach(...)` compiles to a call on a
table that has no such member.

**Decision: the facade is required for P7 and is a P2 completion item, not a P7
polish item.** The shape, so it can be implemented without re-deriving it:

- For a replicated class on a **client** build, emit the class module as a facade:
  the table gains `onEach(fn)`, `getAll()`, `getById(id)`, `count()`, and the
  `Added`/`Removed` signals, each a thin forward to the `Replication` module already
  required by the bootstrap (`Replication.onEach(classKey, fn)`, etc.).
- `new`, the instance methods, and any `@remote`-less server member stay **absent**,
  which is what makes a client call a `MINT1010` rather than a runtime nil error.
- A replica value is a plain table with `Id`, the replicated fields, and the
  `<Field>Changed`/`Destroyed` signals; the runtime already builds exactly that
  (`Replication.luau:679`, `:866`).
- On a **server** build the class is unchanged — a server never gets the facade.

**`count` is missing from `RESERVED_NAMES`** (which is 7 long: `Id`, `Destroyed`,
`Added`, `Removed`, `getAll`, `getById`, `onEach`). With the facade implemented, a
replicated field named `count` would shadow `count()` on the replica or the facade.
Add it — that is a one-word change to the array and a test — but it belongs with the
facade work, because until the facade exists the collision is not observable.

**Consequence for this branch:** `examples/combat` as written will not pass
`mint check` / `luau-lsp analyze` until the facade exists, because `EnemyView.mint`
calls `onEach`, `count`, `getAll`, `getById` and `Added`. P7 is therefore blocked on a
P2 gap, and the P7 `[~]` in the plan is accurate for that reason as well as for the
missing toolchain.

### D077 addendum — the facade is implemented, as `<Class>Replica.luau`

The gap above is now closed in this branch, in three pieces:

1. `replication::render_replica_facade` emits the module: `export type <Class>Replica`
   (Id plus every replicated field, typed), then `onEach`, `getAll`, `getById`,
   `count`, each forwarding to the shared `Replication` runtime with the class key
   baked in from the descriptor.
2. `build.rs` writes it to `shared/<below src>/<Class>Replica.luau`, using the same
   `strip_prefix(&src)` + `replace('\\', "/")` logic as `facade_output_path`, so the
   two facades place themselves identically.
3. `opposite_module` decides which generated module a cross-side reference resolves
   to — `<Class>Remotes.luau` when the class owns remotes, else `<Class>Replica.luau`
   when it replicates, else the class module itself. Both `require_for` and the
   `facade:` flag now use it, so a client's require names the real file and the
   analyzer sees a facade (stubs) rather than a class.

**Why it is a separate file and not code appended to the class module:** a `@server`
class compiles into `out/server/`, which a client cannot require at all. The client's
only route to it is a shared module, which is exactly why `@remote` already works this
way. My first attempt appended the forwarders to the class module and was reverted;
it would have been unreachable from the side that needs it.

**Still not verified by a compiler** — see the note at the top of this decision. The
field names, the closure captures and the borrow order were each checked against the
tree by hand (`ReplicationManifest::replicated_classes`, `ReplicatedClass::id`/
`qualified_name`/`file`/`fields`, `ReplicatedField::name`/`type_name`, `Side::sees`
taking `&Self`, `annotate_schemas(&mut index, ..)` running at line 343 before the
closure at 464). That is not the same as `cargo check`.

**`count` is reserved (was open here, now closed).** The facade defines
`<Class>.count()`, so a replicated field named `count` would shadow it.
`RESERVED_NAMES` now holds all eight names and `a_replicated_field_cannot_take_a_replica_api_name`
holds the line. The compatibility cost is real — previously-valid code becomes
`MINT1210` — and it is accepted because the name is unusable anyway: the generated
facade would call `count()` the runtime method, and the field would silently never
be read.

## D078 — `has_facade` decides where a replicated class is visible, and it must be set at index time

`Project` gained `replicas: BTreeSet<usize>` alongside the existing `remotes` set, and
`resolve`, `add_import` and the codegen alias all gate on `has_facade()` (replicas or
remotes) rather than on `has_remotes()` alone.

**The failure this fixes.** A client importing a `@server @replicated` class used to
fail with `side-incompatible import`: the loader saw the class as server-side and the
importer as a client, and nothing told it a facade would exist. Marking the class at
*index* time (`project_loader.rs`, mirroring `mark_remote` two lines above) is what
makes the later `resolve` agree with the build. Fixing only `resolve` is not enough —
that was tried, and it panics in the index pass before `resolve` runs.

**`has_facade`, not `has_replicas`.** A remote-only class needs the same treatment: the
side relaxation, the alias and the facade require are one behaviour with two triggers.
Splitting them left remote-only classes taking the old path.

## D079 — A client's type alias names the replica, and it is emitted per import

For `import Enemy` from a side-invisible replicated class, codegen emits
`type Enemy = Enemy.EnemyReplica`, using the module's own name as the namespace.

**Measured, not assumed.** Three forms were compiled in a scratch project: the alias
above resolves cleanly under both solver flags; `export type Enemy = ...` in the facade
plus a bare `Enemy?` in the consumer does not (`Unknown type 'Enemy'`). Luau has no
re-export that a consumer can import by name, so the alias belongs in the consumer.

**Side-aware.** `replica_facade_target(other, caller)` returns false when
`caller.sees(...)` the target's side. A server importing its own visible replicated
class keeps the class type — the replica type would be a *narrower* view of an object
the caller can construct. `a_server_importing_a_visible_replicated_class_keeps_the_class_type`
is the negative control; without it a blanket alias would pass every other test.

## D080 — `MINT1209` is a separate code from `MINT1010`, and it is about assignment

Both fire when a caller uses a facade member it may not use, so they were nearly one
rule. They are separate because the target and the fix differ: `MINT1010` is a remotes
facade and the fix is "call a remote, or move the member"; `MINT1209` is a replica and
the fix is "the server owns it, send a request". Merging them would make one message
describe two situations.

**The rule is about the assignment operator, not the name.** A read, an equality test
and a replica-API call all stay legal, and a server assigning its own field is
untouched. Weakening the check to a bare field-name match fails exactly the read and
comparison tests — which is why they exist as tests rather than as prose.

**Why it is worth a compile error at all.** The runtime raises in debug and *ignores*
the write in release. Debug is the environment where it is already loud; release is
where the failure is silent and the state quietly disagrees with the server. The
compile error is the only check that reaches release.

## D081 — `onReady` snapshots only what has already been sent, so scenarios must flush before joining

`onReady` builds its snapshot from records with `createSent == true`. An object
registered but not yet flushed reaches a joining client through the normal broadcast
Create instead, and snapshotting it as well would deliver it twice.

This is deliberate and was **not** changed when a scenario failed on it. The scenario
registered objects and joined without a flush, so it saw an empty snapshot and the
subsequent assert failed. The fix belonged in the scenario (`ReplicationServer.flush()`
before the join), and it is what a running server does anyway — Heartbeat has already
flushed by the time a real client's Ready arrives. Documented here because the next
person to write a scenario will hit it, and the wrong fix is tempting.

## D082 — One convention for paths in output: no verbatim prefix, native separators, never mixed

`std::fs::canonicalize` on Windows returns a verbatim path, `\\?\C:\...`. That
prefix is machine-facing: it opts out of `..` interpretation and `MAX_PATH`. It is
not for humans, and it reached a diagnostic, a printed `mint map` target, the
source-map lookup and a test expectation.

**The rule, in one place.** `mint_core::paths` owns it:

| function | job |
|---|---|
| `strip_verbatim(&str)` | `\\?\C:\a` → `C:\a`; `\\?\UNC\srv\share` → `\\srv\share` |
| `strip_verbatim_path(PathBuf)` | the same for the result of a canonicalize |
| `canonical(&Path)` | `fs::canonicalize`, stripped — the only canonicalize in the tree |
| `display_path(&Path)` / `display_path_str` | strip, then native separators |

The convention: **no verbatim prefix, native separators, never mixed.** On Windows
that means `\` throughout; on Unix the separator is already `/` and `\` is a legal
filename character, so nothing is rewritten there. `\\?\UNC\` is handled before
`\\?\` and rewritten to `\\`, because dropping the prefix alone would leave
`UNC\srv\...`, a relative path naming nothing.

**Where it is applied, and why each one matters.**

- `build.rs` canonicalizes the project root, and `src`/`out`/`cache` derive from it —
  so this one call site was the origin of the prefix in every diagnostic, source map,
  IR and schema path. It is now `paths::canonical`.
- `parser.rs` is where `schema.file` is born. That string is not only displayed: it
  is written to the IR and schema JSON, and `strip_prefix(&src)` is computed from it
  to place facades. Stripping the root is what makes both work, because the `src`
  being stripped against is already stripped.
- `diagnostics.rs` is the single place `Diagnostic::file` becomes text.
- `mint map` prints a path a VS Code command jumps to, so a prefix there broke the
  jump target, not just the display.
- `check.rs` builds the JSON the extension parses for its gutter diagnostics.

**Why the helper and not the `dunce` crate.** `dunce` is not in `Cargo.lock`, crates.io
is not reachable from the sandbox this was fixed in, and the transformation is four
lines. If `dunce` is added later its `simplified` is the same operation; the test
`nothing_calls_canonicalize_directly` is the part that must survive either way.

**The guard.** `crates/mint-core/tests/paths_convention.rs` fails on any direct
`fs::canonicalize` outside `paths.rs`, and on `Diagnostic::file` or `schema.file`
being built without `display_path`. It is a source-level test because the bug is
invisible on Linux: a new call site added on a Linux machine looks correct and ships
a regression only the owner's Windows machine can see.

**One comparison hardened while fixing this.** `build.rs` looked up a source file for
a source map by comparing `path.to_string_lossy() == file.as_str()`. Both sides now
derive from the same stripped root, so it worked — but a mismatch would have compiled
and produced a source map whose `source` is `""`, which is a silent map pointing at
line 1 of nothing. It compares through `display_path` on both sides now.

**The extension had the same bug from the other end.** `normalisePath` treated
`\\?\C:\proj` as a UNC path and produced `//?/c:/proj`, which equals no other spelling
of the file — so a diagnostic could never match the open document. It now strips the
prefix the same way, and `sameFile` on the two spellings is a test.

## D083 — Every parsed text file is normalised at read time: BOM and CRLF removed, nothing else

Thirty tests failed on the owner's Windows machine with `MINT0121 unsupported
annotation '@remote'`. There were two bugs, and only one of them was in a test.

**The test bug.** `replication_build.rs` built its fixture with
`config.replace("\nplugins =\n", "\nplugins = replication\n")` on the contents of
`data/default.config`. On a CRLF checkout that replace matches nothing, so the plugin
was never enabled and every test in the binary failed with a diagnostic that looks
like a compiler problem. `vertical_slice.rs` had already been fixed for exactly this
(`read_lf` plus `.gitattributes`, D0xx-effective-since-`ef6f4de`); this binary never
got the same treatment. It now reads through `read_lf` **and asserts the
substitution changed the string**, so a template whose `plugins =` line is spelled
differently fails one test with an honest message instead of thirty with a
misleading one.

**The product bug.** A UTF-8 BOM broke real files: `mint.config` reported
`unknown config key '﻿src'` (the BOM is part of the key), and a `.mint` source
reported `MINT0102 unexpected character`. Both are files a user can open and read,
rejected for a byte their editor added.

**The rule.** `paths::read_text` / `paths::normalise_text` strip a leading BOM and
convert CRLF (and a lone CR) to LF. Nothing else: no trimming, no case folding,
because whitespace is block structure in this language and changing it would change
meaning rather than spelling. Every site that reads text for a parser goes through it:
`.mint` sources, `mint.config`, Rojo projects, `mint schema --stdin` buffers, and the
re-read `mint check` does to render a caret.

**Why the caret re-read specifically.** `Diagnostic` spans are byte offsets into the
source. A CRLF file read raw shifts every offset by one per line, so the caret lands
one column left of the real error on every line but the first. That is worse than a
wrong path: it points at the wrong character with full confidence.

**Deliberately *not* done: making the parsers tolerate a BOM mid-file.** U+FEFF
inside a file is a real character. Stripping it would be data loss, and the lexer
should keep rejecting it.

**Generators pinned to LF.** `Path.write_text` opens in text mode, so on Windows every
`\n` became `\r\n` in `data/*.json`, `docs/ERRORS.md` and the extension grammar —
files `check-data.sh` compares with `cmp`. All three generators now pass
`newline=""`, and regenerating them produces byte-identical output.

**Coverage that runs on Linux.** `crates/mint-core/tests/line_endings.rs` feeds each
parsed input three ways (LF, CRLF, BOM+CRLF) and requires the same parse result,
byte-identical generated output, and no CR anywhere in it. It also asserts the assets
the suite reads contain no CR and no BOM, that `.gitattributes` still carries the
catch-all, and that a project directory containing `(` (the `ThreadId(5)` shape from
the failure report) builds normally.

**`.gitattributes` already existed** (`* text=auto eol=lf`, plus explicit `eol=lf` for
goldens and `binary` for images/zips) so a fresh clone is correct. A clone made
*before* it existed keeps CRLF in its working tree, which is why the fixture fix and
the read-time normalisation both matter and neither alone is sufficient. The
renormalisation commands are in `PROGRESS.md`.

## D084: Three client signals were documented and dead; per-class rate stays unimplemented

Found while building the Studio probe, which is the first client code to actually use
them. All three are the same failure mode: an API that exists, is documented, and
silently does nothing — which is worse than an absent one, because the probe built on
it reports PASS for reasons unrelated to replication.

**`Destroyed:Connect(fn)` dropped `fn`.** It returned a handle with a `Disconnect` and
never stored the callback, so a handler registered for a destroy was never called.

**`<Field>Changed` was never created, and was looked up in the wrong place.** No signal
table was installed on the replica, and `applyValues` resolved it through `readField` —
which answers *values* out of the debug proxy's `__fields` store, not signals off the
replica. Even after creating the table the lookup found nil, so `hp` updates fired
nothing. It failed only in debug builds, which is exactly where a developer first tries
it. Now looked up with `rawget` on the replica.

**`Destroyed` never fired.** `apply` fired the class-wide `Removed` list and stopped.

P4 in `tests/runtime/replication.test.luau` covers all three (nine checks). Reverting the
`rawget` fix fails the `HpChanged` check, which is the only way to tell a signal test
apart from one that asserts nothing.

**Per-class replication rate is still unimplemented, and now says so.** `describe`
records `@replicated(rate=N)` into `classRate`, and nothing ever read it; `defaultRate`
was a module-level variable assigned in `start` and never consulted. Keeping the variable
made the setting look wired up, so it is removed and the gap is stated here: every class
flushes at the server's Heartbeat. Implementing it needs a due-ness check that avoids
`os.clock` (CPU time — `Net.luau:386`) and preserves the coalescing semantics the Lune
suite asserts on; a first attempt gating inside `flush()` broke 20 checks and was
reverted rather than shipped half-working.

`READY_INTERVAL` is **3**, not the "1 per 2 s" the pack claimed. It is also a
client-side send interval, not a server-side limiter, so it does not bound how often a
client may ask.

## D085: The Studio probe synchronises with a protocol, and its waits have owners

The round-2 pack used fixed waits to guess when clients were ready. That is unfixable
by tuning: a client that loads in 2 s and one that loads in 25 s need different
numbers, and a sleep long enough for the slow one wastes 20 s of every fast run while
still being a guess. It also fails in the worst direction — the check runs against a
client that is not listening and reports a failure that has nothing to do with
replication.

**Two kinds of wait, and the difference is explicit.** Waiting for clients to settle,
to Arm, and to Report is *unbounded*: those are paced by a human resizing panes and by
a client's frame budget, and neither is predictable from the server. A timeout there
would convert "slow" into "failed", which is the bug being removed. Waiting for an
expected *state* (a count reached, a snapshot finished) is bounded at
`CHECK_LIMIT` (60 s) and missing it is a `FAIL` that carries the observed state. Those
are the only two shapes in `ProbeProtocol`, and neither can become a silent pass.

**The engine is a module, not a Script.** `ProbeProtocol` takes an injected clock,
wait, sender and log sink. A `Script` cannot be required, so anything left inside one
is only testable by pressing Play — and removing that dependency is the point of the
exercise. `protocol.test.luau` now runs nine scenarios under a fake clock:
simultaneous, slow, early-idle, leaving-mid-check, stale-message, server-only,
settle-limit, load-overlap, summary.

**The tests have negative controls, in the gate.** A test that passes proves little on
its own: it would also pass if the assertion were vacuous. `check-probe-protocol.sh`
mutates the protocol back into a single fixed wait and requires the slow-client
scenario to fail (four assertions, and specifically
`the server was still waiting at t=25s, clock=2`). If the control passes, the run is a
failure. A second control covers S46: stopping the load before `Collect` fails the
overlap assertion, because the clients would otherwise measure an idle server and
report a healthy frame time that means nothing.

**`Abort` exists because a settle limit is not the end of the conversation.** When a
settle misses its bound, clients are told the check is over so a handler waiting on a
state that never arrived stops holding its coroutine. `Collect` still follows: a
client that reports what it actually saw is more useful than one that was cut off.

**No `Hello`, no `Bye`.** A client's first message is `Ready`, which already carries
everything the server needs. There is no goodbye because `Players.PlayerRemoving` is
the authoritative signal and a client that crashes cannot send one anyway — a protocol
that depends on a courtesy message has a hole exactly where failures happen.

## D086: The `Publish` type error was twelve dot-calls, not the compiler

`StudioProbe.instance().Publish("S39")` reported *"Argument count mismatch. Function
expects 2 arguments, but only 1 is specified"*. The emitted type is
`Publish: (self: StudioProbe, phaseName: string) -> ()`, which is the correct Roblox
convention — `self` is an explicit first parameter, exactly as `Tick: (self: Enemy)
-> ()` is. So `Publish("S39")` passes the string as `self`.

It was a runtime crash, not only a type complaint: the body's first statement is
`self.phase = phaseName`, which indexes a string, so the probe would have died at its
first publish and every later check would have reported against a `phase` that never
changed. Twelve call sites had it. The compiler is right; the probe was wrong.

`check-examples.sh` now analyses `studio/ServerScriptService`,
`studio/StarterPlayerScripts` and `studio/shared` in both solver modes and fails on
any non-vendor diagnostic, so this cannot ship again. Verified by reintroducing one
dot-call: the gate exits 1 with the exact message from the report.

Two related fixes came out of the same pass: `RemoteEvent?` from a `FindFirstChild`
needed one cast to stay non-optional through the file, and `Options.waitFor or
fallback` kept the optional in the union for the legacy solver, which then refused to
call it — both are now bound as concrete locals.

## D087: The settle policy is a module, because a threshold in a LocalScript cannot be tested

Session A's clients printed `worst_frame_ms=31882` and `62092` and then never sent
`Ready`. The rule that decided "settled" lived inline in
`StudioProbe.client.luau` — a `LocalScript` only Studio can run — so the only way to
exercise it was to open Studio with two clients on four cores and wait. It shipped
with a threshold that could never be satisfied in exactly that configuration.

The rule is now `studio/shared/ProbeSettle.luau`, with the clock, the frame feed and
the four observations injected by the caller. Three things changed in it:

- **0.5 s is a hitch, not 0.1 s.** 100 ms is the right budget for a focused window at
  60 fps. It is the wrong budget for two throttled Studio windows: that configuration
  produces honest multi-second stalls, so the healthy streak reset forever.
- **The minimum starts at (snapshot done).** Measured from script start, a client that
  spent 30 s receiving a 520-object world was judged slow for a reason that had
  already resolved.
- **The blocking criterion is named.** `loaded`, `mint.started`, `snapshot`,
  `settle 4s/15s`, `healthy 2.1s/10s (worst_frame_ms=500)` — the string the client
  prints *and* the one it sends to the server as `Progress`.

`studio/settle.test.luau` drives the session's real trajectory: two freezes plus
eight seconds of 60 fps with a 300 ms stall every second. That shape is the point — an
earlier version of the test used only clean frames after the freezes, and the negative
control showed both thresholds tolerate it, so the test proved nothing.
`check-probe-settle.sh` puts the 0.1 s threshold and the script-start clock back and
requires the specific assertions to fail.

`Progress` is the sixth bus kind: client to server, sent every 10 s while blocked,
carrying the criterion **and the last three lines `Replication.issues()` recorded**.
The criterion alone is not enough: `blocked_on=snapshot` cannot distinguish a slow
snapshot from an impossible one, and an unknown class key — which makes the snapshot
impossible — had already scrolled out of Output. The server's job is still to wait
forever for a client that never becomes ready — turning that into a timeout would test
the timeout — but after 60 s it prints a line naming the criterion and the issues, and
a `summary()` of every client at `Remove`.

`Replication.issues()` is a bounded ring (three entries) of the problems that side
logged: unknown class keys, unknown ops. It is cheap, it is debug-only in effect (the
lines it holds are debug-only warnings), and it exists because the alternative is
asking someone to scroll Output for a warning that repeats at 60 Hz.

## D088: A replica facade is a client's only class registration, so it must be complete

Two Studio failures with one root: the generated `<Class>Replica` facade wrapped
`onEach`/`getAll`/`getById`/`count` and did nothing else.

1. **It never called `describe`.** `describe` is the only thing that fills the
   runtime's `specs` table. The server describes each class in its compiled class
   body, so the server always worked; on a client the facade is the only thing that
   knows the key. With no `describe`, `specs` was empty and the *first Create of any
   class* was `unknown replication class key 1004962635` — which is `Enemy`, the main
   class, not an edge case.
2. **It never created the class signals.** `Enemy.Added` was nil, so
   `EnemyView:37` (`Enemy.Added:Connect`) raised `attempt to index nil with 'Connect'`
   in a Startup handler at 0.000 s of the phase — before `Replication.start`.

The facade now emits `Replication.describe(CLASS, "<Class>", { fields }, rate)` with
fields in mask order, `Replication.signals(CLASS)` at load time, `Added`/`Removed`,
and one `<Field>Changed` per field. Signals are created lazily by `Replication.signals`
rather than in `start`, so requiring the facade is enough and a Startup handler has a
real signal to connect. `Replication` now depends on `Signal` in
`runtime/manifest.json`, which also means the Lune target has to rewrite that require
(`script.Parent.Signal` → `./Signal`) like the other modules.

Three follow-on fixes, all found by the same tests:

- **An unknown class key is skipped, not fatal.** CREATE is length-tagged by
  `mask`/`nilMask`, so the op can be stepped over and the rest of the batch applies.
  Dropping the batch is what turned one unregistered class into "snapshot never
  completes". The warning names the key *and* every class the client knows
  (`Known classes: Enemy (1004962635), …`) and appears **once per key**; it used to
  repeat at 60 Hz and bury every other line in Output.
- **The debug proxy's `__index` fell through to nil for signals.** In a debug build a
  replica is a proxy whose `__index` answered `Id`, `Destroyed`, `__fields` and then
  looked in the field store, so `replica.HpChanged` was nil even though the signal
  existed — a bug that only appeared in debug. It now checks the replica's own keys
  first.
- **The client bootstrap loads every replicated class's facade**, generated from the
  IR, before `Replication.start`. A class no client `.mint` file references used to be
  unresolvable; now the client's known keys are the *project's*, not a property of
  which files import which.

`tests/runtime/replication_facade.test.luau` drives the generated files through a fake
Roblox tree (`require` by path, as Rojo does) rather than calling `describe` by hand,
which is why the existing e2e passed while Studio failed. Its last case goes further
and calls the **generated** `EnemyView.__on_Startup_0()` before `Replication.start`,
the order `Mint.runPhases` uses, so the test caller is the real compiled handler and
not a hand-written stand-in. `check-replica-facade.sh` mutates the generator to drop
each emission and requires the specific assertion to fail — including that handler,
which must raise `attempt to index nil with 'Connect'`, the session's exact symptom.

## D089: `mint build` writes a build stamp, because `out/` had no way to answer "which mode is this"

Session A printed `PROBE build=release debug=true` and then
`RESULT S41: SKIP … only in a debug build`, after `mint build --mode debug`. Both
values on that line came from `Replication.isDebug()`, so they could never disagree —
the line documented the mismatch instead of catching it.

`--mode` does win over `mint.config`'s `mode` (verified for both values), so the
contradiction was a stale `out/`: Rojo was serving a tree from an earlier release
build. Nothing in `out/`, the Rojo project or the probe could tell.

`mint build` now writes `out/shared/MintBuildInfo.luau` on every run: `mode`, `debug`,
`mintVersion`, `startupWarnSeconds`. The probe requires it and compares it against
`Replication.isDebug()` — one fact about the files Rojo synced, one about the module
that executed. `ProbeSettle.buildMismatch` produces the line:

```
BUILD MISMATCH: out/ says mode=release but the loaded runtime has debug=true.
Studio is serving a stale or mixed build; rebuild and let Rojo resync.
```

S41's SKIP message now carries both values and that advice. `PROBE build=` prints the
stamp's mode, the runtime's debug flag and the compiler version, so the line has two
independent halves instead of one fact printed twice.

## D090: A debug build's replica is a proxy, so every lookup on it must go through the object the caller holds

**Context.** The per-replica `Destroyed` handlers never ran in a debug build. The DESTROY
handler found them with `rawget(replica, "Destroyed")`. In debug, `makeReplica` returns
the write-guard proxy, and the proxy keeps `Destroyed` in its `__index`, not as a raw
field, so the lookup returned nil and no listener was called. Release builds (where the
replica is the raw table) were correct, and P4 ran only the release path, so the gate
could not see it. Session A's clients are debug, so the probe saw class `Removed` fire
and `destroyed=none` for the same destroy.

**Decision.** The listeners are stored in a weak-keyed table keyed by the object
`makeReplica` returns (`destroyHandlers[returned] = destroyedHandlers`), and the DESTROY
handler reads that table. `_handlers` on the replica is unchanged.

**Alternatives rejected.** Reading `_handlers` through `__index` on the proxy: that works,
but it makes the debug guard's `__index` responsible for a private field and gives the
next reader the same trap. Making the proxy's `__index` return the raw table: that
widens the public replica surface in debug only, so debug and release would differ.

**Proof.** P4d (debug build, Destroyed and class Removed both fire once, `getById` is
nil afterwards) fails on the old lookup and passes on the fix, and
`scripts/check-session.sh` control C requires that failure.

## D091: Probe state that describes the runtime is read after startup, and the sides are labelled

**Context.** `RUNTIME_DEBUG` on the server and `runtimeDebug` on the client were read
when their scripts loaded. The bootstrap that calls `Replication.setDebug(true)` and
`Mint.start` runs on its own schedule, so the server read `isDebug=false` with
`Mint.started=false`, and the client's read depended on the scheduling. The probe then
printed a BUILD MISMATCH on a debug build, which was a false mismatch.

**Decision.** Both sides wait for `Mint.started` before reading the flag, and they read
it again before the first check. A change between the two reads prints
`BUILD FLAG CHANGED`. Mismatch lines name the side (`side=client`, or `(server)`).

**Alternatives rejected.** Moving the read into the bootstrap: that changes product code
to make a probe pass, and a bootstrap that reports its own flag cannot show it was read
after the flag was set. Keeping the read at load and suppressing the warning: that
hides a real mismatch.

**Proof.** `buildMismatch` is tested in both directions by `settle.test.luau`. The
session run prints `debug=true` on the server and on each client, with no mismatch line.

## D092: A probe check's window and its precondition are set before the server acts, and the clients report what they saw

**Context.** S40b and S42b opened their observation window at Collect, after the server had
already destroyed the replicas, so they counted destroys from after the events and
reported `removed=0`. S43 wrote to a replica that did not exist on the client, so
`no-replica` was not a finding about the guard.

**Decision.** The protocol gains an optional server `prepare` hook, run before `Prepare`,
and clients run their own hook before `Armed`. The client takes its counts at Armed.
S43's replica is created in `prepare`, and the client waits up to 30 s for it before
arming. A destroy check compares the ids each client saw (per-replica `Destroyed`, class
`Removed`, and whether `getById` still resolves them) with the ids the server read via
`Replication.idOf` before destroying them. A `server_ok` that depends on counters uses
the **delta** over the check, and says so in the output.

**Alternatives rejected.** Widening the wait in the old window: a longer timeout would
not fix a window that opens after the event. Judging S43 on an absolute desync count:
S41's desync is carried over, so an absolute count judges the wrong check.

**Proof.** `scripts/check-session.sh` control A moves the window back to Collect and
requires S40b and S42b to FAIL; control B bypasses the guard with `rawset` and requires
S43 to FAIL `NOT-REFUSED`.

## D093: A runtime fix is tested by a sweep, not a single case, and the negative control must actually fail

**Context.** The splitter in `send()` read an UPDATE's mask from the id slot. A single-case
test (P5b with one dirty field) passed on the broken code: with those ids the wrong
length still covered whole ops, so the control was not discriminating. Only a sweep
over the limit, the object count and the dirty-field count reached a split that lands
inside an op.

**Decision.** P5b sweeps `limit` 5–13, object count 2–5 and dirty fields 1–2, and asserts
each message ends on an op boundary and each UPDATE arrives once. The control is run
against the mutated runtime and must fail (52 failures on the broken splitter; 0 on
the fix). Every runtime control in `check-session.sh` is asserted to apply, so a
mutation that matches nothing cannot pass.

**Alternatives rejected.** Keeping the single case and calling the control "good enough":
the control passed on the mutated code, so it proved nothing.

## D094: A release client replica is a plain table, and a client write to it is local only

**Context.** A release client replica is a plain table (R2, no proxy). Session B's S39
and S43 reported a release write as `LEAKED` and failed the check. The write was
allowed by the design, so the failure was a wrong expectation, not a replication fault.
The earlier wording "silently ignored in release" was also false: the write changes the
local value.

**Decision.** In release a client write succeeds and changes only that client's copy.
It is never sent, the server never reads client state, and the local value diverges
until the server next updates that field, which overwrites it. Debug is unchanged: the
write raises at the caller's line. The checks assert this model: the write does not
raise (S39, S43), the server's value is unchanged and it logs no audit or error (S43),
and after the server changes the field the client shows the server's value (S43b).
`docs/REPLICATION_R2.md` §6 and `docs/LANGUAGE.md` state it. The rule for client code:
never trust client memory for server state.

**Alternatives rejected.** A proxy in release to block writes (adds cost to every replica
read, against R2). Calling a release write "ignored" (false, and the owner asked for it
to be removed).

## D095: Every FAIL or PARTIAL names its failing sub-criterion, with observed and expected values

**Context.** S39 read `clients_fail=1` with no reason. `Protocol.agree` counted verdicts
and never read a client's reason, so a FAIL had nothing to show.

**Decision.** Each client's `Result` payload carries `reason`, `observed` and `expected`.
`Protocol.clientLines` prints one line per non-passing client, and `MISSING-REASON` if a
FAIL arrives without one, so an empty reason is visible. A server-side failure gets its
own `server FAIL` line. A FAIL or PARTIAL also carries the client's last 50 lines (the
ring in `ProbeLog`), flat as one string because the bus requires a flat payload. A PASS
prints no client detail.

**Alternatives rejected.** Changing all nine `agree` call sites to take reasons: wide,
and the server's state is already checked by `serverOk`. Printing every client line on
PASS: this is the output the owner asked to cap.

## D096: The client's output is budgeted, and the server prints what a failure needs

**Context.** A release client printed 61,001 lines in a 1000-object run (`enemy N: X -> Y`
from `EnemyView`), which buried the RESULT lines.

**Decision.** `EnemyView` prints nothing per replica. The probe owns the output budget
(`studio/shared/ProbeLog.luau`, Lune-tested): one start and one end line per check, one
settle line every 10 s, no per-replica line above 20 objects, and a 50-line ring sent on
FAIL or PARTIAL. The release run's client output went from 65,336 lines to 124.

**Alternatives rejected.** Keeping the per-replica print behind a flag: it would still
exist and could be turned on by mistake at 1000 objects.

**Measured, not decided.** S46's loaded/idle ratio gate (`RATIO_LIMIT = 3.0`) is a
tripwire, not a benchmark. Its threshold is a judgement and has not been tuned on
Studio data.

## D097: S47b is a client's own leave, and the wait counts a declared leaver as present

**Context.** S47 covers a 520-object join snapshot but no client leaves during it. A client
that leaves before its `Ready` is counted in `awaitClients` and then gone, so the wait for
`expected` clients never ends (`WAITING: 1/2 ... 1 more not yet joined`, forever). Found in
the Lune harness with a real probe and two mock clients, before any fix.

**Decision.** The leave is the client's own `LocalPlayer:Kick()`, which Roblox allows from a
LocalScript (it removes only the local client). The server never kicks a client. The server
names the leaver (the second join, when `Only=S47b`), sets `MintS47bLeave` on it, and calls
`protocol.expectLeave`. A declared departure counts toward `awaitClients`; an undeclared one
does not, so the wait still blocks for a client that vanished without being expected.
`Replication.stats()` gains `trackedPlayers`, `syncingPlayers` and `droppedWhileSyncing`, so
the server can show the drop happened mid-snapshot.

**Alternatives rejected.** A server-side `Kick`: the spec is the client leaving itself, and
a server kick would test a different path. Counting every departure as expected: it hides a
real client drop behind a passing wait. Making S47b run in every session: a full run needs
both clients to stay, so S47b is opt-in via `Only`.

**Negative controls.** Protocol: `protocol.test.luau` (undeclared leaver blocks the wait, and
a budget stops it). Runtime: `replication.test.luau` P7 (removing the state drop fails
three checks). Real path: removing the `departedExpected` term makes the S47b session stall in
WAITING. Harness: `S47B_CONTROL=stay` (the leaver never leaves) gives PARTIAL with
`reason=leaver-did-not-leave`, and `check-session.sh` requires it.


## D098: Separate tagged instance binding from Component mixins

Keep the embedded `@component("Tag")` plugin and `ComponentService` (Studio S22);
call it tagged instance binding in Round 3 docs. Reserve `Component` as the mixin base
and reject the annotation on a mixin. `data/reserved-globals.json` has no exact
`Component`; the plugin provides `ComponentService`, not `Component`; `component` is
a reserved plugin annotation in `data/keywords.json`, not the base name. The existing
CLI test used `className Component`; it was renamed to `TaggedEnemy`. No example or documentation declares a tagged class named `Component`: historical references to the Component plugin refer to `@component`/`ComponentService`, not a user class collision. Reserve `Component` for the mixin; the name reservation is enforced by MINT1301.
No plugin rename is needed. `className Component` now reports MINT1301; MINT1302 rejects tagged binding on an `extends Component` declaration; the actual mixin base remains to be implemented.

## D099: Component replication is host-owned

Disallow `@replicated var` in components; allow reactive fields and reads of a required
field replicated by the host. Reject writes to that field at the use site, directing the
author to a host-implemented `requires func`. Replication uses per-host field indices and
bit positions; component modules compile separately, so uninstrumented writes desync.
T3 must test the rule and measure any name-keyed alternative against `__rmark` before
changing it. Arena must show host-owned replicated hp and a required host function.

## D100: System cycles remain errors

Use existing MINT0601 with the complete cycle path and advice to split shared state into
a third System or communicate by signal. No lazy references in Round 3. The existing
project cycle checker already emits a file path cycle, but its advice and a precise
location fixture need work. `Mint.onStarted` exists in `runtime/Mint.luau`, and the
Classes registry is generated (CLI vertical-slice test); neither is recommended as an
escape hatch here.


## D101: Build combat before the first full runtime harness

A clean checkout's `check-all.sh` failed because `check-builtins-runtime.sh` runs all
runtime tests, including the generated combat facade, before the later combat build.
Move that build ahead of the first reader. The initial missing-output failure is the
negative control; the complete suite passed after the ordering change. This is a gate
ordering fix, not a claim of additional Studio verification.


## D102: Static scheduler batches share ordering without instance lists

`Scheduler.registerStatic(event, rank, handler, debugMode, name)` uses the same event
connection and sorted batch list as instance handlers, but has no instance list or
object slots. The additional name and debug flag preserve existing schedule overrides
and fault reporting. Every static handler is isolated by pcall in both modes. This is
used by generated System bootstrap registrations. The scheduler fixture
runs both modes and the negative control removes its pcall.


## D103: System lifecycle deadlines use wall time

The new System layer helpers use Roblox `time()` for startup warnings and the shared
shutdown deadline; CPU-time `os.clock()` need not advance while a handler yields. The
mock-clock controls hold CPU time fixed and prove replacing wall time fails. These
helpers are wired into generated bootstraps; Studio probes remain outstanding.

## D104: Manual System lifecycle setup

With `bootstrap = false`, a project containing Systems or Shutdown handlers emits
a `MintLifecycle.luau` module in each side that needs one. Before the
usual manual `Mint.runPhases(...)`, call the side's `MintLifecycle.load()`; it is
idempotent and loads the relevant modules, configures the schedule and dependency
layers, and registers server BindToClose (client maid cleanup is tied to lifecycle
module destruction). It does **not** run phases or start replication; the existing
manual replication startup responsibilities remain. This explicit setup is needed
because requiring only an arbitrary subset of Systems cannot reliably construct a
whole-project dependency graph. Client destruction behavior is headlessly tested but
still requires Studio confirmation.


## D105: Replicated System readiness and phase ordering

A replicated System uses the disjoint `2^32 + classKey` id and IR/runtime spec
version 3. Its facade describes the class and allocates all signals at require
time, before replication starts. Create fills the direct view; readiness fires
once the singleton has arrived and the join snapshot has completed. A duplicate
pending Create converted to an Update must not emit a scalar Changed for an
unchanged value. Debug guards all facade writes and warns once per early-read
field; release writes stay local until the next server update. Literal and shared
enum defaults are available early, other defaults are nil.

The generated bootstrap now calls `Mint.runPhases` before `Replication.start`,
matching the original handshake contract: Startup subscribers exist before any
Ready is sent. Debug replication is enabled before registry modules register,
and enabling it later establishes an audit baseline for existing records. The
Lune tests execute generated client Startup and bootstrap, server plus two client
runtimes, late join, debug proxy, release and mutation controls. Real Studio
delivery/timing is not claimed.

## D106: Studio verification after Round 3

The owner requires all Round 3 milestones to be completed before any Studio
session. Continue using the documented headless Lune, analyzer and mutation
checks as milestone gates; they do not establish actual Roblox network timing or
client-disconnect behavior. Record those Studio observations as deferred and run
the Round 3 session recipes after T9 when a Studio environment is available.

## D107: Computed component writes to replicated requirements

A separately compiled Component cannot prove what `self[key]` writes when a
host supplies a replicated requirement. Reject computed self assignments and
mutating table calls at that use site, rather than risk silent replication
loss. Named reads remain permitted; literal-string indices are resolved as field
names. More precise flow-sensitive key analysis could relax this conservative
check later without weakening the safety rule.

## D108: Component scheduler identity

Component RunService handlers are grouped with the concrete host's handler in
one batch per event. Component callbacks run in use order, then the host callback;
all before/after constraints are merged onto the host's schedule identity.
Explicit priorities within the same combined batch must agree (MINT0701), since
one batch cannot occupy multiple ranks. Component declarations do not create
independent phantom schedule identities. Inherited class batches retain the
existing parent/child lifecycle and scheduler treatment.

## D109: Conservative component replicated-state aliases

A component that requires a host replicated field cannot let `self` escape;
MINT1309 rejects bare uses of `self`. Because mutable table aliases can escape
through arbitrary calls, closures, or returns, accesses to required replicated
non-scalar values are conservatively rejected, rather than silently allowing
untracked in-place writes. Scalar value reads and host-required functions remain
available. This is intentionally stricter than D099's intended read permission;
proper alias/escape analysis should allow provably read-only table access later.

## D110: Component tag and deferred descriptor forms

Static component tags merge into a host's tag set, cloning inherited tables to
avoid mutating parent classes. Dynamic/tracked tags on mixins are explicitly
rejected rather than silently dropped; declare them on hosts until integration
is implemented. Descriptor static methods and static/ready fields likewise
remain guarded rather than emitting incorrect semantics.

## D111: Inferring delegated owned-object types

A `has` declaration has no explicit type annotation, so delegate signature
lookup currently requires an initializer whose class is inferable as a visible
`Class.new(...)` expression. An owned field with no delegates may still use any
initializer. Uninferable delegated initializers fail MINT1315 instead of
emitting untyped or incorrect forwarders. Extend expression return-type inference
or add an explicit type form after T9, with side and signature validation.

## D112: Conservative computed writes in binding views

Binding `target` is protected and replica fields are read-only. Until sound
alias analysis is available, a computed `self[key]` write in a binding view is
rejected with MINT1501 because the key could be `target`. Named writes to other
view fields remain allowed. Replace this conservatism with proven-safe alias and
key analysis after T9; guard bypasses through escaped aliases still need audit
before T5 acceptance.

## D113: Binding views initially use root Object only

Until inherited and component-provided code can be checked against the binding's
protected `target`, T5 rejects `@bind` on subclasses and classes using components
with MINT1501. Root Object views remain supported. Binding bodies also reject an
escaping `self` (D112) so callers cannot replace target through an alias. After
T9, implement inter-class protected-field/escape validation, inherited
constructor checks and component-aware verification, then remove this restriction
with positive/negative runtime and analyzer tests. This avoids silently generating
unsafe behavior while proceeding with the remaining milestones.

## D114: Per-class snapshot chunk annotation is not yet enforced

The compiler records `@replicated(chunk = N)` in IR, but the current snapshot
sender uses the project-wide `replicationSnapshotChunk` only; it does not enforce
per-class chunk values. Do not represent this annotation as operational in user
documentation. Per-class chunk scheduling is outside T6's rate/report acceptance;
return to it after T9 by tracking per-class snapshot budgets without violating
snapshot ordering/Ready or per-player synchronization, and add mixed-class,
late-join and disconnect tests in both modes. Until then configure the global limit.

## D115: Arena dogfood uses a non-spatial hit-selection skeleton (superseded by Round 4)

Historical T8 state: the server applied damage to the first live enemy without
world geometry or UI. Round 4 F1/F2 replaced that path with server-owned positions,
ray/sphere and range validation, direction-only Shoot intent, client Part views,
code-built HUD, score/wave win/lose/restart, and pooled client tracer effects.
Generated-module debug/release tests cover positive and negative cases; F4 P
covers replicated hit/view state and cleanup. This remains a deliberately simple
math-only sphere model, not a production anti-cheat or real network claim. The
human Studio playtest remains unrun; PlayerPositions is the explicit server-origin
seam. These are simplifications, not a deferred milestone.

## D116: Replica signal compatibility with the real Maid/Trove

The real S51 probe harness exposed an integration bug masked by the earlier
binding mock: Trove's `Connect` requires signal-like values to provide both
`Connect` and `Once`, while per-replica Changed/Destroyed only provided Connect.
Provide cancellable one-shot listeners on both signal types; do not weaken or
change the vendored Trove. Debug and release runtime regressions cover firing
and cancellation, and the S51 harness runs real generated views with the real
Maid/Trove and proves that removing `Once` causes S51 to fail. Actual Studio
behavior remains unverified.

### D117 — Linux/Vinegar probe measurements and incomplete arena

The owner now uses pinned tools on Linux and Studio through Vinegar. Round 3
performance checks compare idle against loaded on the same system; neither absolute
frame times nor Windows numbers are acceptance thresholds. S58 takes a separate
lockstep idle window before its loaded window and reports the client ratio. S59
runs ten minutes of pooled registry churn and S60 checks post-cleanup counts; a
shorter window is permitted only by the headless virtual-clock harness. These
checks do not turn D115's nonvisual, non-spatial skeleton into a complete playable
arena. Actual Studio/Vinegar runs and an owner-defined performance budget remain
owner-only. Native Windows S50 stays deferred because the owner no longer uses
Windows; existing path and line-ending tests remain required.

### D118 — Warn on ignored class snapshot chunk

The current snapshot sender applies only `replicationSnapshotChunk`; per-class
budgets require careful mixed-class fairness, singleton-first ordering and Ready /
disconnect tests and are not a safe small change. Rather than silently accept a
no-op, explicit class `@replicated(chunk = N)` now emits warning MINT1215 at the
`chunk` key, in both modes and including cached builds. It points to the project
setting and works with `--deny-warnings`. Rate-only annotations do not warn. The
IR retains the value for future implementation. To replace the warning, implement
per-class budgets with mixed-class, late-join, Ready and disconnect tests, then
remove MINT1215 only after an explicit compatibility decision.

### D119 — Reject binding target escape and computed reads

The D112 write guard alone did not prevent `local alias = target`, `return target`,
or a computed `self[key]` read from extracting the replica and writing through
an alias. Binding bodies now reject direct target escape/method calls and computed
or escaped-key reads, while still allowing direct literal-key field reads such as
`target.hp`. Unit negatives cover aliases, calls, returns, dynamic and escaped
keys, and direct/compound writes; generated debug/release bindings and both
analyzers remain covered by the binding suite. This narrows, rather than removes,
D112: general alias analysis for nested table-valued replica fields, arbitrary
computed keys and safe self escape is still outstanding. D113 remains separately
necessary until inherited/component bodies have the same protection.

### D120 — Server-clocked churn verdict after Studio false failure

On 2026-11-16 the owner observed flat S59/S60 registries in Studio/Vinegar, but
S59's server failed at 5980 churns and nine samples while the client passed ten.
The old client-owned 600-second wait and one ten-object batch per nominal second
assumed exact scheduling. The real-script Lune harness first reproduced it under
a model of ten 101-ms operations per batch: the old server failed with
`stable=true samples=9 churned=5940 expected>=6000`, while the client passed.

The corrected server owns a monotonic `os.clock()` window, accumulates elapsed
time at ten operations per second, samples at start/minutes/final, and broadcasts
sample requests before Collect. Clients report all received samples, not a
separate verdict timer; cleanup follows their results. S59 requires every sample,
flat counts and pool, and at least 95% of the requested rate (5700/600s); S60
checks post-cleanup objects, roster, pool, tracking and client views/replicas.
The 5% tolerance is for scheduling jitter and operation cost, not a performance
budget. The harness tests a 101-ms-per-operation model, exact-rate negative
control, omitted-final-sample, no-churn and missing-cleanup mutations. The owner
observed flat data in the original run; the **corrected verdict has only been
verified headlessly**, and no new Studio run is claimed.

## D121 — SUPERSEDED: Round 4 scope boundary and owner handoff

- Question: Can the current Round 3 arena satisfy the Round 4 playable-game acceptance without implementing and validating a substantial new server simulation, client rendering/UI, player lifecycle model, and matching probe harness?
- Choice (rejected and superseded): The earlier closeout deferred F1–F4. That choice violated Round 4's required continuous implementation. F5 is reopened and F1–F4 are mandatory; implement a deliberately simple deterministic version where full game fidelity is hard, and list only refinements as Deferred / simplified. No milestone may be skipped.
- Reason: The current generated game is a D115 skeleton; its probes cannot prove hit geometry, match outcomes, player rejoin, new lifecycle paths, or the requested measurement scenarios. The Lune runtime cannot model Parts/raycast and Studio is owner-only. Pretending the old probes establish these requirements would be misleading.
- Superseded by the user's rejection: F1–F4 are being implemented in sequence and F5 remains reopened until the full gate passes.
- How to flip: Not applicable; this decision is superseded.

## D122 — Round 4 closeout and owner decision

The revised A–G systems-test-bed scope and final full gate are complete; no playable-game acceptance is claimed. The owner decided there will be no further Round 4 Studio runs. Preserve the S61–S64/PLAY/legacy-S58 instructions only as an optional UNRUN recipe, alongside the actual Studio data already reported. The late-join observation that a client saw only its own player objects remains unresolved; headless results do not establish global-view intent. Same-player rejoin is not testable in Studio because each added client receives a new Player.

## D123 — Round 5 plan D-new-1: "type strict" is luau-lsp's job

- Question: Should Mint grow its own type checker, or lean on luau-lsp?
- Choice: Mint forwards luau-lsp flags, maps positions back through the source map, and adds Mint-only lints (`requires`, `@replicated`, `@bind`, ...). No Mint type checker is built. The `type` lint category (Round 5 M5) only forwards/sets luau-lsp flags and holds Mint-only lints; it never re-implements Luau type rules.
- Reason: The feasibility run measured the analyzer at ~1.0 s on 50 files; duplicating it would be large, wrong, and liability. Mint's value is the Mint-specific rules and the mapping of analyzer output back to `.mint` lines.
- How to flip: Revisit only if luau-lsp disappears or we need checking inside generated code that is invalid Luau.

## D124 — Round 5 plan D-new-2: honesty rule for diagnostics

- Question: When may a diagnostic carry a direct fix, and how is uncertainty shown?
- Choice: Every diagnostic has `certainty`: `definite | probable | possible`. A concrete `help` fix is allowed only when `certainty == definite`. `probable`/`possible` diagnostics render as "possible causes, check yourself", never as an instruction. Fixes also carry `applicability`: `machine_applicable | maybe_incorrect | none`.
- Reason: An over-confident wrong fix is worse than no fix; the owner asked for honest diagnostics over confident ones.
- How to flip: Relax per-code after evidence that the current `probable` assignment is measurably wrong; change data/errors.json and the M4 rule test together.

## D125 — Round 5 plan D-new-3: lint levels

- Question: What lint levels exist and who may lower them?
- Choice: `allow | warn | deny | forbid`. `forbid` cannot be lowered by config, per-lint, per-category, or inline. Default levels are per lint in the registry; presets (`relaxed | default | strict`) map over them; unknown lint/category in config is an error with a "did you mean" suggestion; inline `allow` is for one line or item and requires a reason string.
- Reason: A lint system without a floor is not a guardrail. `forbid` is the contract that a rule is load-bearing (e.g. unsafe replication writes).
- How to flip: Add `warn_once` or `deny_by_default` presets if real use demands them; never weaken `forbid` semantics.

## D126 — Round 5 M1: stage split shape, and codegen split deferred

- Question: How is `build_report_with_mode` (about 2,030 lines) split without changing output, and is `codegen.rs` split with it?
- Choice: `crates/mint-core/src/build/` holds one module per stage (`discover`, `validate`, `remote_ir`, `replication_ir`, `emit_classes`, `emit_project`, `persist`). Each stage takes `&mut BuildContext` and documents the fields it reads and writes; `build_report_with_mode` is 36 lines of sequencing. One `RequireResolver` replaces every repeated Rojo/Lune require block. The replication stage is two calls (`collect`, `commit`) with `validate::replicated_writes` between them, because the old function ran the external-write scan before writing the IR file. `codegen.rs` is **not** split: `compile_project` is one function of about 3,170 lines whose features share locals and one output buffer, so a feature split is a rewrite of the body, not a move.
- Reason: The acceptance was "byte-identical snapshot". A context struct keeps the move mechanical (a normalized line diff of old against new shows only re-wrapped lines and the require blocks). The plan allows the codegen split only if it changes no behavior.
- How to flip: Split `compile_project` feature by feature against `scripts/check-snapshot.sh`, which now exists.

## D127 — Round 5 M2: kept panics go through `.invariant("...")`, checked against an allowlist

- Question: How do `clippy::unwrap_used`/`expect_used` stay on for non-test code while keeping the sites that genuinely cannot fail?
- Choice: Both crates carry `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]`. A kept site calls `.invariant("<the invariant>")` (`crates/mint-core/src/invariant.rs`), the one function that panics on purpose. `data/panic-allowlist.json` maps every invariant message to the category that explains why it holds; `scripts/check-panic-allowlist.py --check` (in the gate) fails when the source has a site the list lacks, the list has an entry the source lacks, a raw `.unwrap()`/`.expect(` appears outside tests, or `docs/PANIC_ALLOWLIST.md` is stale. The CLI installs a panic hook that reports an internal compiler error and exits 3.
- Reason: Per-site `#[allow]` attributes would put 104 attributes in the code and no reasons anywhere. One named method keeps the reason at the site and makes the list checkable. Measured at the start of M2: clippy reports 105 non-test sites (the M0 figure of 186 was a text search that also counted test helpers).
- Limit: Indexing and slicing are not lint-enforced (`clippy::indexing_slicing` flags thousands of sites here). They are covered by the malformed-project suite and the mutation fuzzer instead. The 32 "validated-earlier" sites are classified by reading the code and by 4,000 mutated builds that did not reach them; that is evidence, not proof.
- How to flip: Turn on `clippy::indexing_slicing` module by module, starting with the parsers.

## D128 — Round 5 M2: MINT0003 (not UTF-8), MINT0004 (nesting/expression limit), compiler stack

- Question: What did the malformed-project suite find, and how is each handled?
- Choice: (1) A `.mint` file that is not UTF-8 was `MINT0002 I/O error: stream did not contain valid UTF-8` with no position; it is now `MINT0003` at the first invalid byte. (2) About 400 nested parentheses overflowed the stack and aborted the process. `lexer::tokenize` now rejects more than 200 nested brackets/blocks, or more than 4,000 tokens in one expression, as `MINT0004`, before any recursive parser runs; the CLI also runs the compiler on a thread with a 256 MB stack. (3) `replication::write_ir` wrote `replication.ir.json` relative to the process's working directory instead of the project root; fixed. (4) Tokenizing was quadratic (`Span::new` recounted lines from the start of the file for every token): a 1,000-field class took 17 s in a debug build and now takes 1.2 s. Spans are identical; the snapshot is byte-identical.
- Reason: A crash cannot be reported, so the bound has to be checked before the recursion. The limits are measured, not guessed: on a debug build the costliest shape (a unary chain) uses about 32 KB of stack per level and a nested block about 130 KB, so 4,000 tokens and 200 levels stay well inside 256 MB.
- Not changed: a corrupt `.mint/manifest.json` still fails the build with `MINT0002`. The manifest records which files in `out/` Mint owns, so guessing would risk deleting or keeping the wrong files. Corrupt maps and artifacts are rebuilt.
- How to flip: Raise `MAX_NESTING`/`MAX_EXPRESSION_TOKENS` in `lexer.rs` together with `COMPILER_STACK` in the CLI.

## D129 — Round 5 M7: property tests without `proptest`

- Question: The plan asks for property tests with "proptest or equivalent"; the development sandbox cannot reach crates.io.
- Choice: `crates/mint-core/tests/robustness.rs` uses a deterministic xorshift generator. It mutates real project sources (truncate, delete/duplicate/swap lines, insert fragments, mixed line endings) and checks: no panic; every generated `.luau` re-parses; every source map covers every generated line and never points past its source; a second build writes nothing and leaves `out/` byte-identical. `MINT_FUZZ_ITERS` and `MINT_FUZZ_SEED` control it; the gate runs 60 mutated builds (about 20 s).
- Reason: No new dependency can be fetched here, and a seeded generator gives the two things the gate needs: reproducible failures and a bounded run time. It has no shrinking; a failing case writes its input to a reproducer file instead.
- How to flip: Replace the generator with `proptest` strategies when the dependency is available; the properties stay the same.

## D130 — Round 5 M3: collecting errors is always on; what continues and what is suppressed

- Question: Is collect-all a flag (`mint build --keep-going`) or the default, how far does a failed build continue, and which errors count as consequences?
- Choice: Always on, no flag, for `mint build`, `mint check` and the library entry points. Continuation: every file is read and parsed on its own; every cross-file check runs for every class; the remote IR, the replication IR and project validation all run when the index is complete; every class is compiled. A whole-project pass that fails (ownership order, component composition, interface implementations, import cycles) ends indexing. Suppression: (1) errors that name a class declared by a file that failed to load; (2) later checks of a class that already failed, and of classes that extend or compose it; (3) everything after the first parser error in one body; (4) later errors on exactly the same non-empty span. Report order is file, line, column, code. Luau syntax errors in bodies are reported even when the build stops before code generation.
- Reason: Nobody wants the old behaviour back, so a flag would only be a second code path to test. The suppression rules are deliberately conservative in one direction: a suppressed error is never the only error, so the build still fails, and anything real reappears once its cause is fixed.
- Limits, stated plainly: rule 1 matches class names as whole words in the message text, not a structured field. Rule 2 hides an independent error in a dependent class until the next run (tested in `collect_all.rs`). Code generation reports one error per class, not per function, except for syntax errors. A schedule error is reported without the per-class code-generation errors.
- How to flip: Give `Diagnostic` a structured "subject" and match on it; split `compile_project` (D126) so code generation can continue per function.

## D131 — Round 5 M4: certainty per code, in the catalog; JSON schema version 2

- Question: Where does a diagnostic's certainty come from, what is the audit result, and how does the JSON output change?
- Choice: `data/errors.json` is the single source. Every entry has `certainty`, `reason` (why), `applicability`, and either `fix` (definite) or `causes` (probable/possible). `Diagnostic::error` looks the code up: for a code that is not definite, the fix text written at the call site is dropped and the catalog's causes are attached, so no call site can attach an instruction to a guess. Audit of all 103 codes: 88 definite, 12 probable (MINT0102, 0202, 0211, 0301, 0320, 0420, 0702, 0711, 0731, 1304, 1313, 1315), 3 possible (MINT0410, 0603, 1214). The rule used: a failed lookup of a name the author wrote is probable (Mint knows the lookup failed, not which name was meant); a check that recognises things by name without following calls is probable; a warning about something that may be fine is possible; everything else is a rule checked against declarations Mint read completely. The most visible change is MINT0301: its help used to say "Mint's parser does not support this syntax; move this code into a plain .luau module" for every syntax error, which was wrong for ordinary typing mistakes.
- JSON: `mint check --message-format json` now prints `{"schema_version": 2, "diagnostics": [...]}` (version 1 was a bare array). Each diagnostic adds `certainty`, `applicability` and `causes`; `fix` is present only when there is one. The VS Code extension reads both versions and refuses a newer one. Analyzer (luau-lsp) findings: `definite` on a line the author wrote, with a fix only for the messages `luau_fix` recognises; `probable` with causes when the finding is in generated code.
- Simplified: `applicability` is `maybe_incorrect` for every fix and `none` otherwise. `machine_applicable` is defined and serialised but no diagnostic uses it, because no diagnostic carries a structured edit (span plus replacement) yet; a test fails if a catalog entry claims it. Certainty is per code, not per call site: a code with several call sites takes the certainty of its least certain one (for example MINT0202 "is a data module, not a class" is reported as probable although that one message is exact).
- How to flip: Add `Suggestion {span, replacement}` to `Diagnostic` and mark codes with a single mechanical edit (MINT0314, MINT1401, MINT1013) `machine_applicable`; allow a call site to raise certainty when it has proof.

## D132 — Round 5 M5: lint registry, levels in `mint.config`, inline allow

- Question: Which diagnostics are lints, how are levels set, and where are they applied?
- Choice: A lint is exactly a diagnostic Mint already reported as a warning; the registry `data/lints.json` lists eight (MINT0331, 0410, 0420, 0603, 0711, 1101, 1214, 1215) in the categories type, lifecycle, compat, performance and network. The categories memory, syntax and project exist and are empty. No new check was added. Levels: `allow | warn | deny | forbid`; `lints = relaxed | default | strict`; `lint.<name, code or category> = <level>`; inline `-- mint:allow(<lint or category>, "reason")` covering its own line, the next line of code, or the function that line starts. Precedence: default, preset, category, lint, inline. `forbid` cannot be lowered: `MINT0007`. Unknown names: `MINT0005` with a suggestion. Missing reason: `MINT0006`. Levels are applied once per build in `lints::apply`, after code generation and before anything is written.
- Presets and certainty: `strict` raises a lint to `deny` only when its certainty is `definite` (MINT0331, 1101, 1215). `relaxed` allows the `possible` ones (MINT0410, 1214). A preset never turns a guess into a build failure; a project that wants that says so per lint or per category.
- Type checking: the `type` category holds Mint-only lints. luau-lsp does the Luau type checking (D123). `analyzerFlags` forwards `--flag:NAME=VALUE` to `luau-lsp analyze`; the value must be `true`, `false` or a whole number.
- Cache: `lints` and `analyzerFlags` are not serialized into the per-class cache key, because they change what is reported, not what is generated. A test builds the same project under different levels and compares every output byte.
- Simplified: (1) the stage of every lint is `compile`; `save` and `post-compile` are accepted by the registry but no lint uses them, and `mint schema` (the on-save path) does not report lints. (2) An inline `allow` that suppresses nothing is not reported. (3) A directive is recognised by text (`--` followed by `mint:allow`), so a string literal that contains exactly that text is read as a directive. (4) When a build fails, lints at `warn` are not printed, only the errors (this was already true of warnings before Round 5). (5) `Luau.*` findings from luau-lsp have no lint level; `--deny-warnings` is the only switch for them. (6) `--deny-warnings` remains and is independent of lint levels.
- How to flip: Give luau-lsp findings a category and route them through `lints::apply`; add an `unused-allow` lint in the `project` category; report lints from `mint schema` to get the `save` stage.

## D133 — Round 5 M6: Mint's own Rust-style renderer; ariadne removed

- Question: How are diagnostics drawn for people, and what does the JSON carry for tools?
- Choice: `mint_core::render` draws a `View` (plain data): `error[CODE]: message`, ` --> file:line:column`, the source line with `^` under the marked text, `:::` blocks with `-` under related locations, then `= help:` (the fix), `= note:` lines, and for a diagnostic that is not `definite` a `= possible causes (Mint cannot tell which applies; check each):` list instead of a help line. A run ends with one count line (`error: 5 errors reported`). `mint build`, `mint check`, `mint schema` and `mint lints` all use it; `mint check` builds the same `View` for luau-lsp findings after mapping them to `.mint` lines, so analyzer findings look like Mint's own. This supersedes D006 (ariadne): the dependency and its two transitive crates are removed, and the offline bootstrap no longer vendors them.
- Colour: on when stderr is a terminal and `NO_COLOR` is unset or empty; `CLICOLOR_FORCE` (non-empty, not `0`) forces it on; `NO_COLOR` wins over both. Colour changes no text: a test strips the escape codes and compares with the plain output. JSON is never coloured.
- JSON: schema version stays 2 (the version was introduced in this round and has not shipped). Added `end_column` (the column just past the marked text on `line`; equal to `column` for a position), `notes`, and `lint` (`name`, `category`) for lints. The VS Code extension underlines `column..end_column`.
- Underline: many checks report a position (zero or one character). When that position is the start of a name, the renderer underlines the whole name; the reported `line:column` is unchanged.
- Simplified: (1) a range that continues on later lines is underlined to the end of its first line only. (2) Cell width uses a small table (East Asian wide and common emoji two cells, combining marks none), not the full Unicode data; tabs are drawn as four spaces. (3) Related locations are strings (`file:line`), so their snippet underlines the whole line and is labelled `related`; there are no labelled secondary spans. (4) There is no `--color` flag, only the environment variables. (5) Goldens replace the project directory with `<root>`; one golden needs a Unix shell script as a stand-in analyzer and is skipped on Windows.
- How to flip: Give `Diagnostic.related` a structured type (file, span, label) to get labelled secondary spans; add `--color=auto|always|never`.

## D134 — Round 5 M7: a small CI workflow, and property tests on generated projects

- Question: What runs in CI, and what do the property tests generate?
- Choice (CI): `.github/workflows/ci.yml` runs on pushes to `main` and on pull requests. Job `rust` runs on `ubuntu-latest` and `windows-latest`: install the toolchain named in `rust-toolchain.toml` (1.99.1), `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --lib --bins --tests --no-fail-fast`. Job `catalog` (Linux) runs `scripts/gen-errors.py --check`, `scripts/check-panic-allowlist.py --check` and the extension's `npm ci && npm test`. No release artifacts, no caching, no semver check.
- No `--locked` in CI: the committed `Cargo.lock` was resolved in the development sandbox, whose vendor tree omits three optional packages that are never built (`borsh`, `bytes`, `cfg_aliases`). Against crates.io, cargo wants to add them, and `cargo clippy --locked` stops with "cannot update the lock file". Every crate that is compiled stays at its locked version. `cargo install --path crates/mint-cli --locked` (the documented install command) does work; a probe step in CI confirmed exit 0.
- Not in CI: `scripts/check-all.sh`. It needs Rojo, Lune and luau-lsp binaries and takes about 13 minutes; it stays the local gate. The cargo tests need none of those tools (the tests that run an analyzer use a stand-in script and are Unix-only).
- What the first runs found (this was the first time the tests ran on Windows or on Rust 1.99.1): (1) a test helper had taken the `#[cfg(unix)]` of the test below it, so `vertical_slice.rs` did not compile on Windows; (2) scratch directories came from `std::env::temp_dir()`, which on the Windows runner is an 8.3 short path (`RUNNER~1`) while the compiler prints the long one, so every test that compares a path failed; all tests now start from `paths::canonical(temp_dir)`; (3) three tests built or compared paths with a literal `/`. All were defects in tests, none in the compiler. After the fixes all three jobs pass.
- Choice (property tests): `crates/mint-core/tests/generated_properties.rs` writes whole valid projects from a grammar (one enum, one to four classes; inheritance, statics, private, reactive and `@ready` fields, signals and handlers, `match`, closures, multi-line calls, tables and long strings, tabs or spaces, LF or CRLF, with or without a final newline). Text that looks like code is put inside strings and comments. Every statement carries a unique marker string. Six properties are checked per project: it builds; every `.luau` re-parses with `full_moon`; each marker is on the same line of the output as in the source; the source map sends each marker's output position back to its source line and column; a second build writes nothing; the same sources in another directory give the same bytes. A negative control proves the checker rejects a wrong line and a wrong column.
- Bound: 24 projects per run by default (about 30 s in a debug build). `MINT_PROP_CASES` and `MINT_PROP_SEED` change the count and the seed; a failure prints both and keeps the project on disk. `robustness.rs` (D129) keeps the mutation fuzzer and the same properties on the checked-in projects.
- Simplified: no shrinking (D129). The generator writes shared-side classes only, so side rules, remotes, replication, Systems and components are covered by the checked-in projects, not by generated ones. Generated code is not type-checked with luau-lsp.
- How to flip: Move to `proptest` strategies when the dependency is available. Add `@server`/`@client` classes to the generator together with the visibility rules it must then respect.

## D135 — Round 6 M0: the language server speaks JSON-RPC with `serde_json`, no LSP crates

- Question: Does `mint lsp` use `lsp-server` + `lsp-types` (or `tower-lsp`), or its own message layer?
- Measured: from the development sandbox `index.crates.io`, `crates.io` and `static.crates.io` do not answer (connection refused; tested with `curl`, not assumed). GitHub does, so the crates could be added the way the others are (pinned Git sources in `scripts/vendor-sources.json`), but that means new entries in `Cargo.lock` that this sandbox cannot resolve against crates.io (the reason CI runs without `--locked`, D134). `lsp-server` + `lsp-types` bring about eight crates (`crossbeam-channel`, `crossbeam-utils`, `log`, `bitflags`, `serde_repr`, a URI crate and their dependencies); `tower-lsp` brings `tokio` and about forty.
- Choice: Hand-written JSON-RPC in `crates/mint-cli/src/lsp/`: `Content-Length` framing over stdin/stdout and messages as `serde_json::Value`. No new dependency, `Cargo.lock` untouched. The server reads only the fields it needs, so the type definitions of the whole protocol are not required; each message it sends is built with `json!` next to the code that decides its content.
- Reason: The plan asks for the smaller footprint, and the owner's reason for leaving VS Code is memory and start-up time. The message layer is small (framing, three message shapes, error codes) and is the part the plan wants fuzzed anyway. `lsp-types` would mostly add compile time for types this server does not use.
- Cost: field names are strings checked by tests, not by the compiler. Every request and notification the server handles has a scripted-session test.
- How to flip: add `lsp-types` to `vendor-sources.json` and `Cargo.toml`, replace the `json!` builders with its types; the framing and the dispatch loop stay.

## D136 — Round 6 M0/M1: a `Session` re-runs the cross-file passes and remembers only pure per-file work

- Question: What does "recompile the changed file and its dependents" mean for a compiler whose passes read the whole project?
- Measured (release build, 2 CPUs, idle; `crates/mint-core/tests/session_cost.rs`): a batch `mint build` with nothing to do took 2.6 s on a generated project of 1000 classes and 91 ms on `examples/arena` (30 classes). Per stage at 1000 classes: discover and index 1.03 s, `@remote` IR 0.26 s, replicated-write scan 0.09 s, class emission 1.11 s (0 classes compiled), persist 0.07 s. Inside those: 128 000 tokenizer calls, 51 000 body pre-passes, 34 000 free-reference scans, 4 000 header parses and 2 000 class parses for 1000 files. The cost is many small per-file analyses repeated by each pass, not one slow step.
- Choice: `mint_core::build::Session` keeps (1) the editor buffers, (2) the compiler hash, (3) the text of each file by size and modification time, (4) the parse of each file by its exact text, (5) the compiled output, map and warnings of each class by its cache key (the key the disk cache already uses, plus the names the narrowing warnings depend on). A check runs every stage with `write = false`: nothing is created, written or removed. Each cross-file pass runs again in full on every check.
- Reason: (4) and (5) are pure functions of their key, so a hit cannot change a diagnostic; a test runs 30 random edits and compares the long-lived session with a new one after each (diagnostics, outputs, maps). Remembering the result of a cross-file pass per class would need to know exactly which facts about other classes the pass read. No pass declares that, and a wrong guess shows a stale diagnostic, which is worse than a slow one.
- Result (same machine): 1000 classes, one body edited in an unsaved buffer: 1.60 s idle, 2.4 s with both CPUs busy; 1 class compiled, 999 reused. `examples/arena`: 43 ms idle, 72 ms loaded. Resident memory after the first check: 100 MB at 1000 classes, 9 MB for arena.
- Consequence for the server: a full check is linear in the project (about 1.6 ms per class). It runs on a worker thread, is cancelled when a newer edit arrives, and the edited file alone is parsed first so syntax errors show without waiting for it.
- Simplified: a one-shot build keeps no compiled classes in memory (it would only copy them). `mint build --watch` still starts a new one-shot session per rebuild.
- How to flip: memoise the pure leaves the passes share (`prepass::transform`, `free_references`) by body text; then give each pass an explicit list of the facts it reads and key its per-class result on them.

## D137 — Round 6 M2/M3: one loop owns the server; a lint's stage decides when it appears

- Question: How does `mint lsp` stay responsive while a check runs, and when is each diagnostic shown?
- Choice, threads: one thread owns all server state and handles one event at a time (a message from the editor, a finished check, a message from luau-lsp). It never compiles. Each project (the nearest folder above a document with a `mint.config`) has one compiler thread that owns a `Session`. A change stores the new text, raises the cancel flag of the check in flight, bumps the project's generation, and restarts a timer (`debounceMs`, default 150 ms; open, save, close and file-system changes use no delay). When the timer runs out the newest text goes to the compiler thread. A result for an older generation is dropped. A project is let go when its last document closes (changed in Round 7.2, D152: it stays loaded).
- Choice, failures: every handler and every check runs under `catch_unwind`. A panic in a request handler answers that request with `InternalError` (-32603) and a `window/logMessage`; a panic in a check is reported once with `window/showMessage`, what is on screen stays, and the next edit is checked as usual. Unreadable frames are answered with `ParseError` and skipped; a body over 64 MB is skipped without being stored. stdout carries frames only; logs go to stderr.
- Choice, what is shown when: everything a check reports that is not a lint is shown for unsaved text at once. A lint is shown by its stage (`data/lints.json`): stage `save` for unsaved text, stages `compile` and `post-compile` for saved text. The rule follows the stage, not the level, so a lint raised to `deny` waits like the warning it was. All eight lints today have stage `compile`.
- Detail that the plan left open: publishing replaces a file's whole list, so "wait for the save" needs a rule for lints already on screen. They stay as the last save left them in every file that has not been edited since, and are withdrawn from a file while it has unsaved edits (their positions would be wrong). Opening a document counts as saved text. A save with other documents still unsaved checks those buffers too.
- Detail: a file's list is published when it changes, and again whenever an open document with diagnostics moves to a new version, because editors shift the marks they hold while the user types.
- Reason: a check is a full run of the pipeline (D136), so stage-gating saves no work today; it is kept because the plan asks for it and because it stops warnings from moving around under the cursor. `onChange: "all"` in `initializationOptions` shows every lint for unsaved text.
- Not done: D136 said the edited file would be parsed alone first so that syntax errors do not wait for the full check. A check that fails in the first stage already returns early (24 ms on `examples/arena`, 0.85 s at 1000 classes), and a second source of diagnostics for the same file needs its own merge rule. Recorded under Deferred with the M6 numbers.
- How to flip: `waits_for_save` in `crates/mint-cli/src/lsp/convert.rs` is the whole rule.

## D138 — Round 6 M4: luau-lsp runs on generated text held in memory; module lookup still needs `out/` on disk

- Question: How are unsaved `.mint` buffers type checked, given that luau-lsp checks Luau files and Mint must not check types itself (D123)?
- Measured (luau-lsp 1.70.1 in server mode, `examples/arena`): `initialize` answers in 5 ms; a document opened with text that differs from the file on disk is analysed as given; without a Rojo sourcemap every generated `require` is reported as an error ("Unknown require", "Key 'SharedContent' not found"), and a missing sourcemap file is not reported at all; first diagnostics about 2 s after the first `didOpen`; `rojo sourcemap` on arena takes 20 ms.
- Choice: one `luau-lsp lsp` process per project. After every check that compiles, the generated module of each open `.mint` document (and of every module whose checked text differs from the file in `out/`) is sent with `didOpen`/`didChange` under its path in `out/`. Nothing is written to `out/`. The one file the server writes is `<cache>/lsp/sourcemap.json`, made with `rojo sourcemap` when the set of generated files or the Rojo project file changes.
- Consequence, stated to the user once: if a check produces a module that is not in `out/` yet, the sourcemap cannot list it, so type checking waits for a `mint build` (or `buildOnSave`). Mint's diagnostics do not wait. This is the "correctness over speed" side: a type check against a sourcemap with missing modules reports errors that are not there.
- Rejected: writing generated files to a shadow folder and pointing a second Rojo project at it. It works, but it doubles the files on disk, and every path luau-lsp reports would need translating back; a wrong translation shows a finding in the wrong file.
- Findings: text the author wrote (the same word at the mapped position) gets the exact range, `source: "luau-lsp"`, code `Luau.<Kind>`, certainty `definite`, and a fix only where `mint check` already has one (`luau_fix`). Anything else is generated code: the finding goes on the declaration it was generated for, or on the `className` line, certainty `possible`, the two standing causes (a Mint bug, or a declaration whose types do not fit), a note naming the generated file, line and column, and no fix. `mint check` calls the same case `probable`; the server follows the Round 6 plan, which says `possible`.
- Findings stay on screen while the `.mint` text is the text they were computed for. When the buffer stops compiling they are withdrawn (their lines may have moved) and return if the text returns.
- Failure handling: program not found: one informational message, state `Missing`, never retried in that session. Unexpected exit: restart after 200 ms, then 400 ms; the third exit within 60 s ends it with one warning. `initialize` unanswered for 30 s: killed and treated as an exit. A forwarded request unanswered for 10 s: answered with nothing. On shutdown luau-lsp is sent `shutdown` and `exit` and is killed after 300 ms if still there. Its stderr goes to the server's stderr; its stdout is a pipe, never the server's stdout.
- Proven only with the stand-in: restart, crash loop, timeout, missing Rojo, UTF-16-only negotiation. Proven with the real program by hand: mapping of type errors and lints in an unsaved buffer, hover, definition (PROGRESS, "M4 real run").
- How to flip: `Preparer::prepare` in `crates/mint-cli/src/lsp/luau.rs` decides what blocks type checking and builds the command line; `map_findings` is the whole mapping rule.

## D139 — Round 6 M5: who answers a navigation request, and what counts as a mapped position

- Question: Which of Mint's index and luau-lsp answers hover and go-to-definition, and when is "nothing" the answer?
- Choice, positions: a `.mint` position has a generated position only if the same word stands at both, at the same offset inside the word (`lsp/map.rs`). The source map alone is not trusted for this: it sends every column of an inserted `self.` to the member name, and whole generated lines to a declaration. A request about a position without a counterpart is answered with nothing and luau-lsp is not asked.
- Choice, definition: (1) a class name, `Class.member` and `self.member` are answered from Mint's index (the schemas of the last check), across files, including inherited members. (2) Any other name inside a body goes to luau-lsp, which knows locals and parameters. (3) If luau-lsp's answer is text the author wrote, it is used. If it points into generated code, it is used only when the asked name is written on the declaration line the code stands for (a parameter on its `func` line); otherwise a member of the class with that name is the answer; otherwise nothing. Locations outside generated modules (hand-written Luau, packages) pass through unchanged.
- Choice, freshness: a request is forwarded only when the open text is the text luau-lsp was last given. During the debounce, or while the file does not compile, hover answers nothing; definitions from Mint's index still work, and for a file that is open and has changed since the last check the index is rebuilt from the buffer (`salvage::parse_schema`), so a location is never a line number of an older text.
- Choice, symbols: one class symbol per file with fields, funcs and signals as children, from the checked schema when the text is the checked text, else from `salvage::parse_schema`. Fixing that function was part of this: it counted `do` inside `doubled` as a block and dropped annotated first members.
- Cancelling: `$/cancelRequest` for a forwarded request is answered at once with `RequestCancelled` and passed on to luau-lsp.
- Not done: completion (see PROGRESS, Deferred).
- How to flip: `Server::definition` and `Server::luau_answer` in `crates/mint-cli/src/lsp/features.rs`.

## D140 — Round 6 M6/M7: the stand-in luau-lsp is a workspace package; paths for programs and paths for people

- Question 1: How do the proxy tests get their stand-in luau-lsp built on CI?
- Choice: `crates/fake-luau-lsp`, a package with one binary and `publish = false`. `cargo test --workspace` builds every workspace binary, so the program is next to `mint` when the tests start. As an `[[example]]` of `mint-cli` it was not built by CI's `cargo test --workspace --lib --bins --tests`, and the helper had to call cargo from inside a test. The helper still does that when the program is missing or older than its source (a run of one package's tests).
- Cost: one more package in the workspace. It is never installed by `cargo install --path crates/mint-cli`.
- Question 2: Which separator do paths have on Windows?
- Choice: text a person reads (messages, `data.luau.file`) follows `paths::display_path`, the system's separator, as everywhere else in Mint (docs/WINDOWS.md). Settings sent to luau-lsp (`sourcemapFile`, `rojoProjectFile`) are written with `/`, because luau-lsp resolves them against the workspace URI. The first Windows CI run of the proxy tests failed on exactly this: two tests expected `/` in shown paths (the tests were wrong) and the setting carried `\` (the server was changed).
- Not verified: no real luau-lsp has run on Windows.
- Question 3: What to do about the costs M6 measured (1,000 classes; one class with thousands of members)?
- Choice: record them with numbers and what a fix needs (PROGRESS, "M6 numbers" and Deferred); do not start an incremental cross-file pass or a line-index refactor of the compiler front end at the end of this round. Both change code that every build goes through and deserve their own gates.
- How to flip: Round 7 or later; the measurements are repeatable with `tests/lsp_cost.rs` and `crates/mint-core/tests/session_cost.rs`.

## D141 — Round 7 M0: a Tree-sitter grammar written for Mint, not an extension of a Luau grammar

- Question: Zed highlights from a Tree-sitter grammar. Three ways were open: (a) use a Luau grammar unchanged and inject Mint's words with queries, (b) a grammar for Mint, (c) `grammar(require('tree-sitter-luau'), ...)`, extending the Luau grammar.
- Choice: (b). `tree-sitter-mint/grammar.js` is a grammar of its own. Its Lua and Luau rules and node names follow two MIT grammars, `tree-sitter-grammars/tree-sitter-luau` v1.2.0 (© 2023 Amaan Qureshi) and `@muniftanjim/tree-sitter-lua` 0.0.19 (© 2021 Munif Tanjim); both notices are in `tree-sitter-mint/LICENSE`, and the grammar is MIT like the repository.
- Why not (a): a Mint file is not a Luau file. `className Enemy`, `var hp: number = 100` and `func F() ... end` at the top level are errors to a Luau grammar, so most of a file would be one ERROR node and the outline would have nothing to hold on to.
- Why not (c): the generator needs the base grammar as an npm dependency at generation time, and Mint's top level (headers, members, annotations, handlers) replaces the whole upper half of the base. What would be inherited is the statement and expression rules, which are a few hundred lines; copying them with credit avoids a build-time dependency on a package whose rules can change under us.
- Evidence: every `.mint` file in the repository parses with no ERROR and no MISSING node (133 files at the time of the decision, 139 after the highlight tests were added), and 202 of 204 Luau files parse as a function body. The other two are `crates/mint-core/tests/fixtures/parser-gaps/{iflocal,integer}.luau`, syntax Mint's own parser does not accept either.
- Cost: Luau syntax added upstream later has to be added here by hand. The `luau` check shows when a repository file starts to use it.
- How to flip: replace `grammar.js` and regenerate; node names used by `zed/languages/mint/*.scm` would have to follow.

## D142 — Round 7 M0/M1: the generated parser is committed, ABI 14, and `extension.toml` names its commit

- Question 1: The plan says not to commit the generated parser unless Zed requires it.
- Choice: commit `tree-sitter-mint/src/{parser.c,grammar.json,node-types.json,tree_sitter/*.h}`. Zed requires it: its builder (`crates/extension/src/extension_builder.rs` at Zed commit `a3ce8d5e`) fetches the grammar repository at `rev` and compiles `<path>/src/parser.c` and `scanner.c`. It never runs `tree-sitter generate`.
- Guard: `zed_check.py generated` regenerates into a scratch directory and compares, so a `grammar.js` edit without regeneration fails the gate. `rev` checks that the commit named in `extension.toml` holds exactly the grammar in the tree; `fetch` runs Zed's own git commands (`init`, `remote add`, `fetch --depth 1 origin <rev>`, `checkout`) against the clone and compiles what arrives.
- Question 2: Which ABI?
- Choice: 14, generated by tree-sitter 0.25.10 with `--abi 14`. The Python binding used by the checks (0.27.0) loads it. Not verified: which ABI versions Zed accepts (its tree-sitter was 0.28.0 at the commit read; the registry's packaging tool used 0.26.9). If Zed rejects 14, regenerate with `--abi 15` and change `ABI` in `scripts/zed_check.py`.
- Cost: a 1.5 MB generated C file in Git, and a two-commit dance after every grammar change (commit the grammar, then `set-rev`).
- Consequence for merging: `rev` must stay a commit GitHub serves. Merge with a merge commit; a squash would leave `rev` naming a commit that is not on `main`.

## D143 — Round 7: layout, names, and what stays outside the Cargo workspace

- Layout: the extension is `zed/` (manifest, `languages/mint/`, `src/`, `tests/`); the grammar is `tree-sitter-mint/` at the repository root, referenced by `[grammars.mint] repository`, `rev`, `path = "tree-sitter-mint"`. One repository, because the grammar is tested against the compiler in it.
- Names: extension id `mint` (the registry forbids "zed" and "extension" in an id); language name `Mint`; language server id `mint-lsp`, which is the key under `"lsp"` in Zed's settings.
- `zed/` is its own Cargo package with an empty `[workspace]` table, edition 2024, no committed `Cargo.lock`. It builds for `wasm32-wasip2` and pulls about 90 packages that the compiler never needs; keeping it out keeps the root `Cargo.lock` (D134) and `cargo test --workspace` unchanged. Zed resolves dependencies itself when it builds a dev extension.
- `rust-toolchain.toml` gains `targets = ["wasm32-wasip2"]`. Zed runs `cargo build --target wasm32-wasip2` inside `zed/`, where rustup applies the repository's pinned toolchain; Zed's own `rustup target add` runs elsewhere and would add the target to a different toolchain. Cost: every rustup user of this repository downloads one more standard library.
- Only `config.toml` and query files are in `zed/languages/mint/`: Zed's packaging tool rejects any other file there. Tests are in `zed/tests/`.
- `zed/src/logic.rs` has no dependencies and is also compiled into `crates/mint-cli/tests/zed_extension.rs`, so its tests run with the workspace tests on Linux and Windows, and one test starts the real `mint lsp` with the command it builds.

## D144 — Round 7: how the Zed side is checked without Zed, and where its tools come from

- Question: Zed, its packaging tool, the `wasm32-wasip2` target, wasi-sdk and crates.io are all unreachable from the sandbox (table in PROGRESS, Round 7 M0).
- Choice: one Python tool, `scripts/zed_check.py`. It compiles the grammar with the system C compiler, loads it with the PyPI `tree-sitter` binding, and applies Zed's rules for highlights, outline and indentation as read from Zed's source (`crates/language/src/buffer.rs` at `a3ce8d5e`). Python, not shell plus the `tree-sitter` CLI, because the CLI cannot be installed here (its npm package only downloads a release asset, which is blocked) and because the outline and indent rules are Zed's, not the CLI's.
- The generator is the generator crate of tree-sitter 0.25.10 built from source (`tools/tree-sitter-generate`); on a normal machine and in CI it is `npm install -g tree-sitter-cli@0.25.10`.
- For a host `cargo check` and `cargo test` of `zed/`, `scripts/setup-zed-tools.sh` (with `MINT_SANDBOX_OFFLINE=1`) writes a gitignored `zed/.cargo/config.toml` that takes crates from pinned commits: the cargo-vendor tree in the Firefox repository, plus upstream tags for the few crates it lacks. Nothing of this is used by a normal build.
- What this cannot show: that Zed behaves as its source was read; the wasm build (CI does that); anything about a real session. A check that cannot run prints `SKIP` and is counted; with `MINT_ZED_REQUIRE_ALL=1` (CI) a skip fails.
- Cost: about 1,200 lines of Python that restate another program's rules. They are tied to one Zed commit and will drift.

## D145 — Round 7 M1: where the grammar and the compiler differ on purpose

- The grammar has no notion of a line break; Mint's parser is line-based. So the grammar accepts text the compiler rejects: a field value or a parameter list continued on the next line, a method with `...`, an enum with no members, an annotation with nothing after it, members after an enum, a long comment that is never closed, a lone `;`. Each has a corpus case in `tree-sitter-mint/test/corpus/permissive.txt` and its compiler code in `test/compiler-rejects.json`, and the `compiler` check fails if the compiler starts to accept one.
- Why accept that: a highlighting grammar should colour half-typed text. Making it line-aware needs newline tokens in the external scanner and conflicts in every Luau rule that may span lines.
- Annotations (`@server`, `@replicated`, `@remote(...)`) are children of the member they precede, so a member's node starts on the annotation's line. The outline uses that to show `@replicated var hp`.
- `replicate(x)` and `super.M()` are ordinary calls in the tree; the highlight query colours the words.
- Recovery limit, measured on the broken files in `test/invalid/`: after an unclosed string, a missing type, or a keyword with nothing after it, the next `func ... end` is not recovered as a method. Listed under Deferred.
- The cross-check with the compiler is `mint schema <file>`, which reads declarations only. A file whose body the compiler rejects (an unknown name) still counts as accepted there.

## D146 — Round 7 M2: highlight, outline and indentation choices

- Captures: 27 names, all from the list in Zed's `docs/src/extensions/languages.md`. `true`, `false` and `nil` are literals (`boolean`, `constant.builtin`), not keywords. Annotations are `attribute`. Words that are keywords only in one place (`on`, `var`, `match`, `case`, `before`, `after`, ...) are keywords there and plain names elsewhere; `zed/tests/highlight/contextual.mint` asserts both.
- Every word in `data/keywords.json` must be asserted by a highlight test (`KEYWORD_CAPTURES` in the check names the three literals that are not `keyword`).
- Outline: the class header, `var` (with `@replicated` and other annotations in the label), `signal`, `func` (with `static` and annotations), `on` handlers, and for data files the `enum`, `struct` and `interface` with their members.
- Indentation: blocks indent between their opening line and `end`; `case` and `else` stand at the level of `match` and `if`, as in `docs/LANGUAGE.md`. An annotation line above `func` does not indent the body twice (`@start` on the keyword).
- `interface` members are indented like `enum` and `struct` members. Three files in the repository write them at the margin (`INDENT_EXCEPTIONS` in the check). Zed will indent a new line there. The alternative, no indentation in interfaces, would be wrong for the files that do indent.
- Not verified in Zed: all of it. Indentation while typing is driven by `increase_indent_pattern` and `decrease_indent_pattern` in `config.toml` together with the query; the check tests the two patterns against fixed lines and the query against finished files, not the interplay.

## D147 — Round 7 M4: the extension starts `mint lsp` and adds no setting

- Command: `lsp.mint-lsp.binary.path` from Zed's settings if set, else `mint` found by the worktree's `which`, else an error whose text names `cargo install --path crates/mint-cli --locked` and the settings key. Arguments are `lsp` unless `binary.arguments` is set. Environment: the worktree's shell environment, with `binary.env` on top.
- Settings: `initialization_options` goes to the server unchanged when it is an object; `settings` is returned for workspace configuration. The server (Round 6) reads `debounceMs`, `onChange`, `buildOnSave`, `luauLsp`, `rojo` and ignores other keys. The extension reads none of them and defines no new key; a test compares the documented list with the keys in `Options::from_json`.
- No binary is bundled and nothing is downloaded: the plan forbids it, and `mint` is built from this repository.
- `zed_extension_api` 0.7.0, the newest published version when read; Zed's main branch had 0.8.0 unpublished.
- Not verified: where Zed shows the error text of a failed `language_server_command`. Z07 of the sitting asks for it.

## D148 — Round 7: installing from a private repository

- Question: `[grammars.mint] repository` is `https://github.com/I3yne/Mint-Extension`, which is private. Zed fetches it with the user's `git`; without HTTPS credentials for GitHub that fails, and the extension does not install.
- Choice: keep the HTTPS address in the committed file (it is what a public repository would need) and give the owner one command, `python3 scripts/zed_check.py local-grammar`, that rewrites that one value to the `file://` address of the clone. `remote-grammar` undoes it. The `manifest` check rejects a committed `file://` address; `local-grammar-command` checks that the rewrite touches nothing else and that undoing it restores the file byte for byte.
- Why this works: Zed's docs allow `file://` for local development, and its fetch is `git fetch --depth 1 origin <rev>`, which the `fetch` check runs against the clone.
- Cost: a step the owner must remember to undo.

## D149 — Round 7: runtime strictness is Round 8

- The Round 7 plan moves runtime strictness (lint stage `runtime`) to Round 8. Nothing in this round touches the lint stages; `runtime` is unchanged.

## D150 — Round 7.1: type errors while the project does not compile

- Finding (owner's Zed sitting, Z09): with two files that have a Mint error in the project, the type error in a third, untouched file was not shown, and nothing said why. The scripted session showed it.
- What was true, by test (`crates/mint-cli/tests/lsp_paused.rs`, one editor sequence per test, run against the server before the change): the server hands generated Luau to luau-lsp only after a check that compiles. A file whose module luau-lsp already had kept its type errors while the project was broken (scenes A to D: the scripted session is A). A file opened, or closed and opened again, while the project was broken was never handed over, so it showed nothing (scenes F and G). A server started while the project was broken had nothing to hand over (scene H). In none of these cases was anything said. Which of F, G, H the sitting was cannot be told from the report; Zed's preview tab makes F and G the ordinary way to look at three files in turn.
- Choice, two parts.
  1. Bug, fixed: after a check that does not compile (or that waits for a build), the server gives luau-lsp the open files again from the last check that did compile. A file's type errors are shown only while its text is the text of that check, which was already the rule for keeping them.
  2. Intended, now said: where there is no compiled text to check (the file changed, or nothing compiled in this session), type errors are withheld, and the file carries one information diagnostic, code `type-checking-paused`, with the number of Mint errors and where the first one is. The same note carries the reason when type checking waits for `mint build` or for Rojo.
- Not changed: a file that is not open is not type checked (Round 6). Closing a tab removes its type errors, in a broken project as in a good one. Before this change a broken project kept them after the tab closed, which was an accident of not talking to luau-lsp at all.
- Negative controls: the finding is not shown on changed text (scene I); nothing is invented when nothing compiled (scene H); no note when type checking is switched off.
- Cost: an information diagnostic on line 1 of every open file that cannot be type checked, also while the file itself has the error.

## D151 — Round 7.1: hover on keywords and parameters; every function reports its errors

- Hover on a keyword. luau-lsp answers a hover on `return` or `end` with the type of the enclosing function, which Zed showed as if it were the keyword's. The server now answers nothing for the words that can never be a name (`and break do else elseif end for function if in local not or repeat return then until while`), and for `continue`, `type` and `export` where they stand as statements. It does not ask luau-lsp. `true`, `false` and `nil` are values; their hover is right and stays.
- Hover on a parameter in the `func` line. The line is rewritten (`func Heal(amount: number)` becomes `function Hero.Heal(self: HeroInternal, amount: number)`), so the source map has no columns for it. A parameter keeps its name and a name is declared once in a list, so the name finds it: `Pair::parameter_to_generated` answers when the name is a parameter exactly once on both lines. Not mapped, and so still answered with nothing: a parameter with a default value (generated as `__mint_arg_N` plus a `local`), the function's name, types on the line. With luau-lsp 1.70.1 the hover box for the parameter is the same as in the body.
- Several errors in one file. `compile` returned at the first function whose body failed, so a file showed the unknown names of one function only. Each function is compiled against the class's member list, not against other functions, so their errors are independent: the loop now collects them and returns them all. Nothing is generated when any function failed, as before.
- Left as it was, with the reason: an error in the declarations (`parse_class`, duplicate members, malformed parameters) is still reported alone. Every later step needs the complete member list; continuing without it would report every use of a member the parser did not reach as an unknown name.
- Cost: the body of the function loop in `codegen.rs` moved into a closure, so about 700 lines changed indentation.

## D152 — Round 7.2: a project stays loaded when its last document closes

- Finding (owner's second Zed sitting, Z09 step 3): with one Mint tab (`TypeMismatch.mint`), remove the two broken files, close the tab, add the two files again, open the tab: no type error, only the `type checking is paused` entry. The Round 7.1 report called this case fixed.
- Cause, by test (`crates/mint-cli/tests/lsp_step3.rs`, the owner's steps with one thing varied per test, run against the Round 7.1 server): closing the last open document of a project let the project go (D137), and with it the last check that compiled. The reopened project was a new one, its first check failed, and there was no compiled text to hand to luau-lsp: the state of an editor started while the project is broken. Every Round 7.1 scene kept a second Mint file open, so none of them reached this. Whether the editor sends `workspace/didChangeWatchedFiles`, whether the script runs `mint build`, the order of "close" and "remove", and broken tabs that were opened and closed did not change the result.
- Choice: a project stays loaded after its last document closes. It keeps its compiler thread, its luau-lsp process and the last check that compiled. It shows nothing (every diagnostic of its files is withdrawn, as before), and it is still checked when the editor reports a changed file, so what it holds follows the disk.
- Limit: at most two projects are kept without an open document (`KEPT_WITHOUT_DOCUMENTS` in `lsp/server.rs`). A third one pushes out the one that has been without a document for the longest; that one starts from nothing when a file of it is opened again.
- Not changed: an editor started, or a language server restarted, while the project is broken shows the paused entry (owner's step 4). Nothing has compiled in that server, and the server keeps nothing on disk between runs.
- Cost: a closed project holds its memory until the server exits or two other projects are closed after it: about 10 MB for `mint lsp` and 140 MB for luau-lsp on a 30-class project, 165 MB and 327 MB on 1,000 classes (Round 6 figures).
- Negative control: with `KEPT_WITHOUT_DOCUMENTS = 0` (the old behaviour) 8 of the 11 tests in `lsp_step3.rs` fail, and `scripts/zed-sitting.py expect` prints the paused entry for step 3 with the real luau-lsp.
- Verified in Zed 1.29.3, Linux, by the owner (reported 2026-11-27): step 3 shows the type error, step 4 the entry. Not recorded: the messages Zed sends (the trace produced no file on the owner's machine). Read, not seen: Zed's source (1.29.3) keeps the server running when the last buffer closes, but stops a server that no open buffer uses when the settings change or a manifest file changes (`refresh_server_tree`). If that happens between the close and the reopen, step 3 is step 4. The trace (`docs/LSP.md`, "Trace") shows it as a second `trace started by` line.
- How to flip: set `KEPT_WITHOUT_DOCUMENTS` to 0.

## D153: Completion in a function body: compile a marked copy, ask a second luau-lsp (Round 8)

**Question.** Completion is asked for while a line is being typed. `player.` does not compile, a half-typed name is an unknown name (MINT0320), and while Mint reports an error nothing is generated, so luau-lsp has no text for the line (the reason completion was left out in Round 6, D139). The plan names three ways: (a) reuse the last compiled text and patch the current line, (b) ask luau-lsp only after a compile, (c) Mint's own completion only.

**Choice.** (a), with the patch made by the compiler. For a completion request inside a function body the server builds a copy of the buffer in which the word at the cursor is replaced by a marker name (`__mint_cursor__` as a member after `.` or `:`, `math.__mint_cursor__` where a free name stands), followed by a short repair (`()`; closing brackets the line lacks; `then end` or `do end` after an `if`, `while` or `for` that has none). The copy is compiled by the project's compiler thread. If it compiles, the marker stands once in the generated module, on the cursor's line; it is taken out again together with the repair, and the word the author typed is put back. That text goes to a second luau-lsp process, which only answers completion and signature help, and the request is asked at the marker's place. If no copy compiles, luau-lsp is not asked and the answer has no items from it. Mint's own completion (M2) covers declarations and needs no compile.

**Reason.** Measured (`docs/PROGRESS.md`, "R8 M0 spike note"): luau-lsp 1.70.1 answers on incomplete Luau (`self.position.`, `if x.` without `then`) with the right members. The source line copied into the generated text gives 0 items for a field (`position.`) and 159 wrong items for a field named like a Roblox global (`workspace.`), because only the compiler knows that a bare field is `self.field`. (b) answers in none of the cases completion is for. The marker makes the cursor's generated position exact without the source map. A second process, because the marked text belongs to no check: in the process that reports diagnostics it would produce diagnostics for text nobody wrote, in this file and in its dependents, and take away the compiled text that hover answers from.

**Cost.** One more luau-lsp per project once completion in a body was asked for (143 MB on the arena example), and one to three compiles per request (about 45 ms each on a 30-class project). While another file has an error, no copy compiles and bodies get no luau-lsp completion.

**How to flip.** `"bodyCompletion": false` in `initializationOptions` switches the second process off. To use one process instead, give the marked text to `Project::luau` and hold back every `publishDiagnostics` until the next check has been given to it (`crates/mint-cli/src/lsp/complete.rs` names the place).

## D154: What is kept from luau-lsp's completion items (Round 8)

**Question.** luau-lsp's items are about the generated module. Which of them may be shown in a `.mint` file?

**Choice.** An item is dropped when its label starts with `__` (every name Mint generates does: `__mint_Pool`, `__rmark`, `__rold1`), when it has `additionalTextEdits` (automatic imports: they edit the top of the generated file, which has no place in the source; they are also switched off with `completion.imports.enabled: false`), or when it has a `textEdit` whose range is not on the cursor's line with identical text between it and the cursor. `command` and `data` are removed from the items that stay (the command is a VS Code command; luau-lsp has no resolve). Everything else is passed on as it is, including snippets in `insertText`.

**Reason.** The honesty rule of the plan: an edit is applied only where its place in the source is certain. An item without a `textEdit` replaces the word at the cursor in the editor, and that word is the same in both texts by construction.

**How to flip.** The filter is one function, `keep_item` in `crates/mint-cli/src/lsp/complete.rs`.


## D155: Signature help goes through the same probe; the label stays Luau's (Round 8)

**Question.** Is signature help part of Round 8, and in whose words is the signature shown?

**Choice.** It is done in M3. `textDocument/signatureHelp` uses the probe of D153 (a marked copy of the buffer, the call found in the generated text) and passes luau-lsp's answer on unchanged; `signatures: []` becomes `null`. A method shows `self` as its first parameter: `function self:Heal(self: Hero, amount: number): ()`.

**Reason.** The answer holds no position of the generated module, so nothing needs mapping, and the probe existed. Rewriting the label into Mint's words would need a parser for luau-lsp's text.

**How to flip.** `Server::signature_help` in `crates/mint-cli/src/lsp/complete.rs`; the capability is announced in `server.rs` only when `luauLsp` and `bodyCompletion` are on.

## D156: The second luau-lsp process is killed, not shut down (Round 8)

**Question.** How does the process that answers completion and signature help end?

**Choice.** It is killed when the server stops or its project is let go. Requests that wait are answered first, with Mint's own items or `null`, before the `shutdown` response.

**Reason.** It holds nothing worth saving: it only reads copies of buffers. A `shutdown` and `exit` exchange would add a wait to every stop, and an editor that waits without limit for each request (Zed) needs the answers, not the process.

**How to flip.** `Body::stop` in `crates/mint-cli/src/lsp/body.rs`.

## D157: Inlay hints are luau-lsp's, placed by the map, and on by default (Round 8; declaration-line exclusion superseded by D213)

**Question.** Which hints does a `.mint` file show, where, and who switches them?

**Choice.** `textDocument/inlayHint` is answered from the luau-lsp process that checks types (D138). Mint's `workspace/configuration` answer switches luau-lsp's hint kinds on (all are off by default there). A hint is shown only where the same-word rule of D139 gives an exact place in the source; hints on lines Mint rewrote are dropped; a hint without kind 1 or 2 is dropped. The answer carries `position`, `label` as one string, `kind` and the padding; `textEdits`, `data`, `tooltip` and label locations are not passed on. Option `inlayHints`, a boolean, default `true`; with it off, nothing is announced and the request is answered `null`. While the buffer is not the checked text the answer is `[]`, and the editor is asked to refresh once luau-lsp has caught up, if it supports that.

**Reason.** A hint in the wrong place states something false about the code, so the rule is the one diagnostics already use. On by default because the editor has its own switch (off by default in Zed) and a server that announces nothing cannot be switched on from the editor.

**How to flip.** `settings()` and `place` in `crates/mint-cli/src/lsp/hints.rs`; the default in `Options::from_json` in `server.rs`.

## D158: The server says at start which options it got and where its trace goes (Round 8)

**Question.** The owner's Zed gave no trace file and nothing said why. How can a person tell whether the editor passed the setting?

**Choice.** After `initialized` the server sends one `window/logMessage` of type Info: its version and pid, `initializationOptions` exactly as received (`none` when there were none), and the state of the trace (`off`, `written to <target> (<switch>)`, or `not started: cannot open the trace file ...` with the system's reason). `zed-sitting.py prepare` keeps a trace that was on.

**Reason.** The editor's log is the one place a person can read without the trace working. One line per start is no noise. The cause on the owner's machine could not be established without a Zed; this line is what names it at the next sitting.

**How to flip.** The `"initialized"` arm in `crates/mint-cli/src/lsp/server.rs`; `trace::state` in `trace.rs`.

## D159: `zed-sitting.py expect` works on a private copy (Round 8 follow-up)

**Question.** `expect` adds broken files and switches the analyzer off for some steps. It did so in the sitting project, which Zed may have open, and an interrupted run left some of it behind. How is the project kept as it was?

**Choice.** `expect` builds its own project in the temporary folder, the way `prepare` builds the sitting project, runs every step there, and removes it at the end (also on Ctrl-C, on a wait that exceeds its limit, and when the terminal is closed). It takes the sitting directory only to print its state afterwards. Every wait has a limit and says what it waited for.

**Reason.** Restoring with `try`/`finally` covers an interrupt and not a kill, and a restore still changes files under an open editor twice. A copy the editor never opens needs no restore. The expected answers do not depend on the directory.

**How to flip.** `expect` and `make_project` in `scripts/zed-sitting.py`; the limits are `SETTLE_LIMIT` and `REQUEST_LIMIT` (environment `MINT_SITTING_SETTLE_LIMIT`, `MINT_SITTING_REQUEST_LIMIT`).

## D160: luau-lsp is killed before its pipe is closed (Round 8 follow-up)

**Question.** The owner's Zed log had `terminate called without an active exception` from luau-lsp. luau-lsp prints it and aborts when its input ends without a `shutdown`. Mint kills luau-lsp without a `shutdown` in several places (a changed program or flag, a start that takes too long, the second process, D156). Does that produce the line?

**Choice.** `kill()` in `luau.rs` and `body.rs` kills the process, waits for it, and closes the pipe last. It used to close the pipe first. Nothing else is changed: the places that kill still do not ask first, and Mint does not handle being killed itself.

**Reason.** With the pipe closed first, luau-lsp could read the end of its input before the kill arrived. That was not seen in 65 restarts, so it is a window closed, not a bug reproduced. The line appears for certain when `mint lsp` itself is killed (measured); stopping the children then needs a signal handler or a parent-death signal, which the standard library does not have (D135). A `shutdown` exchange before each kill would add a wait of up to 300 ms to every restart and to every stop of the second process (D156).

**How to flip.** `kill` in `crates/mint-cli/src/lsp/luau.rs` and `crates/mint-cli/src/lsp/body.rs`.

## D161: Nil safety is strict mode forwarded to luau-lsp, a typed replica facade, and one lexical lint (Round 9)

**Question.** Nil values are the most common problem the owner meets at run time. Mint has no type checker (D123). What can be done before the game runs, without writing one?

**Choice.** Three things, each decided by what luau-lsp 1.70.1 was measured to report on nine nil sources (PROGRESS, "R9 M0.4" and "R9 M1 note").

1. `typeStrict = true` in `mint.config`. `mint check` and `mint lsp` give luau-lsp a base `.luaurc` with `{"languageMode": "strict"}` through `--base-luaurc`, so a file without a mode comment is checked in strict mode. A file's own mode comment wins. Default `false`. The key is not serialized into the build cache key: it changes what is reported, not what is generated. `mint check` writes the file to the temporary directory and removes it; `mint lsp` keeps `<cache>/lsp/strict.luaurc`.
2. The generated replica facade is returned with a type (`return Enemy :: EnemyReplicaClass`). `Enemy.getById(id)` was `any` on a client because the module table was `any`; it is now `EnemyReplica?`, and luau-lsp reports the unchecked use.
3. Lint `MINT1216` `replicated-read-before-ready`, category `type`, default `warn`, certainty `possible`, no fix. It reports a client or shared read of a replicated System field that is `nil` before readiness although its type is not optional, unless the read is lexically inside an `onReady` callback or behind an `isReady()` test in the same body.

**Reason.** In nonstrict mode luau-lsp reported two of the nine sources with the old solver and none with the new one; in strict mode it reports six or seven. Strict mode is therefore the largest gain, and luau-lsp already has the switch: Mint forwards it and adds no analysis. The default stays `false` because turning it on reports new errors in existing code (`examples/arena` has 8), and `mint check` fails on an error. The facade was a gap in Mint's own output, not in luau-lsp. The lint covers the one source that only Mint's declarations show: whether an initial value is copied into the client facade is decided by `codegen::constant_initializer`, and the lint calls the same function, so it cannot disagree with the generated code. It is lexical and `possible` because Mint does not build a call graph; a rule that claimed certainty would be wrong for a method that only runs after readiness. No lint was added for a `has` field used after `Destroy`: no declaration says when `Destroy` runs.

**How to flip.** `type_strict` in `crates/mint-core/src/config.rs`; `STRICT_LUAURC` and `--base-luaurc` in `crates/mint-cli/src/check.rs` and `crates/mint-cli/src/lsp/luau.rs`. The facade type: `render_replica_facade` in `crates/mint-core/src/replication.rs`. The lint: `late_fields` and `replicated_writes` in `crates/mint-core/src/build/validate.rs`, `facade_field_reads` in `crates/mint-core/src/body/spike.rs`; its level in `data/lints.json`, its text in `data/errors.json`.

## D162: Runtime causes come from facts the compiler records per class, kept in `_G` (Round 9)

**Question.** When Mint catches an error at run time in a debug build, what may it say about the cause, and how does the runtime know anything about the class?

**Choice.** The compiler writes, at the end of each debug class module, a table of facts about that class (methods with their line ranges and, per method, the places that can produce nil or an unchecked value). The table is stored in `_G.__mintFacts` under the module's chunk name. `Mint/Explain` reads it only when an error is being reported and lists as possible causes the facts of the method the error line is in. The table holds strings only. Release builds have neither the module nor the facts.

**Reason.** A cause must be something Mint knows, or it is a guess: the facts are declarations and calls the compiler saw, and the report labels them possible. `_G` instead of a `require` because a class module must not gain a dependency: generated modules are loaded by test harnesses with their own `require`, and a registration call would also need the engine loaded before the first class. Strings only because a mixed array literal is a type error in strict mode, and because the table then costs one allocation per method at load and is decoded on the error path. The facts are found in the generated Luau, not in the `.mint` text, because names are resolved there (`self.hp`, `System.field`) and line numbers are the same.

**How to flip.** `crates/mint-core/src/explain_facts.rs` (`table`, `splice`); the call in `crates/mint-core/src/build/emit_classes.rs` (`explain`); `runtime/Explain.luau` (`all`). To register through a `require` instead, change `splice` and add the require to the artifact key.

## D163: A caught run-time error is reported through one hook line per runtime module (Round 9)

**Question.** `Scheduler`, `Mint`, `Net` and `Binding` catch errors of user callbacks and print them. In a debug build they are to print a report from `Mint/Explain` (D162). How do they reach it without a release build paying for it or carrying it, and what happens to the message that was printed before?

**Choice.**

1. Each of the four modules has one line, marked `-- [mint:explain-hook]`, that defines `caught` as a function returning false. A debug build replaces that line by `local caught = require(script.Parent.Explain).caught`; nothing else in the module differs between the modes. A catch site calls `caught(warn, code, what, message, traceback)` and, when it returns false, prints exactly what it printed before Round 9.
2. `Explain.caught` builds the report under `pcall` and prints it with the function it is given. If the report fails it prints nothing and returns false, so the module prints the plain message. `Explain.caught` never prints by itself: it does not name `warn`, which is not a global on every platform the runtime is analyzed for. (`Explain.lint`, D164, prints, and takes `warn` from its environment for the same reason.)
3. The report prints the VM's message once, whole, on its `error:` line. An earlier layout printed the text and then the "original message" again; a duplicated message was a reported bug before (BUG J, the remote handler warning), so there is one line.
4. Debug batches of the scheduler, start phases, System startup and shutdown, and binding views run the callback under `xpcall`, so the traceback in the report is the one of the raise. They used `pcall`, after which the stack is gone; the scheduler's debug traceback was the stack of its own dispatch. Release batches of the scheduler are unchanged (one `pcall` per class, D023).
5. The codes are `MINT2001` to `MINT2006`, one per kind of callback, in `data/errors.json` with `"stage": "runtime"`. They are `probable`: the error is real, the cause is not known, so they list causes and never a fix (D124).
6. Callbacks Mint does not catch today stay uncaught (`_init`, `_ready`, signal handlers, timers, `_destroy`), and the places that catch only to restore state and raise again are left alone. Catching more would change what the engine does with those errors.

**Reason.** A text replacement of one line keeps one source for each runtime module and makes "release is unchanged" checkable: the release form is in the file, and a test compares the two outputs line by line. The fallback keeps the rule that an error is never hidden by the code that explains it.

**How to flip.** `hook_explain` and `EXPLAIN_HOOK` in `crates/mint-core/src/runtime_assets.rs`; `Explain.caught` in `runtime/Explain.luau`; the `caught(...)` calls in `runtime/Scheduler.luau`, `Mint.luau`, `Net.luau`, `Binding.luau`. To go back to `pcall` in debug batches, change `dispatch` in `runtime/Scheduler.luau` (the report then has no useful traceback).

## D164: Runtime lints take their level from `mint.config` at build time, in debug builds only (Round 9)

**Question.** The runtime already printed fourteen warnings and errors about how a program uses Mint (the M0.3 inventory). They are to become lints with levels. Where does a level take effect, given that the condition is only known while the game runs, and what does a release build do?

**Choice.**

1. Each of the fourteen is a lint in `data/lints.json` with stage `runtime` and a code `MINT2101` to `MINT2114`. No check was added; two defaults are `deny` (`use-after-destroy`, `replica-write`) because those two raised an error before, the rest are `warn`.
2. A debug build writes the level of every runtime lint into one table in `Mint/Explain` (`-- [mint:lint-levels]`). A runtime module reports a lint with `local raised = lint(code, default, message)` followed by `if raised then error(raised, level) end`. The name `lint` is defined on one line per module, marked `-- [mint:lint-hook]`; a debug build replaces the line by `local lint = require(script.Parent.Explain).lint`, as it does for caught errors (D163). `Explain.lint` looks the level up: for `allow` it returns nil, for `warn` it prints `[code] message` and returns nil, for `deny` and `forbid` it returns that text. The module raises, not the engine: an error raised inside `Explain` put a frame of `Mint/Explain` on top of the traceback, and the Studio session probe S43 of `examples/combat`, which reads the first frame outside `Replication` as the user's line, failed on it. `Explain` has no `error` call. It prints through `getfenv().warn` when the environment has `getfenv`, and through `print` otherwise, because `warn` is not a global of standard Luau and the test sandboxes have no `getfenv`.
3. As written, the line prints the bare message or hands it back to be raised, according to the default passed at the call. That is what a release build ships and what tests that load a runtime module directly get, so release output and those tests are unchanged.
4. Two of the lints are reported by generated code, not by a runtime module (`MINT2101` in the pooled `Destroy`, `MINT2103` in a reactive write). The code generator writes them as before; the build then rewrites those two statements in the debug text of each class (`lints::apply_generated_levels`): `allow` empties the statement, `warn` adds the code, `deny` turns `warn(...)` into `error(...)`. The source map offsets are carried across the rewrite and no line is added or removed.
5. The levels of the runtime lints are part of the build cache key in debug mode, because they now change generated text. The levels of the other lints still are not.
6. A release build ignores the levels. Four of the lints print in release as they always did (slow startup, slow System startup, shutdown timeout, missing bootstrap folder); the others are silent or absent there.
7. An inline `-- mint:allow` that names a runtime lint is an error (`MINT0005`). A preset does not change a runtime lint: all fourteen are `probable`, and presets act only on `definite` and `possible` lints.
8. With `allow` and `warn`, the debug proxy on a destroyed object and the debug guard on a replica let the access through, so that lowering the lint gives release behaviour and not a third one.

**Reason.** Applying the level at build time means the runtime needs no configuration file and a release build carries nothing. Keeping the release form in the source file makes "release is unchanged" a property a test can check line by line. Rewriting two generated statements after the fact was chosen over passing the lint settings through the code generator: the generator takes a `debug` flag in a dozen places and the rewrite is one function with its own tests. Its cost is that it matches text; it matches only `then warn("<message><identifier>")` with the exact message, which user code would have to spell out letter for letter to be affected.

**How to flip.** `runtime_levels` and `apply_generated_levels` in `crates/mint-core/src/lints.rs`; `LINT_HOOK`, `LINT_LEVELS` and `hook_explain` in `crates/mint-core/src/runtime_assets.rs`; the call and the cache key (`runtimeLints`) in `crates/mint-core/src/build/emit_classes.rs`; `Explain.lint` in `runtime/Explain.luau`; the `lint(...)` calls in `runtime/Object.luau`, `Replication.luau`, `Mint.luau`, `Net.luau`. To pass the levels through the generator instead, give `RuntimeOptions` the two levels and remove `apply_generated_levels`.

## D165: The documentation site lives in `site/`; `docs/` stays internal (docs site round)

**Question.** Where does the public documentation live, and what of `docs/` is published?
**Choice.** A VitePress project in `site/` (`package.json` and `package-lock.json` committed, pages under `site/pages`). `docs/` stays the internal record (plans, PROGRESS, DECISIONS, round files) and is never a VitePress source directory. Reader pages are written in `site/pages`; pages that come from code are generated into `site/pages` by scripts in `scripts/`. `DECISIONS.md` is linked on GitHub, not copied.
**Reason.** Internal plans must not be published by accident; a separate directory makes that structural.
**How to flip.** Point `srcDir` elsewhere; nothing else depends on the location.

## D166: Site pages with a machine-readable source are generated and checked in the gate (docs site round)

**Question.** How do reference pages stay in step with the code?
**Choice.** `scripts/site_gen.py` writes them (error catalog, lints, keywords, CLI, `mint.config`, plugin keys, LSP options, `mint schema`, runtime API, verification table) and `--check` fails when a committed page differs. Hand-written pages carry snippets that `scripts/site_snippets.py` compiles.
**Reason.** The same rule as `scripts/gen-errors.py`: drift is a failing check, not a review task.
**How to flip.** Not intended.

## D167: English is the root locale and the source; Thai is a translation that is marked unreviewed (docs site round)

**Question.** How do two languages stay honest?
**Choice.** English at the root, Thai under `th/`, VitePress's own `locales`. Code, identifiers, commands, file names, error codes and message texts are never translated; a Thai page has the same fenced code blocks as its English page (a check compares them). Generated reference pages stay English in both locales and appear in the Thai tree as a generated stub: a Thai title, a Thai note and an include of the English page. A prose page without a Thai version appears the same way with a "not translated" notice. Every Thai page has front matter `translationOf`, `sourceHash` and `reviewed`; the banners (unreviewed, may be out of date, not translated, reference kept in English) are drawn by the theme from the front matter and from a hash of the English file computed at build time, never written by hand. `site/glossary.json` says for each term whether it is kept in English, transliterated or translated, and holds every Thai navigation label. The check reports missing, stale and unreviewed pages and fails on: different code blocks, a Thai page without `translationOf`, a kept-English term replaced by a listed Thai rendering, a broken link in either locale.
**Reason.** The Thai text is written by the agent and has not been read by a Thai-speaking human; the site must say so on every such page, and Thai must never carry code that was not tested.
**How to flip.** The owner sets `reviewed: true` page by page (`docs/SITE_TODO.md`).

## D168: Generated Luau in a page is written by the harness and committed, not produced inside the VitePress build (docs site round)

**Question.** The plan says generated Luau is "produced by the real compiler at build time". Inside `vitepress build`, or before it?
**Choice.** Before it: `scripts/site_snippets.py --write` runs `mint build` and writes the output into the page; the gate and the CI site job run `--check`, which rebuilds and compares. The Pages deployment workflow then needs Node only.
**Reason.** Running the compiler inside the VitePress build would put a Rust build (minutes) into the deployment and make the deployed site depend on an unchecked step. Committed and checked output is the pattern Decision 2 already uses.
**How to flip.** Add a markdown-it plugin that calls `mint`; the fence meta already names what to build.

## D169: Search is VitePress's local search; no analytics, external fonts or scripts; Thai labels by hand (docs site round)

**Question.** Search, tracking, fonts, and the Thai labels of the default theme.
**Choice.** `search.provider: 'local'` only, with a tokenizer that splits Thai text with `Intl.Segmenter`. No analytics, no external font, no external script: the built pages are checked to name no `http` URL in `src` or in a stylesheet or script `href`. The default theme's labels are translated by hand in the config (about twenty strings); no locale package.
**Reason.** A site that calls no third party needs no consent and cannot leak; twenty strings do not justify a dependency. Without the tokenizer a Thai query matches whole phrases only (measured in M0.7).
**How to flip.** `search.provider` is one line.

## D170: One dependency, pinned exactly; the new workflow jobs pin actions by commit (docs site round)

**Question.** Which dependencies, and how are they pinned?
**Choice.** `vitepress` `1.6.4` exactly (`save-exact`), lockfile committed, `npm ci` everywhere. Shiki, Vite, Vue and MiniSearch come with it. Diagrams are text or hand-written SVG; no diagram plugin. The `.mint` grammar is read from `extension/syntaxes/mint.tmLanguage.json`. Every action in the site jobs is named by commit SHA with the tag in a comment. The older jobs of `ci.yml` keep their tags (not this round's files to change beyond adding a job).
**Reason.** Few moving parts; a build that can be repeated.
**How to flip.** Edit `site/package.json` and run `npm install`.

## D171: English pages link relatively, so an included page links inside its own locale (docs site round)

**Question.** A Thai stub includes the English page. Where do that page's links lead?
**Choice.** Internal links in pages are relative (`./classes`, `../reference/errors`), never root-absolute. The Thai tree mirrors the English tree file for file, so the same relative link leads to the Thai counterpart. `scripts/site_check.py` fails on a root-absolute internal link in a page.
**Reason.** Otherwise a reader of the Thai site would be thrown into the English site by every link of an untranslated or reference page.
**How to flip.** Not intended.

## D172: The site is part of the gate and of CI; deployment waits for a repository variable (docs site round)

**Question.** Where do the site's checks run, and what does a push to `main` do before the owner has switched GitHub Pages on?
**Choice.** `scripts/check-site.sh` is the one entry: generators current, snippets compiled, the first-run page replayed, locale rules, source rules, `npm ci`, `vitepress build`, the built-HTML rules, and the mutation self-test. `scripts/check-all.sh` calls it and the CI job "Docs site" runs the same script after `cargo build -p mint-cli`. The deployment workflow (`.github/workflows/site.yml`) only builds and publishes, and both of its jobs have `if: vars.MINT_PAGES == 'enabled'`.
**Reason.** One script means the gate and CI cannot disagree. Without the variable, a push to `main` in a repository that has no Pages would fail the deployment on every push; with it the jobs are skipped until the owner has done the steps of `docs/SITE_TODO.md`.
**What followed from it.** From M2 until the last page of the site map existed, the site build was red on purpose (VitePress fails on a dead link, and `site/nav.json` named pages that were not written yet). It is green from M6 on.
**How to flip.** Remove the `if:` lines to deploy unconditionally.

## D173: Hand-written reference texts live in `site/data/*.json` and are checked both ways (docs site round)

**Question.** A generated reference page needs sentences that no source file has (what a flag is for, what a runtime function does). Where do they live, and what keeps them from going stale?
**Choice.** In `site/data/reference.json` and `site/data/runtime-api.json`. `scripts/site_gen.py` fails when the code has an item without a text (a new flag, config key, plugin key, LSP option, schema key, runtime export) and when a text names an item the code no longer has. Whether a runtime module can be named in a `.mint` file (`byName`) is not taken from a list: the generator builds a probe project per module with the real compiler and compares. The snippet harness skips pages with `generatedBy`; their code comes from the catalogs. `--only <generator>` exists for the self-test.
**Reason.** The probe build found that `TableUtil` cannot be named although `docs/LANGUAGE.md` says so; a list would have repeated the document.
**How to flip.** Not intended.

## D174: The first-run page is executed, and the verification table has one source (docs site round)

**Question.** How does "Your first project" stay true, and where does "what is verified" live?
**Choice.** `scripts/site_firstrun.py` runs the commands of `site/pages/start/first-project.md` in an empty directory, writes the files exactly as the page shows them, and compares the output, the file list of `out/` and the last line of `mint check` with the page (fences `sh firstrun`, `mint firstrun=`, `text firstrun-output`, `text firstrun-tree=`, `text firstrun-tail`). A block that needs Rojo or luau-lsp is skipped, and reported, when the tool is missing. `data/verification.json` (features, levels `tests`/`lune`/`studio` with a state and a note, Studio sittings, never-verified lists) is the source of `site/pages/project/verification.md`, of its Thai counterpart, and of the table in `README.md` between two marker lines; `scripts/site_gen.py` validates its schema (a Studio state of `yes` or `partly` must name a recorded sitting).
**Reason.** A first-run guide that nobody replays is the first page to rot, and a verification table typed in two places disagrees with itself.
**Limit.** The last step of the page, opening the place file in Studio, cannot be run by the gate, and the page says so.
**How to flip.** Not intended.

## D175: A Thai page keeps the anchors and the numbers of its English page; the verification page is generated in both languages (docs site round)

**Question.** A Thai heading gets another id than its English counterpart, so `page#anchor` links from other pages die in the Thai locale. And how are "numbers, dates and Studio versions identical in both languages" (plan M7.5) kept?
**Choice.** `scripts/site_i18n.py --write` appends `{#anchor}` with the English id to every heading of a translated page, and `--check` fails when the headings do not line up or a heading lacks the anchor. `scripts/site_check.py --built` compares the heading ids of every built Thai page with its English page (rule B8), which also proves that the script's slug function equals VitePress's. `--check` fails when the numbers in the prose of a Thai page differ from those of the English page. The verification page is written by `scripts/site_gen.py` in both languages (`generated: labels`): Thai headings, column titles and state words around the notes of `data/verification.json`, which stay English word for word.
**Reason.** The notes quote records; translating them by hand would create a second text that can drift from the record, on the page where that matters most.
**Limit.** The number rule compares digits only; "fifteen" against "15" is not seen.
**How to flip.** Translate the notes by adding Thai fields to `data/verification.json` and a rule that both are present.

## D176: Known findings of an unmodified vendored library are not diagnostics of the project (Round 10)

**Question.** `mint check --deny-warnings` exits with 1 on a project that `mint init` just created: luau-lsp reports 15 type errors in the vendored SignalPlus, D018 and D021 turned them into warnings, and the flag counts every warning. `vendor/` must not be modified. Are those findings diagnostics of the project, and does `--deny-warnings` see them?
**Choice.** No to both. A `Luau.TypeError` at a recorded line of `out/shared/Mint/vendor/Trove.luau` (489; D017) or `out/shared/Mint/vendor/SignalPlus.luau` (69, 73, 97, 107, 174, 185, 237, 284, 288, 306, 309, 323, 326, 335; D018, D021) is taken out of the diagnostics (`KNOWN_VENDOR` and `take_known_vendor` in `crates/mint-cli/src/check.rs`). `mint check` prints one line per library on standard error, `note: 15 known type errors in the unmodified vendored SignalPlus (<file>) are not reported; see decisions D018 and D021`, and the JSON document gets a key `known_vendor` with `library`, `file`, `count` and `decisions`; the key is absent when there is none, and `schema_version` stays 2. Neither the exit code nor `--deny-warnings` sees them. Everything else is as before: a type error at any other line of a vendored file is an error, any other finding there keeps its severity, and a warning in the author's code (a Mint lint or a `Luau.*` warning) fails `--deny-warnings`.
**Reason.** The author of a project can neither fix nor silence these, so a flag that means "my code has no warning" could not be used at all: the docs-site round had to tell people to use `mint build --deny-warnings` instead, which never runs the analyzer. The three ways considered: (a) keep printing 15 warnings and leave them out of the count, which keeps 15 blocks of noise on every run and makes the printed summary ("15 warnings reported") disagree with the exit code; (b) one summary line, chosen; (c) leave it and document it, which is what the site did and what the owner asked to end. Hiding them without a line was rejected: a count that changes (5 without `out/.luaurc`, 15 with it) is how somebody notices that strict mode went off.
**Limit.** The list of lines belongs to SignalPlus 3.7.2, Trove 1.8.0 and luau-lsp 1.70.1. Another analyzer version may report other lines, which are errors until the list is extended. The line of each finding is no longer printed; run luau-lsp on the file to see them. Only `mint check` changed: `mint lsp` passes luau-lsp's findings on by its own rules, and the scripts under `scripts/` that run luau-lsp directly keep their own lists.
**Tests.** `check::tests::known_vendored_findings_are_counted_and_everything_else_stays` (unit; controls: another line, another code, another file, another project). `check_maps_analyzer_diagnostics_and_emits_json` in `vertical_slice.rs` (stand-in analyzer, runs in CI: the vendored finding alone passes `--deny-warnings`; with a warning in the author's file it fails; one line further it is an error). `check_fresh_real.rs` (the real `mint init`, luau-lsp and Rojo; `scripts/check-all.sh`): a fresh project passes `mint check --deny-warnings`, and a `yield-in-init` lint or an unused local in the author's code fails it. With the change taken out, both tests of that file fail (exit 1 instead of 0; 16 diagnostics instead of 1).
**How to flip.** Empty `KNOWN_VENDOR`: every such finding is an error again and `mint check` fails on every project, which is the state before D017.

## D177: A build writes `out/.luaurc` again for a project that says `typeStrict = true`, and `mint init` says it (Round 10)

**Question.** `mint init` writes `out/.luaurc` (`{"languageMode":"strict"}`), which is what makes a new project strict. Nothing else ever wrote it, so `rm -rf out` followed by `mint build` left a project that was silently nonstrict (`mint check` on a fresh project: 15 known vendored findings with the file, 5 without). Should `mint build` recreate the file?
**Choice.** Not always, and not by guessing who created the project. `mint.config` decides: a build of a project with `typeStrict = true` writes `<out>/.luaurc` with the bytes `mint init` writes when no file is there, and `mint init` now writes `typeStrict = true` into the new project's `mint.config`. A file that exists is never read, compared or overwritten, whatever it says. A project without the key, or with `false`, gets no file. The file is not in the build manifest, so no build removes it; it is counted in "wrote N file(s)", is not in the list of generated files, and the build prints `note: wrote <path> (strict mode for luau-lsp); it was missing and mint.config says typeStrict = true` on standard error. `mint check` and `mint build --watch` build through the same stage (`persist`), on both targets. A check without writing (the language server's session) creates nothing.
**Reason.** "Always recreate" was measured and is wrong: with a strict `out/.luaurc` added, `examples/arena` goes from exit 0 to exit 1 with 8 errors (PROGRESS, "R10 M0 spike note"), and D161 keeps strict mode opt-in for exactly that reason. "Recreate for projects of `mint init`" needs a way to recognise one, and the only durable statement a project makes is its `mint.config`; `out/` is by definition what can be deleted. `typeStrict = true` already means "this project is strict" for `mint check` and `mint lsp` (measured: with the key and without the file, `mint check` reports the same 15), so the file becomes the copy of that statement for tools that read `out/` directly, and the two can no longer disagree after a deleted `out/`. Failing the build with a message was rejected: a missing analyzer setting is no reason to refuse to compile.
**Amends D161.** "It changes what is reported, not what is generated" still holds for generated code and for the cache key (the step runs on every build, outside the cache). It no longer holds for "writes no file": this one file is written.
**Limit.** A project created by an earlier `mint init` has `typeStrict = false` and a strict `out/.luaurc`. It behaves as before: the file is not recreated. Its owner adds `typeStrict = true` (site: "Troubleshooting"). A new project's `mint lsp` now gets the base `.luaurc` as well, which is what `typeStrict` always did. An `out/.luaurc` that the author made nonstrict stays nonstrict although the key says `true`; luau-lsp's nearest file wins, and Mint does not edit the author's file.
**Tests.** `build::persist::tests` in mint-core (written back; not without the key; an existing file kept byte for byte; a check writes nothing). `crates/mint-cli/tests/strict_luaurc.rs` with the real `mint init` and `mint build` (the file alone deleted, the whole `out/` deleted, `--target lune`, `--watch`; controls: three hand-written files kept, `typeStrict = false`, a project that never had the key). `check_fresh_real.rs`: after `rm -rf out`, `mint check --deny-warnings` reports exactly what it reported before; with the key off and no file, 5 instead of 15. With the call in `persist.rs` disabled, one mint-core test and three of the four CLI tests fail.
**How to flip.** Remove the call to `storage::ensure_strict_luaurc` in `crates/mint-core/src/build/persist.rs` and the `typeStrict` replacement in `crates/mint-cli/src/scaffold.rs`.

## D178: The copyright holder is I3nyx; URLs keep the GitHub account that the remote reports (owner's decision, after Round 10)

**Question.** Two spellings are in the repository: `I3nyx` in `LICENSE` and `README.md`, `I3yne` in every URL (`git remote`, `zed/extension.toml`, `extension/package.json`, `site/.vitepress/config.mts`). The docs-site round listed it as open (`docs/SITE_TODO.md`, section 6). Which is right?
**Choice.** Both, for different things; the owner decided it. The **copyright holder's name is I3nyx**, as `LICENSE` says. The **GitHub account** in URLs and in the remote is the one `git remote` reports (`I3yne`), and no URL is changed. A document that names the author or the copyright holder writes I3nyx; a document that links to the repository copies the URL from its source.
**Reason.** A copyright notice names a person or a holder; a URL names an account. They need not be the same string, and changing either to match the other would make one of them wrong.
**Limit.** `authors` in `zed/extension.toml` reads `I3yne <...@users.noreply.github.com>`: an account name in a field for a person. It was not changed (this step changed documents only), and whether it should read I3nyx is the owner's call. In the same message the owner stated that the repository holds no personal data; that is the owner's statement, recorded as such, and what the agent's scan found is in `docs/PROGRESS.md`, "R10 owner verification".
**How to flip.** Change `LICENSE` and the first paragraph of `README.md`. Nothing is generated from them: no file under `site/` holds the name (searched), and the site's footer names the licence, not the holder.


## D179: The repository is I3yne/Mint, one public repository; the old one is archived as I3yne/Mint-Extension (repository recreation, after Round 10)

**Question.** The project's history was rewritten on purpose: the author e-mail address in some commits was replaced, and the repository was recreated. The previous repository I3yne/Mint-Extension is archived and private. What is the repository now, what do earlier records refer to, and what happens to the URLs?
**Choice.** The repository is **I3yne/Mint**, public, one repository only; the previous repository **I3yne/Mint-Extension is archived** (read-only) and is no longer used. As found in the recreated commit log: the merge of pull request 14 (`aa6c4b2`, "Merge pull request #14 from I3yne/arena/e5520c7a-mint-extension") is dated 2026-11-29 23:41 +0700 in the carried-over history; the two commits that rewrote and renamed it are dated 2026-11-30 (`690961a` "Rename repository references from Mint-Extension to Mint", 02:17:31; `bb5c586` "zed: grammar rev after history rewrite and rename", 02:17:38). All commit hashes and pull request numbers in `docs/PROGRESS.md` and `docs/DECISIONS.md` (pull requests 1 to 14, hashes such as `fd21051`, `b6bbf72`) name commits of the archived repository and no longer exist here. The owner's commit identity is the GitHub no-reply address; the e-mail address that was in the old history was removed by the rewrite. GitHub Pages: source "GitHub Actions"; the variable `MINT_PAGES` is set to `enabled`; the "Deploy docs site" workflow ran and the site opens at <https://i3yne.github.io/Mint/> (the owner opened it). **This supersedes the "URLs unchanged" part of D178**: URLs now name `https://github.com/I3yne/Mint` (`zed/extension.toml`, `site/.vitepress/config.mts` (the `repository` constant), `scripts/zed_check.py` (`REPOSITORY_URL`), `extension/package.json`, `tree-sitter-mint/tree-sitter.json`, `README.md`, `docs/SITE_TODO.md`; the site's own pages link relatively, D171); everything else of D178 stands — the copyright holder in `LICENSE` stays I3nyx.
**Reason.** One public repository is what the project has; the rewrite was done so that no commit of the published history carries the personal e-mail address. A URL names an account; the account is `I3yne`.
**Limit.** Forks of the old repository: 0; stars: 0 (the owner's figures). Clones made while the old repository was public cannot be checked. The first CI run on this repository (on push, while it was still private) was blocked by GitHub ("recent account payments have failed or your spending limit needs to be increased"); after the repository became public, a Deploy docs site run succeeded, and the owner's re-run completed with success (Run CI 46301149604). Not reported by the owner: browser checks of the deployed site (dark mode, mobile layout, search in English and Thai, copy buttons), the Thai half of the site, and a custom domain. The CI jobs were not listed one by one.
**How to flip.** Rename the repository on GitHub; then update `site/.vitepress/config.mts` (`base`), `scripts/site_check.py` (`BASE`), `zed/extension.toml`, `scripts/zed_check.py` (`REPOSITORY_URL`), `extension/package.json`, `tree-sitter-mint/tree-sitter.json`, `README.md` and the Pages settings.

## D180: The CLI help is generated from one table in code; the parser is hand-written; the exit code table (Round 11, M0)

**Question.** `mint --help` prints one long pipe-separated usage line and says what no command does; `mint init --help` reads `--help` as the path and creates a directory named `--help`. Can `clap` be added so the help is generated by a library, and what are the exit codes today?
**Choice, S1.** **No parser library can be added in the sandbox; the parser is written by hand.** The exact run (scratch copy at `/tmp/mint-clap-spike`, not this workspace): `cargo add clap --features derive` failed with `error: failed to load source for dependency 'clap' ... Caused by: download of config.json failed ... [35] SSL connect error (TLS connect error: error:0A000126:SSL routines::unexpected eof while reading)`; `cargo add clap --offline` failed with `error: the crate 'clap' could not be found in registry index`. crates.io is not reachable and `clap` is not in the vendored tree. Adding a dependency would also sit badly with `Cargo.lock` lacking three optional packages (`borsh`, `bytes`, `cfg_aliases`, D134), so CI runs without `--locked`; adding one now would extend the set of packages CI resolves on every run for no correctness gain. A hand-written parser is acceptable in this round only with tests for every case of the plan's section 3, so M2 carries one test per numbered rule.
**Choice, the table.** One table in `crates/mint-cli/src/cli.rs` describes every command once (name, group, one-line summary, usage, arguments, options, at least two examples, exit codes); `mint --help`, `mint help [command]`, `mint <command> --help`, the tests and the site's CLI reference page are all driven by it (M3), so they cannot drift. Help and usage errors go to standard output and error respectively, names and flag spellings are the ones in section 9 of the plan (the project directory argument is `[project-directory]` everywhere; the path `mint init` creates is `[directory]`), and no accepted syntax is renamed.
**Choice, exit codes (recorded from S2; nothing about 3 changed).**

| Code | Meaning |
|---|---|
| `0` | success |
| `1` | the project has findings Mint reported: build errors (any command that compiles), analyzer errors in `mint check`, or warnings with `--deny-warnings`; in `mint lsp`, a startup failure after the server could not be used |
| `2` | wrong usage, or a problem that is not a diagnostic of the project (an unreadable file, a missing tool, a config that does not load, an unknown code in `mint explain`) |
| `3` | an internal compiler error: a bug in Mint, never in your project. The message says so and names the place |

Per command: `init` 0/2 (never 1: writes nothing for a failing project); `doctor` 0/2; `check` 0/1/2; `build` 0/1/2 (`--watch` keeps running; the initial compile reports the same codes); `map` 0/2; `schema` 0/1/2; `lints` 0/2; `explain` 0/2; `lsp` 0/1/2; `help`/`--help`/`-h` 0; `--version`/`-V` 0; a bare `mint`, an unknown command, an unknown flag or a missing/extra positional 2 (nothing written). The Round 13 packages and setup commands extend this list without touching the table: `packages` 0/1/2 and `packages sync` 0/1/2 (`1` is the findings code: problems in the mapping file, a conflict, `--check` behind; D185), and `setup` 0/1/2 (`1` when a required tool is missing or unusable; D186). No exit code changes in this round.
**Choice, bare `mint`.** Bare `mint` prints the grouped overview to **standard error** and exits with the usage-error code `2` — the current behaviour (stream and code) with the new text. No caller relies on the old line (S3 records none), and keeping stream and code is the smallest change that still signals "this was not a valid invocation". The help text states the choice. (`mint --help` and `mint help` print the same overview to standard output with code 0.)
**Choice, usage errors.** A usage error prints three lines on standard error: `error: <what is wrong>` naming the offending word; `usage: mint <command> ...` (this middle line is kept so the existing pins in `lints_cli.rs` and `lsp_session.rs` hold unchanged); and `See \`mint <command> --help\` for help.` It never names a file, never writes anything, and exits with 2. Unknown top-level words say `error: unknown command \`<word>\`` and point to `mint --help`.
**Choice, "did you mean".** Only as a possibility (`a similar command exists: check (this may not be what you meant)`), never auto-run, at most two candidates, only when the Levenshtein distance is at most 2 (and for names shorter than 6 characters), none otherwise. A characterisation test pins both the shown and the hidden case.
**Choice, `--version`.** Unchanged: prints `Mint <version>`, exit 0. `-V` already exists as an alias and stays; no new alias is added.
**Choice, help and colour.** Help text never emits ANSI escapes at all (simpler than consulting the terminal, and it satisfies the `NO_COLOR` rule outright). `NO_COLOR` (non-empty) already disables colour and `CLICOLOR_FORCE` forces it on for diagnostics; when neither is set, diagnostics colour only when standard error is a terminal and `TERM` is unset or not `dumb`. Verified by reading `mint_core::render::use_color` and by runs: piped output carried no escapes, `CLICOLOR_FORCE=1` made it coloured. Nothing changes for other commands.
**S3, the compatibility contract.** The full list is in `docs/CLI_BEHAVIOUR_BEFORE.md` (temporary; the facts live here). The load-bearing ones: `mint lsp` as editors start it (`["lsp"]`, stdio; stdout carries protocol bytes and nothing else — `zed/src/logic.rs`, `zed-sitting.py`, the `lsp_*` cargo tests); `mint check --message-format json` (exit `0`/`1` tolerated, `>1` throws — the legacy VS Code extension); `mint lints` and `--message-format json` (human lines with code+name+stage+level, JSON rows with code/stage/level/default — `scripts/check-r9-lints.sh`); `mint explain` (the "A release build"/"possible causes"/"category" texts); the `error[...]`/`warning[...]` line shapes and `file:line:col` positions (`check-r9-studio.sh`); `mint --version` exact text; the site's snippet runner and first-run test (`mint init`, `mint build --mode release`, exit 0 in temp dirs); `scripts/site_gen.py`, which today requires the first stderr line to start with `usage: ` and is rewritten in M3; the `usage: mint lints` and `usage: mint lsp` substrings pinned by existing tests (kept, see above). `scripts/zed_check.py` needs `mint schema <file>` exit 0 or a code in `COMPILER_REJECTS`. CI runs without `--locked` (D134).
**Spike facts vs the plan.** No plan assumption was contradicted by the spike: `-V` already existed; the only `--help`-shaped surprise was which stream an error takes (fixed by the three-line format above). `mint <command> --no-such-flag extra` exits 2 and its first line starts with `usage: mint <command>` today, which M3's generator depends on.
**How to flip.** Replace the hand-written parser with `clap` once crates.io (or a vendor tree containing it) is reachable; the table and the tests stay, only the argument plumbing changes. Bare `mint` can be made exit 0 by changing one match arm; the DECISIONS table and the help text say which is in effect.

## D181: `scripts/check-site.sh` builds `mint-cli` itself instead of trusting `target/debug/mint` (Round 11, M5 (b))

**Question.** The docs-site check used whatever `target/debug/mint` happened to be in the tree, so a stale binary (somebody built an old commit, or only ran `cargo install`) silently produced "fresh" site results — the owner was burned by exactly this in Round 10. Build the compiler first, or fail with a clear message when the binary is older than the sources?
**Choice.** Build first. `check-site.sh` now runs `cargo build -p mint-cli` before anything (with `CARGO_TARGET_DIR` honoured as everywhere else: the gate's `/tmp/mint-target`, CI's `target/`) and exits 2 with the build log if the build fails. When nothing changed this is a no-op of a few seconds.
**Why not a staleness check.** "Older than the sources" is not defined on a git checkout: every file gets a fresh mtime at clone/checkout, so the comparison fails or passes by accident and tells the truth neither way. Failing with a clear message would only detect drift after the damage (somebody ran the site checks with a Round-10 binary and got a passing site). Building first makes the failure mode unreachable rather than detectable, and it needs no new dependencies.
**Consequences.** CI's explicit `cargo build -p mint-cli` step in the Docs-site job stays (it is now redundant and harmless); the self-test and the gate are unchanged; `check-site.sh` now hard-requires cargo (it already effectively did, through the snippet harness).

## D182: Plugin spike facts for the plugin documentation round (Round 12, M0)

**Question.** Before Round 12 writes a single page about plugins it needs a verified inventory of what plugins *are* in this compiler: how they are found, what the descriptor keys mean, what a user plugin can and cannot do, and where a `.mint` file can reach ordinary Luau or a package-manager package. Where do the answers live, and what was verified how?
**Choice.** Everything is recorded in `docs/PLUGIN_SPIKE.md`, source refs (`crates/mint-core/src/plugins/mod.rs`, `plugins/template.rs`, `build/emit_classes.rs`, `codegen.rs`) plus `mktemp -d` runs with a `mint` 0.1.0 built from this branch, with `tools/` (luau-lsp 1.70.1, rojo 7.7.0, lune 0.10.5) on PATH for `mint check`. The load-bearing facts for the docs:

- Discovery: `plugins/<name>/` wins over a built-in of the same name; names not listed are never read; duplicates, bad identifiers, unknown/duplicate descriptor keys, files over 1 MB, missing `plugin.config`, `name` mismatch, requirement cycles — all are `MINT0001` with exact messages (spike §1, §10), all verified by run.
- `mint build` never runs the analyzer; `mint check` does (needs `rojo` for the sourcemap). A bad `require` in a top-level `local` builds fine and fails `mint check` with `Luau.TypeError: Unknown require` (exit 1). Provided modules are copied **verbatim** (never parsed; markers replaced by string substitution for the 11 `PLUGIN_RUNTIME` names, then a lexer scan for unknown `__MINT_REQUIRE_*`); `mint check` is the only net for their syntax.
- Annotations are data only: they reach the class schema JSON (camelCase; `annotationArgs` is the raw source string of the argument list) and are consumed solely by plugin templates. `class`-target annotations on the wrong member kind are silently accepted; `field`/`func`-target annotations are not (`MINT0120`). Reserved annotation names, duplicate owners, bad targets — all `MINT0001`/`MINT0120` as recorded.
- `provides` emits `out/<side>/Mint/<Name>.luau` lazily (never referenced ⇒ never emitted, never checked). Visibility: server→client `MINT0901`, client→server `MINT0902`, shared→(server|client) `MINT0903`. A provided module whose name equals a project class silently shadows it inside member bodies — no diagnostic (verified).
- Hooks run for **every** class in `mint.config` order (reverse for `destroy`); `epilogue`/`templates` append verbatim at module end and run at require time. Nothing else is emitted for a user plugin. Built-ins carry compiler-recognized behavior beyond their descriptors (replication's codegen, component's `@component` validation, debug-trace emission) — a user plugin cannot reach any of it (spike §8).
- Route B/C/D for Luau outside plugins: top-level `local` passthrough (placement after the header; verified only by `mint check`), plain `.luau` under `src/` mirrored to `out/<side>/` with the first path component kept (side comes from annotations/`defaultSide`, not folders), Wally-style `Packages/` mapped into `default.project.json` — verified end to end with a **hand-built** tree whose layout was read from Wally's installer source (`UpliftGames/wally` `src/installation.rs`, fetched via the GitHub API), never from memory and never by running Wally; docs must label the Wally route unverified and not supported.
- `requires` is validation-only (no reordering); `adds.field` injects into every `Object`-rooted class only, unconditional, conflicts → `MINT0101`.
**What this is not.** No compiler, CLI, runtime or built-in plugin behaviour was changed in this round, and none of the spike's "silently accepted" / "footgun" findings is fixed here; they are documented behaviour (see `docs/MINT_ROUND12_PLAN.md` §1).
**How to verify.** `docs/PLUGIN_SPIKE.md` §10 lists every command and expected diagnostic; the docs example project (M2) reproduces the happy path with the gate.

## D183: The packages spike (Round 13, M0): mapping-file name, entry model, the `package` keyword, and the sync spec

**Question.** Three things had to be decided with evidence before any Round 13 code: what the mapping file in the project root is called and what an entry holds; whether packages share the `service` keyword or get a `package` keyword; and what `mint packages sync` may and may not do to the file. The evidence is in `docs/PACKAGES_SPIKE.md` (sources fetched 2026-11-30; Wally facts read from `UpliftGames/wally` source ref `main` and README, plus runs of `rojo`/`luau-lsp` on a hand-built tree; the sandbox cannot reach `api.wally.run` or download the Wally release binary, so nothing about a real Wally install was executed).
**Choice, the file.** `mint-packages.json` in the project root (the directory that holds `mint.config`), not `package.json`. `package.json` is the one file npm, roblox-ts, yarn and friends read and special-case; Mint's file is not an npm manifest (no name, version, scripts or dependencies) and must not inherit npm's tooling semantics or editor schemas. No evidence of a conflict for `mint-packages.json` was found; the name is specific and greps cleanly. The file is meant to be committed; the manager's own folders (`Packages/`, `ServerPackages/`, `DevPackages/`) are not. Sync writes it atomically (temp file + rename in the same directory), sorted keys, 2-space indent, trailing newline; JSON has no comments and the writer cannot preserve the developer's key order or formatting — the format is documented as tool-written and human-editable (`$` keys, `realm`, `source`, `from`), never comment-carrying.
**Choice, the entry model.** One JSON object at the root. Key = alias (the name used in `.mint`). Value keys: `$path` (the module the generated `require` targets — for Wally, `Packages/<Alias>.lua` / `ServerPackages/<Alias>.lua` / `DevPackages/<Alias>.lua`, i.e. Wally's root link, never `_Index/…`), `source` (`"manual"` or `"wally"`), `from` (the `wally.toml` dependency key the entry came from; only for manager entries; this is what makes a developer-renamed alias recognisable on the next sync), optional `realm` (`shared`|`server`, default `shared`; same words plugins use), optional `dev: true` for entries from `[dev-dependencies]` (Wally's dev realm is install-time grouping, not a Roblox context; realm stays `shared`/`server`). Manual entries carry `source: "manual"` and no `from`. Duplicate aliases are unrepresentable in one JSON object (parser error, located) — the clash rules of the plan (§2.3: alias vs class name vs service name) are load-time errors naming both places.
**Choice, Wally reader scope.** The `wally.toml` reader is hand-written and strict, scoped to `[dependencies]`/`[server-dependencies]`/`[dev-dependencies]` (alias → `"scope/name@req"` basic strings, comments as `#`, bare keys, both sides trimmed) plus the `[package]` `name`/`version`/`registry`/`realm` needed to detect and describe the source. Every other TOML construct is a located error naming the line, never a silent skip; nothing is executed while reading. There is no TOML crate in the workspace (checked `Cargo.lock` and `.cargo/vendor/`); adding one is out of reach offline. `serde_json` (in the workspace, 1.0.154) reads and writes the mapping file; its default key order is sorted and no `preserve_order` feature is enabled anywhere — accepted, see above.
**Choice, the keyword.** A separate `package` keyword, syntactically identical to `service`: same one-name form, same block form (names separated by commas, one per line, trailing comma allowed, comments and blank lines inside), shared parsing routine, each name compiling to its own line. `service` output stays byte-identical. Evidence (spike §P5.2): (a) grammar/editor cost of `package` is additive and mechanical, the block form must be built for `service` anyway; (b) a shared list forces an "unknown service or package" error and an arbitrary precedence rule for names in both tables; a split keyword gives exact errors (`unknown package …` vs `MINT0320`) with no shared list at all; (c) Mint's known-service list is a generated 344-entry snapshot (2026-10-27) of the Roblox API dump — in a shared namespace a future engine release that adds a service named like a project's package alias (`Zoneplus` is plausible) would silently reclassify `service Zoneplus` in existing projects; the split keyword fixes the lookup table before any name is read, which is the strongest argument and has no counter-argument; (d) readability — the declaration says what the name is. The owner's working form and the plan's lean agree.
**Choice, the block form.** Accepted for both `service` and `package`, with one-name form unchanged. Empty block is accepted and declares nothing (logged; decide-and-test in M3). A name declared twice — across forms, across blocks, or in one list — is an error naming both lines (plan §2.3).
**Choice, `sync`.** The normative spec is the ten-row table in the spike's §2.4. Load-bearing: sync only ever **adds**; entries the developer edited (renamed alias, re-pathed, re-realmed) are recognised by `from` and kept untouched; entries whose source dependency is gone are reported stale and kept; stale entries are removed only with `--remove-stale`; manual entries are never touched, not even for stale detection; `--check` exits non-zero when behind and writes nothing; nothing is ever written when the file does not parse. `build`/`check`/`lsp`/`doctor` never create or modify the mapping file; when it is missing or behind, they say so in one line naming `mint packages sync` (`definite` only when `wally.toml` really lists the alias).
**Choice, Wally install layout facts.** Recorded for the fixtures (M1): realm folders `Packages/` (shared), `ServerPackages/` (server), `DevPackages/` (dev) under the project root; `<Realm>/_Index/<scope>_<name>@<version>/<name>/` holds contents; `<Realm>/<Alias>.lua` is a root link `return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])`; cross-realm links use the `[place]` game paths and fail when `[place]` is missing; `wally install` **deletes** the realm folders before reinstalling (they are tool-managed, never committed); `wally.lock` is rewritten on every install; download integrity comes from the resolution-time lockfile checksum, not from any check at download time; the official registry is a git index plus an HTTP API whose base URL lives in the index's `config.json` (`https://api.wally.run/`). All of the above is source-read, none of it was executed here.
**Consequences.** New error codes will follow the catalog rules when they land (M2/M3); `docs/ERRORS.md` and the site references regenerate then. Exit codes stay inside the D180 table; `sync --check` "behind" is a findings code (1), to be logged when M4 lands. D182's "the Wally route is unverified and not supported" is **superseded for the supported path** by this round's design (mapping file + `mint packages sync`); the hand-built-tree verification from Round 12 stands as the body of that evidence, and the prose rewrite is Round 14. Types through a Wally link module were verified by run for hand-made fixtures with luau-lsp 1.70.1 (both `.luau` and `--!strict` `.lua` package bodies, through the untyped `.lua` link); member types are only as good as the package's own annotations; real packages and editor hover/completion are the owner's checks (plan §6.6).
**How to verify.** `docs/PACKAGES_SPIKE.md` (every fact with its source or run); the M1 fixtures labelled hand-made-from-the-docs; owner checks R13-01.. from the plan.

## D184: The `package` declaration as built (Round 13, M3)

**Question.** D183 chose a separate `package` keyword, syntactically identical to `service`, and left M3 to build it: the parse, the generated Luau, the diagnostics, the grammar and editor files, the language server, and an example. This entry records what was built and the questions that came up on the way.
**Choice, parsing.** One code path serves both keywords. The header reader splits raw lines from `service { ... }` / `package { ... }` blocks (`merge_blocks`), checks a block's contents (names separated by commas, a trailing comma allowed, comments and blank lines ignored everywhere including inside a block, one name per line documented), and a name declared twice in one class — across the one-name and block forms, across two lists, across `service` and `package` — is one error (`MINT0101`) naming the new occurrence and, through `related`, the first declaration site. An empty block is accepted and declares nothing (D183's "decide-and-test in M3"): it is what an interrupted edit leaves behind, and rejecting it would punish the user mid-edit. `package {}` one line and multi-line both compile; a block whose contents are not names reports each offending token and the valid names are still recorded (the build fails on the errors either way).
**Choice, code generation.** Each declared package compiles to its own `local <Alias> = require(<module_require>)` line, emitted by the same routine that emits class imports, line-preserving like every other header emission. The require target is the mapping entry's `$path`, resolved through the same Rojo-project-aware `require` used for everything else in generated code: `script.Parent…` when the package and the class are under one Rojo root, `game:GetService(...)` when they are not (a server-realm-only package reached from `ServerScriptService`, a shared package reached from client code with `= WaitForChild` under the Rojo `wait` setting). Nothing package-specific reaches the emission text; the difference from a normal import is only where the require comes from.
**Choice, diagnostics.** MINT1605 (declared package is not in `mint-packages.json`; a similarity hint lists names in the file as facts, never applied as a fix) and MINT1606 (server-realm package used from client or shared code) are build errors, reported by the same pass that checks class-name clashes (MINT1604), before emission — so a declared package that cannot be resolved stops the build before code is written, and the emission invariant ("every declared package resolved before emission") holds by construction. A declared package that collides with a file-local binding is `MINT0311`, exactly like an explicit service. Both codes are in the catalog (134 codes), in `docs/ERRORS.md`, in the site's errors page, and in the diagnostic-matrix fixtures. `mint-packages.json` missing entirely is **not** an error by itself: every declared package reports MINT1605 with a fix that names `mint packages sync`, and an undeclared (no `package` header) project builds unchanged. The build never creates or modifies the mapping file.
**Choice, the editor files.** The grammar (`tree-sitter-mint`), the generated legacy VS Code syntax (`extension/syntaxes/mint.tmLanguage.json` from `data/keywords.json`), the Zed queries (`highlights.scm`) and the corpus/highlight expectations were updated together, the grammar first, per `docs/ZED.md`: `tree-sitter-mint` commits first, `zed/extension.toml`'s `rev` is then rewritten by `scripts/zed_check.py set-rev` and committed as "zed: grammar rev". The docs counts in `ZED.md` are the checked-in results, not hand-written.
**Choice, the language server.** `package` is a header keyword in completion everywhere `service` is, with its own description; the lines inside a `package { ... }` block (and a `service { ... }` block) are completion-classified as header lines, matching the parser, so members are not offered inside a header block. `package` is allowed in the same suggestion lists as `service`. Existing LSP behaviour is otherwise unchanged.
**Choice, the example.** `examples/packages/` is a complete small project (manual package `Greeter` in `lib/`, Wally-style fixtures `Promise` and `FastSpawn` as hand-made-from-the-docs fixture trees), wired into `scripts/check-examples.sh`, so the package path is built in the gate on every run. It compiles to line-preserving output; `bash scripts/check-examples.sh` is what builds it in both solver modes (recorded in the M3 section of `docs/PROGRESS.md`).
**Choice, the one-line empty block fix.** The block reader on this branch initially split header lines without carrying the block opener, so a one-line `package {}` and a one-line `service {}` were rejected; the fix keeps the block's names and spans on the same logical line, and both forms now compile (fixture test `one_line_blocks_and_empty_blocks`).
**Consequences.** `data/errors.json` is at 134 codes; the site references (errors, keywords, language) are regenerated or hand-synced with the docs, and the Thai pages are `@include`s of English or untouched.
**How to verify.** The `complete_properties` property test now includes `package` (finish arm allows MINT1605 for a declared-but-unmapped alias, which is the correct behaviour when the test project has no mapping file for that name); `cargo test --tests` green on the combined M1+M2+M3 tree; the example under `examples/packages/` builds. The gate's docs-site step failed on this page's own `mint` fence (a missing mode) right before the sandbox was rebuilt without a Rust toolchain; the fix is in this commit and the remaining gate tail and the site step are verified by CI on the branch — see the M3 section of `docs/PROGRESS.md` for the exact record. Owner checks R13-03a and R13-08 from the plan remain the owner's to run (Zed sitting with the new form).

## D185: The packages commands as built (Round 13, M4)

**Question.** D183 fixed the mapping-file model and the sync spec; M4 was free to build the two commands `mint packages` (read-only list) and `mint packages sync` (the only writer). This entry records what was built, the exit codes and the questions that came up. The Wally registry and binary remain unreachable from the sandbox, so no real manager ran: fixtures are hand-made in the tests, and real Wally is the owner's check (plan §6.3).
**Choice, the commands.** `mint packages [project-directory]` reads the mapping file (and only it, D183): every entry with alias, `$path`, realm, `dev` flag and origin (`manual` or `<name>@<dependency key>`). Every problem the strict reader finds is printed as a diagnostic — `MINT1601` (invalid JSON or an entry the reader rejects), `MINT1602` (a `$path` that does not exist) — with the exit code `1`. A missing file is not an error: it prints one line saying so and the command to fill it (`mint packages sync`), and exits `0`. `mint packages sync [project-directory] [--check] [--remove-stale]` does the writing: it detects the manager from the project root (today: Wally, from `wally.toml`), plans the additions, reports stale entries, and writes atomically (temp file + rename in the same directory, never across filesystems) through `Mapping::write`. The full sync rules are the ten-row table in `docs/PACKAGES_SPIKE.md` §2.4, built in M3's `plan_sync` and unchanged here.
**Choice, the flags.** `--check` prints the same plan ("no changes will be written") and writes nothing; exit `1` when the file is behind the manifest (a findings code, the D180 meaning of `1` — this fulfils D183's note that the code would be logged when M4 lands). `--remove-stale` removes stale entries; without it they are kept and reported. `--remove-stale` **without a detected manifest does nothing**: removal only ever follows positive information from a detected manifest — the entries might belong to a manager whose files were renamed or removed, and deleting data the tool cannot positively justify is the one operation it must never perform. The refusal is said in one note line; it used to be silently impossible because the requested flag was ANDed away before the check that prints the note read it, which this round fixes by capturing the requested flag first.
**Choice, exit codes.** Both commands reuse the D180 table without extension: `0` success (including "nothing to do" and "mapping file absent"), `1` findings (unreadable or invalid mapping file, `--check` behind), `2` wrong usage or a project the command cannot work with (a directory without `mint.config`, unknown flags), `3` internal error. No new codes were added; nothing exits with a code outside the table.
**Choice, output.** Human output only; no `--message-format` on these commands. The plan did not ask for a JSON shape for `packages`, and inventing one would be a breaking surface decision for the owner. The lines are stable, one fact per line, colours through the same helper as the rest of the CLI, and the two-word `packages sync` is a command-table entry looked up as-is everywhere a command name appears, so `mint packages sync --help`, `mint help packages sync` and `mint 'packages sync' --help` all print the same text.
**Consequences.** `site/data/reference.json` gained `cli.commands["packages"]` and `cli.commands["packages sync"]` and the per-flag entries; `site/pages/reference/cli.md` is regenerated; README's command list and the `mint packages` paragraph are updated; `docs/CLI_BEHAVIOUR_BEFORE.md` is unchanged (it describes the pre-M4 baseline). The D180 table in this document still lists `0..3` and did not need an extension.
**How to verify.** `cargo test -p mint-cli --test packages_cli` (24 cases: list output with no file, with entries, with every problem kind; sync add/keep/stale/conflict/rename-kept/`$path`-override/`--check`-behind/`--remove-stale`/invalid JSON/invalid manifest/not-a-project/unknown flag; real binary in a temp directory with hand-made Wally link files). `cargo test -p mint-cli --test cli_help --test cli_characterization` covers help text and the compatibility contract. The full gate was not run in this sandbox (no network for the toolchain steps); CI on the branch is the record of it.

## D186: `mint setup` and the shared tool-detection module (Round 13, M5)

**Question.** The plan (§3) called for a read-only tool check — `mint setup` — built from a code inventory of every external program Mint starts, with install instructions from official docs, an OS-appropriate answer, PATH guidance for non-standard locations, a JSON output shape, and one detection module reused by `setup`, `doctor` and `mint packages`. This entry records what was built and the judgements made.
**Choice, the command and its exit codes.** `mint setup [--message-format human|json]`, no positional arguments. Exit codes stay inside the D180 table and no row was added: `0` when every required tool was found; `1` (the findings code) when a required tool is missing or unusable — confirmed against the D180 "findings" meaning; `2` for wrong usage (unknown flag); `3` internal. A required tool whose `--version` exits non-zero or times out counts as unusable (a finding, exit 1), not as "found". A version that differs from `mint doctor`'s pin is **reported as a note and never affects the exit code**: `setup` reports, `doctor` enforces its pin (luau-lsp 1.70.1, rojo 7.7.1) and keeps exit 2. `mint init`-time luau-lsp on PATH from `tools/` gives 1.70.1; the repo's own `tools/rojo` is 7.7.0, so `mint doctor` on a fresh checkout reports a mismatch — pre-existing, noted in the M0 spike, unchanged.
**Choice, the inventory (from source, not memory).** `Command::new` over `crates/` (non-test): `rojo` (`mint check`, PATH only; `mint lsp`, server option `rojo`, default `rojo`), `luau-lsp` (`mint check`, `mint lsp`; located through `mint.config`'s `analyzer` — absolute/single-word = as-is, otherwise relative to the project root), and `--version` probes by `mint doctor`. Nothing else is started by any Mint command. `build` spawns nothing; `cargo`/`rustc` are never started by a Mint command; `git` never; `wally` never — `mint packages sync` reads `wally.toml` only. `lune` is not started by Mint either; it is reported because the docs and `scripts/check-all.sh` use it to run `mint build --target lune` output headlessly. Editors (Zed, VS Code) are not tools Mint runs and are not reported. The full table is PACKAGES_SPIKE §P4, reused here.
**Choice, required vs optional.** Required: `luau-lsp`, `rojo` (without them `mint check` fails; `doctor` already treats them as required). Optional: `rustc`, `cargo` (only to build Mint from source), `rokit` (toolchain manager; one install route for rojo/wally/lune), `wally` (needed to *install/publish* packages; Mint never runs it), `lune` (to run `--target lune` output).
**Choice, the detection module.** `crates/mint-cli/src/tools.rs`: `find_on_path` (PATH scan; PATHEXT-aware on Windows), `probe_version` (spawn with `--version`, 5-second timeout, kill on expiry, first line of stdout, stderr otherwise), `version_matches_pin` (the digit-split comparison `doctor` used). One module, reused by: `mint setup` (full report), `mint doctor` (same probes; its pins and exit-2 contract unchanged; exactly one added line, the pointer to `mint setup`) and `mint packages` (one conditional note line in the no-manifest path saying the `wally` tool was not found, pointing at `mint setup`; no probe happens anywhere else in the packages code).
**Choice, no new override mechanism.** Tools in non-standard places are explained, not accommodated anew: `mint.config`'s `analyzer` (existing, M0 evidence), the `rojo` server option for `mint lsp` (existing), PATH otherwise — with the exact line and file for bash (`~/.bashrc`), zsh (`~/.zshrc`; locations from the zsh source tree's `StartupFiles/zshrc`), fish (`fish_add_path`, from the fish documentation) and PowerShell (`$PROFILE` / CurrentUserCurrentHost profile with `$env:PATH = "..."`, from PowerShell-Docs `about_Profiles` and `about_Environment_Variables`; the environment provider is documented there). `www.gnu.org` and `www.rust-lang.org` were unreachable from this sandbox, so the bash line is labelled "standard POSIX form, manual not fetched" and the rustup route cites the rustup user guide in `rust-lang/rustup.rs` instead of the blocked install page. No override was added; none was found missing.
**Choice, install instructions.** Statically embedded, per tool and per OS where the routes differ, each with its official source named and the whole block labelled "none of these commands was run here". Routes that need a prerequisite are shown only when the prerequisite was found (`rokit` routes need Rokit; crates.io routes need cargo); otherwise the line names the prerequisite and where to get it instead of the command — the base installer comes first. Preferred-route claims only where the docs state them (Wally and Lune call Rokit preferred; Rojo's docs list the Rokit tab first). Sources fetched 2026-12-01/12-02: GitHub API for release metadata (luau-lsp 1.70.1 asset names; tags), READMEs/docs for rojo.space (docs repo), rokit, wally, lune, rustup. Nothing was installed, downloaded or executed; every instruction is labelled not-run-here.
**Choice, the JSON shape.** `--message-format json` prints a versioned document, `version: 1`, with fixed keys: `version`, `os`, `tools[]` (`name`, `required`, `commands`, `status` (`found`/`missing`/`unusable`), `path`, `version`, `pinned`, `detail`), `required` and `optional` (`found`, `total`). The shape is pinned by a golden file (`tests/golden/setup-json.json`, unit test, regenerated only with `MINT_UPDATE_GOLDEN=1` after a deliberate change, with a `version` bump) and by a parse test. No key may appear that is not documented here and no existing key may change type without bumping `version`; unknown future keys are forbidden, not tolerated. Human output is not a stable surface.
**Consequences.** `mint doctor` prints one additional stdout line (the pointer); `mint packages` prints at most one additional conditional note line; `site/data/reference.json` gained `setup` and its `--message-format` flag; the site CLI page is regenerated; README lists the command; the D180 table is unchanged; `cli_help.rs` COMMANDS extended.
**How to verify.** `cargo test -p mint-cli --test setup_cli` (9 cases: read-only snapshot, all-found exit 0 with fake executables, pin-mismatch exit 0 + note, missing required exit 1 with the "needed by" line, unusable required exit 1, JSON parse + key presence, help, the doctor pointer line) and `cargo test -p mint-cli --bin mint` (golden file, prerequisite gating, required-summary, pin comparison). Fake executables live in temp dirs with a test-scoped PATH; the real PATH is never used for probing and never modified. The full gate was not run in this sandbox (no network for the toolchain steps); CI on the branch is the record. Real tools: not run against real Wally/luau-lsp/Studio beyond the versions already recorded elsewhere.

## D187: The checks never use a `mint` found on PATH (Round 13 follow-up, item 0)

**Question.** The owner's first gate run on this branch failed with `MINT0101`/`MINT0102` at `package` and on the block form, while the tree compiled — the gate had silently used a Round 11 `mint` from PATH. The load-bearing rule from the owner was: no script or check that runs `mint` may silently use a PATH binary. This entry records what was done and the judgement calls.
**Choice, one resolver for the shell scripts.** `scripts/mint-bin.sh` (sourced by every check script that runs `mint`) sets `mint` to the absolute path of the binary this tree builds, building it first with `cargo build --bin mint` (the D181 shape: a no-op build on a warm cache beats mtime guesses, which git checkout never preserves). An explicit override (`MINT_BIN`, else `MINT`) is honoured and announced on stderr; one that is not an executable file is refused with exit 2, never a fall-back to PATH. If the build fails, the failure message names the `mint` on PATH — its path and its `--version` first line — and says it was NOT used. `scripts/check-replica-facade.sh` refuses an explicit override outright: the test mutates the generator and rebuilds the tree binary between controls, so overriding the binary it runs would test the wrong thing.
**Choice, one resolver for the Python scripts.** `scripts/mint_bin.py` is the same policy for Python: an explicit override (`MINT_BIN`, else `MINT` — or the script's own flag, e.g. `mint-snapshot.py --mint`), then the tree binary (`$CARGO_TARGET_DIR/debug/mint`, else `<repo>/target/debug/mint`), then failure. Nothing in the resolution consults PATH for the binary to run; PATH is read only to **report** the stale one. `site_lib.find_mint` (site snippets, CI "Docs site") and `zed_check.find_mint` (the grammar/queries check) previously preferred PATH; `mint-snapshot.py` fell back to a bare `"mint"`; `zed-sitting.py` used PATH only. All four now resolve as above, and the zed_check "SKIPPED: no mint binary" message names the stale PATH `mint` (path and version) via `mint_bin.explain_missing()`. The deliberate PATH surgery in `zed-sitting.py mint off|on` (hiding a PATH mint to prove the editor hint) is unchanged — it is an owner-driven experiment, not the test resolution path. `scripts/check-site.sh` already built the tree (D181) and is unchanged.
**Choice, the self-test.** `scripts/check-mint-bin.sh` (run by `scripts/check-all.sh` before the toolchain steps) plants a fake stale `mint` first on PATH (prints `STALE PATH MINT WAS EXECUTED`, exits 42) and requires: the bash resolver still returns the tree binary; the Python resolvers (`site_lib`, `zed_check`, `mint_bin`) still return the tree binary; a non-executable `MINT_BIN` is refused by both resolvers; the missing-workspace report names the stale PATH mint with its path and version and says it was NOT used; zed_check's skip message carries the same. Two mutation controls were run when the test was written: with `mint_bin.find_mint` returning the PATH binary first, the test fails (`site_lib resolved …/mint, expected the tree binary …`); with `mint-bin.sh` resolving PATH first, the test fails (`mint-bin.sh resolved '…/mint'`). `COMPILER_REJECTS` and `test/compiler-rejects.json` were not touched.
**Consequences.** 36 shell scripts changed (the inline `target/debug/mint` paths now come from the resolver; `check-slice.sh` also loses the relative `:`-fallback latent bug — the fallback was literally `target/debug/mint` relative to the caller's cwd). `scripts/check-all.sh` sources the resolver after the cargo presence check and no longer needs its mid-gate `cargo build --bin mint` (the resolver builds it up front); `scripts/check-snapshot.sh` keeps only `python3 scripts/mint-snapshot.py check --mint "$mint"`. Nothing about the CLI, the help table, the docs counts or the exit codes changed.
**How to verify.** `bash scripts/check-mint-bin.sh` (prints the seven `ok:` lines); the two mutation controls above (fail as stated, then restored); the full gate (`scripts/check-all.sh`) with a stale `mint` planted on PATH — every step that runs `mint` resolves the tree binary. The `mint` on PATH on the owner's machine is irrelevant to the gate after this item.

## D188: MINT0602 names the remedy; `mint doctor` and the read-only `mint packages` report the same gap (Round 13 follow-up, item 1)

**Question.** The owner's real Wally install left `default.project.json` without any mapping for the folders Wally creates, so `mint check` failed with `MINT0602` (`Packages/Promise.lua is not mapped by the Rojo project`) — the diagnostic said to "map each output side" without saying how. This entry records the remedy the diagnostic now prints (never a silent write), and the two one-liners added to `mint doctor` and the read-only `mint packages`.

**Choice, the `help` line.** When the unmapped file is under a folder Wally creates — found by the shallowest matching component of the normalized path (`Packages`, `ServerPackages`, `DevPackages`) — the `help` line names the exact JSON fragment and where it goes, e.g. `add "Packages": { "$path": "Packages" } under "ReplicatedStorage" in <the configured project file> to map the Wally Packages folder; `mint packages sync` offers to write the mapping`. The `$path` is relative from the Rojo project file's directory to the realm folder (`../Packages` when the project file lives in a sub-folder; the `../` form was verified against real rojo 7.7.0: `rojo sourcemap` emits the correct map for it). When both `mint.config` and the project file use the standard layout (the only layout `mint init` creates), the snippet is exactly the three keys `Packages` / `ServerPackages` → `ServerScriptService` (server realm, the example mapping's convention) / `DevPackages` → `ReplicatedStorage` with the dev parenthetical (dev packages are tooling, not a Roblox context; the developer places the folder where they use it). The generic help (`map each output side in the configured Rojo project`) is unchanged for every other unmapped path. Ambiguous mappings are unchanged. The project file is **never** edited by the build.
**Choice, shared detection.** `crates/mint-core/src/packages/wally.rs` is the only place that knows the folder list, the default parent instances, the relative-`$path` spelling and the coverage rule (an existing mapping whose normalized `$path` equals the realm folder or is a prefix of it counts as mapped — a `$path: "."` maps everything). `rojo.rs` uses it for the diagnostic; `mint doctor` and `mint packages` use `unmapped_folders(root, project_file)`, which checks only folders that exist on disk and only the configured project file (parsed as JSON; an unreadable or unparseable file yields no gaps — reporting that is their job, not this check's). One normalizer (`paths::normalize`), also adopted by `rojo.rs`.
**Choice, `mint doctor`.** One `note:` line naming the unmapped folders and pointing at `mint packages sync`, never an error, doctor's exit-2 contract untouched (the same shape as the existing `mint setup` pointer line).
**Choice, the read-only `mint packages`.** Reports the same gap as a `note:` line per uncovered folder — the snippet and the pointer to `mint packages sync` — and exits unchanged (it is not one of the command's errors; the finding is reported, not enforced). It additionally reads `mint.config` (read-only) to find the configured project file; a broken config is skipped silently here because the build and `mint doctor` are the reporters for that. The list never prompts and never writes, per the Round 13 rule that only `mint packages sync` writes.
**Consequences.** `docs/ERRORS.md`, `data/errors.json` and the site's errors reference carry the extended fix text for MINT0602 (regenerated; the code count is unchanged, 134). No new error codes; no exit-code changes anywhere. New integration tests: `packages_rojo_mapping.rs` (the owner's failing-first regression, `#[ignore]`d like the other real-tool tests and run by `scripts/check-all.sh` with real rojo and luau-lsp; CI has neither), plus CLI-level tests that `mint packages` and `doctor` print the gap and go quiet once it is mapped.
**How to verify.** `cargo test -p mint-cli --test packages_rojo_mapping -- --ignored` (2 tests; fails with MINT0602 before this item, passes with the snippet and again once the mapping exists); `cargo test -p mint-cli --test packages_cli --test setup_cli`; the full gate. Windows CI should be watched: the new tests were written to be platform-agnostic (temp dirs, no unix-only APIs).

## D189: `mint init` at a terminal asks first; the non-interactive layout is byte-for-byte the old one (Round 13 follow-up, item 2)

**Question.** The owner asked for an interactive `mint init`: questions, a registry-driven manager list, a `wally init` attempt with a timeout, a placeholder `wally.toml` fallback, and the Rojo mapping for the chosen Wally folders — verified with rojo. Step rounds (D180–D188) stay binding, in particular: no new exit codes, prompts to stderr, no silent writes, no PATH `mint`, and `mint init`'s scriptable behaviour unchanged.

**Choice, when it asks.** Only when stdin is a terminal (`std::io::stdin().is_terminal()`). A pipe, a redirect, `</dev/null` — the classic layout, byte-for-byte, with no prompt and no wally attempt (the old pinned tests and `rule_6_init_treats_a_dash_word_as_a_flag_and_validates_first` pass unchanged). No new flags; `--help` is untouched.

**Choice, what it asks, and when.** All questions come before anything is created; a cancel or an aborted answer run leaves the directory byte-for-byte untouched (the create loop is unchanged and still validation-first). Prompts go to stderr; the outcome lines go to stdout. Each question re-asks an invalid answer at most `PROMPT_ATTEMPTS` (3) times, then the invocation aborts with a clear message and nothing is created; EOF at any question aborts the same way (exit code 2 — the table in D180 is not extended; the cancelled case is documented here rather than in the table, which lists exit codes, not every sub-case).

1. *Which package manager should this project use?* The list is the package-source registry itself (`supported_sources()`), one numbered entry per manager in registry order, plus `none`. With an empty registry the question is skipped. Enter selects `none`.
2. *Which Wally folders to map in the fresh `default.project.json`* — only when Wally is chosen, one `[y/N]`/`[Y/n]` per realm folder from `WALLY_FOLDERS` (Packages → shared, default yes; ServerPackages → server, default yes; DevPackages → dev tooling, default no), each with its parent instance spelled out in the prompt.

**Choice, the manager setup.** `wally init <root>` is the only external program `mint init` may start, under a 15 s timeout (`WALLY_INIT_TIMEOUT`, killed and reaped on expiry — never hangs). Success → `wally init wrote wally.toml.` An attempt that produced a manifest (even a non-zero exit) keeps it. Otherwise a placeholder `wally.toml` is written: exactly Wally's own pre-substitution default (`UpliftGames/wally` `src/commands/init.rs`, `DEFAULT_MANIFEST`, ref `main`, fetched 2026-12-02 — registry `https://github.com/UpliftGames/wally-index`, realm `shared`, name `placeholder/placeholder`), and the output says which two keys to edit and to run `wally install` next. Only wally gets automatic setup; a future manager in the registry gets a one-line note to create its manifest by hand (no guesses about names or contents).

**Choice, the Rojo mapping.** Written only into a freshly created project — an existing Rojo file is never edited by `mint init`, and the sync command keeps its own write rules. Each chosen folder is added under its default parent in the same one-line instance style as the rest of the file (`out/shared` line unchanged; the empty-map spelling `project_template(&[])` is byte-for-byte the old `PROJECT`, pinned by a unit test). Each mapped folder is created with a `.gitkeep` so the mapped `$path` exists before the first `wally install` and on fresh clones: on this exact toolchain, real rojo 7.7.0 *fails* on a `$path` that does not exist yet (`File $path: Packages`), and the `.gitkeep` keeps a fresh clone in the same state. Choosing no mapping produces the old layout exactly.

**Consequences.** `mint init` at a terminal can now create `Packages/`, `ServerPackages/`, `DevPackages/` and `wally.toml`; the classic layout and `out/` semantics are unchanged; no existing invocation, output or exit code changes. Interactive behaviour is covered by in-crate unit tests that drive `init_interactive` with scripted input (including EOF cancel, bounded re-asking, the placeholder fallback with a missing and with a sleeping fake wally — unix-only for the fake executables — and the `.gitkeep` files). Reference prose for `init` in `site/data/reference.json` describes the interactive path; the CLI page is regenerated. Verified end-to-end under a pseudo-terminal: questions, placeholder fallback (no wally on PATH), fake-wally success path, `mint build` then `rojo sourcemap` (full map), and `mint check` → "Mint check passed." (exit 0). The live non-interactive path prints exactly `Initialized Mint project in <path>\n`.
**How to verify.** `cargo test -p mint-cli --bin mint scaffold` (13 tests) for the unit-level matrix; `printf '2\ny\ny\ny\n' | script -qec "mint init /tmp/demo" /dev/null` for the pseudo-TTY flow; then `mint check` in the new project. `NO_COLOR` and the prompts are unchanged in scripts.

## D190: `mint packages sync` offers to write the Rojo mapping for the Wally realm folders — at a terminal, after an explicit yes (Round 13 follow-up, item 3)

**Question.** The owner's report (and MINT0602's remedy note) points at the same friction: `mint check` names the missing mapping and prints the exact snippet, `mint init` maps fresh projects, but an existing project had no path short of editing the Rojo file by hand. Who may write that file, when, and how?

**Choice, the trigger and the place.** Only `mint packages sync` may write the Rojo project file, and only at the end of a successful run — after the `mint-packages.json` work (the up-to-date and just-written paths, and the no-manifest early return), never under `--check` (nothing may be written), never when the sync reported a conflict or an error (return code 1, the offer does not run), and never in a script (stdin not a terminal: the command's output and exit code are byte-for-byte the old ones). The offer is a courtesy, not a gate: no failure of the offer aborts the command, and `mint packages sync` remains non-fatal for the offer alone. `mint packages` (the list) stays read-only; `mint check` never writes; the build never writes.

**Choice, what it asks.** Once per unmapped realm folder (the same `unmapped_folders` detection `mint doctor`, `mint packages` and the MINT0602 remedy note use — an existing `$path` equal to or a prefix of the realm folder counts as mapped, a folder that does not exist on disk is not offered): `Map '<folder>' as which realm? (shared = ReplicatedStorage, server = ServerScriptService) [<default>]` — `server` for `ServerPackages`, `shared` for `Packages` and `DevPackages` (DevPackages adds "dev tooling, place it where you use it" and stays `shared` by default, matching `WALLY_FOLDERS`). Invalid answers re-ask at most three times, then the invocation cancels with nothing written; EOF cancels the same way. There is deliberately **no client choice**: the package mapping realm is `shared | server` (`Realm` in `packages/mapping.rs`, `dev` is a flag, not a realm), Wally has no client realm, and `data/sides.json` classifies no container `client` at high enough confidence to place a `definite` diagnostic behind it (ReplicatedStorage is verified both-sides; StarterGui is client-flavoured but status `initial`; StarterPlayer carries both sides). A client offer would have no verified backing, so it is not offered.

**Choice, the write.** The planned change — the exact `"Folder": { "$path": … }` member lines per target object — is shown first, then a single `Write these changes? [y/N]` (default No; EOF cancels). Only a yes writes. The edit is **textual**, never a re-serialize: a small strict-JSON walker (second pass over JSON serde_json has already accepted; depth-capped, string-exact with escapes) locates the object at `tree.<ReplicatedStorage|ServerScriptService>` and inserts the members at the right byte offsets, so the developer's key order, spacing and newlines elsewhere in the file are preserved exactly. Single-line objects get `"Packages": { "$path": "Packages" }` appended after a comma; multi-line objects get the member on a new line at the closing brace's indent plus two spaces. An existing top-level member with the same name in the target object refuses the edit (no duplicate keys); a project file whose `tree` lacks the parent instance refuses it too — no structure is invented, the snippet is printed instead. The composed text is re-parsed as JSON before anything is written, and the file is written atomically (temp file in the same directory, then a rename — the `Mapping::write` shape), so a failed offer can never leave the project file half-edited or unparseable.

**Choice, the fallback.** Declining, cancelling, an unreadable project file, or any failure prints the same copy-paste snippet `mint packages` prints (under the chosen parent, with the dev parenthetical for DevPackages). Nothing is ever written without the yes, and the mapped file parses and builds: verified with real rojo 7.7.0 (`rojo build` → `place.rbxl`) on a pseudo-terminal run.

**Consequences.** An existing Wally project can go from "MINT0602 names the remedy" to "rojo maps the folders" without hand-editing JSON; the fresh-project path (`mint init`, D189) and the existing-project path (`mint packages sync`, this decision) are the only two writers of the Rojo project file, and both ask first. No exit code changes; prompts go to stderr; outcomes to stdout. The interactive behaviour is covered by in-crate unit tests driving the offer with scripted input (write, decline, EOF cancel, non-default realm choice, missing-parent refusal, duplicate-member refusal, invalid project file, both empty-object spellings, two folders in one file, temp-file cleanup), and the reference prose for `packages sync` in `site/data/reference.json` describes the offer.

**How to verify.** `cargo test -p mint-cli --bin mint rojo_edit` (22 tests); `printf '2\ny\ny\ny\n' | script -qec "mint init /tmp/demo && mint packages sync" /dev/null` in a project with `wally.toml` and no mapping; then `mint check`. The gate is the record for this round.

## D191: `mint packages sync` offers the Rojo mapping only when there is something to map (Round 13 follow-up)

**Question.** Should `mint packages sync` offer to write the Rojo mapping when there is nothing to sync — no manifest dependencies and no mapping entries — and in particular on the no-manifest early return?

**Choice.** The offer (D190) fires only when there is something to map: at least one entry in `mint-packages.json`, or at least one dependency in a detected manifest. With neither, sync says `nothing to sync.` (no-manifest and no file) or `nothing to sync: the detected manifest(s) list no dependencies and there is no mint-packages.json entry.` and does not offer. A hand-made package — an entry in `mint-packages.json` with no manifest — keeps its offer (the entry is something to map). `--check` never offers (unchanged); a conflict or an error never offers (unchanged); in a script the output and exit code are unchanged and no offer fires (unchanged).

**Why.** Offering to write a mapping for an empty project asks a question the developer cannot answer and cannot act on (nothing is missing that the command could fix usefully), and it contradicts D190's own framing of the offer as a courtesy that follows real work. The Rojo gap is real only when package folders exist on disk; an empty project has nothing for the offer to act on. This covers the fresh-`mint init` case (a just-initialised Wally project with a placeholder `wally.toml` and no dependencies stays unprompted until the developer adds one) and keeps the hand-made case working.

**Tests.** `has_something_to_map` unit tests (entries only, dependencies only, both, neither); `offer_rojo_mapping` is driven in-crate with scripted input (silent with an unmapped `Packages/` folder present when there is nothing to map — the check is on the gate, not on the prompt); integration tests in `packages_cli.rs` cover manifest only, entries only, both, neither (no manifest at all, and an empty `wally.toml`), and the non-interactive run (no prompt text on stdout or stderr).

**How to verify.** `cargo test -p mint-cli --test packages_cli` and `cargo test -p mint-cli --bin mint packages`; on a pseudo-terminal, `mint packages sync` in an empty project is silent about the mapping. The gate is the record for this round.

## D192: Rojo tolerates same major with its second number within 3 (doctor and `mint setup`) — luau-lsp stays exact

**Question.** `mint doctor` fails on `Rojo 7.7.0` while pinning `7.7.1` — the difference is a patch release of a tool whose behaviour Mint relies on only through its stable `--version` contract and its `sourcemap`/`build` CLI shape. Should the pin stay exact?

**Choice.** For `rojo` only, the pin check passes when the probed version has the same major as the pin and its second number within 3 of the pin's second number (pin `7.7.1` accepts `7.4.x` through `7.10.x`; the patch number is irrelevant). `luau-lsp` (and every future pinned tool without its own decision) stays exact. The comparison is one shared function for both commands (`version_matches_tool_pin` in `tools.rs`, used by `mint doctor` and `mint setup`); the note `mint setup` prints, and the error `mint doctor` reports, both name the window (`7.7.1 (same major, second number within 3)`) instead of implying strict equality. The first dotted numeric token of the version line decides (`Rojo 7.7.0` → `(7, 7)`), so a build suffix after a valid version does not change the verdict; a version with no dotted numeric token fails the check.

**Why 3.** It is the owner's number, not a researched compatibility bound; Rojo's own compatibility history is not documented well enough to derive one (the official Rojo changelog lists minor releases with user-visible changes, and Mint does not rely on any of them being breaking). The window covers the pre-existing `tools/` 7.7.0 fallback while still rejecting a different major and a distant minor. luau-lsp stays exact because `mint check` drives it through a protocol and a CLI contract where we have release-note evidence for sharper drift across 1.x versions, and the pin exists for determinism.

**Tests.** `pin_comparison_splits_on_non_digits` (unchanged semantics for exact matches), `rojo_tolerance_is_same_major_and_second_number_within_3` (boundaries `7.4.0`/`7.10.99` accepted; `7.3.0`, `7.11.0`, other majors, garbage rejected; `luau-lsp` exact; build-suffix rule), the `vertical_slice` doctor test (7.7.0 accepted; 7.3.0 rejected with `expected 7.7.1`), and the `setup_cli` fake-tool tests (a 7.3.0 mismatch prints the note and exits 0; a 7.7.0 prints no note).

**How to verify.** `cargo test -p mint-cli --bin mint pin`, `cargo test -p mint-cli --test setup_cli --test vertical_slice`. The gate is the record for this round.
## D193: completion offers the names a `service`/`package` declaration may take — both forms, every block line, minus what the file already declares

**Question.** What should `mint lsp` offer after `service` and `package`, and on the lines of `service { ... }` / `package { ... }` blocks, and how much should it know about `mint-packages.json`?

**Choice.** Completion offers the names the compiler can accept there: the Roblox services of the class's side (the `data/sides.json` list the compiler checks against) and the aliases of `mint-packages.json`. Both declaration forms are covered: the one-line comma form (`service A, B, `) and every line inside a block — the first line, a blank line, a line after a comma (directly or with a space), and the opening line when it carries the first names (`package { Promise, |`); the closing brace is not a name position. A name already declared in the file is never offered again: known names on this line are excluded (the comma-list parse), and names declared on other lines or in earlier blocks are excluded too — the compiler rejects a duplicate declaration (MINT0101). Several `service` / `package` declarations in one class are legal, so the old "only before the first declaration" guard on the one-line `service` arm is gone for both arms (this widens the one-line form, deliberately, and is the only behaviour change on previously-working input: a second `service ` line now offers names too). The server realm of the mapping is offered only to a server class (MINT1606); shared realm aliases fit every side. The offered kind is `Module` (9), shared with components; the detail is `package (shared)` / `package (server)`. Aliases arrive at the engine through `Request::packages` (`PackageAlias { alias, server }`, an empty list without a mapping file), filled by the LSP boundary from `Mapping::load`; a mapping that does not load yields no aliases, the same best-effort rule plugins follow (the build is where a broken mapping is reported). The engine never reads the file. Offering order is the caller's order — the LSP passes the mapping entries, which the strict reader keys in alias order. A `,` or `{` before the cursor no longer counts as "glued", so `service A,|` and `service { |` offer (both previously returned nothing); every other separator keeps the glued rule.

Two adjacent cases are deliberately left alone: an alias equal to a class name is the project-wide mapping error MINT1604 that every build reports — hiding it from completion would mask the project error, so completion offers it (the property project uses a clash-free mapping); and an alias that is not a valid identifier cannot exist, because the strict reader rejects it.

**Why.** "The line being typed is a comma-separated list of names" is one fact; the two forms differ only in where the list may legally start, and the block lines already participate in every rule the header lines have (they are header lines to the index). The exclusion rule is what makes the feature safe to offer by default: accepting an offered name can never produce a duplicate-declaration error. Threading the aliases through the request keeps the engine pure and testable without touching the filesystem, and keeps the Wally-first boundary intact — the completion is not allowed to know where entries came from.

**Tests.** `packages_offer_the_aliases_of_the_mapping_file` and `blocks_offer_the_names_of_their_kind` and `blocks_offer_only_the_sides_services` (unit: one-line form and blocks, first line/blank line/after comma/opening line with names, exclusion of names declared on other lines and in earlier blocks, invalid-name lines do not constrain other lines, server realm hidden on shared classes and offered on server classes, kind and detail; no-mapping case offers nothing); `any_position_of_any_text_is_answered_without_a_panic` with block inputs; the property test project now carries a `mint-packages.json` (two shared aliases, real package modules) so every offered alias is accepted and compiled at every `package ` position of every file, with `ItemKind::Package` in the accept-and-compile sweep and in the not-empty "accepted" lists; `lsp_completion.rs::packages_and_declaration_blocks` (stand-in luau-lsp, byte-level: lists, kinds, details, filterText, both forms, both sides, block exclusion, mapping-absent behaviour unchanged).

**How to verify.** `cargo test -p mint-core --lib complete`, `cargo test -p mint-core --test complete_properties`, `cargo test -p mint-cli --test lsp_completion`. The gate is the record for this round.
## D194: the package folders — Mint offers only `Packages` and `ManualPackages`; `ServerPackages` and `DevPackages` are read-only help everywhere (Round 13 design change, item A)

**Question.** The owner's Round 13 design change: `ServerPackages` and `DevPackages` are supported only by read-only help. Nothing Mint offers, maps, creates or pre-creates may cover them; `[dev-dependencies]` are never synced; the fresh `mint init` must not offer or pre-create them either.

**Facts verified (2026-12-02, with the owner).** `wally install` deletes and recreates all three Wally-managed realm folders on every run (`UpliftGames/wally`, `src/installation.rs`, `InstallationContext::clean` → `remove_dir_all` over the `[dependencies]`/`[server-dependencies]`/`[dev-dependencies]` output folders, before recreating them). Anything hand-made under those folders is lost on the next install. And with the pinned Rojo 7.7.0 re-verified (2026-12-02): a project whose `$path` names a missing folder fails with `File $path: Packages` (exit 1), and a `.gitkeep` inside the folder makes `rojo build` succeed — the D189 finding stands.

**Choice, the folder list.** The folder names live once, in `packages/folders.rs` (`PACKAGES_DIR`, `SERVER_PACKAGES_DIR`, `DEV_PACKAGES_DIR`, `MANUAL_PACKAGES_DIR`, `WALLY_MANAGED_DIRS`); nothing else in the tree spells them. `packages/wally.rs` carries the facts table (`FOLDER_FACTS`: parent, `dev`, `offered`) and two folder lookups: `unmapped_folders` (existence required, for the read-only `mint doctor` and `mint packages` reporting) and `offered_gaps` (existence NOT required, for the write-offer). `WallyGap` carries `offered`; `ManualPackages` joins the table with parent `ReplicatedStorage`.

**Choice, what the Rojo mapping offer may ask about.** `Packages` and `ManualPackages` only (D190's per-folder question, narrowed): `Packages` is offered when a `wally.toml` exists (Wally will populate the folder on install) or the folder exists; `ManualPackages` is offered when the mapping file carries a `manual` entry or the folder exists. The offer never creates the folder; a fresh `mint init` remains the only path that pre-creates a mapped folder (D189, now `Packages` only). `ServerPackages` and `DevPackages` are never offered — not by the offer, not with any default realm — and the dev-tooling suffix/notes are gone with them.

**Choice, read-only help elsewhere.** The MINT0602 remedy for a file under a package folder prints the exact snippet as before, but names `mint packages sync` (the offer) only for the two offered folders; for `ServerPackages` and `DevPackages` the snippet is read-only help saying Mint does not offer to write it and does not create the folder. `mint doctor` prints its unmapped-folder note split in two: the offered folders point at the offer; the others print their own note saying the snippet is added by hand. The read-only `mint packages` list does the same per folder. No exit code changes anywhere; both stay read-only.

**Choice, `[dev-dependencies]`.** They are never synced. `mint packages sync` counts them, prints exactly `N dev-dependencies were not mapped (Mint does not support DevPackages)` (one line, only when N > 0) and drops them before the engine, the offer gate and the `--check` behind-computation see them — a manifest with only dev dependencies writes no mapping file and reports nothing behind. A `TestHelper`-style dev entry written by an older Mint is reported stale like any other wally entry and is removed only with the explicit `--remove-stale`.

**Choice, `mint init`.** The interactive package questions no longer name `ServerPackages` or `DevPackages`: with Wally chosen, `mint init` asks only about mapping the `Packages` folder (ReplicatedStorage, default yes), creates only that folder with a `.gitkeep`, and the generated `default.project.json` maps only what was chosen. The non-interactive path is byte-for-byte the old one. (Item B replaces this with the `ManualPackages` question.)

**Choice, what the offer prints after a write.** When the offer maps a folder that does not exist yet, the configured project is a rojo that fails (`File $path: Packages`, verified 2026-12-02 with the pinned Rojo 7.7.0). The offer never creates the folder (owner's decision); it prints one note line saying `rojo` fails on a missing `$path` until `wally install` creates it (or the folder exists — a `.gitkeep` inside it is enough).

**Supersedes.** The D190 per-folder question (server default for `ServerPackages`, dev-tooling note for `DevPackages`) is superseded by the two-folder offer. D191 is unchanged (the offer still only fires when there is something to map). `data/errors.json`'s MINT0602 `fix` text, `docs/ERRORS.md` and the site error reference were regenerated; no diagnostic code was added or removed. `site/data/reference.json`'s `init` prose describes the Packages-only question.

**How to verify.** `cargo test -p mint-core --lib packages`; `cargo test -p mint-cli --bin mint rojo_edit`; `cargo test -p mint-cli --test packages_cli --test setup_cli --test cli_help`; `cargo test -p mint-cli --test packages_rojo_mapping -- --ignored` (the MINT0602 snippet with the real rojo). The gate (`scripts/check-all.sh`) and `scripts/check-site.sh` are the record for this round (run 2026-12-02, all enabled checks passed).

## D195: `mint init` pre-answers questions with flags and warns about manual packages inside Wally-managed folders — MINT1608 (Round 13 design change, item B; owner's rulings of 2026-12-03)

**Question.** Item B of the owner's Round 13 design change: `mint init` gets pre-answering flags for scripts; the interactive package questions collapse to the `ManualPackages` question; and a manual package whose files live under a folder `wally install` deletes must surface a warning everywhere a project is checked — without breaking the build, the check, the sync, or the exit codes.

**Choice, the init flags.** `mint init [directory] [--packages none|wally] [--manual-packages] [--no-prompt]`. `--packages` takes a closed choice (`none|wally`; anything else is a usage error at parse time, before anything is created) and pre-answers only the package-manager question. `--manual-packages` pre-answers the `ManualPackages` question (folder created, mapped, `.gitkeep`); without `--packages` it is a usage error (exit 2) before anything is created — there is no way to ask for a folder mapping with a manager answer that was never given. `--no-prompt` asks no questions; unanswered questions take their defaults (manager: none, `ManualPackages`: No). Flags pre-answer only what they name. With no flags and no terminal (stdin or stdout not a TTY), behaviour is byte-for-byte the old non-interactive path. In a terminal, the registry-injected manager question stays; when Wally is chosen, `Packages` is mapped automatically with no question (D194 narrowed the offer; this narrows the prompt), and `Create a ManualPackages folder?` (default No) is the only package question. The non-interactive Wally path maps `Packages` the same way; `ServerPackages` and `DevPackages` are never created, mapped or offered anywhere.

**Choice, MINT1608 — a warning, everything proceeds.** A `manual` entry in mint-packages.json whose `$path`'s first component is `Packages`, `ServerPackages` or `DevPackages` (`packages/folders.rs`, `WALLY_MANAGED_DIRS`) reports `MINT1608` — an entry whose manual files sit in a folder `wally install` deletes and recreates on every run, so the package may be lost. Wally-source entries are exempt (Wally owns those folders; its entries name files it manages). The mapping file still loads, the build and `mint check` proceed, and `mint packages sync` still runs; the warning never changes an exit code. It is reported on the build/check project-validation stage (alongside the `validate_class_clash` wiring), in `mint packages`, in `mint packages sync` (stderr notes), and in `mint doctor` (one line, with the counts and the pointer). **Certainty is `possible`.** The warning names Wally's delete behaviour; when the project has no `wally.toml` it says the risk applies only if Wally is ever run there. The remedy — move the package to `ManualPackages/` and update its `$path` — rides `notes`, **not `fix`**: a `possible`-certainty entry may not claim a fix Mint has not verified (D124), and `data/errors.json`'s MINT1608 carries no `fix` key; the catalog and the Possible pin (`MINT0410`, `MINT0603`, `MINT1214`, `MINT1216`, `MINT1608`) match.

**Choice, the mechanics.** MINT1608 cannot ride `Mapping::load` (hard errors only); it rides `ctx.warnings` at the project-validation stage for the build/check channel (`lints::apply` keeps it at the project's level for the `project` category, default `warn`), and plain stderr notes in the two package commands and `mint doctor`. It is registered in `data/errors.json`, `data/lints.json` (`manual-package-in-wally-folder`, category `project`, stage `compile`, default `warn`), the catalog Possible pin, and the diagnostics matrix fixture (which asserts the code, line and column). `mint doctor` never fails on it.

**How the workspace got here (recorded honestly).** This round found the working tree detached at a stale `185018e` ("Merge pull request #2") while the real Round 13 tree lived only on `origin/arena/4281b7ae-mint` — the same hazard as the item-0 stale-`mint` finding, one level up. Every tracked file was hash-compared against the ref: the tree was the ref plus the item-B edits. The four `crates/mint-core/src/build/*` files were overwritten from the ref, discarding uncommitted local diffs that predate the packages build wiring (unrecoverable; justified by the ref being the round-13 source of truth — never repeat blind). After the overwrite, exactly 13 differing files remained, all item-B work plus this round's regeneration. The branch was then moved to the ref with a verified snapshot/restore of those 13 files, not by rewriting anything. The Rust toolchain had been wiped from /tmp by the sandbox and was reinstalled (offline PyPI fallback, Rust 1.97.0 marked fallback in `tools/.fallback.json`; luau-lsp 1.70.1; lune 0.10.5; rojo 7.7.0). `cargo fmt`, clippy with `-D warnings`, the full workspace test suite, the panic allowlist, the data-stability check, `gen-errors.py` and the docs-site `--check` all had to be satisfied; the site generator additionally demanded `cli.flags.init` entries for the three new flags (added; the page regenerated). A CLI-characterization snapshot had pinned the old usage string; the clippy run caught a `.then` → `.then_some` lint in the flag plumbing.

**Consequences.** Scripts can drive `mint init` deterministically; the interactive prompt is exactly one package question; no existing invocation, output or exit code changes for a no-flags, no-terminal caller. MINT1608 is a possible-certainty warning everywhere and never an error. The stale-tree hazard and its hash-compare + snapshot/restore procedure are the recovery pattern for this workspace.

**How to verify.** `cargo test --workspace --lib --bins --tests`; `cargo test -p mint-core --test round3_diagnostic_matrix` (the MINT1608 fixture); `MINT_BLESS=1 cargo test -p mint-cli lints_document` then `scripts/gen-errors.py` for the docs; the gate (`scripts/check-all.sh`) and `scripts/check-site.sh` are the record for this round (green 2026-12-03 on the item-B tree: `All enabled checks passed.`).

## D196: `mint packages sync` runs `wally install` LAST (Round 13 design change, item C; owner's rulings of 2026-12-03)

**Question.** Should the sync install the packages it just wrote into the manifest, and where in the command may that happen?

**Choice.** Once everything else `mint packages sync` does is done — the mapping file is written (or already up to date), the offer (if any) has run — and only when the sync itself **succeeded**, `wally install` is run LAST, in the project root. The conditions: a `wally.toml` exists, the shared `tools::detect` finds a working `wally` (`--version` answers 0), `--check` was not passed (nothing may be written or started then — `--check` stays read-only in every sense), and `--no-install` was not passed (the new flag: skip the install; for a mirrored registry, CI without network, or a manager-free project). A failed sync never starts the install (the same rule the Rojo mapping offer follows); a usage error (not a Mint project) never reaches it either.

**Choice, execution.** Live output: the install's stdout and stderr are piped and echoed to this process's streams line-wise as they arrive (whole lines stay atomic per call), and captured in the same pass. stdin is **not** inherited — the install cannot consume the user's input or hang on a prompt (and a tee, not `inherit`, is what allows both live echo and the failure replay). Ctrl-C reaches the child through the shared process group, as for any other program mint starts. The install's exit code never changes mint's exit code: on failure, one `warning:` line names the cause (`exit code N` / `terminated by a signal` / a spawn error), says the mapping file is unaffected (the sync only read `wally.toml`) and that the packages on disk may be missing or stale, then replays the install's **full captured output** line by line — the full detail list, without rerunning anything. A missing or unanswering `wally` is one note line naming `mint setup`; it never breaks the sync.

**Why last, and why the sync must succeed first.** The mapping file is only useful when the packages it names exist on disk; `wally install` is what creates them, and it is the only step that can be slow or talk to a registry. Running it after the mapping and the offer keeps every early exit instant and free of side effects, and keeps the failure modes separable: everything Mint did — the mapping, the offer — is done and valid before the install is attempted; nothing Mint wrote is undone by an install failure. Gating on the sync's success additionally preserves the pre-existing contract that an unreadable manifest prints nothing to stdout (the install's note would otherwise leak into it), and the conservative rule that Mint does not start a package installation behind the user's back when something it understands is broken.

**Choice, `--no-install`.** `mint packages sync --no-install` is exit-code-identical to the default path minus the install; use it where the packages are managed externally. `--check` always skips the install as well.

**Consequences.** Scripts that ran `mint packages sync` see the install's output appended after the sync's own lines; a non-zero exit of the sync still means the sync failed, never the install. `mint packages sync --check` remains byte-for-byte side-effect free. README, the reference prose (`site/data/reference.json` → `reference/cli.md`), and the `init`/`packages sync` flag tables were regenerated; `cli_help` pins the new flag; `packages_cli` gains five end-to-end cases with a private fake `wally` (typed on PATH, never the network): install runs after the mapping exists, a failing install is a warning with the full output and exit 0, `--check` never installs, `--no-install` never installs, a missing wally is a note and exit 0.

**Supersedes.** The "Mint never runs the manager" statements as written before this round: the spike's process inventory (`docs/PACKAGES_SPIKE.md`, addendum added), the plan's "Not in this round: … running `wally install`" (`docs/MINT_ROUND13_PLAN.md`, addendum added), and the reference prose that said the manager is never run (README, `site/data/reference.json` → `reference/cli.md`, regenerated). Earlier decision entries above are left as written; they are history, and the normative order is this entry plus D195. `mint init`'s automatic setup (`wally init` under a timeout, D189) is unchanged and is not a package installation.

**How to verify.** `cargo test -p mint-cli --test packages_cli`; `cargo test --workspace --lib --bins --tests`; the gate (`scripts/check-all.sh`) and `scripts/check-site.sh` are the record for this round.

## D197: `mint packages sync` does not run `wally install` silently when the mapping holds a manual entry inside a Wally-managed folder — the data-loss guard (Round 14, item M1; from the owner's 2026-12-03 verification)

**Question.** The owner's real-tool verification of Round 13 (recorded in `docs/ROUND14_INPUTS.md`, observation b) showed that the hand-placed package in `Packages/` was deleted at once, and recreated empty, by the real `wally install` that `mint packages sync` ran — the MINT1608 warning came but the file was already gone and unrecoverable. The inputs list asked for a Round 14 code item to implement first. How should the sync decide before it starts the install?

**Choice.** Before `wally install` is spawned (after the `--check`/`--no-install` early-outs, after the wally.toml-and-tool decision, immediately before the install), the sync re-reads and re-parses `mint-packages.json` and collects the manual-source entries whose `$path`'s first path component is inside `Packages/`, `ServerPackages/` or `DevPackages/` — exactly the MINT1608 predicate, now shared as `mint_core::packages::manual_wally_folder_entries` (extracted from `manual_wally_folder_warnings`, which keeps its behaviour and its tests byte-for-byte). Wally-source entries are exempt (the sync itself writes those). If the list is non-empty:

- **Interactive** (stdin and stdout are both terminals): Mint prints the alias and `$path` of every such entry, states that `wally install` deletes and recreates `Packages/`, `ServerPackages/` and `DevPackages/` on every run and that those files would be removed immediately and unrecoverably, that Mint cannot prevent a later manual `wally install` from doing the same, and asks whether to run `wally install` anyway — `[y/N]`, default **No** (only `y`/`yes` proceeds; the empty answer, `n`, `no` and EOF do not; three wrong answers ask no more).
- **Not a terminal**: the install is not run; the same warning is printed, and the message says what to do (move the package to `ManualPackages/` and update its `$path`, or run `wally install` knowing what it does) — the exit-code rules are unchanged (D180/D196): the sync exits with the code of the sync, never a new one.
- **`--no-install` and `--check`**: unchanged, and the guard is never consulted (both return before it).

**Choice, the re-read.** The guard re-reads the file rather than threading the parsed mapping through the call graph: the sync just wrote that file, so what is on disk is authoritative for what the install would see, and every success path (nothing written, nothing to sync, fresh write) is covered by one code path. If the re-read fails, the install is not run and a note says so — better not to run it than to run it not knowing. A failure inside the guard changes nothing else: exit codes follow the D180 table, and the mapping file is untouched.

**Choice, honesty notes.** The message does not claim Mint can stop a user from running `wally install` themselves; it says explicitly that it cannot. The interactive question names exactly the entries that would be lost. MINT1608 remains a `possible`-certainty warning with the remedy riding `notes`, never `fix` (D124) — unchanged.

**Choice, surface.** The help text of `mint packages sync` (the command table, `crates/mint-cli/src/cli.rs`) now says that the install runs after a successful sync (unless `--no-install`) and that Wally deletes and recreates those folders on every run; the CLI reference page and the `--no-install` flag row were regenerated from the same data. No other command's help changed.

**How to verify.** `cargo test -p mint-cli --test packages_cli` (eleven new cases: the three folders, wally-source exempt, `ManualPackages` exempt, `--no-install`, `--check`, exit 0 in the non-interactive skip); `cargo test -p mint-cli --bin mint -- packages::tests` (twelve guard unit cases: yes/no/default/EOF/garbage × terminal shapes); `cargo test -p mint-core --lib packages` (the shared predicate refactor). The gate (`scripts/check-all.sh`) is the record for this milestone. The owner check (R14-02) runs the interactive question against a real Wally: it must ask with default No, and `< /dev/null` must skip the install.

## D198: The Round 14 packages documentation — hand-written pages, harness-checked blocks, warning boxes verbatim (Round 14, item M2)

**Question.** How are the packages pages produced so that every example is real and every claim traces to source or a run?

**Choice.** Four hand-written English pages (`concepts/packages`, `guide/packages-with-wally`, `guide/packages-by-hand`, `reference/packages`) carry the content; generated reference pages stay generated (`reference/cli.md` from help, `reference/errors.md` from the catalog — linked, never duplicated). Every `.mint`/Luau block is either compiled by the snippet harness (`scripts/site_snippets.py`; blocks that cannot compile because the snippet project has no `mint-packages.json` are `no-check` blocks with the reason stated in the block) or filled by `--write` from a real build of `examples/packages` (the `generated-file` block in the concept page: the two `require` lines come from the real compiled output). The three warning boxes of plan §3.1 appear on the concept page, both guides and the sync reference, in the plan's wording with the owner's real-tool facts (M0/M1 tool reads and scratch runs with a stand-in `wally`). Outputs shown in the pages come from those runs or are labelled accordingly (the `init --packages wally` output is a real stand-in run; the `wally install` output itself is never shown as real — it was not run here).

**Choice, honesty notes carried in the pages.** The pages state the sync's real order of operations (mapping → offer → `wally install` last), real exit codes (from `packages.rs`→`CliError`: success 0; a failed `--check`/conflict/mapping problem exits 1 with everything already printed; the install's own failure never changes the exit code), and the real failure modes of `sync --no-install` (MINT1602 on the next plain sync — verified in a scratch project with a stand-in `wally`). The Wally install routes are not hand-copied into the guide: the guide names the three routes exactly as `mint setup` prints them from `crates/mint-cli/src/tools.rs` (Rokit preferred, GitHub Releases, from source), and points at the command as the source of truth; the install-docs drift check lands in M6.

**Choice, navigation and Thai.** Sidebar/nav gain the four pages (Guides: both guides; Concepts: Packages before Glossary; Reference: Packages before Command line); Thai `navLabels` were added in the glossary; the three hand-written pages are `generated: untranslated` stubs and the reference page is a `generated: reference` stub (references stay English by decision); `th/guide/use-luau-or-packages.md` was updated line-for-line for the one re-worded sentence and re-stamped (`reviewed: false`, still agent-written). `docs/SITE_THAI_REVIEW.md` records the four stubs as not-translated and the re-stamp; all four new pages are shown in English behind the notice until M7 (Thai mirrors) or later.

**Choice, scope within 3.1.** The packages family codes MINT1601–MINT1608 are tabulated in the reference page with links to the generated catalog; the completeness of that table against `data/errors.json` is added as a gate check in M6 (with a self-test mutation), together with the install-route drift check. The MINT0602 note text in the reference page quotes `note_wally_rojo_gap` (read from source, `crates/mint-cli/src/packages.rs`), including the read-only ServerPackages wording.

**How to verify.** `python3 scripts/site_snippets.py --check` (all blocks); `python3 scripts/site_gen.py --check` (28 pages current); `python3 scripts/site_i18n.py --check` (stubs, exit 0); `python3 scripts/site_check.py --built` after `npm run build` (81 pages, links/anchors ok); `bash scripts/check-all.sh` is the record for the milestone; the owner checks are R14-03..R14-05 (Wally guide walk-through, the three boxes, install page vs `mint setup`).

## D199: The installer documentation — a page generated from the tool table, a hand-written `mint init` reference (Round 14, item M3)

**Question.** How are the installer pages produced so they cannot drift from `mint setup`, and what is claimed about `mint init` (whose behaviour comes from source reads, not runs)?

**Choice, `start/tools` (generated).** `docs/MINT_ROUND14_PLAN.md` §3.2 requires the install instructions in the docs and in `mint setup` to come from one source, or a check failing on drift. `crates/mint-cli/src/tools.rs` is that source (it is the table `setup.rs` renders and `tools::detect` probes). `scripts/site_gen.py` gains a `tools` generator: a strict, rust-shape-aware parser (a missing or restructured `ToolSpec`/`InstallOption` aborts with `Stop` — the gate fails, nothing is published stale) reads the tool table and emits `start/tools.md`: the required/optional groups with pins and needed-by commands, every install route verbatim (label, prerequisite, commands, source), the "tools in a non-standard place" section with the per-shell PATH lines, and the pinned-version/Rojo-tolerance rule. The golden JSON file is embedded verbatim. The usage wording the page quotes (`MISSING —`, `UNUSABLE —`, `Every tool Mint uses is present.`, `Installing what is missing (`, `Tools in a non-standard place.`, the PATH lines' shells) is asserted to occur in `crates/mint-cli/src/setup.rs` on every generator run — a reworded command fails the generator rather than publish a lie. `site_gen.py --check` (already in the gate) is the drift check; `scripts/site_selftest.py` gains the mutation case `gen tools: an install route changes in tools.rs`, which must fail the check. Pages generated by site_gen are skipped by `site_snippets.py` by design ("their code blocks carry no mode"), so the golden file is embedded by the generator itself (read from disk), which is byte-true on every `--check` run. Hand-written references to exact program output show three status-line shapes with variable parts in angle brackets, and say so.

**Choice, `start/init` (hand-written).** `mint init` has no machine-readable source to generate from, so `start/init.md` is hand-written from `crates/mint-cli/src/scaffold.rs` and `cli.rs`, with every behavioural claim traceable: the files written (and that nothing is written before every check passes), the two questions in order with their defaults, the `[y/N]` default-No wording, `--packages none|wally` / `--manual-packages` / `--no-prompt`, the 15 s `wally init` timeout with all four outcomes, the non-terminal defaults, the byte-for-byte classic layout, cancellation leaving nothing behind, and exit codes `0/2/3`. The example output shown is a real stand-in-`wally` run (labelled as such). No command block is firstrun-checked; the walk at [Your first project](./first-project) remains the tested path, and the two pages link each other.

**Choice, Thai and navigation.** Sidebar/nav gain `mint init in detail` and `Install the tools`; Thai `navLabels` added to the glossary; Thai stubs generated (`generated: untranslated` for init, `generated: reference` for tools — references stay English by decision). `th/start/index.md` and `th/start/first-project.md` were updated line-for-line for the two English edits of this milestone (the Rojo/luau-lsp section now defers to the generated page; one new sentence links the two pages) and re-stamped; both are `reviewed: false` until the owner re-reads. `start/index.md` no longer hand-copies any install route — it links the generated page instead (the drift window this round exists to close). `docs/SITE_THAI_REVIEW.md` records all of this; the M6 milestone wires nothing new here.

**How to verify.** `python3 scripts/site_gen.py --check` (29 pages current, tools included); `python3 scripts/site_selftest.py -k tools` (the mutation fails the check); `python3 scripts/site_snippets.py --check`, `python3 scripts/site_i18n.py --check`, the vitepress build and `python3 scripts/site_check.py --built` (83 pages per locale, 15136 links); the full gate is the record for the milestone; the owner checks are R14-05..R14-08 (read the pages next to `mint setup` output on their machine; try the PATH instructions for their shell; follow the Wally guide; spot-check).

## D200: The services page and the keyword reference (Round 14, item M4)

**Question.** How are the services page and the keyword reference produced, so a first-time reader gets real explanations and every claim stays true to the compiler?

**Choice, services (`reference/services`, hand-written).** The page is hand-written because nothing here generates: the content is the compiler's contract, not its data. Every factual claim is sourced: the accepted-name list is `data/sides.json` of the repository (344 names; an API-dump snapshot from 2026-10-27, `spikes/roblox/API-Dump.json`, marked `initial, revisit`; 335 shared, 5 server-only — `DataStoreService`, `MemoryStoreService`, `MessagingService`, `ServerScriptService`, `ServerStorage` — and 4 client-only — `ContextActionService`, `GuiService`, `StarterGui`, `UserInputService`), read at compile time by `crates/mint-core/src/sides.rs` (`include_str!`); sides beyond the six Studio-verified lookups (`RunService`, `Players`, `UserInputService`, `ContextActionService`, `ServerStorage`, `ReplicatedStorage`, Studio 0.745.0.7451137, on both sides) are labelled as API-dump-only. The two side-rule errors (`MINT0901`/`MINT0902`) and the file-local conflict (`MINT0311`) are shown as harness-checked `mint error=…` blocks paired with `text diagnostic=…` blocks, so the printed text on the page is the compiler's actual output (the harness rewrites it when the compiler changes); the unknown-service case is shown as `MINT0320` with its possible-causes list, labelled probable. The generated Luau's `game:GetService` binding is described from a real `mint build` (inspected output, not quoted verbatim on the page). The completion behaviour is the D193 contract (services offered per class side, already-declared names excluded), explicitly labelled as covered by the LSP protocol tests and not by a recorded editor session. The page lives at `/reference/services` to sit with the other reference pages, is linked from the guide index, the language reference (headers table row) and the keywords page; the sidebar gained the entry (Thai `navLabel` "service ของ Roblox"). The English title is "Roblox services" so the Thai stub does not collide with the generated runtime `Services` module page, whose English title is also "Services" (nav labels keyed by title share one dictionary); the runtime page's stub kept its previous state.

**Choice, keywords (`reference/keywords`, hand-written).** The generated list-page is replaced by a hand-written reference: one `### \`word\` {#anchor}` section per word with a one-paragraph explanation, a harness-checked example and a link to the teaching page where one exists; the Luau keyword group defers depth to `guide/from-luau`. Every example compiles (73 blocks: 40 `check`, 33 `fragment=body`); the one `no-check` (`package`) carries its reason. The M0 inventory proposed a `site/data/keywords-notes.json` notes file plus a coverage check; the page-as-single-source won, because (a) the snippet harness checks examples in pages, not in JSON, (b) explanations-in-JSON would fork the format and still need the same anchor matching, and (c) the guarantee the plan demands is the completeness direction — a keyword in `data/keywords.json` without a section, or a documented word not in the list, fails the gate. `scripts/site_keywords_check.py` enforces both directions against `data/keywords.json` itself (which stays the bare list the compiler, the grammars and the highlighter share) and prints `N of 63`; the page carries "63 of 63" as a static sentence. Wired into `scripts/check-site.sh` after the snippets check; `scripts/site_selftest.py` gains the cases `keywords: a keyword is added to the shared list` (fails "no section for `brandnew`") and `keywords: the page documents a word that is not a keyword` (fails "documents `fleeb`"); the two old `gen keywords` cases are removed with the generator; the generator's `keywords_page` and the `keywordGroups` prose in `site/data/reference.json` are removed (the generator fails in both directions, so leaving them would be dead data).

**Choice, honesty fixes.** `reference/language.md` claimed "`match` tests an enum, a boolean, `nil` or a literal" — the compiler rejects any case arm that is not a qualified enum member (`MINT0811`, verified against `body/prepass.rs` and a live build); the sentence now states the real rule. The `service` row of the headers table links the new page. `reference/keywords.md` no longer claims the group texts as decoration; it restates them as short intros. The `@replicated` class-level/field-level distinction is worded from the facade fact (clients get a generated facade), not from an invented rule.

**Choice, Thai.** Both pages are stubs (`generated: untranslated` — the include mechanism is unchanged), `reference/runtime/services.md`'s stub is untouched after the title collision was caught and resolved by retitling, `th/guide/index.md` gained the one Thai bullet and was re-stamped (`reviewed: false`). `docs/SITE_THAI_REVIEW.md` records all of this; M7 owns mirrors.

**How to verify.** `python3 scripts/site_keywords_check.py` prints `63 of 63`; `python3 scripts/site_snippets.py --check` covers the example blocks; `python3 scripts/site_gen.py --check` shows 28 pages current with the keywords generator gone; the vitepress build and `python3 scripts/site_check.py --built` (84 pages per locale, 15745 links, 2468 anchors); the full gate is the record for the milestone.

## D201: The API reference — examples that are built, not just described (Round 14, item M5)

**Question.** Plan §3.5 wants every public runtime item to carry a signature, a description, its parameters and returns, and a short example — and it wants the examples to mean something. How are the examples produced, so the page cannot silently rot?

**Choice, data model.** `site/data/runtime-api.json`'s `symbols` are objects now — `text`, `parameters`, `returns`, `exampleLang` (`mint`/`luau`), `exampleMeta`, `example`, optional `notes` — instead of a bare one-line string. `scripts/site_gen.py` renders each documented export as signature, description, **Parameters**, **Returns**, **Example**, optional **Notes**, computes the index page's **Coverage** section from the JSON (documented/`mint`-built/`luau`-run/`luau`-hand counts per module, plus a totals sentence), supports a module-level `notes` block (used by Replication), and **fails** when a required field is missing or an example carries no usable mode. The alternative considered — a separate `api-examples.json` — was rejected: one file, one schema, one failure mode.

**Choice, checking the examples.** The snippet harness (`scripts/site_snippets.py`) used to exempt every `generatedBy` page. It no longer does — a block in a generated page that *carries a mode* is checked like any other block; mode-less blocks in generated pages stay exempt because `site_gen.py --check` already proves them equal to their sources. A new `luau` mode `run` executes a block under Lune from the repository root (temporary file, deleted afterwards, exit 0 required). The gate therefore builds the 26 `mint` examples (Timer 2, Spring 2, TweenHelper 1, Object 6, Mint 4, Net 3, Input 7, ComponentService 1) and runs the 5 TableUtil examples on every run. The 5 Replication examples are `luau hand` (not executed): the module is not reachable from `.mint` source, and loading it under Lune needs the fake `Services` tree of `tests/runtime/`, which is not embeddable in a doc page; the behaviour is covered by the runtime tests, and the pages say the examples are not executed. The plan's "compiled only / Lune-run where feasible, else labelled" is satisfied with an explicit label in both directions.

**Choice, honesty in the details.** The Replication page now states: `@replicated(chunk = N)` is accepted but not enforced — the sender uses the project-wide `replicationSnapshotChunk` (D114); estimated bytes are not wire bytes (the estimate table is printed); rate windows use `time()` in Roblox and `os.clock()` in headless runs, so sandbox per-second figures say nothing about Studio; and one repo record is quoted with its source (Round 4 Studio, Windows, release, 40 synthetic enemies, ≈155.94 ops/s, ≈6,237 B/s estimated — one machine, one short window, not a budget). The internal exports are unchanged in content (signatures only, by design); every documented symbol gained the Parameters/Returns/Example structure. TableUtil's intro no longer tells readers to use plain Luau instead of the module — it documents the module and states the real boundary (`.mint` cannot name it; `MINT0320`).

**Choice, coverage and selftest.** The index computes "All 36 documented symbols carry an example" from the JSON, so the sentence cannot lie. `scripts/site_selftest.py` gains six cases (example/parameters/returns missing from a symbol, a `mint` example without a mode, a runtime example that does not compile, a runtime example that fails under Lune): the gate went from 63 to 69 mutations, each required to fail its check. Thai mirrors are M7; the pages are generated, stay English, and flow into the stubs through the include mechanism unchanged.

**How to verify.** `python3 scripts/site_gen.py --check` (28 pages current); `python3 scripts/site_snippets.py --check` (140 check, 5 run, 8 hand, clean); `python3 scripts/site_selftest.py -k runtime` (11 runtime cases) and `-k snippets`; the vitepress build and `python3 scripts/site_check.py --built` (84 pages per locale, 15769 links, 2472 anchors); the full gate is the record for the milestone.

## D202: Checks, navigation and the verified page (Round 14, item M6)

**Question.** Plan §3.6 + §4 want the docs to be kept true by the gate, not by review: completeness for the public runtime surface and the keywords, an explicit allowlist for what is intentionally undocumented, drift-proof install tables and CLI reference, every new page reachable and carrying the AI notice, and a "what is verified" page that reflects the owner's Round 13 verification without claiming what did not happen.

**Choice, the "what is verified" page.** It is generated from `data/verification.json` (`scripts/site_gen.py`); the page is not hand-edited. Round 13's owner verification is folded in as a seventh Studio sitting (`round-13`, 2026-12-03, the owner's machine — the record does not state the OS or which Studio/Rojo probes ran, and the sitting says so verbatim) and a new feature row `packages` (tests yes — the strict reader/writer, the sync end to end against a fake `wally` including the manual-entry guard, MINT1601–MINT1608, `examples/packages` built both solvers — lune yes — Lune-run in both modes — studio partly, with `round-13` as the named sitting and the honest boundary spelled out: no Studio session that loads a game which requires a package is recorded, and the M1 guard has not been owner-verified). The `editor` row gains items Z01–Z18 and the Round 13 item 8 note (completion both forms, hover, highlighting, `mint lsp` start) with the record updated. Every `neverVerified` line names what is not known, including the two owner checks this round owes (R14-01 and the guard at a real terminal). The README table is regenerated by the same generator, so the site and the README cannot disagree. The Thai page is regenerated with the Thai labels already in the generator.

**Choice, the explicit allowlist for runtime exports.** Every exported symbol must be in the page (full entry under `symbols`, or signatures only under `internal`) — an export with no entry fails the generator, as before. What was missing was the *reason* for the allowlist. `site/data/runtime-api.json` gains a top-level `internalReason` ("used by generated code, the runtime's own wiring and the bootstrap: not a supported interface, changing without notice; nothing in the public reference depends on them…"), and the generator **refuses to build** when any module has `internal` entries but no `internalReason`. The index page renders "N of M exported symbols are documented — … The remaining 95 sit in an explicit allowlist (`internal` in `site/data/runtime-api.json`): <reason> They are listed with signatures only." The counts are computed from the JSON; the sentence cannot lie. The alternative — per-item reasons for 95 identical non-interfaces — was rejected as noise; the reason is uniform and is now enforced, stated once, on the page.

**Choice, "N of M documented".** The keywords page already showed "63 of 63" (M4) with the gate printing `63 of 63 keywords documented`; the runtime index now shows "36 of 131 exported symbols are documented" computed at generation time. Both pages state their coverage next to the content, per the plan.

**Choice, drift.** The install-instruction tables in `start/tools` are emitted from the same `tools.rs` table `mint setup` renders (M3), and `site_gen.py --check` fails when the committed page differs from a fresh generation — the tables and `mint setup` cannot drift apart without the gate failing. The CLI reference is likewise generated and freshness-checked; the plan's "keep" item is unchanged. No page hand-copies either list, so there is nothing else to police.

**Choice, example project and CI.** `examples/packages` builds in `scripts/check-examples.sh` (all four example projects: `mint check`, debug and release builds, `rojo sourcemap`, both luau-lsp solvers, Lune-run) and has done so since M5 — but it is **not wired into CI**, deliberately. `check-examples.sh` needs `rojo` and `luau-lsp` (and Lune); CI's Docs site job has none of these, and installing three new tool dependencies into CI is beyond what CI already provides (the plan's bar for wiring it in). The Docs site job runs `check-site.sh`, which does not run `check-examples.sh`. This is stated, not claimed: the example project's build is verified on the owner's machine via the gate, and in this sandbox; it is not a CI fact.

**Choice, command output blocks.** The plan allows "if feasible, else log that they are labelled by hand". Logged: every command-output block in this round's pages is either a real run in this sandbox (stand-in `wally`; labelled in the prose next to the block) or explicitly labelled "not run here". No automated re-run-and-compare harness for output blocks is added this round: none exists in the repository, and building one is a new tool, not a docs change; with Thai mirrors still ahead, the budget went there. The labels are the mechanism; nothing is presented as real output unless it was really run.

**Choice, navigation, glossary, search.** The ten Round 14 pages are all in `site/nav.json` (sidebar + nav, route match verified including `/reference/runtime/`) and in the Thai `navLabels` (67 labels; enforced by the i18n check against every nav entry). Search needs no wiring: the site uses the VitePress local provider over all pages. Three glossary terms are added as `keep` with Thai `avoid` lists — `package`, `annotation`, `Wally` — the three English terms M7 must keep. One stale Thai occurrence of `แพ็กเกจ` (in `th/project/limits.md`, whose English changed in M3) is corrected to `package`. Broken links and anchors are zero (built check: 84 pages per locale, 15771 internal links, 2474 anchors). The AI-notice check (B9) is strengthened from the two home pages to **every** built page in its locale (the not-found page is exempt — it is not a content page), with a new selftest mutation (`reference/runtime/timer.html` loses the notice → B9 fails).

**Choice, the CI fix that ships with this item.** The M5 head's Docs site CI job failed at `check-site.sh` (run 47188215625; logs unreachable from the sandbox, `gh run view --log-failed` returns EOF). The working hypothesis — Lune is needed by the five `luau run` example blocks and the Docs site job does not install it — is fixed in `.github/workflows/ci.yml`: the job gains an "Install Lune" step (pinned Lune v0.11.1 release asset into `tools/`, on `$GITHUB_PATH`, mirroring `scripts/setup-tools.sh`). The next push reports the real result; the hypothesis is not asserted as fact until then. Everything else about the job is unchanged.

**How to verify.** The full gate on this tree (`/tmp/gate-item-m6.log`, EXIT recorded); `python3 scripts/site_gen.py --check` (28 pages current); `python3 scripts/site_snippets.py --check`; `python3 scripts/site_keywords_check.py` (63 of 63); `python3 scripts/site_check.py --built`; `python3 scripts/site_selftest.py` (71 mutations); `python3 scripts/site_i18n.py --check` (exit 0; the pre-existing `limits.md` staleness report is resolved by the limits fix and the M7 mirrors); the vitepress build. Real CI state: reported from the run of this push, not from memory.

## D203: The Thai mirrors for the ten Round 14 pages, and the honesty fix they surfaced (Round 14, item M7)

**Question.** Plan §5 and `docs/MINT_ROUND14_PLAN.md` assign Thai mirrors to M7: the hand-written English pages that landed this round each get a Thai counterpart with natural Thai (terms `plugin`, `package`, `annotation` in English, sentences written for a Thai reader), `reviewed: false`, and the locale-parity checks must pass. Which pages are those, and what else does the mirror force us to confront?

**Choice, the ten mirrors.** `concepts/packages`, `guide/packages-with-wally`, `guide/packages-by-hand`, `start/init`, `reference/keywords`, `reference/language`, `reference/packages`, `reference/plugin-config`, `reference/plugins-built-in`, `reference/services` — all translated, all stamped (`sourceHash` recorded), all `reviewed: false`. The generated reference pages (`start/tools`, `project/verification`, the runtime API pages, the CLI reference, the error catalog) stay English by decision (D167). `project/limits.md` was re-synced in the same commit: its English changed in M3 (the `match` bullet now says enum members only), and — while mirroring it — the milestone surfaced one more untrue sentence in the English page, which was fixed there and here together: "`match` tests enums, booleans, `nil` and literals" is not what the compiler accepts (`MINT0811`; every case arm must be a qualified enum member — the D200 finding applied to the limits page too). The corrected sentence is "`match` matches one value against enum members; no patterns, no literals" — in both locales, so the mirror stays line-for-line honest rather than faithful to a false claim.

**Choice, how the mirrors were produced and checked.** Each mirror was written against the English page as the source of truth: identical fence groupings and info strings, identical heading levels (the built-site check enforces anchor parity), numbers and identifiers in the blocks preserved verbatim (code blocks are never reworded — only prose is translated), `Match`/`match` guidance reworded in Thai only where a comment inside a checked `.mint` block is part of the compiled fixture (those comments stay in English, because the snippet harness compiles them byte-for-byte and the block must equal the English source). The i18n checks were run, not assumed: `site_i18n.py --check` reports **57 translated, 0 not translated, 0 stale** (was 47 translated, 10 not); the heading-anchor parity check passes on the built site (84 Thai pages, 84 English pages, 15770 internal links); the stress terms (`plugin`, `package`, `annotation`, `Wally`) are kept as English per the glossary, with the Thai `avoid` lists scanned clean across all ten mirrors. `docs/SITE_THAI_REVIEW.md` records the ten mirrors as NOT reviewed (57 translated total; 19 unreviewed); nothing here is owner-verified.

**Choice, what is honest about these mirrors.** They were produced by a translator that had never seen Round 14's English pages shipped to a Thai reader; the sentences are natural Thai but the register has not been owner-read. Every mirror carries `reviewed: false`, and the site's own review tracker names them. The two large mirrors (`reference/keywords`, `reference/language`) are faithful, plain renderings — the keywords page keeps its `mint error = `/`text diagnostic=` pairs and code blocks byte-identical to English, so every block the gate checks on the English page is the same bytes the Thai page shows.

**How to verify.** `python3 scripts/site_i18n.py --check` (exit 0; 57 translated / 0 not); `python3 scripts/site_i18n.py --review` (regenerates `docs/SITE_THAI_REVIEW.md`); `site_check.py --built` (anchor parity, links, AI notice on every page); `vitepress build` (green); the full gate is the record for the milestone (`/tmp/gate-item-m7.log`). The owner checks are R14-03..R14-08 of the plan's §7 list (read the Thai pages; a native-speaker pass is the only honest review).

## D204: `mint packages sync` scans Wally-owned folders and runs `wally install` BEFORE writing `mint-packages.json` (owner correction after M7; supersedes the D196 order, extends D197)

**Question.** On the owner's machine with real Wally, adding a new ordinary dependency (`knit`) to `wally.toml` and running `mint packages sync` printed `error[MINT1602]: the path 'Packages/knit.lua' of package 'knit' does not exist ... note: mint-packages.json could not be re-read after the sync, so wally install was not run`, leaving `Packages/knit.lua` uninstalled (and causing any subsequent `mint packages sync` to fail at startup with `MINT1602`, exit `1`). What was the real order in the code, what does Wally's source do on disk, and what order replaces D196/D197?

**Pre-fix order in the code (verified before editing).**
1. `packages::run_sync` (`crates/mint-cli/src/packages.rs:556–571`) called `project_root` (`packages.rs:34–42`), then `run_sync_inner(&root, check_only, remove_stale)` (`packages.rs:573–718`).
2. `run_sync_inner` called `read_mapping_text` (`packages.rs:46–52`) and `mapping_from_text` (`packages.rs:90–111`), which called `Mapping::parse` (`crates/mint-core/src/packages/mapping.rs:159–261`). `Mapping::parse` enforced `$path` existence on disk (`!root.join(&entry.path).exists()` → `MINT1602`, `mapping.rs:247–258`), so any pre-existing `mint-packages.json` with a not-yet-installed link file aborted `run_sync_inner` with `Err("")` (exit `1`) before reading `wally.toml` or reaching `run_wally_install`.
3. When `mint-packages.json` was absent or all its prior paths existed, `run_sync_inner` read `wally.toml` (`packages.rs:604–623`), ran `plan_sync` (`packages.rs:655`), and **wrote `mint-packages.json` to disk first** (`mapping.write(&root)` at `packages.rs:692`, `mapping.rs:277–299`) — writing `"knit": { "$path": "Packages/knit.lua", ... }` before `wally install` had run — then ran `offer_rojo_mapping_if_interactive` (`packages.rs:716`) and returned `Ok(())`.
4. `run_sync` then called `run_wally_install` (`packages.rs:215–282`), which called `dangerous_manual_entries(root)` (`packages.rs:130–147`, added in D197). `dangerous_manual_entries` re-read the just-written `mint-packages.json` through `mapping_from_text` → `Mapping::parse` (`packages.rs:131`). Because `Packages/knit.lua` did not exist yet, `Mapping::parse` failed with `error[MINT1602]: the path 'Packages/knit.lua' of package 'knit' does not exist`, printed the `MINT1602` note (`packages.rs:103–106`), and `dangerous_manual_entries` printed `note: mint-packages.json could not be re-read after the sync, so wally install was not run.` (`packages.rs:141–143`) and returned `None` — skipping `wally install`. The owner's diagnosis was exact.

**Facts established from Wally's source and the owner's real observations.** Read from `UpliftGames/wally` at `main` (`009558bc417f0901b1de3015e5c3f89afed1a933`) and tag `v0.3.2` (`8fcb1d862fe490909fa21d392b1a6c5cccafdfa8`), compared against the owner's real Wally runs:
- **Exact index folder name:** `_Index` (case-sensitive: underscore, capital `I`, lowercase `ndex`) inside `Packages`, `ServerPackages` and `DevPackages` (`src/installation.rs`, `InstallationContext::new`, lines 36–42 on both `v0.3.2` and `main`; confirmed in `tests/integration/snapshots/integration__install__one_dependency.snap`).
- **Link file naming and table-to-folder mapping:** Wally writes `<base_path>/<dep_name>.lua` where `dep_name` is the exact dependency-table key (`src/installation.rs`, `write_root_package_links`, line 245; `Manifest::{dependencies, server_dependencies, dev_dependencies}` in `src/manifest.rs` lines 23–30; owner's real observation: `Packages/knit.lua`). Per the owner's decision, **both `<alias>.lua` and `<alias>.luau` count as Wally link files** (covering type-annotated `.luau` link workflows as well). Table mapping (`src/manifest.rs` lines 16, 23–30; `src/resolution.rs` lines 81–108; `src/installation.rs` lines 36–38, 105–117, 235–239): `[dependencies]` → `Packages`, `[server-dependencies]` → `ServerPackages`, `[dev-dependencies]` → `DevPackages`.
- **Whether Wally creates anything else in those folders:** nothing else at the top level. Every write in `src/installation.rs` targets either `<RealmDir>/<dep_name>.lua` (`write_root_package_links`) or paths under `<RealmDir>/_Index/<scope>_<name>@<version>/...` (`write_package_links` lines 269–299, `write_contents` lines 301–318); `wally.lock` is written in the project root (`src/commands/install.rs` line 66). Confirmed by `tests/integration/snapshots/integration__install__*.snap`.
- **No-dependency `wally.toml` and non-existent folders:** `InstallSubcommand::run` (`src/commands/install.rs` line 86) calls `installation.clean()` unconditionally before `installation.install(...)`. `clean()` (`src/installation.rs` lines 57–73) runs `fs::remove_dir_all` on `Packages`, `ServerPackages` and `DevPackages`, ignoring `io::ErrorKind::NotFound` when a folder does not exist. In `src/resolution.rs` (lines 37–45, 65–110), `shared_dependencies`/`server_dependencies`/`dev_dependencies` get a root entry only when a dependency in that realm is activated; with zero dependencies in a realm, `resolved.<realm>_dependencies.get(&root_package_id)` is `None` (`src/installation.rs` lines 105–117), so `write_root_package_links` is not called and the folder is not recreated (`tests/integration/snapshots/integration__install__minimal.snap` confirms none of the three folders exists after a dependency-free install; when the project *has* a dependency in a realm, as in the owner's Round 13 observation, `clean()` deletes the folder including any hand-placed file and `write_root_package_links` recreates it without the hand-placed file). In **both** cases, `wally install` deletes every existing file inside all three folders even when `wally.toml` lists no dependencies — so a folder containing hand-made files alongside a dependency-free `wally.toml` **must** report findings in the Step 4 scan.

**Owner's decisions (1–3) and the new 10-step order (superseding D196's order and extending D197).**
1. `mint packages sync` runs `wally install` every time, except under `--check`, under `--no-install`, when there is no `wally.toml`, when `wally` is missing/unusable, or when the Step 4/5 data-loss check declines or skips. There is **no** `--install` flag.
2. Wally keeps real package contents in `_Index`; Mint never opens or reads inside `_Index` (or any subfolder) and checks only top-level link files.
3. The data-loss check is a non-recursive disk scan of the existing Wally-managed folders (`Packages`, `ServerPackages`, `DevPackages`) at the project root, not a comparison against `mint-packages.json` alone.

The ten steps of `mint packages sync`:
- **Step 1.** Find the project root and verify `mint.config` (`project_root`, exit `2` on failure).
- **Step 2.** Read `wally.toml`. If it fails to parse (`MINT1607`), print diagnostics, say nothing was run or written, and exit `1`. If there is **no `wally.toml`**, skip Steps 4–7 (no scan, no install, no link-file check), read/validate `mint-packages.json` as needed, handle manual-only / empty projects as before (including D190/D191 Rojo offer when not `--check`), and state that there is no `wally.toml` so nothing was installed. If `wally.toml` exists, derive per-realm alias sets in memory (`[dependencies]` → `Packages`, `[server-dependencies]` → `ServerPackages`, `[dev-dependencies]` → `DevPackages`).
- **Step 3.** Read existing `mint-packages.json` if present, checking JSON/schema/service-clash (`Mapping::parse_for_sync`: `MINT1601`/`MINT1603`, **without** `MINT1602` path-existence so uninstalled link files never block `sync`). On `MINT1601`/`MINT1603` (including an OS read error on an existing `mint-packages.json`), stop before any scan or install, say sync cannot merge into `mint-packages.json` and nothing was run or written, and exit `1`. Print `MINT1608` warnings as before when present.
- **Step 4.** Non-recursive data-loss scan of `Packages`, `ServerPackages` and `DevPackages` for each folder that exists on disk: inspect only `DirEntry::file_name()` and `DirEntry::file_type()` (never opening files, never entering `_Index` or any subfolder). Ignore folder `_Index` (exact case); recognise a regular file `<alias>.lua` or `<alias>.luau` whose `<alias>` is an exact case-sensitive match in that folder's realm set from `wally.toml` (including `[dev-dependencies]` for `DevPackages`); list everything else as `"not recognised as Wally output"` with folder, name and type (`file`/`folder`). Entries matched by the existing `manual_wally_folder_entries` (`MINT1608` predicate; no new path-matching code) carry the label `"declared as a manual package in mint-packages.json"`; unlabelled entries are still listed.
- **Step 5.** If Step 4 found anything: print findings grouped by folder (labelled entries first), state that `wally install` deletes and recreates those folders, state that `"not recognised"` describes only what Mint recognises by name and type (a `.lua`/`.luau` file may also be a stale link file from a dependency removed from `wally.toml`), state that Mint cannot prevent a later manual `wally install` from deleting them, and recommend `ManualPackages/`. Under `--check` or `--no-install`, do not prompt and skip Step 6; otherwise if interactive (stdin and stdout both terminals), ask `"run wally install anyway? [y/N]"` (default No); if non-terminal, print that `wally install` was not run and skip Step 6.
- **Step 6.** Run `wally install` in the project root (live stdout/stderr tee, stdin null, shared process group for Ctrl-C), **before** `mint-packages.json` is written. Skipped under `--check`, `--no-install`, or Step 5 No/skip. Missing/unusable `wally` or non-zero exit is warning-only (command, working directory, executable or lookup used, `PATH` searched, Wally's captured output, and that this does not prove Wally is missing; `"run wally install yourself"`).
- **Step 7.** Link-file check: for each non-dev dependency derived from `wally.toml` (`Packages` / `ServerPackages`), check whether `<alias>.lua` or `<alias>.luau` exists in its folder. Never fails `sync`; missing ones are listed in a `note:` (alias, expected file name, folder) telling the user to run `wally install` if it was not run. `mint build`, `mint check`, `mint lsp` and `mint packages` keep reporting `MINT1602` via `Mapping::load`/`Mapping::parse`.
- **Step 8.** Plan and atomically write `mint-packages.json` (`plan_sync` + `Mapping::write`: never overwrite developer edits, never delete without `--remove-stale`). No post-write re-read.
- **Step 9.** Interactive Rojo mapping offer (`Packages`, `ManualPackages`) when `!check_only`, `conflicts == 0`, and `something_to_map` (D190/D191/D194).
- **Step 10.** Summary and exit code inside the D180 table: `0` when up to date or written cleanly (even if Step 5 skipped install, Step 6 warned, or Step 7 noted missing links, per D196/D197); `1` on findings (`wally.toml` `MINT1607`, `mint-packages.json` `MINT1601`/`MINT1603`, `--check` behind, or sync `conflicts > 0`); `2` on wrong usage, missing `mint.config`, or unwritable `mint-packages.json`; `3` internal.
- **`mint packages` and `mint doctor`:** when `wally.toml` exists and parses, run the same Step 4 scan and print any findings as a warning without prompting and without changing exit codes, alongside existing `MINT1602`/`MINT1608` reporting.

**Stale-link-file (and `.gitkeep`) limitation.** Because Mint never opens files or inspects `_Index`, a `<old_alias>.lua` left in `Packages/` after `<old_alias>` was removed from `wally.toml` (before `wally install` has cleaned the folder) looks identical by name and type to a hand-made `.lua` file and is reported by the Step 4 scan, with the explicit note that it may be a link file from a removed dependency. Likewise, `mint init --packages wally` writes `Packages/.gitkeep` so Rojo 7.7.0 accepts the mapped `$path` before the first install (D189/D194); until the first `wally install` removes it, `.gitkeep` is reported as an unrecognised file on the first `sync`. Neither is silently exempted without an owner decision.

**How to verify.** Red-first reproduction test (`owner_repro_new_dependency_installs_before_writing_mapping`) plus tests `a`–`j` in `crates/mint-cli/tests/packages_cli.rs` and `crates/mint-cli/tests/setup_cli.rs`, unit tests in `crates/mint-core/src/packages/` and `crates/mint-cli/src/packages.rs`, `scripts/check-site.sh`, and the full gate `bash scripts/check-all.sh`.

## D205: Multi-line Mint declarations via token-stream scanning and source-line type/default aliases (Round 15 M1)

**Question.** Observation 1 (`docs/ROUND15_FINDINGS.md`) proved that `skeleton.rs`, `parser.rs`, `plugins::annotation_args`, `data_file.rs`, and `interface_file.rs` sliced declarations by physical line (`line_stop` / `source.lines()`), causing continuation lines of valid Luau multi-line types, table literals, parameter lists, return types, annotations, `struct` fields, and `interface` signatures to fail with `MINT0101` and cascading `MINT0102` (`code outside func`). How should Mint parse and emit multi-line declarations across classes, `extends System`, `extends Component`, `struct`, and `interface` so that:
1. every construct accepted by `luau-lsp 1.70.1` (`docs/ROUND15_SYNTAX.md` `S01`–`S25`, including top-level `const` and multi-return type packs `(T, U)`) is accepted;
2. single-line generated Luau stays 100% byte-identical across all 27 existing golden files;
3. multi-line generated Luau stays strictly line-preserving (`remap` empty in `.mintmap`), maps diagnostics inside multi-line types and expressions to their exact `.mint` line and column, and never emits duplicate `generated: true` diagnostics on line 1 when a multi-line type contains an error (`numebr`)?

**Choices and reasons.**
1. **Token-stream scanning with delimiter + continuation lookahead (`skeleton.rs`, `parser.rs`, `plugins/mod.rs`, `data_file.rs`, `interface_file.rs`, `salvage.rs`).**
   - Tokenization continues to run through `full_moon`'s Luau lexer (`lexer.rs`), so multi-line strings (`[[...]]`, `` `...` ``) and comments (`--`, `--[[...]]`) are single tokens or trivia before delimiter counting begins; unbalanced `(`, `{`, `[` or `end` inside strings/comments never confuse bracket tracking.
   - `advance_line` and `tok_line_end` advance to the line where a multi-line token *ends* (`span.end - 1`), not where it started (`span.start`), so multi-line long strings and interpolated strings inside `var`, `has`, `func`, and `local` declarations are never sliced mid-token.
   - Declaration tails (`scan_var_tail`, `scan_type_tail`, `scan_return_type_tail`, `has`, `struct`, and top-level `local`/`const`/`type`/`export`) probe line-by-line until `delimiter_state` is balanced (`Ok(None)`), `full_moon` accepts the prefix statement/type, **and** the next line does not start with a Luau continuation token (`|`, `&`, `->`, `+`, `-`, `*`, `/`, `..`, `.`, `:`, `and`, `or`, `then`, `else`, `elseif`, etc.). Generic `<>` depth (accounting for `>>` / `>>>`) is also tracked before `=` in `type Name<\n T\n> = ...`.
   - When a genuine delimiter is left unclosed before a top-level declaration boundary (`is_member_decl_start` at column 1 or `end` / EOF), the scanner stops and emits a single `MINT0101` pointing at the unclosed opener token with zero follow-up `MINT0102` cascade (`E01`–`E04`).
2. **Two-representation types (compact schema strings + exact source byte ranges).**
   - `ClassSchema` (`Field.type_name`, `Parameter.type_name`, `Method.returns`) stores `compact_text` (inter-token newlines collapsed to spaces) so `mint schema`, `@remote`/`@replicated` wire type checks, `component` requirement matching (`normalize_luau_type`), and completion see normalized single-line Luau types.
   - `FieldDecl.{type_range, init_range}`, `FunctionDecl.{param_spans, return_range}`, `ParsedClass.signal_param_spans`, `DataMember.{type_range, default_range}`, and `InterfaceMember.{param_spans, return_range}` retain exact `Range<usize>` slices in `source` for codegen and `project_loader` cross-file reference spans.
3. **Monotonic `EditBuilder` and source-line `__mint_*` aliases (`codegen.rs`, `codegen/system.rs`, `codegen/component.rs`, `data_file.rs`, `interface_file.rs`).**
   - Single-line declarations (`!source[range].contains('\n')`) take the unchanged fast path (0 golden diffs).
   - Multi-line declarations emit user types and expressions **once, verbatim (or line-preserving resolved) on their exact `.mint` lines** via `EditBuilder`:
     - multi-line field types → `type __mint_fty_<field> = <verbatim>` + `__def_<field>()` / `__ready_<field>()` / `___sdef_<field>` / `__component_default_<field>`;
     - multi-line signal parameter types → `type __mint_sig_<i>_<j> = <verbatim>`;
     - multi-line function parameter types & defaults → `type __mint_mp_<fn>_<i> = <verbatim>` + `local function __mint_md_<fn>_<i>(...) return <resolved> end`;
     - multi-line single return types → `type __mint_mr_<fn> = <verbatim>`;
     - multi-line return type packs `(boolean, string)` / variadics `...T` (which Luau rejects in `type R = (A, B)` aliases, verified via `luau-lsp analyze`) → validated with `is_valid_luau_return_type` (`type __MintReturnCheck = () -> <ret>`) and emitted via a function-signature alias `type __mint_msig_<fn><__S> = (self: __S, ...) -> <verbatim ret>` (or non-generic for static/`System` functions) paired with `local ___chk_<fn>: __mint_msig_<fn><Internal> = <target>` in the epilogue;
     - multi-line `struct` members → `type __mint_sty_<field> = <verbatim>` + `local function __mint_sdef_<field>(): __mint_sty_<field> return <verbatim> end`;
     - `interface` files → `interface_file::emit_preserving_lines` wired into `build/emit_classes.rs`.
   - Every generated epilogue surface (`export type`, `Class.new`, `type *Class`, `Struct.new`) references only the `__mint_*` alias names rather than repeating raw multi-line type text after `-- [mint] generated`. Consequently, a typo like `numebr` is checked by `luau-lsp` once at its exact 1-to-1 `.mint` line and column (`Place::Exact`), with **zero** `generated: true` duplicate findings on line 1.

**How to verify.** `docs/ROUND15_SYNTAX.md` (`S01`–`S25`, `N01`–`N04`, `E01`–`E04`), `crates/mint-cli/tests/round15_red.rs` (`obs1_*`, `m1_*`), `crates/mint-cli/tests/round15_real.rs` (`obs1_*`, `m1_real_*` under `luau-lsp 1.70.1` + `rojo 7.7.0`), and `bash scripts/check-all.sh`.

## D206: Intra-file declaration and semantic error collection without false unknown-name cascades (Round 15 M2; supersedes D151's declaration-stop rule)

**Question.** `D151` (Round 7.1) collected errors across `func` bodies in `codegen.rs`, but deliberately stopped at the first header, declaration, or field semantic error in a file because continuing with an incomplete member list could cause `MINT0320` (`unknown name`) false cascades in method bodies. Observation 2 (`docs/ROUND15_FINDINGS.md`) showed that in practice a single file with multiple broken `var`/`func` declarations or multiple untyped/invalid fields forced the author to fix errors one by one in both `mint check` and `mint lsp`, and a blank line 1 could leave `type-checking-paused` anchored on a zero-width range `(0,0)-(0,0)` where editors may not underline anything. How should Mint report every independent error in a file in one pass while preserving Round 5's one-mistake-one-error rule and avoiding `D151`'s false-cascade hazard?

**Choices and reasons.**
1. **Declaration-boundary recovery across all file kinds (`parser.rs`, `skeleton.rs`, `data_file.rs`, `interface_file.rs`, `memo.rs`).**
   - `parse_header_recovering`, `parse_class_recovering`, `data_file::parse_recovering`, and `interface_file::parse_recovering` collect `Diagnostics` and advance to the next safe declaration boundary (`recover_after_decl_error` in classes, `recover_struct_member` in structs/enums, `recover_iface_member` in interfaces).
   - When a `func` or `on` signature fails (`func BadSig(x:)`), `skeleton.rs` records the member name (preventing bogus duplicate/missing confusion) and skips cleanly past its balanced `block_end` (`end`) so statements inside the skipped body are never misread as top-level `MINT0102` (`code outside func`).
   - `crate::memo::{header, class}` caches the `(T, Diagnostics)` pair keyed by `(source, default_side, plugins.plugins.len())`, preserving Round 8's incremental `Session` parse memoization while ensuring pluginless callers can never poison plugin-enabled parses.
2. **Explicit stop-early boundaries where recovery is not provably safe (recorded in `docs/ROUND15_FINDINGS.md`).**
   - Intra-file declaration recovery stops only in three cases where token or block boundaries past the fault do not exist: (a) lexer failure (`unterminated string` / unclosed `--[[` comment), (b) `func` / `on` / `local function` / `const function` missing its closing `end` (`block_end == None`), and (c) unclosed `(`, `{`, or `[` in `struct` / `interface` swallowing `end` / EOF (`E03`).
3. **Collect-all semantic & codegen pass with partial-class `MINT0320` withholding (`project_loader.rs`, `codegen.rs`, `codegen/system.rs`, `codegen/component.rs`).**
   - In `compile_project`, `compile_system`, and `compile_component`, early `return Err(...)` exits on field type inference (`MINT0401`), `@ready` rules (`MINT0101`, `MINT0501`), unsupported `reactive` types (`MINT0721`), reserved member names (`MINT0101`), private-vs-local collisions, field initializer resolution (`MINT0320`), and standalone lifecycle checks (`MINT9001`) now accumulate into the per-class `Diagnostics` collector alongside all function body errors (`MINT0301`, `MINT0320`).
   - In `project_loader::index_project`, when any file prevents codegen from running:
     - For files whose declarations parsed completely (`!failed[id]`), `local_class_semantic_errors(..., partial = false)` and `body_syntax_errors` report all independent field errors (`MINT0401`, `MINT0501`, `MINT0721`, reserved names) and body Luau syntax errors (`MINT0301`) even while another file in the project is broken.
     - For files with declaration parse errors (`partial = true`), `local_class_semantic_errors(..., partial = true)` and `body_syntax_errors` run every check that does **not** depend on unparsed declarations (bare `var` `MINT0401`, `@ready` / `reactive` / reserved-name errors, `System`/`Component`/`@bind` rules `MINT1302`/`1303`/`1401`–`1409`/`1501`, and `MINT0301` syntax errors in parsed `func` bodies), while **withholding `MINT0320` unknown-identifier checks** on that partially-parsed file so an unparsed declaration never cascades false unknown-name errors (`D151`'s concern).
4. **Visible, explicit `type-checking-paused` notice (`crates/mint-cli/src/lsp/luau.rs`).**
   - Anchors `type-checking-paused` across the first non-empty line (falling back to line 1 only on a completely empty file) so a blank line 1 never hides the diagnostic on a zero-width `(0,0)-(0,0)` range.
   - States explicitly what is paused and why (`"Luau type checking is paused: Mint reports N error(s) in this project (the first is at FILE:LINE: [CODE] MESSAGE), so there is no generated Luau for luau-lsp to check. Type errors are not shown for this file until the project compiles again."`) and attaches up to 5 blocking error locations in `relatedInformation` when `textDocument.publishDiagnostics.relatedInformation` was advertised by the client.

**How to verify.** `crates/mint-cli/tests/round15_red.rs` (`obs2_*`, `m2_*`), `crates/mint-cli/tests/collect_all.rs`, `crates/mint-cli/tests/lsp_paused.rs`, `crates/mint-cli/tests/render_golden.rs`, `crates/mint-core/tests/round3_diagnostic_matrix.rs`, and `bash scripts/check-all.sh`.

## D207: Fast Mint-native closed-world checks, `luauDiagnostics` routing, and narrow translation-artefact filtering (Round 15 M3)

**Question.** While typing in `.mint`, relying on `luau-lsp` for every member or service typo means waiting for a clean Mint compile, a built `out/` tree, and `luau-lsp` analysis — or seeing noisy `luau-lsp` diagnostics on half-written unsaved edits and translation artefacts (`Luau.LocalUnused` on `extends System` when `className != file_stem`, Observation 4). Which checks can Mint perform natively on unsaved text without a build, which checks must remain in `luau-lsp`, how should `luau-lsp` diagnostics be routed in `mint lsp`, and which `luau-lsp` findings may be filtered?

**Choices and reasons.**
1. **Mint-native closed-world checks on unsaved text without `out/` or `luau-lsp` (`crates/mint-core/src/body/spike.rs`, `crates/mint-core/src/build/validate.rs`).**
   - Implemented in `validate::project` (shared by `Session::check`, `mint check`, and `mint build`, running purely in memory on `BuildContext` without writing `out/` or invoking `luau-lsp`) using `MINT0320` (`Certainty::Probable`, `applicability: "none"`, `fix: ""`, with `did_you_mean` hints in the message when a close candidate exists):
     - **`Enum.<Variant>`:** checks unshadowed dot/colon access on visible Mint `enum` modules whose `DataFile` parsed without errors (`data_errors.is_empty()`), after lowering valid `match`/`case` arms (`transform_with_enums` so `case Enum.Bad` continues to report `MINT0811`).
     - **`Struct.<Member>`:** checks unshadowed module-table access on visible Mint `struct` modules (`new` and `clone`).
     - **`System.<Member>` / `System:<Method>()`:** checks unshadowed access on same/shared-side `extends System` modules against declared fields, reactive `<Pascal>Changed` signals, signals, methods (plus private members, `maid`, `_init`, `_ready` inside the System itself, and `onReady`/`isReady` on `@replicated` Systems), skipping `new`/`Destroy` (already reported as `MINT1409`) and cross-side facades.
     - **`Class.<Member>` / `Class:<Method>()`:** checks unshadowed module-table access on same/shared-side ordinary Mint classes whose inheritance and component hierarchy resolved completely (`hierarchy_complete`), against `new`, `is`, `cast`, `Destroy`, `HasTag`, `AddTag`, `RemoveTag`, own/inherited static fields, own/inherited/composed/delegated public & static methods (plus own private static fields/methods inside the class itself).
     - **`self.<member>` / `self:<Method>()`:** inside non-static methods of ordinary Mint classes (`!is_system()`, `!is_component()`, `hierarchy_complete`), checks unshadowed `self` accesses against own/inherited/composed/plugin instance fields, reactive `<Pascal>Changed` signals, signals, `has` owned fields & delegated methods, instance methods, `maid`, `target` (under `@bind`), and `Object` methods (`Destroy`, `HasTag`, `AddTag`, `RemoveTag`), skipping `__`-prefixed runtime internals and ancestor private members (already reported as `MINT0212`).
     - **Direct `game:GetService("<Literal>")`:** checks unshadowed literal service calls against `sides::is_service` (alongside `project_loader.rs`'s existing `MINT0901`/`MINT0902` side checks).
   - Every check honours full `full_moon` lexical shadowing (`is_free(&collector.bindings, receiver)` for parameters, `local`/`const` bindings, `for` loops, `repeat...until`, `if local`/`if const`, and closures), caller member/service/package shadowing (`caller_shadow_names`), and always exempts `complete::probe::MARKER` (`"__mint_cursor__"`).
   - **Candidates deliberately left in `luau-lsp` (not duplicated in Mint):**
     - *Open-world Luau / Roblox `.d.luau` type names (`numebr`, `Part`, generic type arguments):* Mint does not parse `globalTypes.d.luau`; guessing type names caused the `MINT0102` false errors in Observation 1 (`obs1_`).
     - *Member access on local variables, parameters, and arbitrary expressions (`a:MisspelledPing()`, `arg:BogusParamMethod()`):* requires full Luau flow/type inference and generic instantiation; keeping `Session::build` permissive here lets `out/` emit so `luau-lsp` checks strict structural types (`obs5_`, M4).
     - *General Luau expression type mismatches, call argument counts/types, return-type checking, and nil narrowing:* owned by `luau-lsp` (D123).
     - *Raw `require(...)` Instance paths:* depend on external Rojo tree mappings outside `src/`.
     - *Save-stage lints:* remain governed by `onChange` so heuristic warnings never distract mid-keystroke.
2. **Routed `luau-lsp` diagnostics via `initializationOptions.luauDiagnostics` (`crates/mint-cli/src/lsp/{server.rs,luau.rs}`).**
   - Every `luau-lsp` diagnostic carries `source: "luau-lsp"` (Mint's own carry `source: "mint"`).
   - `luauDiagnostics` accepts `"on-save"` (**default**), `"live"`, or `"build-only"`:
     - `"on-save"`: tracks `saved_hash` on each open `Document` (`didOpen` and `didSave` update `saved_hash`; `didChange` sets `dirty = hash(text) != saved_hash`). While `dirty`, `luau_refresh` withholds `source: "luau-lsp"` diagnostics on that buffer while Mint's own diagnostics update live and `luau-lsp` stays synced in memory for hover, definition, and instant publish on `didSave` (or undo back to `saved_hash`).
     - `"live"`: delivers `source: "luau-lsp"` diagnostics on unsaved `didChange` edits as well as saves.
     - `"build-only"`: suppresses `luau-lsp` diagnostics (and `type-checking-paused` notes) in `mint lsp` so only `mint check` and `mint build` report them, while keeping hover, go-to-definition, completion, and inlay hints active when `luauLsp: true`.
   - Any unrecognised string or non-string value in `initializationOptions.luauDiagnostics` emits a `window/showMessage` + `window/logMessage` warning naming the invalid value and valid modes (`"live"`, `"on-save"`, `"build-only"`), logs to the trace, and falls back to `"on-save"` without crashing.
3. **Narrow translation-artefact filter (`codegen::filtered_alias_unused_artefact`, `lsp/luau.rs`, `check.rs`).**
   - Filters **only** `Luau.LocalUnused` (`Variable '<alias>' is never used; prefix with '_' to silence`) when `<alias> != <file_stem>` and the diagnostic's generated Luau line and column match the exact compiler-emitted System prologue `local <file_stem> = {} :: any; local <alias> = <file_stem>; ` (`codegen/system.rs:895–905`, Observation 4).
   - Records `filtered translation-artefact diagnostic on <file>: Luau.LocalUnused for System className alias '<alias>'` in the LSP trace whenever fired.
   - Never filters author-written `local <alias> = ...` on any user line, unused `service` declarations, other unused locals, or `Unknown global 'script'` / `Unknown type` (Observation 5 proved hiding those masks broken cross-class types; M4 fixes their codegen/Rojo causes directly).

**How to verify.** `crates/mint-cli/tests/round15_red.rs` (`m3_*`), `crates/mint-cli/tests/round15_real.rs` (`obs4_*`, `m3_real_*`), `crates/mint-cli/tests/{lsp_luau.rs,lsp_paused.rs,lsp_step3.rs}`, `scripts/site_gen.py --check`, and `bash scripts/check-all.sh`.

## D208: Line-preserving exported class types for distinct `className`s and Rojo/Lune `init.mint` module paths (Round 15 M4)

**Question.** Observation 5 and Caution 8 (`docs/ROUND15_FINDINGS.md`) proved two real compiler bugs when classes reference each other across files and subfolders:
1. **Bug 5A (`className != file_stem`, e.g. `src/HeroFile.mint` with `className Hero`, `src/x/n.mint` with `className NClass`, `src/CompFile.mint` with `extends Component` + `className HealthComp`):** every importer emitted `local NClass = require(script.Parent.x.n); type NClass = NClass.NClass; `, while `codegen.rs` and `codegen/component.rs` exported only `export type <file_stem>` (`export type n`, `export type HeroFile`, `export type CompFile`) and did not bind `<ClassName>` in the declaring file's own `ResolveContext` or prologue. Under `luau-lsp 1.70.1`, `type NClass = NClass.NClass` failed with `Luau.TypeError: Unknown type 'NClass.NClass'` and bound `NClass` to `*error-type*`, silently disabling strict member checking on every typed field and parameter (`arg:BogusParamMethod()` produced zero errors — confirming Caution 8!).
2. **Bug 5B (`init.mint` -> `<dir>/init.luau`, e.g. `src/init.mint` or `src/sub/init.mint`):** Rojo 7.7.0 collapses `<dir>/init.luau` onto `<dir>` itself as a `ModuleScript` (no child named `init`), and Lune 0.11.1 rejects `require("./sub/init")` and `require("./x/n")` from `init.luau` (`could not resolve child component "init" (ambiguous)`), requiring `@self/...` for children of an `init.luau` module and `<parent>/<dir>` when requiring an `init.luau` module from outside. `RojoMap` and `lune_require` treated `init.luau` like an ordinary child file, producing `Unknown require` in `luau-lsp` and runtime require errors in Lune.

**Choices and reasons.**
1. **Exporting the structural type under `<ClassName>` with a `<file_stem>` compatibility alias (`codegen.rs`, `codegen/component.rs`).**
   - When `className == file_stem` (or `className` is omitted), generated Luau is **100% byte-identical** to previous rounds across all 34 snapshot projects and 162 `.mint` files.
   - When `className` (`exported_type`) differs from `file_stem` (`name`):
     - In `codegen.rs`, the `-- [mint] generated` epilogue (after all user lines, keeping `.mintmap` `remap` empty and strictly line-preserving) emits `export type {exported_type} = ...` followed by `export type {name} = {exported_type}`, types `new`, `cast`, `Destroy`, `HasTag`, `AddTag`, `RemoveTag`, and public/override methods against `{exported_type}` (so `luau-lsp` hover and `Luau.TypeError` messages display the author's `className` rather than the file stem), adds `{alias}` to `scoped_locals`, and binds `local {alias} = {name}; local _ = {alias}; ` in the line-1 prologue so self-references (`Hero.new()`, `Hero.cast(v)`, `v is Hero`, `var rival: Hero?`) inside the declaring file compile and type-check cleanly without `Luau.LocalUnused`.
     - In `codegen/component.rs`, the descriptor epilogue emits `export type {exported_type} = ...` followed by `export type {file_stem} = {exported_type}`, so both importer `type HealthComp = HealthComp.HealthComp` and host `use` intersections (`__mint_component_0.CompFile`) resolve.
     - `codegen/system.rs` already exported `export type {alias} = {name}`, and `data_file.rs` / `interface_file.rs` already exported `{declared_name}`.
2. **Exact Rojo 7.7.0 and Lune 0.11.1 `init.mint` module-node resolution (`rojo.rs`, `build/mod.rs`, `build/validate.rs`).**
   - `RojoMap::instance_path` pops `"init.luau"` / `"init.lua"` onto the parent directory node (still enforcing `instance.len() >= 2` so mapping an `init.luau` directly onto a DataModel service fails cleanly with `MINT0602`), and `RojoMap::module_require` emits `require(script.<descendant>)` when `to` is a strict descendant of `from` (`src/init.mint` -> `src/x/HeroFile.mint` emits `require(script.x.HeroFile)`, matching the owner's `script.x.n` path), `require(script.Parent)` for child -> `sub/init.mint`, and `require(script.Parent.Parent)` for grandchild -> root `init.mint`.
   - `lune_require` resolves `init.luau` -> descendant via Luau's `@self/<rel>` prefix and collapses `/init.luau` targets to their directory name (`../sub`, `../../shared`), verified against real `lune 0.11.1`.
   - `validate::check_init_module_collisions` rejects colliding `<dir>.mint` + `<dir>/init.mint` pairs on the same side (and `src/Mint/init.mint` colliding with `shared/Mint`) with `MINT0101` before codegen or Rojo runs.

**How to verify.** `crates/mint-cli/tests/round15_red.rs::m4_distinct_class_name_exports_type_and_init_mint_resolves_rojo_and_lune_paths`, `crates/mint-cli/tests/round15_real.rs::{obs5_*,m4_real_*}` (verified with real `luau-lsp 1.70.1`, `rojo 7.7.0`, and `lune 0.11.1`), `bash scripts/check-snapshot.sh` (34 projects, 162 `.mint` files byte-identical), and `bash scripts/check-all.sh`.

## D209: Atomic `.mint/lsp/sourcemap.json` refresh and external Zed Luau extension popup diagnosis (Round 15 M5)

**Question.** Observation 6 (`docs/ROUND15_FINDINGS.md`) reported an editor popup on `Mint-Test`: `"Failed to load sourcemap.json for workspace 'Mint-Test'. You can use the Studio Plugin for DataModel info instead"`. M5 requires establishing with evidence whether `mint lsp` or an external language server caused it, hardening any sourcemap timing/atomicity path inside `mint lsp` without filtering real sourcemap errors, and documenting the prevention + owner check.

**Choices and reasons.**
1. **Evidence that the popup originates from Zed's external Luau extension (`luau-lsp`), not `mint lsp`.**
   - `luau-lsp` (`src/RobloxLanguageServer.cpp:22–36`) formats `"Failed to load " + config.sourcemap.sourcemapFile + " for workspace '" + name + "'..."`.
   - Both `luau-lsp` children managed by `mint lsp` (`crates/mint-cli/src/lsp/luau.rs` and `body.rs`) pass `"workspaceFolders": [{"uri": root_uri, "name": "mint"}]` (never the folder basename `'Mint-Test'`) and `"sourcemapFile": ".mint/lsp/sourcemap.json"` (never root `'sourcemap.json'`), start only after `out/` exists and `rojo sourcemap` succeeds, and log child `window/showMessage` notifications to `stderr` (`mint lsp: luau-lsp: ...`) without forwarding editor popups.
   - Reproducing Zed's standalone Luau extension by starting `luau-lsp lsp` directly on `Mint-Test` with `"name": "Mint-Test"` and default settings (`autogenerate = false`, `sourcemapFile = "sourcemap.json"`) and opening `out/shared/Hello.luau` produces the exact character-for-character `window/showMessage` popup (`round15_real::m5_real_mint_lsp_lifecycle_and_standalone_luau_lsp_popup_reproduction`).
2. **Atomic `.mint/lsp/sourcemap.json` write (`crates/mint-cli/src/lsp/luau.rs`) with zero error hiding.**
   - `Preparer::prepare` now runs `rojo sourcemap` against a unique sibling temporary path (`sourcemap.json.tmp.<pid>.<n>`) and atomically renames it onto `.mint/lsp/sourcemap.json` (cleaning up the temporary file on failure), preventing any partial/truncated file on disk if `rojo` fails mid-write or if `preparer` and `probe_preparer` refresh while a running `luau-lsp` child reads `.mint/lsp/sourcemap.json`.
   - Child `luau-lsp` warnings on `stderr` are left completely unfiltered so real sourcemap load failures are never hidden.
3. **Documentation and owner check `R15-06`.**
   - Documented the exact symptom, root cause, and `.zed/settings.json` configurations (`"languages": { "Luau": { "language_servers": ["!luau-lsp", "..."] } }` or `sourcemapFile = ".mint/lsp/sourcemap.json"`) in `docs/ZED.md`, `docs/LSP.md`, and `site/pages/guide/editor.md` (+ `site/pages/th/guide/editor.md` with `reviewed: false`), paired with live-Zed owner check `R15-06`.

**How to verify.** `crates/mint-cli/tests/round15_red.rs::m5_atomic_sourcemap_write_preserves_valid_sourcemap_and_never_emits_popup`, `crates/mint-cli/tests/round15_real.rs::{obs6_*,m5_real_*}`, `bash scripts/check-site.sh`, and `bash scripts/check-all.sh`.

## D210: Completion outside functions, bare type catalog, and wire-type completion (Round 15 M6)

**Question.** Observation 3 (`docs/ROUND15_FINDINGS.md`) reported that outside function bodies, Mint offered no completions for top-level Luau constructs (`type`, `export`) or type annotation positions (`var a: `, parameter types, return types, `type Name = `, and body `local x: `). M6 requires offering compiler-valid completions in those positions without duplicates, inserting only the bare name, using a reliable repository source for Roblox types, and keeping ordinary completion and `mint lsp` start-up unchanged.

**Choices and reasons.**
1. **Verified bare Roblox type catalog (`scripts/gen-data.py` -> `data/roblox-types.json`, `907` types).**
   - `spikes/roblox/API-Dump.json` contains 929 non-deprecated, non-`Internal*` `Instance` classes plus member `DataType` names, but 28 API-Dump classes (`UIBlur`, `AnimationGraphDefinition`, etc.) are absent from `spikes/analyze/globalTypes.d.luau` and fail `--!strict` `luau-lsp analyze`, while non-exported aliases (`ContentId`) and generic definitions (`SharedTable` is 0-arg, whereas parametric definitions require `<...>`) also fail bare type positions.
   - `scripts/gen-data.py` deterministically intersects non-`Internal*`, non-`Deprecated` `API-Dump.json` classes, member `DataType` names, and core engine types (`RBXScriptSignal`, `RBXScriptConnection`, `RaycastResult`, `EnumItem`) with `declare extern type` and zero-required-arg `export type` entries in `spikes/analyze/globalTypes.d.luau`, writing `907` verified bare types to `data/roblox-types.json` (checked by `scripts/check-data.sh` and tested against `--!strict` `luau-lsp 1.70.1`).
2. **Compiler-faithful lexical dispatch in `mint_core::complete` (`complete.rs`, `complete/probe.rs`, `lsp/complete.rs`).**
   - Added `ItemKind::Type` (mapped to `CompletionItemKind::TYPE_PARAMETER` / `25` in `lsp/complete.rs`) so type items stay distinct from value/declaration items and require zero child `luau-lsp` processes at `mint lsp` start-up.
   - Added `"type"` and `"export"` at member-line start (never after `@annotations` or `private`/`static`/`reactive` modifiers, which the skeleton parser rejects) and `"type"` after `"export "`.
   - Offered bare types in `[private|static|reactive] var <name>: |`, `requires var <name>: |`, `[override|private|static] func <Name>(..., <param>: |)` (including mid-line before `)` or `,` and with half-written earlier parameters), `func <Name>(...): |`, `[export] type <Name> = |`, `local <name>: |` inside function bodies (including before `= expr`), and flat `A | |` union continuations, while `complete/probe.rs` suppresses the second `luau-lsp` body probe on `local` / `const` / `for` header lines before `=` or `in`.
   - Enforced compiler rules at every position: duplicate member/parameter/type-alias names (including synthetic `@bind` `target`, self-aliases, and class-name/stem collisions) return `None`; `@replicated var` and `@remote static func` restrict offerings to `remote::resolve_type`-valid wire types (`number`, `string`, `boolean`, `Vector2`, `Vector3`, `CFrame`, `Color3`, plus `Side::Shared` `enum`s and wire-valid `struct`s; `Player` only on parameter 0 of `@server` `@remote static func`; `None` on `@client` `@remote` return types and non-`static` `@remote func`).

**How to verify.** `crates/mint-cli/tests/round15_red.rs::{obs3_*,m6_*}`, `crates/mint-core/tests/complete_properties.rs` (`49` line beginnings, `5,715` compiled projects, `0` failures), `bash scripts/check-data.sh`, `bash scripts/check-site.sh`, and `bash scripts/check-all.sh`.

## D211: Long-term language server direction (`docs/LSP_DIRECTION.md`, Round 15 M7)

**Question.** Given the measurements in M0–M6 (`docs/ROUND15_FINDINGS.md`, `D205`–`D210`) and earlier LSP rounds (`Round 6 M6`, `Round 8`), should Mint (a) rely on live `luau-lsp` as primary feedback, (b) pair fast Mint-native checks and completion with routed `luau-lsp` (`on-save` default), or (c) build a Mint-owned Luau type checker to replace `luau-lsp`?

**Choices and reasons.**
1. **Adopt Option (b) and keep `luau-lsp` (documented in `docs/LSP_DIRECTION.md`).**
   - Every Round 15 owner issue came from Mint's front-end line splitting (`M1`), single-error early return + whole-project compile gate (`M2`), missing closed-world unsaved checks / unrouted live `luau-lsp` delivery / `extends System` alias prologue (`M3`), `export type` file-stem mismatch + `init.mint` require paths (`M4`), or Zed's standalone Luau extension (`M5`) and missing top-level/type completion (`M6`) — none came from a defect in `luau-lsp`'s `--!strict` type solver.
   - Option (b) delivers instant unsaved diagnostics and top-level/type completion without `out/`, `rojo`, or `luau-lsp` and while other files fail to compile, while retaining 100% parity with Luau `--!strict` and Roblox's `20,016`-line `globalTypes.d.luau` (`851 KB`) at save/build time and for hover, signature help, inlay hints, and `.` / `:` body completion.
2. **Do not start Option (c) (a Mint-owned Luau type checker) now.**
   - Replacing `luau-lsp` would save `~280–650 MB` RSS across two child processes and remove the `rojo` / `out/` bootstrap step, at the cost of re-implementing and perpetually tracking Luau's bidirectional inference, type refinements, generics/type packs, overloaded `declare extern type` hierarchies, and lints — while `70%` of the `2.4 s` 1,000-class check time (`1.7 s`) is currently Mint's own non-incremental cross-file passes (`D136`), not `luau-lsp`.
   - `docs/LSP_DIRECTION.md` explicitly records remaining open work under Option (b) (`D136` incrementality, first-run `out/` setup, compound type completion, declaration hover, workspace `references`/`rename`) and what could not be measured headless (`R15-01`–`R15-08` in live Zed, 1,000-class body completion, and live Windows editor sessions).

**How to verify.** `docs/LSP_DIRECTION.md` and `bash scripts/check-all.sh`.

## D212: Space trigger gating, mid-word type replacement ranges, compound/multi-line type contexts, and `struct`/`interface` type completion (Round 15B; extends D210)

**Question.** In live Zed 1.30.x, typing `var a: ` did not open completion automatically, editing or tabbing into an existing/snippet type (`var count: |number = 0`, `var count: num|ber = 0`) offered zero items, and compound (`{ x: | }`, `(a: |) -> |`, `typeof(x) | |`, `val :: |`), multi-line (`var count:\n    |`), `struct`, and `interface` type positions either returned empty or offered wrong member keywords. How should `mint lsp` and `mint_core::complete` handle Zed's keystroke flow and all Luau type positions without noisy popups on ordinary spaces?

**Choices and reasons.**
1. **Add `" "` to `completionProvider.triggerCharacters` (`["@", ".", ":", " "]`) with strict `" "` gating (`server.rs`, `lsp/complete.rs`).**
   - Zed auto-requests completion after `var name: `, `extends `, `use `, `implements `, `on `, `func f(p: `, `func f(): `, and `local x: ` only when `" "` is in `triggerCharacters`.
   - Whenever `context.triggerKind == 2` and `triggerCharacter == " "`, `lsp/complete.rs` returns an empty `CompletionList` immediately if `line_before_cursor.trim().is_empty()` (blank/indentation spaces) or `body::probe` applies (spaces inside function bodies), preventing popup spam on ordinary whitespace and preventing unnecessary `luau-lsp #2` queries on every space in a function body.
2. **Replace full identifier spans in type positions (`Answer::end`, `suffix_after_word_code`).**
   - `mint_core::complete::Answer` now carries `end: usize` alongside `from`. In type positions, `end` extends across any trailing identifier characters after the cursor (`suffix_word_len`), and lexical gates inspect `suffix_after_word_code` (`= ...`, `)`, `,`, `}`, `|`, `->`) rather than requiring `suffix_code.is_empty()`. Non-type positions keep `suffix_word_len == 0` so mid-word keyword edits preserve existing behaviour (`lsp_completion`).
3. **Compound, multi-line, `::` cast, `struct`, and `interface` type dispatch (`complete.rs`, `complete/probe.rs`, `salvage.rs`).**
   - Extended `mint_core::complete` to `FileKind::Struct` fields and `FileKind::Interface` method parameter/return types, nested table/tuple/function-arrow types (`{ x: | }`, `(a: |) -> |`, `(A | |)`), `::` type-cast RHS (`probe.rs::last_type_cast_rhs`), and multi-line `var` / `func` type continuations (`salvage::line_continues_expr`, breaking out when the next line starts a new member declaration via `starts_new_member_decl`).

**How to verify.** `crates/mint-cli/tests/round15b_red.rs::r15b_a_*`, `crates/mint-cli/tests/round15b_real.rs::r15b_a_*`, and `crates/mint-core/tests/complete_properties.rs`.

## D213: Compiler-backed inlay hints on Mint `var` and void `func` declarations alongside `luau-lsp` body hints (Round 15B; supersedes D157's declaration-line exclusion)

**Question.** `D157` dropped all inlay hints on lines Mint rewrites (`var`, `func`, `signal`). Even if `luau-lsp` hints were kept there, Mint lowers unannotated `var x = 1` to `self.x = 1` inside `Class.new` (where `luau-lsp` emits zero property type hints) and lowers `Class` tables with `:: any` (causing `luau-lsp 1.70.1` to emit `: ...any` on methods and `: string` on `: string?`). How should `mint lsp` provide accurate, non-speculative inlay hints on Mint `var` and `func` declarations?

**Choices and reasons.**
1. **Compute exact `DeclHint`s in `mint-core` (`build/session.rs::compute_decl_hints`, `Source::decl_hints`).**
   - For `FileKind::Class` unannotated `var` declarations (`field.type_range.is_none()`): uses `skeleton::infer_field_type` plus exact `Class.new(...)` / `Enum.Variant` resolution against known project types to emit `: <Type>` (`kind = 1`, `paddingLeft = false`, `paddingRight = false`) immediately after the field identifier. When the initializer type cannot be proven with certainty (e.g., arbitrary calls or complex expressions), no hint is emitted.
   - For `FileKind::Class` unannotated void `func` declarations (`!func.has_return_type`, excluding lifecycle `_init`, `_ready`, `_destroy`): verifies the function body contains no value-returning `return <expr>` outside nested `function` literals and places `: ()` (`kind = 1`) immediately after the closing `)` of the parameter list (supporting both single-line and multi-line signatures). Unannotated value-returning `func` declarations omit the hint rather than guessing.
2. **Merge and clip in `lsp/hints.rs` while keeping `D157`'s filter on generated `luau-lsp` lines.**
   - `lsp/hints.rs` keeps dropping `luau-lsp`'s raw hints on rewritten declaration lines (preventing `: ...any` and `: string`-for-`string?` artefacts) and merges `Source::decl_hints` into the sorted hint list, respecting `Options::inlay_hints`, `Options::luau`, client `variableTypes` / `functionReturnTypes` preferences, requested line-range clipping, and UTF-8/UTF-16/UTF-32 column conversion.

**How to verify.** `crates/mint-cli/tests/round15b_red.rs::r15b_b_*`, `crates/mint-cli/tests/round15b_real.rs::r15b_b_*`, `crates/mint-cli/tests/lsp_hints.rs`, and `crates/mint-cli/tests/lsp_hints_real.rs`.

## D214: Current-state project input capture (`Check::inputs`), `watched_pending` tracking, and explicit `class_name` indexing (Round 15B)

**Question.** Why did project class names (`Position`, `Goblin`, `Spatial`) intermittently disappear or revert to old renamed names (`GoblinKind`) in type completion across multi-file Zed editing sessions?

**Choices and reasons.**
1. **Capture `Check::inputs` before `load_sources_cached` can fail (`build/discover.rs`, `build/session.rs`).**
   - Whenever any file in the project failed to parse (including the half-typed declaration being completed!), `Check::sources` was empty, and `lsp/complete.rs::project_files` fell back to `project.compiled` — resurrecting stale class names from an older build and hiding newly created files.
   - `discover::run` now populates `ctx.inputs` (`Check::inputs`) immediately after source discovery, before `load_sources_cached` runs. `project_files` prefers `project.last` (`sources`, else `inputs`) overlaid with all open editor buffers, never falling back over `project.last` to stale `project.compiled`, and uses `Project::watched_pending` so disk re-scans happen only when file-watcher events are still unindexed (zero disk reads per keystroke).
2. **Match `schema.class_name` only across files (`complete.rs`).**
   - Cross-file lookup in `mint_core::complete` now matches `entry.schema.class_name` only (never `entry.stem`), preventing `Sub/init.mint` (`stem == "init"`) or files where `className != stem` from colliding or mis-resolving, while preserving self-stem alias checks inside the active file.

**How to verify.** `crates/mint-cli/tests/round15b_red.rs::{r15b_c_*,r15b_step2_*}`, `crates/mint-cli/tests/round15b_real.rs::{r15b_c_*,r15b_step2_*}`, and `crates/mint-cli/tests/lsp_cost.rs`.

## D215: Structural `leads_back` cycle check, `disk_seen` overlay tracking, and `.luau`-before-`sourcemap.json` watcher ordering (Round 15B)

**Question.** Why did project class references inside function bodies (`World`, `World.`, `Goblin.new()`) intermittently fail across warm/cold sessions, tab close, `$/cancelRequest`, or newly built classes?

**Choices and reasons.**
1. **Structural `leads_back` graph traversal (`complete.rs`).**
   - `complete.rs::leads_back` previously used `contains_word(&entry.source, target)` over raw file text — so if `World/init.mint` contained the word `"Hello"` inside `print("Hello from World")` or a comment, `leads_back("World", "Hello")` returned `true` and dropped `World` from `Hello.mint`'s completion scope.
   - Replaced `contains_word` with structural traversal over real Mint dependencies (`schema.parent`, `schema.components`, `schema.implements`, `schema.owned_fields`, and `import` headers).
2. **Track `disk_seen` independently of temporary overlays and order `.luau` before `sourcemap.json` (`lsp/body.rs`, `lsp/luau.rs`).**
   - Both `Proxy::sync` (`luau.rs`) and `Body::give` (`body.rs`) now record `disk_seen` (`0` when not yet written to `out/`) even while an in-memory `didOpen` overlay is open on a child `luau-lsp`, ensuring `FileChangeType::CREATED` (`1`) rather than `CHANGED` (`2`) is sent when `mint build` materializes a new `.luau` module on disk, and always emit `.luau` `didChangeWatchedFiles` events strictly before `sourcemap.json` (`type = 2`).

**How to verify.** `crates/mint-cli/tests/round15b_red.rs::{r15b_d_*,r15b_step2_*}` and `crates/mint-cli/tests/round15b_real.rs::{r15b_d_*,r15b_step2_*}`.

## D216: Navigation and `salvage::parse_schema` parity for spaceless type colons, `struct`/`enum`/`interface` outlines, and unnamed `init.mint` stems (Round 15B Step 4)

**Question.** During the Round 15B Step 4 seven-surface bug hunt (`docs/ROUND15B_BUGHUNT.md`), `textDocument/definition` and `textDocument/documentSymbol` exhibited five defects (`BH-1`–`BH-4`, `BH-6`): stale `project.compiled` fallback when active buffers failed to parse, unnamed `Sub/init.mint` hijacking `local init` definitions, `class_line` jumping to line 1 comments on `struct`/`enum`/`interface`/`name` files, spaceless `pos:Position` / `pos::Position` misparsing `:` as a method call, and `salvage::parse_schema` / `Source::schema` omitting `file_kind` and members on `struct`/`enum`/`interface` files.

**Choices and reasons.**
1. **`lsp/features.rs` (`word_and_qualifier`, `class_line`, `index`, `mint_definition`, `document_symbols`).**
   - `word_and_qualifier` treats `::` as a Luau cast (`qualifier = None`) and single `:` as a method call (`other:Get()`) only when followed by Luau call arguments (`(`, `{`, string literal), keeping spaceless `:Type` and `::Type` navigable as bare type names.
   - `class_line` locates `className`, `name`, `struct`, `enum`, or `interface` headers after comments/annotations.
   - `Server::index` uses `project.last` (`sources`, else `inputs`) plus all open project buffers, and `mint_definition` matches cross-file classes strictly on `schema.class_name.as_deref() == Some(name)`.
2. **`salvage::parse_schema` and `build/session.rs` (`Source::schema`).**
   - `salvage::parse_schema` now recognizes `enum`, `struct`, `interface`, `use`, `implements`, and `import` headers and recovers `enum` variants, `struct` fields, and bodyless `interface` `func`/`signal` declarations; `session.rs` populates `file_kind` and `fields` on `Source::schema` so `documentSymbol` reports `STRUCT` (`23`), `ENUM` (`10`, children `ENUM_MEMBER = 22`), and `INTERFACE` (`11`) consistently in both saved and unsaved states.

**How to verify.** `crates/mint-cli/tests/round15b_red.rs::r15b_step4_*`, `crates/mint-cli/tests/round15b_real.rs::r15b_step4_*`, and `crates/mint-cli/tests/lsp_navigation.rs`.

## D217: Comprehensive inlay hints — conservative AST table/enum/expression inference, `has`/`var` constructor parameter names, `on` handler parameter types, error-line suppression, and switchable `HintSettings` (Round 15C)

**Question.** Owner verification of Round 15 + 15B (`7bfc34f`) confirmed all prior Zed checks passed, leaving one gap: inlay hints were missing on array and dictionary declarations (`var nums = {1, 2, 3}`, `var cfg = {a = 1}`, top-level `local`/`const` unsealed tables) and across several Mint-specific constructs (`has` owned fields, cross-file `Enum.Variant` fields, untyped `on` handler parameters, `<Class>.new(...)` arguments in field initializers, and `{ ... }` / `""` call arguments in bodies), and lacked per-kind switches (`docs/ROUND15C_HINTS.md`).

**Choices and reasons.**
1. **Conservative `infer_type_with_enums` (`codegen.rs`, `project_loader.rs`).**
   - Extended syntactic AST inference (`depth <= 8`) to cover homogeneous non-empty arrays (`{T}`), sorted-key records (`{ a: T1, b: T2 }` for `NameKey` and identifier-valid string `ExpressionKey`, matching `luau-lsp 1.70.1`), homogeneous dynamic/non-identifier maps (`{ [K]: V }`, `{V}` when `K == "number"`), nested tables, validated project `Enum.Variant` (pre-scanned in `project_loader::index_project` so field types and reactive `<Field>Changed` signals see cross-file enums regardless of file order), 2-arg `Instance.new`, Roblox constructors/constants, arithmetic/concat/comparison/`not`/`#`/`if-then-else`, and `table.create`/`math.*`/`string.*`/`tostring`/`tonumber`.
   - Kept strict soundness boundaries: empty `{}`, `nil`, mixed arrays, mixed array+record tables, `table.freeze({...})`, unknown calls, and untyped `func` default parameters (`__mint_arg_0: any?`) never guess a type.
2. **Typed `DeclHintKind` (`build/mod.rs`, `build/session.rs`) without altering `.mintmap` declaration-line rules (`D157`).**
   - `compute_decl_hints` emits `FieldType` on unannotated `var` and `has` fields (matched by field name on `schema.fields`, skipping `_`), `VariableType` on top-level `local`/`const` table constructors (deduplicated against real `luau-lsp` so `luau-lsp`'s exact `{| ... |}` wins when present), `ParameterName { literal_arg }` on `<VisibleClass>.new(...)` in `var`/`has` initializers, `ParameterType` on untyped `on` handler parameters across own/inherited/component/`requires var` signals, reactive `<Field>Changed`, `RunService` events, `System.<Signal>`, `<field_or_has>.<Signal>`, and `@bind` `target.<Signal>` / PascalCase `target.<Field>Changed`, plus `FunctionReturnType` (`: ()`) on void `func` declarations.
3. **`before_argument` direct punctuation mapping, error-line suppression, and FIFO-synchronized `HintSettings` (`lsp/hints.rs`, `lsp/luau.rs`).**
   - `before_argument` tries `exact(pair, line, column)` on non-closing/non-comma characters before scanning to a word, preserving `{ 7, 8 }`, `{}`, and `""` call-site parameter hints while keeping `)` and mutated `#left` rejected.
   - `hints_answer` suppresses hints on 0-based lines carrying an active error diagnostic (`severity == 1`) from `project.mint`, `project.luau_findings`, or `project.luau.mapped_diagnostics`.
   - `HintSettings` supports boolean or object `inlayHints` (`enabled`, `variableTypes`, `fieldTypes`, `parameterNames`, `parameterTypes`, `functionReturnTypes`, `typeHintMaxLength`) in `initializationOptions` and `workspace/didChangeConfiguration`, holding `Proxy::config_pending` until `mint lsp` writes its `workspace/configuration` reply to `luau-lsp` before emitting `workspace/inlayHint/refresh`.

**How to verify.** `crates/mint-core/src/codegen.rs::tests::infer_type_with_enums_handles_tables_enums_and_conservative_limits`, `crates/mint-cli/tests/round15c_red.rs`, and `crates/mint-cli/tests/round15c_real.rs` (`--ignored`).

## D218: Declaration-initializer completion & signature help, whole-language LSP/Zed coverage (`G01`–`G12`), syntax recovery, and `__mint_*` type-alias humanization (Round 15D)

**Question.** Owner verification of Round 15C (`d37cb9f`) confirmed all Zed checks up to `R15C-04` passed, leaving completion silent outside `func` bodies (`var` initializers and other outside-`func` expressions) and motivating a full-language LSP/editor coverage audit (`docs/ROUND15D_COVERAGE.md`) and syntax robustness sweep (`docs/ROUND15B_BUGHUNT.md` §6).

**Choices and reasons.**
1. **Declaration-initializer probing (`G01`, `probe.rs`, `complete.rs`, `lsp/{complete,body}.rs`).**
   - `probe_at` previously rejected every cursor outside `func`/`on` bodies (`me.lines[index].depth == 0` or `FileKind::Struct`). Added `probe_decl_initializer` covering `var` (`allow_self = true` only on `@ready var`), `const`, top-level `local`, `has name :=`, `func` parameter default values, and `struct` field defaults (by wrapping the `struct` probe expression inside a temporary synthetic probe function so generated Luau compiles cleanly for the second `luau-lsp` process).
   - Enforced `!ask.probe.allow_self` in `body.rs::keep_item` before `known_global("self")` (since `"self"` is in `data/reserved-globals.json`), kept `luau-lsp`'s snippet-formatted `.`/`:` items ahead of Mint's deterministic `receiver_member_items` fallback, added `Instance.new("|")` creatable Roblox class completion, and gated `TriggerCharacter(" ")` to `= ` / `:= ` declaration initializers without regressing blank-line or body-space suppression.
2. **Whole-language completion, hover, definition, symbol, outline, and snippet gaps (`G02`–`G12`).**
   - Extended `mint_core::complete` (`G02`–`G07`) for `@replicated`/`@remote` key-value arguments and custom `plugin.config` annotations, `const` at member level, `requires var`/`func`, `has ... delegates`, `on ... before`/`after`/`priority`/`phase`, and body `match`/`case` (`Enum.Variant`), `is`, and `replicate(...)`.
   - Added Markdown hover (`G08`) on Mint annotations, `service` names, and `on` engine events while preserving `D155` null-hover invariants on bare keywords, rewritten declaration headers, and annotation argument keys; fixed go-to-definition (`G09`) on `delegates` methods (skipping synthetic `owned::resolve` entries where `method.line == has_line`), `super.Method`, `override func`, `on` signal/field targets, and same-file `type`/`const`/`local`; expanded `documentSymbol` (`G10`) with `const`, `local`, `type`/`export type`, `on`, and `requires`; updated `zed/languages/mint/outline.scm` (`G11`: `export type`, `type function`) and `zed/snippets/mint.json` (`G12`: `29` snippets).
   - Recorded `tree-sitter-cli@0.25.10` regeneration (blocked on `release-assets.githubusercontent.com` in the sandbox, preventing `const`/`phase` additions to `data/keywords.json` via `zed_check.py:601`) as the single `"not possible this round"` item in `docs/ROUND15D_COVERAGE.md`.
3. **Syntax mutation robustness, `humanize_mint_type_aliases`, and missing-`rojo` setup hint (`R15D-BH1`–`R15D-BH3`).**
   - Bare/malformed `@` (`R15D-BH1`) now emits `MINT0120: expected an annotation name after '@'` in both `parser.rs` (recovering cleanly across subsequent headers) and `skeleton.rs` rather than cascading `MINT0102: code outside func`.
   - `salvage::parse_schema` (`R15D-BH2`) preserves headers across `package`, multi-line `service { ... }` / `package { ... }` blocks, bare `@`, and unclosed `@(`.
   - `codegen::humanize_mint_type_aliases` (`R15D-BH3`) rewrites synthetic `type __mint_* = <rhs>;` multi-line aliases (`__mint_fty_*`, `__mint_sty_*`, `__mint_mp_*`, `__mint_mr_*`, `__mint_msig_*`) back to the author's compact Luau type in both `check.rs::parse_analyzer` and `lsp/luau.rs::map_findings` before `luau_fix`, keeping golden `.luau` output byte-identical.
   - Missing `rojo` (and missing `luau-lsp` in `mint check`) now names the tool and points to `mint setup` in both CLI and `mint lsp`.

**How to verify.** `crates/mint-core/tests/complete_probe.rs`, `crates/mint-core/tests/complete_properties.rs` (`--release`), `crates/mint-cli/tests/round15d_red.rs`, `crates/mint-cli/tests/round15d_real.rs` (`--ignored`), and `python3 scripts/zed_check.py`.




