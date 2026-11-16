# MINT Replication Plan, Round 2: `@replicated` (for the repo agent)

Put this file at `docs/MINT_REPLICATION_R2_PLAN.md`. It extends `docs/MINT_REPLICATION_PLAN.md` (Round 1, `@remote`, implemented and verified in Studio) and `docs/MINT_IMPLEMENTATION_PLAN.md`. **Section 0 and 0.1b of the main plan apply unchanged**: do not end your turn after checkpoints, never wait for the owner, small commits, short `docs/PROGRESS.md` entries (add a "Replication R2" section with milestones P0 to P8), Studio-only checks go to `docs/STUDIO_TODO.md` starting at **S39**, run `scripts/check-all.sh` only at milestone boundaries, write whole files per call.

Starting state: M0 to M12 and Round 1 are done and Studio-verified (S01 to S24, S26 to S38). The owner runs Windows native (Rust 1.99.1, Rojo 7.7.1, Lune 0.11.1, luau-lsp 1.70.1) and WSL; make sure new scripts work on both. Round 1 left room: reserved annotation `@replicated`, IR field `"scope"`, `Net` registry not tied to statics, `RemoteEventBackend` trait, authority = server only. If the repo's Round 1 documents (`docs/REPLICATION.md`, DECISIONS) contradict this plan, read them first, then follow this plan and log the deviation.

---

## 1. Scope

### In scope
Server-authoritative replication of **instance fields** of server classes to all clients:
- `@replicated` on `var` fields (and an optional class-level `@replicated(...)` for options).
- Compiler instrumentation of writes (same mechanism as `reactive var`, no metatables on server objects).
- Per-field dirty tracking, coalescing, **one batch per tick**, default 20 Hz.
- Object lifecycle replication: Create, Update, Destroy, with fresh network ids on every `new` (including pool recycles).
- **Join snapshot** with a client handshake and chunked sending.
- **Read-only replicas** on clients with typed facade API (`Added`, `Removed`, `getAll`, `getById`, `onEach`, per-field `<Field>Changed`, `Destroyed`).
- Debug tooling: replica write guard, incoming-batch validation, **desync auditor**.
- Same transport as Round 1 (RemoteEvent) through the `RemoteEventBackend` trait, using a **flat-array wire format** designed so a buffer backend can replace it later.

### Out of scope (do NOT build)
Interest filtering (every client sees everything; hook only), prediction/rollback, client-authoritative fields, unreliable replication, buffer backend, diff-based struct/array updates (whole value is sent), instance remotes (`enemy:TakeHit()`), named singleton ids (a singleton is just one server object), replicated Instances/Map/any/function fields, `@ready var` combined with `@replicated`.

### Security statement (must appear in docs and in LANGUAGE.md)
Every replicated field is visible to **all** clients. Never replicate secrets. The server never accepts state from clients; the only client-to-server message is the validated, rate-limited, idempotent "ready" handshake.

---

## 2. Decisions already made (do not re-open; log deviations)

| Topic | Decision |
|---|---|
| Unit | Instance fields of server classes; a singleton is one object |
| Types | Same set and limits as Round 1 validators; struct/array sent whole when marked dirty (depth 4, `remoteMaxArray`) |
| Rate | Per-field dirty bits, coalesced; one batch per tick; `replicationRate = 20` Hz default, per-class override |
| Reliability | Reliable ordered only |
| Creation | Server only. Client gets **read-only replicas**, not real class instances |
| Ids | Increasing counter, **new id on every `new`** (pool recycles = Destroy old id + Create new id); no reuse, no generation counter |
| Visibility | Broadcast to all (IR `"visibility": "all"`); `relevantTo(player)` hook reserved |
| Join | Handshake after client Startup completes; server sends chunked snapshot; per-player sync state |
| Client API | Replica with `<Field>Changed(new, old)` signals and `Destroyed`; client writes forbidden by 3 layers (type, debug runtime guard, targeted compile error) |
| Prediction | Out |
| Transport | One RemoteEvent, flat-array batches, via `RemoteEventBackend` |
| Write capture | Compiler rewrites assignments (no `__newindex`), plus a **debug desync auditor** |

---

## 3. Language design

