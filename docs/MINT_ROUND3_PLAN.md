# MINT Round 3 Plan: the game-building layer (historical plan)

> Historical planning document. Its original arena-based "ready for real use" acceptance was a Round 3 target, not evidence that the arena is a finished game. Round 4 superseded that framing with a systems test bed; current verification and deferred scope are in `docs/PROGRESS.md`.

Put this file at `docs/MINT_ROUND3_PLAN.md`. It extends `docs/MINT_IMPLEMENTATION_PLAN.md`, `docs/MINT_REPLICATION_PLAN.md` (Round 1) and `docs/MINT_REPLICATION_R2_PLAN.md` (Round 2). **Section 0 and 0.1b of the main plan apply unchanged**: do not end your turn after checkpoints, never wait for the owner, small commits, short `docs/PROGRESS.md` entries (add a "Round 3" section with milestones T1 to T9), Studio-only checks go to `docs/STUDIO_TODO.md` continuing the numbering after the highest existing S-number, run `scripts/check-all.sh` only at milestone boundaries, write whole files per call.

**This plan is a historical design plan only; its arena-based real-game acceptance is superseded and was not fulfilled as a finished-game claim.** It was written without knowledge of the repo's current state, open bugs, or earlier Studio results, and it deliberately contains no bug-fix work. Whoever adopts it (a chat or agent that can see the repo) must first reconcile it with the current code, `docs/PROGRESS.md`, `docs/DECISIONS.md` and `docs/STUDIO_TODO.md`: update names, decision numbers, error-code ranges, file paths and milestone order where the repo differs, add any fix work that is still open, and log the changes in `docs/DECISIONS.md`. Where this plan and the repo disagree about existing behavior, the repo is right.