### 3.1 Syntax
```
--!strict
@server
className Enemy
@replicated(rate = 10)                     -- optional class-level options

@replicated var hp: number = 100
@replicated reactive var state: State = State.Idle   -- also gives server-side StateChanged
@replicated var pos := Vector3.zero
@replicated var loot: {string} = {}
var aiTimer := 0                           -- not replicated

func Hurt(amount: number)
    hp -= amount                           -- instrumented
    loot[#loot + 1] = "gold"              -- in-place write: marks `loot` dirty
    table.insert(loot, "gem")             -- recognized mutating call: marks dirty
    replicate(loot)                        -- explicit intrinsic for anything else
end
```
Client:
```
@client
className EnemyView
on Enemy.Added(enemy)                      -- generic `on <expr>.<Event>` form works on the facade
    print(enemy.Id, enemy.hp)
end

func Bind(enemy: Enemy)                    -- `Enemy` as a TYPE from the client = replica type
    enemy.HpChanged:Connect(function(new, old) ... end)
end
```

### 3.2 Rules
1. `@replicated` targets: `var` fields (instance only) and the class header. Not `static`, not `private`, not on `@ready var`, not on `func`. Class must be `@server` (a descendant of a replicated class is automatically a replicated class and must be server too).
2. Field types must be supported (Round 1 set). Max **32** replicated fields per class **including inherited** (field mask is a 32-bit integer). Field names may not be `Id`, `Destroyed`, `Added`, `Removed`, `getAll`, `getById`, `onEach`, or end with `Changed` when that would collide with an existing signal.
3. Inherited replicated fields come first (parent order), then the child's, in declaration order. Field indices are part of the IR.
4. **Write capture** inside the class (and its subclasses): assignment statements whose target is the field are instrumented. Supported forms: `f = e`, compound `f += e`, `f.x = e` / `f[i] = e` (in-place, marks dirty without comparing), mutating calls on the field as the first argument of `table.insert`, `table.remove`, `table.clear`, `table.sort`, `table.move`, `table.freeze` is **not** allowed, and the intrinsic statement `replicate(f)` for anything else. Unsupported forms (multi-assignment involving a replicated field, dynamic index into the field holder, writes through aliases) are `MINT1207` with the same limits as `reactive` (MINT0720/0722). Writes via aliases or from other classes **cannot be detected**; that is what the desync auditor (3.6) and the external-write check are for.
5. Scalars compare old/new (`~=`) and mark dirty only if changed. Tables (struct/array) are marked dirty on every write form; whole value is sent.
6. Writes before the object is registered (id nil) are ignored; registration happens right after the table is created, before `_init`, so initial values are carried by the Create op.
7. Writes after `Destroy` are ignored.
8. If the field is also `reactive`, one inlined sequence compares once, marks dirty, then fires the signal.
9. **External writes** (other classes assigning `enemy.hp = x`): exported type is read-only when `useReadModifier = true` (config; keep whatever default the repo has); additionally add a targeted compile error `MINT1206` for assignments `<name>.<replicatedField> = ...` when `<name>` is a parameter or local with an explicit Mint class type that has that replicated field (same technique as D029). Because `useReadModifier` is `false` by default (Studio rejects `read`, D048), the read-only type layer is normally absent, so also add warning `MINT1214`: an assignment `<expr>.<name> = ...` outside the declaring class where `<name>` equals a replicated field name of any class in the project and the receiver type is unknown (name-based, may false-positive; suppressible). Document the limits.
10. The class-level `@replicated(...)` accepts `rate = <hz>` and `chunk = <n>` (snapshot objects per message override). Unknown arguments are `MINT1211`.
11. `replicate(f)` is a contextual intrinsic recognized only as a statement call with a single identifier argument that resolves to a replicated field (`MINT1208` otherwise). Add it to `data/keywords.json`, the grammar and snippets.

### 3.3 Client-side facade (extends Round 1's `<Class>Remotes` module)
The shared module generated for a class with `@remote` and/or replicated fields exports (typed in strict mode):
- the Round 1 remote stubs (unchanged),
- `Added`, `Removed` (signals, future events only), `onEach(fn): Connection` (calls `fn` for existing replicas, then for future ones), `getAll(): {Enemy}` (snapshot array), `getById(id): Enemy?`, `count(): number`,
- **the type `Enemy`** = the replica type: `Id`, the replicated fields (read-only via `read` when enabled), one signal `<Field>Changed(new, old)` per replicated field, and `Destroyed` signal. No methods, no private fields, no non-replicated fields.
The compiler's Round 1 rule MINT1011 ("opposite-side class used as a type") is **relaxed for replicated classes**: from the client side the identifier `Enemy` as a type means the replica type. Any other member (`Enemy.new`, `Enemy.hp` on the class value) stays MINT1010. Server-side code keeps referencing the real class.