### 0.1 Repo state to reconcile (facts from the Round 2 closeout; verify each against the repo)
- **Base branch**: Round 3 starts from `main` after the Round 1 + Round 2 PR (#3) is merged. First action: `git log` against the remote, confirm R0 to R8 of both rounds are present. The sandbox has been re-provisioned mid-session before; the remote branch is the source of truth.
- **Replication as implemented**: `docs/REPLICATION.md`, `docs/REPLICATION_R2.md`, decisions D077 onward (use the real numbers), IR v2 in `.mint/replication.ir.json`. `classKey` is a stable FNV-1a 32-bit hash of the qualified class name (collision is `MINT1213`); object ids come from a forward-only counter; client facades are `shared/<folder>/<Class>Replica.luau`, register their class spec when **required**, and create their signals at require time (Round 2 bugs: client facade registered nothing, signals did not exist before the runtime started). Client writes: debug replicas are proxies that raise at the caller's line, release replicas are plain tables so a write is local-only (D094); `MINT1209` rejects obvious client assignments. The runtime assets are embedded in the CLI binary (`include_str!`), so a runtime edit needs a CLI rebuild before `mint build` shows it.
- **Error codes in use**: 10xx sides, 11xx remotes, 12xx replication (1205, 1207 to 1210, 1212 to 1214, plus 1209 for client writes). Reserve free 13xx for composition, 14xx for Systems, and unused 12xx codes for `@bind` diagnostics in the replication family (D098–D100); allocate exact codes when implemented.
- **Name clash check**: a `Component` plugin already exists (Round 1 era). Before adding `extends Component` as a mixin, read that plugin's annotations, base names and docs; keep the embedded tagged-instance plugin (`@component("Tag")` / `ComponentService`) and reserve `Component` for the mixin base. Reject `@component` on mixins. The only tagged class named `Component` was a test fixture; it is renamed `TaggedEnemy`. Existing documentation mentions the plugin name but declares no such user class. `className Component` is now reserved by MINT1301; MINT1302 rejects tagged binding on a mixin; the mixin base itself still needs T3 implementation (D098).
- **Windows**: already done, do not redo: D082 (verbatim `\\?\` prefix stripped by `paths.rs`), D083 (CRLF/BOM via `read_text`), `.gitattributes`, `tests/line_endings.rs`, generators write LF.
- **Open Round 2 items**: Session A passed probe S41; the S44 auditor intent is covered by its alias check. Owner-reported S48 registry results are flat; not covered: server-initiated kick, network timeouts, same-player rejoin; the `--!native` comparison was never recorded.

### 0.2 Studio and test conventions (mandatory; learned in Round 2)
1. **No paste-in scripts.** Studio checks are Rojo-synced probes (`examples/<game>/studio.project.json`, a server Script and a client LocalScript) that print `RESULT S##: PASS|FAIL|PARTIAL|SKIP ...` and one `PROBE SUMMARY` block on the server. Reuse the existing probe framework (`ProbeProtocol`, `ProbeBus`, `Only`/`ExpectedClients` attributes, harness gate) instead of writing a new one. Rojo 7.7 cannot set Script attributes, so attributes are set by hand and the docs say so.
2. **Lockstep, never fixed waits.** The server waits (unbounded) for all expected clients to be genuinely ready (loaded, started, snapshot done, settled), then runs each check as Prepare, Armed, act, Collect, Result with step ids. Waits for expected state are bounded and report FAIL with the observed state. A client that leaves is removed from the set; a declared leaver counts as present.
3. **Every FAIL carries its reason** (sub-criterion, observed vs expected) per client, printed in the server summary. Client output is capped (one line per check, no per-object prints above 20); facts the owner needs travel to the server in the Result payload.
4. **Writes that must replicate or must not warn come from compiled `.mint` code.** Plain Luau writes are invisible to the compiler and only belong in deliberate alias/desync checks.
5. **Run every e2e in debug and release.** Round 2 had a bug that existed only in the debug proxy path and was invisible to a release-only test. Debug-only checks print `SKIP` in release.
6. **Probe correctness is gated**: luau-lsp on the probe scripts in both solvers with zero non-vendor diagnostics; the Lune session harness runs the real probe code against the real build output with mock clients (early, slow, leaving); every fix gets a negative control that fails without it.
7. **Build-mode truth**: the probe prints `build=` from `out/` and from the loaded runtime and warns on mismatch. Sessions: A debug with 2 players, B release with 1 player plus the scoped grep, C release performance and a 10-minute registry-count churn check (registry counts, not process memory, are the leak evidence).
8. **Performance numbers are always idle vs loaded on the same machine**, with silent clients; Studio throttles unfocused windows and heavy output, so absolute frame times mean nothing.

---

## 1. Goal and acceptance

**Historical Round 3 aspiration only—not a statement of current state or acceptance:** make Mint usable to build a real multiplayer game without hand-written class boilerplate. The original plan named `examples/arena` as an acceptance vehicle; Round 4 superseded that target. The arena is a systems test bed, and no finished-game or "ready for real use" claim is made.

## 2. Scope

### In scope
1. **`System`** base class (singleton services with ordered lifecycle and shutdown), including replicated Systems (named singleton ids).
2. **Composition**: `Component` + `use` (compile-time mixins with a separately compiled module per component), `has` (owned component object with delegation), `interface` + `implements`.
3. **Client bindings** `@bind(ReplicatedClass)`: view/controller classes created per replica.
4. **Replication finishing**: per-class `rate` (if not already complete), bandwidth/cost measurement tooling, written decision doc on when to build interest filtering vs a buffer backend.
5. **Polish**: `if x is Class` narrowing rewrite, the remaining error-code location fixtures, Windows scripts/docs review, extension updates, docs.
6. **Dogfood game** `examples/arena` and its Studio test pack.

### Out of scope (do NOT build; keep hooks and design notes only, section 11)
Interest filtering, buffer backend, unreliable replication, `@replicated` with `@ready var` (stays MINT1205), prediction, `Entity` base class (**dropped**: it existed for `soa`), instance remotes, data stores, UI framework, Promise.

---

## 3. Decisions already made (do not re-open; log deviations)

| Topic | Decision |
|---|---|
| `Entity` | Dropped from the project. `Object` already has lifecycle. |
| `System` model | A class whose members are **all implicitly static**; no `new`; one module-level singleton; reuses the existing static machinery. |
| System startup order | Derived from the **auto-import graph** (a System referencing another System starts after it), plus explicit `before/after` on handlers. Cycles are already errors. |
| Composition | `Component` mixins are **compiled as their own module** (line-preserving, correct tracebacks) and flattened onto the host at class definition. No source splicing. |
| `has` | Plain object ownership with generated typed forwarders and owned destruction. |
| `interface` | Zero runtime cost for checking (compile-time), plus a cheap `is/cast` via a per-class `__implements` set. |
| Client logic on replicas | `@bind(Class)` creates a Mint instance per replica; replica is available as the `target` field. |
| Replication extras | Not in Round 3. Triggers defined by measurement (section 7). |
| Interest filtering vs buffer | Interest filtering first when needed. |

---

## 4. `System`

### 4.1 Syntax and semantics
```
--!strict
@server
extends System
className Matchmaker

@replicated var phase: Phase = Phase.Lobby    -- replicated System: see 4.4
var queue: {Player} = {}                      -- all members are implicitly static
private var cooldowns := {}

signal RoundStarted(round: number)            -- one module-level signal

func _init()                                  -- runs at module load; no yield; may not use other Systems
end
func _ready()                                 -- runs in the Startup phase in dependency order; may yield
    ...
end
on Startup()                                  -- instance-style handlers: `self`-less, same as static handlers
on Heartbeat(dt) after Physics               -- registered once with the Scheduler as a static handler
on Shutdown()                                 -- server only; runs from BindToClose in reverse dependency order

func Add(p: Player) ... end                   -- public
private func Tick() ... end
```
Usage from other classes: `Matchmaker.Add(p)`, `Matchmaker.queue`, `Matchmaker.RoundStarted:Connect(...)` (auto-import brings the module; `.` calls, no `:`).

Rules:
- `extends System` is the only way to declare one (`extends X` where X is a System is an error: Systems cannot be subclassed).
- The class has **no `new`**, no `Destroy`, no `pooled`, no tags (`MINT14xx`, one code per misuse; see 9). `self` is not defined (error, suggest bare names). `private` members are hidden from the exported type like private statics (existing behavior).
- Everything that works for static members today must work for all members: `signal` (module-level), `reactive var` and `@replicated var` instrumentation must be extended to **static field writes** (`Matchmaker.phase = ...` form), `on <expr>.<Event>`, the `maid` field (module-level, cleaned at shutdown), `service`, `match`.
- Lifecycle: `_init` at module load; `_ready` during the `Startup` phase ordered by the import graph (a dependency's `_ready` completes before dependents start; independent Systems run concurrently like other Startup handlers). `on PreStartup/Startup/PostStartup` handlers keep their current semantics and run in the phase of the same name; `_ready` belongs to `Startup` and runs before the System's own `on Startup` handlers. Warn after `startupWarnSeconds` as today.
- `Shutdown` is a new server-only phase driven by `game:BindToClose`; handlers run in reverse dependency order, each in its own thread, bounded by the platform limit (document 30 seconds; configurable `shutdownTimeout`, default 25). Using `on Shutdown` on the client is an error. Update `data/events.json` and the schedule generator.
- `on RunServiceEvent` in a System registers a **static** handler: add `Scheduler.registerStatic(event, rank, fn)` (no instance lists, no per-instance indices; same ordering, error-isolation and debug/release rules as instance handlers).
- Side rules: Systems follow the same side checks. A shared System is allowed (runs on both sides).
- Output shape: module-level table `S`, fields stored on it (`S.queue`), methods as `function S.Add(...)`, private funcs as locals, returned typed facade. Expected performance equals current static access; add a benchmark row (System field read/write and method call) to `bench/` and `bench/studio/`.

### 4.2 Auto-import and callers
Referencing a System by name from any class auto-imports the module (existing mechanism). The import graph gives the startup order; compute and print it in `mint build --verbose` (new flag) and store it in the build manifest for tests. Two Systems that reference each other (for example Score and Wave) are common; if import cycles are errors, the message must print the cycle path and suggest breaking it with a signal or a third System. Use MINT0601 with the cycle path and suggest splitting shared state into a third System or communicating by signal; no lazy references in Round 3 (D100).

### 4.3 Debugging and maps
Line-preservation holds as for classes. Tracebacks show `Matchmaker.Add` style names. Add golden tests for each member kind.

### 4.4 Replicated Systems (named singleton ids)
A System with `@replicated var` is a **replicated singleton**: the object id is fixed (reserved id space derived from the class id, never from the counter), it is always present in the join snapshot, and the facade exposes it directly (no `getAll`):
```
-- client
GameState.phase                    -- read-only field on the facade table (kept up to date in place)
GameState.PhaseChanged:Connect(function(new, old) ... end)
GameState.onReady(function() ... end)   -- fires after the snapshot; `GameState.isReady()` also available
```
Fields before readiness hold their declared default values when those are compile-time constants, otherwise they are `nil` (typed as non-nil; documented: do not read before `onReady`; in debug mode reads before readiness warn once). The server writes through the same instrumentation as instance fields (static form). Server updates use the same batches and ops (Create is sent once at registration; Update afterwards). IR gets `"singleton": true` and a reserved id. Update the client `Ready` handshake so a singleton snapshot is sent first. Add Lune e2e tests (late joiner sees current values; signals fire in order).

Constraints from Round 2 (all testable):
- **Singleton id**: reserved space above 2^32 (for example 4294967296 + classKey), which the forward-only object counter never reaches; uniqueness is inherited from the `classKey` collision check (`MINT1213`). The IR version is bumped and runtime/spec are versioned together.
- **Client timing**: the singleton facade must register its spec, create `<Field>Changed`, `onReady` and `isReady` at **require time**, and be usable from a `Startup` handler before the client replication runtime starts (this exact ordering broke `EnemyView` in Round 2; add the same ordering test). The client bootstrap's eager spec load includes singletons.
- **Writes**: `ScoreSystem.score += 1` from another server class is instrumented (receiver is a class name, so the compiler can see it); writes through aliases are only caught by the debug desync auditor.
- **Client write protection**: debug raises `read-only` at the caller's line, release is local-only (D094), obvious client assignments are `MINT1209`. Test both modes.

---

## 5. Composition

### 5.1 `Component` and `use`
```
-- src/components/Health.mint
extends Component
requires var owner: Instance?            -- members the host must provide (typed)
requires func Die()
var hp: number = 100
private var lastHit := 0
signal Damaged(amount: number)
func TakeDamage(amount: number)
    hp -= amount
    lastHit = os.clock()
    Damaged:Fire(amount)
    if hp <= 0 then Die() end            -- `Die` resolves to the host's method
end
```
Host:
```
extends Object
use Health, Movement                     -- header statement, one line, comma list
func Die() ... end
```
Rules:
1. A component file is compiled **as its own module** exactly like a class (line-preserving, own golden tests, own tracebacks) and exports a descriptor used by `Mint.use(Host, Component)` at host definition time. A component cannot be instantiated (`Health.new` is an error) and cannot `extends` anything else.
2. `Mint.use` copies the component's public and private method functions into the host's method table (flatten, no per-call cost), merges its field defaults into the host constructor via a component `__fields(self)` initializer function (so default expressions evaluate in the component's scope), registers its signals (per-instance, created in the host constructor), tags, `on` handlers (registered under the host's schedule/ready phase), and chains hooks: `_init`/`_ready` run component-first in `use` order, then the host's own; `_destroy` runs host first, then components in reverse order.
3. **Private component fields are namespaced** on the instance (`Health__lastHit`): the resolver rewrites bare names inside the component to the mangled instance key. Private functions stay locals of the component module. A host cannot see them.
4. `requires var/func` declares what the component needs from the host. Inside the component these names resolve like members. At each `use` site the compiler validates that the host (including its parents and other used components) provides every requirement with a matching declared type (`MINT13xx`).
5. **Name collisions** between host members, parent members and members of any used component are compile errors listing both sources (never silent override). `override` is not applicable to component members.
6. Types: the host's internal and exported types are intersections of the host schema and the used components' public schemas (generated from schemas). Component signals appear in the host's exported type.
7. Components may themselves `use` other components (depth limit 2, cycles are errors).
8. A component needs no `className` unless referenced by name; `use` accepts a class name or a relative path string.
9. Source maps: component code lives in its own module so `mint map` and tracebacks resolve to the component's `.mint` file directly.
10. **Replicated state and components (resolve with a spike at the start of T3).** Replication instrumentation uses per-class field indices, a separately compiled component cannot know them, and a missed write is a silent desync (the worst failure class in Round 2). Rule for Round 3: `@replicated var` is not allowed inside a component (`MINT13xx`); `reactive var` is allowed (signals are by name); reading a `requires var` replicated by the host is allowed; and at each `use` site, if component code assigns a `requires var` that the host declares `@replicated`, that is an error telling the author to use a `requires func` instead. Host-side replicated fields are written by host code or through host-provided functions the component calls. The T3 spike tests this rule; measure any alternative (for example a name-keyed mark resolved at `use` time) against `__rmark` before proposing a change (D099). `examples/arena` must exercise this rule (for example `Enemy` owns `@replicated var hp`, `Health` calls `requires func OnHealthChanged`).

### 5.2 `has` (owned object with delegation)
```
has inventory := Inventory.new() delegates Add, Remove, Has
```
- Declares a field `inventory` whose value is created in the host constructor (initializer rules as for other defaults), **owned**: `Destroy` on the host destroys it after the host's `_destroy` and before `maid` cleanup.
- `delegates` generates typed forwarder methods on the host using the signature copied from the delegate's schema (`function Host.Add(self, item: Item, n: number) return self.inventory:Add(item, n) end`). Types referenced by those signatures must be importable from the host (project classes/data types or Roblox types), otherwise `MINT13xx` explains which type is missing. Delegated names collide-check like any member. Private members cannot be delegated.
- Optional `has` without `delegates` is allowed (owned field only).

### 5.3 `interface` and `implements`
```
-- src/Damageable.mint
interface Damageable
func TakeDamage(amount: number)
signal Died()
end
```
Host header: `implements Damageable, Healable` (one line).
- Compile-time check: the host (own, inherited and component-provided members) provides each member with the same name, parameter count and normalized parameter/return type text; mismatches list expected vs found (`MINT13xx`).
- Exported types: the host type is intersected with each interface type, so `func Hit(target: Damageable)` type-checks with any implementer.
- Runtime: each class gets `Class.__implements = { Damageable = true }` (merged with parent/components). The interface module exports `is(x)` and `cast(x): Damageable?` (metatable `__implements` lookup; no allocation) and the type. Interfaces cannot contain fields or default bodies in Round 3.

---

## 6. Client bindings: `@bind`

```
--!strict
@client
@bind(Enemy)                               -- Enemy is a replicated server class; `Enemy` is the replica type here
className EnemyView

var model: Model? = nil
func _init()                               -- no parameters; `target` is provided by the binding
    model = createModel(target.Id)
end
on target.HpChanged(new, old)              -- `target` is a protected built-in field typed as the replica
    updateBar(new)
end
func _destroy() ... end
```
- `@bind(X)` (class target, owned by the `replication` plugin) requires a `@client` class, an Object (not a System), and `X` replicated (`MINT15xx` otherwise). It adds the protected field `target: X` before name resolution (use the plugin field mechanism from D037) and rewrites the generated constructor to take the replica: `EnemyView.new(replica)` sets `target` in the table literal; user `_init` has no parameters.
- Runtime `Binding`: during the client `Startup` phase (**before the `Ready` handshake is sent**), it calls `X.onEach(...)`, creating one view per replica (existing replicas included) and `Destroy`ing it when the replica is removed. Views are not poolable in Round 3. Errors in a view's constructor are isolated (warn, no view for that replica).
- Registration: the class registers `Binding.register(EnemyView, Enemy)` in its epilogue; `bootstrap = false` users must call `MintRemotes.load()` (existing) which now also starts bindings.
- Debug mode: leak report includes live views.
- Tests: Lune e2e with two mock clients and a late joiner (each replica produces exactly one view; removal destroys exactly once; `HpChanged` handlers disconnect on destroy). Run it against debug (proxy replicas) and release builds, with view creation happening inside a `Startup` handler before the client replication runtime starts, and assert that per-replica `Destroyed` fires in debug (a Round 2 bug lived exactly there).

---

## 7. Replication finishing

1. **Per-class `rate`**: if `@replicated(rate = N)` is still not implemented per class (a note in the decision log may reference it), finish it using the per-class accumulators designed in Round 2 section 3.8. Tests with two classes at different rates in one batch cycle.
2. **Measurement tooling** (needed to decide interest filtering vs buffer):
   - Extend `Replication.stats()` with per-class counters per second: objects, ops, values sent, estimated bytes (documented approximation: estimate size per type, e.g. number 8, Vector3 12, string length + overhead), flush cost (os.clock around flush), client apply cost.
   - `Replication.report()` returns a printable table; debug mode can print it every N seconds (`replicationReport` config, default 0 = off).
   - Studio pack entry (S-number continuing) that spawns N objects with M changing fields per tick and prints the report next to Roblox's Network stats; tell the owner exactly what to record. Round 2 already has `Replication.stats()` and flush cost measurement used by S46; extend them rather than adding a second mechanism, and follow section 0.2 item 8 (idle vs loaded, silent clients).
3. **Decision doc** `docs/REPLICATION_NEXT.md`: when to build interest filtering vs buffer backend vs unreliable, with the measured triggers (owner-defined thresholds go in the doc once S-results exist; until then: "build interest filtering when flush or apply cost exceeds the frame budget at the target object count, or replication dominates traffic in Network stats"), the encoding notes (Vector3 f32x3, CFrame position f32x3 plus compressed quaternion, enum index, struct by IR order, strings length-prefixed, nil via mask bit, per-field numeric precision option), versioning (protocol version plus IR hash in the `Ready` handshake; mismatch disables replication on that client with a clear error) and the unreliable design (UnreliableRemoteEvent, latest-wins, sequence numbers, periodic reliable resync, payload cap).
4. Keep `@replicated` + `@ready var` as MINT1205 and say why in the docs.

---

## 8. Polish

1. **Narrowing rewrite** (main plan 7.6): `if x is Class then` where `x` is a simple local/parameter becomes `if Class.is(x) then local x = x :: Class ...` on the same line; also `elseif`; skip with warning `MINT0331` when the branch assigns to `x`; source map records the shadow. Works for classes and interfaces (`Damageable`); replica types have no `is`, so they are skipped. Tests: analyzer clean in both solvers, golden, line-preservation.
2. **Error-code fixtures**: the plan's rule is a code/line/column test for every catalog code. Audit `docs/ERRORS.md` against tests and add every missing fixture. Include all new Round 3 codes.
3. **Windows**: audit scripts and docs for Windows-native use (the owner already builds with Rust 1.99.1/Rojo/Lune/luau-lsp on Windows). Do not rewrite the bash suite. Deliver `docs/WINDOWS.md` (commands for `mint build/check`, Rojo, tool installation, known differences, how to run the test suite via WSL or Git Bash) and fix any path/line-ending issues you can find by code review (`\\` vs `/`, CRLF in generated outputs and goldens, case-insensitive file names). Add a test that generated output files use `\n`. Mark anything needing a Windows run as an S-entry for the owner. Round 2 already fixed verbatim paths, CRLF/BOM handling and generator line endings (see 0.1), so the remaining work is `docs/WINDOWS.md`, the unverified `watch` (notify) behavior on Windows, any dependency that returns verbatim paths, and documenting that `scripts/check-all.sh` needs WSL or Git Bash.
4. **Extension**: grammar, snippets and schema-driven features for `System`, `use`, `has`, `delegates`, `implements`, `interface`, `requires`, `@bind`, `Shutdown`, `replicate(...)`; completion of component/interface members; semantic tokens for component-provided fields; `Mint: Map Roblox error` for component modules. Node tests and VSIX packaging stay green.
5. **Docs**: `docs/LANGUAGE.md` sections for System, composition, bindings; `docs/GETTING_STARTED.md` updated to the arena flow; regenerate `docs/ERRORS.md`; `docs/ARCHITECTURE.md` updated; keep the security statement for replication.

---

## 9. Diagnostics (add to the catalog; each needs code/line/column test and explain text)

These ranges are proposals; see 0.1 for the codes already used, pick free ranges, and keep `docs/ERRORS.md` generated. Add a test that fails when any catalog code lacks a code/line/column fixture, so the audit cannot rot:
- **13xx composition**: `use` of a non-component; component instantiated; component extends something; unmet `requires`; requirement type mismatch; name collision (host/parent/component/component); component cycle or depth > 2; private member delegated; `delegates` of unknown member; delegate signature type not importable; `implements` of a non-interface; missing/mismatched interface member; interface with fields; `@replicated var` inside a component; component code assigning a `requires var` that the host replicates.
- **14xx systems**: `extends System` misuse (subclassing a System; `new`/`Destroy` on a System; `pooled`/tags on a System); `self` in a System; `Shutdown` on the client; instance-only header in a System; replicated singleton with unsupported combination.
- **12xx bindings (unused codes)**: `@bind` on a non-client, non-Object, or non-replicated target; user `_init` with parameters on a bound class; assignment to `target`; `@bind` argument not a class.

---

## 10. Milestones

### T0: Reconcile and close Round 2
- [x] Verify the base (section 0.1), apply the reconciliation notes to this plan (names, decision numbers, error ranges, the `Component` name check), fix the S41/S44 wording in `docs/STUDIO_TODO.md`, record the S48 registry results, and log all plan changes in `docs/DECISIONS.md`.
**Accept:** `scripts/check-all.sh` green on the base; plan reconciled and committed. Current state and decisions are recorded in D098–D100; 13xx/14xx are free, and binding diagnostics should use available 12xx replication codes rather than the proposed 15xx range.

### T1: System (compiler)
- [x] `extends System`, all-static lowering, startup ordering from the import graph, `Shutdown` phase and BindToClose runner, `Scheduler.registerStatic`, static-field instrumentation for `reactive`, signals as module-level, goldens and Lune e2e (ordering with yields, shutdown order, error isolation), benchmarks.
**Accept:** goldens analyzer-clean in both solvers; e2e green debug and release.

### T2: Replicated Systems
- [x] Singleton ids, snapshot handling, facade direct field access, `onReady`, IR `"singleton"`, tests (late joiner, signal order), debug early-read warning.
**Accept:** Lune e2e with server plus two clients green.

### T3: Components and `use`
- [ ] Component modules, `Mint.use`, field/signal/handler/hook merging, private mangling, `requires` validation, collision errors, intersection types, golden and e2e tests (hook order, destroy order, collisions).
**Accept:** analyzer clean in both solvers; e2e green; tracebacks map to the component file.

### T4: `has` and `interface`
- [ ] Owned fields with delegation forwarders, destroy chain, `interface`/`implements` checks, `__implements`, `is/cast`, tests.
**Accept:** goldens and e2e; error fixtures for each code.

### T5: Client bindings
- [ ] `@bind`, `target` field, `Binding` runtime, startup ordering with the Ready handshake, tests with two clients plus late joiner, leak report integration.

### T6: Replication finishing
- [ ] Per-class rate, measurement tooling and report, `docs/REPLICATION_NEXT.md`.

### T7: Polish
- [ ] Narrowing rewrite, remaining error fixtures, Windows review and `docs/WINDOWS.md`, extension updates, docs.

### T8: Dogfood game `examples/arena`
Build the acceptance game entirely in Mint (no hand-written Luau classes):
- Server Systems: `WaveSystem` (spawns waves, uses Pool), `ScoreSystem` (replicated singleton with score, wave number, phase enum), `Matchmaker`-style lobby phase.
- `Enemy` (replicated, pooled, `use Health, Movement`, `implements Damageable`, tags, Heartbeat handler), `Projectile` (pooled).
- Shared `enum`/`struct` types, `@remote` for `Shoot`/`Respawn` with validation.
- Client: `EnemyView` (`@bind(Enemy)`), `Hud` (client System reading `ScoreSystem` replicated state), Input plugin for aim/shoot.
- Lune e2e with server plus two mock clients; `mint check` clean; Rojo build; debug and release.
**Accept:** `scripts/check-all.sh` green; example documented in `docs/GETTING_STARTED.md`. T8 is large; it may be split into T8a (server Systems, Enemy/Projectile, Lune e2e) and T8b (client, Input, `@bind`, Hud, Rojo build).

### T9: Studio pack and closeout
- [ ] `docs/STUDIO_TODO.md` entries (continue the existing numbering) as Rojo-synced self-reporting probes per section 0.2 (no paste-in scripts), sessions A/B/C with exact expected output, covering:
  - System startup order with a yielding `_ready`, dependency order, `Shutdown` (use Studio stop, BindToClose behavior and time limit);
  - replicated System: late join sees state, `onReady`, signal order;
  - component host: hook order, destroy order, collision-free behavior, tracebacks into the component file;
  - `has` delegation and owned destroy chain; `interface` `is/cast`;
  - `@bind`: one view per replica, late join, removal, two clients;
  - per-class rate with two classes;
  - measurement report in Studio next to Network stats (record numbers);
  - narrowing rewrite analyzer behavior in Studio;
  - Windows native run of `mint build/check` and the documented commands;
  - Historical acceptance proposal (superseded; not current): try a full arena session with two Studio clients and compare frame/memory observations with the replication report. This is not a Round 4 acceptance or claim that the arena is a finished game.
- [ ] Final `docs/PROGRESS.md` summary, DECISIONS audit, `scripts/check-all.sh` green, everything pushed.
**Final reply:** milestones done and not done, and the first three Studio tests the owner should run.

---

## 11. Backlog after Round 3 (design notes only)
Interest filtering (`relevantTo(player)`, per-player op filtering, built on the syncing-player filter), buffer backend (see `docs/REPLICATION_NEXT.md`), unreliable fields, `@replicated` with `@ready var` if a real case appears, view pooling for `@bind`, instance remotes, Promise plugin, `mint fmt`, DataStore plugin (ProfileStore-style), UI framework integration, more built-in plugins.