Replica creation order guarantee: **a replica's fields are fully set before `Added` fires, and `Added`/`<Field>Changed`/`Removed` signals are fired after the whole batch has been applied** (so handlers see a consistent world).

### 3.4 Lifecycle semantics
- `Enemy.new()` on the server assigns id N, registers the object, flags it new. The **Create op is built at the next flush** from current field values (so values assigned in `_init`/`_ready` before the flush are included). `Destroy()` before the first flush cancels the Create (nothing is sent).
- `Destroy()` queues a Destroy op, removes the object from dirty queues (skip flag; no allocation), and unregisters.
- Pool recycle: the runtime Pool path must run unregister (Destroy op for the old id) and register (new id) so a recycled object is a new replica. Integrate with D035 and test: stale client replicas never receive updates for a recycled instance.
- Ids are positive integers from a server-wide counter; never reused within a server session. Overflow is impossible in practice (document 2^53).

### 3.5 Wire format (flat array; one RemoteEvent argument per batch)
```
batch := { op, ... op, ... }   -- concatenated ops
CREATE   = 1, classKey, objId, mask, nilMask, v1..vn   -- mask has all replicated bits; nilMask (subset of mask) marks fields whose value is nil and whose slot is OMITTED; n = popcount(mask & ~nilMask), values in field-index order
UPDATE   = 2, objId, mask, nilMask, v1..vn   -- nil is never written into the array (holes break RemoteEvent arrays); `T?` fields set to nil use nilMask
DESTROY  = 3, objId
SNAPSHOT_DONE = 4                            -- marks end of this player's snapshot
```
`classKey` is a stable 32-bit FNV-1a hash of the class's qualified name (NOT an index into a sorted list: a sorted index would change the generated files of unrelated classes when a class is added, which Round 1 forbids). The same value is the class `id` in the IR. Two classes with the same key are `MINT1213` (rename one). The client parses with the class spec (field counts come from `mask`/`nilMask` popcounts), so no type tags are needed. **A client cannot skip an op of a class it does not know**, so the generated client bootstrap must eagerly load the spec of every replicated class (like Round 1's `MintRemotes.load`); an unknown `classKey` in debug is a loud error naming the key and drops the rest of that batch. Debug mode: client validates structure and value types per class spec (reuse Round 1 validators) and warns with class/field on violation. Batches over `replicationMaxBatchValues` (config, default 2000 values) are split into several RemoteEvent calls, order preserved.

### 3.6 Debug desync auditor (debug mode only, zero cost in release)
Every `replicationAudit` seconds (config, default 5, `0` disables) compare, for each live replicated object and field, the **current value** against a shadow copy of the **last value sent** (shadows are deep-copied at flush time, only in debug). If a value differs and the dirty bit is not set, warn once per `(class, field)`: `desync: Enemy.hp changed without instrumentation (write via alias or another class?)`. Provide `Replication.audit()` to force a pass from tests. Release builds contain none of this code.

### 3.7 Join snapshot protocol
1. Client sends `Ready` (internal remote, client to server, no payload) **after `Mint.started`** (startup phases finished) so client code can connect to `Added`/`onEach` first. The client resends `Ready` every 3 s (max 10 tries) until it receives its first batch or `SNAPSHOT_DONE`, because the server listener may not exist yet at the first call (Round 1 default `clientWaitForChild = false`). Resend is idempotent; the server rate-limits it (internal spec through the Round 1 `Net` machinery, e.g. 1 call per 2 seconds per player) and ignores it if the player is already synced or syncing.
2. Server creates per-player state: `syncing`, a **fixed list of the object ids alive at that moment whose CREATE has already been flushed** (objects flagged new but not yet flushed are excluded; they reach this player through the normal broadcast CREATE, so no double CREATE). A duplicate CREATE for an id the client already has is, in debug, a warning; the values are applied and `Added` does not fire twice, and a `synced` set. It sends the list in chunks of `replicationSnapshotChunk` objects (default 50) as CREATE ops reading **current** values, one chunk per heartbeat (never one big frame), then `SNAPSHOT_DONE`.
3. While a player is syncing, shared broadcast batches are **filtered per player**: UPDATE/DESTROY ops for objects not yet in that player's `synced` set are dropped (the later snapshot chunk carries the latest value, or the object was destroyed and is skipped), CREATE ops for objects created after the snapshot began are delivered normally and mark synced. Objects destroyed before their snapshot chunk are removed from the pending list.
4. A player that has not sent `Ready` gets nothing. `PlayerRemoving` drops all per-player state.
5. Client: until `SNAPSHOT_DONE`, `Added` events fire as chunks apply (document that `onEach` is the recommended API); after it, normal streaming.

### 3.8 Flush scheduling
- One lazy Heartbeat registration (through the Scheduler with the **last rank** so same-frame writes are included) created only when at least one replicated class exists (zero cost otherwise).
- Per-class accumulator for `rate`; classes due this frame contribute their dirty objects to one batch; the batch is sent to every synced player (loop `FireClient`), per-player filtered only for syncing players.
- Flush order of ops within a batch: preserve **chronological per object** order. For each object the ops are Create (if new), then Update. A Destroy removes all pending ops of that object and emits a Destroy op only if its Create was already sent. Order across different objects follows queue order.
- Zero allocation on the hot path of a tick with no dirty objects; reuse batch arrays between ticks (clear, do not recreate) where the transport copies them (verify RemoteEvent does not retain the table; it copies, so reuse is safe, but test).

---

## 4. IR changes (`irVersion: 2`)

Add (keep Round 1 fields intact; bump the version and keep a reader for version 1 so caches invalidate cleanly):
```
"replicatedClasses": [ {
  "id": 2871394002, "qualifiedName": "Enemy", "file": "src/Enemy.mint", "line": 5,
  "parent": "Creature" | null, "visibility": "all",
  "rate": 20, "chunk": 50,
  "fields": [ { "index": 0, "name": "hp", "type": {...}, "reactive": false, "line": 8, "owner": "Enemy" } ]
} ],
"remotes": [ { ..., "scope": "static" } ]
```
Extend the `RemoteEventBackend` trait with `emit_replication(ir, class) -> GeneratedFiles` (facade additions, per-class spec/validators, field masks, class ids). Generated Luau must come only from the IR.

---

## 5. Runtime (`runtime/Replication.luau`, shared module with `server` and `client` halves; all Roblox access through `Services`)

Server half: id counter, `register`/`unregister`, per-class dirty queues with skip flags, `__rmark(obj, bit)` (the function captured by instrumented code; must be tiny and allocation-free), flush, per-player sync state, snapshot chunker, Ready handler, `PlayerRemoving` cleanup, stats, debug shadows and auditor.
Client half: batch applier (ops table dispatch, fixed parse), registries per class (`byId`, array for `getAll`), replica construction (plain table with fields in release; in debug a proxy with `__index`/`__newindex` where writes raise `replica fields are read-only (server authoritative)` with a traceback to the caller), signal queue fired after the batch, `Ready` sender after startup, `onEach`.
Hidden fields on server objects use reserved names starting with `__r` (reserved prefix; MINT diagnostic if user code declares them).
`Replication.stats()` returns counters (objects, batches, ops, bytes estimate in values, dropped-for-syncing, audits). `Replication.reset()` for tests.

Config additions in `mint.config`:
```
replicationRate = 20
replicationSnapshotChunk = 50
replicationMaxBatchValues = 2000
replicationAudit = 5          -- debug only, seconds, 0 disables
```
Unknown keys keep failing with did-you-mean; include these in the cache key.

---

## 6. Diagnostics (add to the catalog; regenerate `docs/ERRORS.md`; every code needs a code/line/column test and an explain text)
`MINT1201` `@replicated` on a non-`var`, static, private, or `@ready var` member; `1202` replicated class not `@server`; `1203` unsupported replicated field type; `1204` more than 32 replicated fields (including inherited); `1205` `@replicated` with `@ready` (not supported in Round 2); `1206` external write to a replicated field (targeted check); `1207` unsupported write form to a replicated field; `1208` `replicate(...)` misuse; `1209` write to a replica field from client code (targeted check, same technique as 1206); `1210` reserved or colliding field/API name; `1211` bad `@replicated(...)` arguments; `1212` hidden-field prefix `__r` used by user code; `1213` two replicated classes with the same `classKey` hash; `1214` (warning) possible external write to a replicated field name. Round 1 `MINT1010`/`1011` messages are adjusted for replicated classes (mention the replica API in the fix line).

---

## 7. Milestones

Checkbox legend: `[x]` done and green at HEAD; `[~]` **written but not re-executed
since the session lost its Rust toolchain** (see `PROGRESS.md`) — done work that a
reader must re-run before trusting; `[ ]` not done.

### P0: Study, spike, design doc
- [x] Read Round 1 docs and code (`Net`, facade generation, IR, backend trait, auto-import side relaxation), the `reactive` write instrumentation, Pool (D035), Scheduler ranks, startup phases and `Mint.started`.
- [x] **Spike** (promoted into tests; no `spikes/` directory is kept, since the item's own terms are that it becomes tests): prove the reactive instrumentation covers compound writes, named brackets, in-place table writes and `table.insert/remove/...` calls on a field with correct line preservation, and writes inside nested functions, `task.spawn`/`task.delay` callbacks and loops; list forms that cannot be supported and confirm they produce MINT1207.
- [x] Write `docs/REPLICATION_R2.md` (design as implemented, wire format, snapshot protocol, limits, security) and record decisions/deviations in `docs/DECISIONS.md`.
**Accept:** spike tests pass; doc exists.

### P1: Syntax, rules, IR v2
- [x] Annotation handling for `@replicated` (field and class targets, arguments), rule checks, MINT12xx diagnostics, `replicate` intrinsic recognition, schema output (`mint schema` lists replicated fields, class ids, indices), IR v2 file, cache invalidation.
  **Verified against the real build:** `mint schema` on the combat `Enemy` lists `hp, state, position, loot` as replicated; `.mint/replication.ir.json` carries `irVersion: 2`, the class id `1004962635` and a per-field `index`.
**Accept:** error fixtures for all codes; IR golden.

### P2: Compiler instrumentation and codegen
- [x] Write-capture rewrites (3.2.4) combined with `reactive`; inheritance of replicated fields; register/unregister calls in generated constructors/Destroy; goldens analyzer-clean in both solver modes; line-preservation invariant holds.
  **Verified in the generated `Enemy.luau`:** `Enemy.__rregister` in `new`, `Enemy.__runregister` in `Destroy`, and `__rmark(self, n)` after a plain assign, a compound assign (`self.hp -= amount`), two writes on one line, and `table.insert(self.loot, item)` against a whole-value field.
**Accept:** goldens for each write form, inheritance, reactive combo, pooled class.

### P3: Server runtime
- [x] `Replication` server half (section 5), flush scheduling, wire format, per-player snapshot protocol, Ready handler, Pool integration, stats.
- [x] Lune tests with mocked Players/remotes/Scheduler/Heartbeat: coalescing, one batch per tick, rate override, create-then-destroy before flush, destroy ordering, new id per recycle, snapshot chunking, filtering during snapshot, late joiner, player leaving mid-snapshot, Ready spam, batch splitting.
**Accept:** runtime tests green; analyzer clean.

### P4: Client runtime and facade
- [x] Client half, replica construction, signal queue after batch, `Added/Removed/onEach/getAll/getById/count`, debug write guard and incoming validation.
- [x] Facade generation (3.3), relaxed MINT1011 rule, `on Enemy.Added(...)` works; Ready sent after `Mint.started`; client targeted compile error `MINT1209`.
- [x] Lune e2e: server plus two mock clients wired through the mock network.
**Accept:** e2e green in debug and release; both solvers clean for facades and replicas.

### P5: Desync auditor, config, polish
- [x] Auditor (debug only), config keys, `Replication.audit()`, stats; verify release builds contain no shadow/auditor code (golden/text test).
**Accept:** tests that deliberately mutate through an alias trigger exactly one warning.

### P6: Tooling
- [x] `mint check`/source maps blame the `@replicated` field line for generated spec errors; extension grammar for `@replicated(...)` and `replicate(...)`, snippets (`replicated-class`, `replicated-var`), schema-driven completion of replica API after `ClassName.` on the client; `Mint: Map Roblox error` still works for facade traces. Node tests and VSIX packaging stay green.

### P7: Example
- [x] Extend `examples/combat` (or `examples/shop`): server `Enemy` (hp, state enum, position-like Vector3, loot array), spawner using Pool, client `EnemyView` using `Enemy.onEach`, a second client scenario in the Lune e2e. Rojo build, `mint check` clean, debug/release.
  **Executed:** `scripts/check-examples.sh` runs `mint check`, Rojo sourcemap/build, `luau-lsp analyze` under both solver flags and the Lune scenario, for debug and release, and exits 0. The second client is a real second runtime module with its own replica table; the fake remote is keyed by player, as a `RemoteEvent` is.

### P8: Docs and Studio pack
- [x] `docs/LANGUAGE.md` section, `docs/GETTING_STARTED.md` mention, regenerated `docs/ERRORS.md`, security statement, limits list (aliases, external writes, 32 fields, whole-value tables, no interest filtering).
- [x] `docs/STUDIO_TODO.md` entries **S39 and up** with paste-ready scripts and expected output, tiered:
  - S39 create/update/destroy to one client (happy path), signals order;
  - S40 two clients (Studio Start with 2 players), both see the same state;
  - S41 late join with 500 live objects (chunked snapshot, no frame spike; record frame time), updates during snapshot not lost;
  - S42 pooled recycle: old replica removed, new replica has a new id, no cross-talk;
  - S43 client write attempt in debug errors at the caller line; release behavior documented;
  - S44 desync auditor: write through an alias triggers the warning once;
  - S45 startup ordering: `onEach`/`Added` connected in a client Startup handler sees every object exactly once;
  - S46 performance: 1,000 objects changing every tick at 20 Hz, server frame time and client apply time; `--!native` comparison;
  - S47 player leaving mid-snapshot and rejoining; `Ready` spam rejected;
  - S48 memory growth over 10 minutes of create/destroy churn.
  **Studio-verified (owner):** Session A passed the actual probe S41 auditor check, including the alias warning (the S44 intent); the original plan S41 late-join snapshot corresponds to probe S47, a 520-object stand-in rather than a real rejoin. S46 and S47b and Session A/B counts were reported. S48 registry run: 6000 churned in 10 minutes, roster 10, live_objects 11 (including the replicated probe singleton), tracked_players 1, pooled_available 990 flat, client replicas 10 flat; process memory +8–10 MB is noise, with no leak shown. Not covered: server kick, timeouts, same-player rejoin, `--!native` comparison.
**Accept:** final `scripts/check-all.sh` green on the owner's tool versions.

---

## 8. Security and correctness checklist (test or document each)
1. Clients cannot change server state through replication; the only inbound message is `Ready` (rate-limited, idempotent, payload-free).
2. No server-only field leaks: only `@replicated` fields are serialized; the replica type exposes nothing else.
3. A client that never sends `Ready` receives nothing; a malicious client repeating `Ready` cannot force repeated full snapshots.
4. Snapshot work is chunked (no unbounded frame time) and bounded by object count.
5. Batches are bounded and split; no allocation proportional to client input.
6. Destroyed/recycled objects never receive late Updates; ids are never reused.
7. Debug-only checks (validation, write guard, auditor) are absent from release output.
8. Documented limits: secrets are visible to all clients, no interest filtering, alias writes undetectable in release, whole-value table sends, 32-field limit.

## 9. Hooks for later rounds (design notes only)
Interest filtering: `relevantTo(player)` per class (IR `visibility` becomes an enum) with per-player op filtering (the per-player filter for syncing players is the seed). Buffer backend: implements the same trait; the flat wire format maps to a buffer with varints and field-type-driven encoding. Named singleton ids and `System`: reserve id space. Unreliable fields: needs periodic full resync.

## 10. Final checklist
`scripts/check-all.sh` green; `docs/PROGRESS.md` has the Round 2 summary and exact resume point; `docs/DECISIONS.md` has every deviation; `docs/STUDIO_TODO.md` has S39 and up in tiers; everything committed and pushed. Final reply: milestones done and not done, and the first three Studio tests the owner should run.
