# MINT Replication Plan, Round 1: `@remote` (for the repo agent)

Put this file at `docs/MINT_REPLICATION_PLAN.md`. It extends `docs/MINT_IMPLEMENTATION_PLAN.md`. **Section 0 (operating rules) and 0.1b (do not end your turn early) of that plan apply here unchanged**: checkpoints in `docs/PROGRESS.md`, small commits, never wait for the owner, Studio-only checks go to `docs/STUDIO_TODO.md`, run `scripts/check-all.sh` only at milestone boundaries, write whole files per call. Add a new section "Replication" to `docs/PROGRESS.md` with the milestones R0 to R7 below and tick them as you go.

Context: M0 to M12 are implemented and the owner has verified the combat example, startup phases and stack-trace mapping in Studio (S24, S12, S07 passed). Defaults not yet re-decided by the owner stay as they are in the repo. If a Studio result in `docs/STUDIO_TODO.md` says otherwise, follow the file.

---

## 1. Scope

### In scope (Round 1)
- `@remote` on **`static func`** in `@server` or `@client` classes: typed, validated network calls.
- Directions: client to server (event, and request/response), server to client (to one player, to all, to all except one).
- Generated **validators** from parameter types, **rate limiting** per remote per player, a **violation signal**, handler error isolation.
- A shared generated **facade module** per class so the opposite side can call the remotes with normal syntax (`Shop.Buy("sword", 1)`) without breaking the side rules.
- **Intermediate representation (IR)** of all remotes, independent of the transport, so a buffer/Blink-style backend can be added later without changing syntax.
- Runtime module `Net`, diagnostics, tests (Lune mocks), example, docs, Studio test pack.

### Out of scope (do NOT build; keep hooks only)
- `@replicated` state sync, network ids for instances, authority, join snapshots, interest filtering, replicated destroy.
- Remotes on instance methods (`enemy:TakeHit()`); only `static func`.
- Buffer serialization backend (reserve config value `remoteBackend = buffer`, error `not implemented`).
- Server to client request/response (`InvokeClient`): never implement it (a stuck client can stall the server).
- `Instance`, `Map`, function, thread and `any` parameters.
- Automatic kicking/banning. The game decides policy from the violation signal.

### Delivered as an embedded plugin
Replication is an **embedded plugin named `replication`** implemented in Rust like Input and Component (see D036 to D041 and `plugins/`), enabled with `plugins = replication` in `mint.config`. When disabled, `@remote` keeps reporting MINT0121. Read how Input/Component hook into annotations, provided modules and side checks before designing.

---

## 2. Language design

### 2.1 Syntax
```
--!strict
@server
className Shop

static var prices := 0                    -- ordinary static state is allowed

@remote
static func Buy(player: Player, itemId: string, count: number)
    -- runs on the server; `player` is the sender (never trust other arguments)
end

@remote
static func GetPrice(player: Player, itemId: string): number
    return prices_for(itemId)             -- return type => request/response (client to server only)
end
```
Client-side class:
```
@client
className Hud

@remote(to = player)                      -- default for server to client
static func ShowMessage(text: string)     -- runs on the client when the server calls it
    ...
end

@remote(to = all)
static func Announce(text: string) ... end

@remote(to = except)
static func PlayerJoined(name: string) ... end
```
Call sites (any side that is allowed to call):
```
-- client code
Shop.Buy("sword", 1)                      -- fire and forget
local price = Shop.GetPrice("sword")      -- yields; returns number? ; nil on timeout/failure

-- server code
Hud.ShowMessage(somePlayer, "Welcome")    -- to = player: first argument is the target player
Hud.Announce("Round start")               -- to = all: no player argument
Hud.PlayerJoined(excludedPlayer, "Bob")   -- to = except: first argument is the player to skip
```

### 2.2 Rules
1. `@remote` requires `static func` (`MINT1001`), a class with an explicit `@server` or `@client` side (`MINT1002`, even if `defaultSide = shared`), and the `replication` plugin enabled.
2. **Direction follows the class side**: handler in a `@server` class = client to server; in a `@client` class = server to client.
3. **Client to server handlers must declare `player: Player` as their first parameter** (explicit, so the analyzer sees it). `MINT1003` if missing or mistyped. The generated client stub omits it. **Server to client handlers must not declare `player`.** For server to client remotes the generated server-side stub signature is extended by the facade: `to = player` gives `(target: Player, ...rest)`, `to = except` gives `(except: Player, ...rest)`, `to = all` adds nothing. The client handler never declares these; the facade types must match so the analyzer accepts the calls.
4. **Return type** (`: T`) is allowed only on client to server remotes and makes them request/response. The return type must be a supported type; the stub returns `T?` (nil on timeout, validation failure, or handler error). Server to client with a return type is `MINT1008`. The declared return type must be non-optional; a declared `T?` is `MINT1014`. The stub returns `T?`, where nil means timeout, validation failure or handler error (these cases are not distinguished).
5. `@remote(...)` arguments (see 2.3). Unknown or ill-typed arguments are `MINT1006`.
6. Parameter and return types must be in the supported set (section 4); otherwise `MINT1004` with a fix suggestion (for example "send an id and look the Instance up on the receiver"). Types that are Mint `enum`/`struct` must live in a **shared** side module (`MINT1005`).
7. Two remotes with the same `Class.Func` name cannot exist; the qualified name is the transport name. Class names containing `.` are impossible, so `Class.Func` is unique if classes are unique per side set. A `@server` and a `@client` class with the same `className` must not both declare remotes with the same name (`MINT1007`).
8. A `@remote` func may call other static members like any static func; it has no `self`.
9. The `@remote` annotation line is consumed (blank in the output) following the line-preserving rule already used by other annotations.

### 2.3 Annotation arguments
Use whatever argument syntax the existing annotation parser supports (see D039). Required capabilities (extend the parser minimally if needed):
- `to = player | all | except` (server to client only, default `player`)
- `reliable = true | false` (default true; `false` only if `UnreliableRemoteEvent` exists in the shipped Roblox definitions and analyzes clean; if not, report `MINT1006` "not supported by this Roblox definitions snapshot")
- `rate = <number>` and `window = <seconds>` (client to server only)
- `timeout = <seconds>` (request/response only)
- per-parameter limits: `<param>.min`, `<param>.max` (numbers), `<param>.maxLen` (strings), `<param>.maxCount` (arrays). If the existing parser cannot express dotted keys, use repeated annotation lines (`@limit count min=1 max=99`) and document the choice in DECISIONS.md.

Defaults come from `mint.config` (section 7).

### 2.4 Cross-side calls and the facade (the key design)
Normal side rules (MINT0901 to MINT0904) forbid client code referencing a `@server` class. Remotes need an exception that stays safe:

- For every class with `@remote` functions the compiler generates a **shared facade module** `out/shared/<same relative dir>/<ClassName>Remotes.luau` containing: the typed stubs, the per-remote validators, the IR-derived metadata (qualified name, direction, options). Both sides may `require` it.
- When a file on the **opposite side** references class `X` and `X` has remotes, the auto-import imports **`XRemotes`** (bound to the identifier `X`) instead of reporting a side error. The facade's exported type contains only the remote functions, so in strict mode any other member access (`Shop.prices`, `Shop.new()`) is an analyzer error. Additionally the compiler reports `MINT1010` for the simple pattern `X.<name>` where `<name>` is not a remote of `X` (when not shadowed). Using `X` as a **type** from the opposite side stays an error (`MINT1011`, "class is server-only; only its remote functions are callable").
- References to classes without remotes from the opposite side keep the existing side errors. Shared files still cannot reference server/client classes (and cannot reference facades of one-sided classes... they may import the facade only if it lives in shared and the file is shared: allow it, since facades are shared modules, but the stubs require the right runtime side at call time and error with a clear message if misused).
- The class module itself requires its own facade to get validators and metadata and registers handlers in its epilogue: `Net.handle(Remotes.Buy, Shop.Buy)`.
- Facades import only shared data modules (enums/structs) and the runtime `Net`; never the class. No import cycles.
- Source maps: facade files are fully generated; map their ranges to the `@remote func` line in the `.mint` source (use the `generated` ranges mechanism). Runtime error messages from validators include `Class.Func`.

### 2.5 Loading
Handlers register when the class module loads. A class that has `@remote` members must be loaded even if nobody `require`s it:
- the compiler emits `out/<side>/MintRemotes.luau` exporting `load()` that requires every remote-handler class of that side;
- the generated bootstrap (server and client) calls it before startup phases;
- with `bootstrap = false` the user calls `require(...MintRemotes).load()`; document it.
Server remote instances are created by `Net` at load time; the client waits for them lazily (see 3.3).

---

## 3. Runtime: `Net` (in `runtime/`, shared module, `--!strict`)

All Roblox access goes through `Services` (so Lune tests can mock): add `Services.createRemoteEvent(name, unreliable)`, `Services.createRemoteFunction(name)`, `Services.remoteFolder()` or equivalent; `Players`, `RunService`, `ReplicatedStorage`.

### 3.1 Server side
- Folder `ReplicatedStorage.<remoteFolder>` (default `MintRemotes`, created once by `Net`). One `RemoteEvent` (or `RemoteFunction` for request/response, `UnreliableRemoteEvent` if enabled) per remote, **named by qualified name**, created when its handler registers, `Parent` set only after the connection is made.
- `Net.handle(spec, fn)`: connects `OnServerEvent`/`OnServerInvoke`. Handler wrapper order:
  1. rate limit (token bucket per remote per `Player`; table keyed weakly by Player; cleaned on `Players.PlayerRemoving`);
  2. argument count/type validation via the spec's validator (reject extra arguments: calling with more arguments than declared fails);
  3. call `fn(player, ...)` inside `pcall` (error isolation; warn with `debug.traceback`, never propagate);
  4. for request/response: validate nothing on the way out, return the value (or nil on error).
- Violations (rate exceeded, validation failed) fire `Net.Violation(player, remoteName, reason)` (a Mint-style Signal; fires in both debug and release but is itself rate-limited to avoid log spam). Debug mode also `warn`s with remote name, player name and reason. Release mode drops silently apart from the signal. Never kick automatically.
- Server to client stubs: `fireClient(spec, player, ...)`, `fireAllClients(spec, ...)`, `fireAllExcept(spec, except, ...)` (loop over `Players:GetPlayers()`).

### 3.2 Client side
- `Net.handle(spec, fn)` for server to client handlers: waits (in a spawned thread, `WaitForChild` with a generous timeout and a warning after it) for the remote instance, then connects `OnClientEvent`. In debug mode the client validates incoming arguments (a developer safety net); in release it trusts the server.
- Stubs `fireServer(spec, ...)` and `invokeServer(spec, ...)`. **In debug mode the stub runs the validator before sending and raises an error at the call site** (so the Studio stack trace points at the caller's `.mint` line); in release it sends directly (the server validates anyway).
- `invokeServer` implements a **timeout** (spec option, default `remoteTimeout`): run `InvokeServer` in a spawned thread, resume the caller on reply or on a `task.delay` timeout, return nil on timeout. Document that a timed-out call may still execute on the server.
- Remote instance lookup is lazy and cached; the first call after join may yield until the remote exists (the server creates remotes at its own load, which normally precedes any client request). Never busy-wait.

### 3.3 Race and lifecycle rules
- A client calling before the server has registered the remote yields in `WaitForChild` up to the timeout, then errors in debug / drops in release with a warning.
- Handlers registered twice for the same name: error at load (`Net.handle` asserts).
- `Net.reset()` for tests only (clears registries, disconnects).

### 3.4 Stats
Keep cheap counters per remote (calls, rejected, errors) readable through `Net.stats()`; allocation-free in release hot paths.

---

## 4. Types and validators

Validator generation maps the declared type to inline checks (no per-call table allocation for scalars):

| Type | Check |
|---|---|
| `number` | `type == "number"`, not NaN (`v == v`), not infinite, optional `min`/`max` |
| `string` | `type == "string"`, length <= `maxLen` (default `remoteMaxString`), valid UTF-8 optional flag off by default |
| `boolean` | `type == "boolean"` |
| `Vector2`, `Vector3` | `typeof` check, every component finite |
| `CFrame` | `typeof`, position and rotation components finite |
| `Color3` | `typeof`, components finite and in [0, 1] |
| Mint `enum` | value is one of the enum's strings |
| Mint `struct` | table (not array), each declared field validated recursively, **no unknown fields**, no metatable |
| `T?` | `nil` or `T` |
| `{T}` | table with array shape (keys `1..n` only), `n <= maxCount` (default `remoteMaxArray`), each element validated |
| literal unions of strings/numbers | membership check |

Everything else is `MINT1004`. Reject cyclic or shared-reference tables in structs/arrays (depth limit, default 4, `MINT1004` for deeper declared types). Validators must be pure and fast; golden-test the generated code.

---

## 5. IR (transport-independent)

The compiler builds one IR for the whole project and writes it to `.mint/remotes.ir.json` (outside `out/`) and into the class schema (`mint schema`). Shape (versioned, `"irVersion": 1`):
```
{ "remotes": [ {
  "id": 12,                         // index in sorted qualifiedName order; lives ONLY in the IR file and schema, never embedded in generated Luau (it would change files of unrelated classes when a remote is added and break incremental builds)
  order; both sides generate from the same IR in one build
  "qualifiedName": "Shop.Buy",
  "class": "Shop", "file": "src/shop/Shop.mint", "line": 14,
  "direction": "clientToServer" | "serverToClient",
  "target": "player" | "all" | "except" | null,
  "kind": "event" | "request",
  "reliable": true,
  "params": [ { "name": "itemId", "type": {"kind":"string","maxLen":32} }, ... ],
  "returns": { ... } | null,
  "rate": 30, "window": 1, "timeout": 10
} ] }
```
Generated code (facades, validators, `MintRemotes.load`) is produced **only from the IR** by a `RemoteEventBackend`; define the backend as a Rust trait so a future buffer backend implements the same trait. The numeric `id` must NOT appear in any generated Luau in this round; it is exposed only in the IR file and `mint schema` for a future backend.

---

## 6. Diagnostics (add to the catalog; regenerate `docs/ERRORS.md`)

Range 10xx. Each needs a code, message, location and fix line, a test with code/line/column, and an explain text:
`MINT1001` remote on non-static func; `1002` remote needs explicit side; `1003` missing/misplaced `player: Player`; `1004` unsupported type; `1005` enum/struct param not shared; `1006` bad `@remote(...)` arguments; `1007` duplicate remote name; `1008` return on server to client; `1009` `to` on a client to server remote; `1010` non-remote member used on an opposite-side class; `1011` opposite-side class used as a type; `1012` not allocated: a disabled plugin keeps reporting `MINT0121` (a gap in numbering is fine); `1013` handler declares `player` on a server to client remote; `1014` request/response return type unsupported. Plus warnings: `1101` remote with no parameter limits on strings/arrays (informational default applied).

---

## 7. Config additions (`mint.config`)

```
plugins = replication            -- enables @remote
remoteBackend = remoteevent      -- remoteevent | buffer (buffer: error "buffer backend is not implemented yet", not "unknown value")
remoteFolder = MintRemotes
remoteRate = 30                  -- calls per window per player per remote
remoteWindow = 1
remoteMaxString = 200
remoteMaxArray = 64
remoteTimeout = 10
```
Unknown keys keep failing with did-you-mean. The cache key must include these and the IR.

---

## 8. Milestones

### R0: Study and design doc
- [ ] Read `docs/MINT_IMPLEMENTATION_PLAN.md` sections 4 to 7 and 14, DECISIONS D036 to D041, the embedded Input/Component plugin code, the annotation argument parser, side checking, auto-import, bootstrap generation, and `Services`.
- [ ] Write `docs/REPLICATION.md` (design as implemented, IR spec, rules table, limitations, security notes) and log every decision that deviates from this plan in `docs/DECISIONS.md` with how to flip it.
- [ ] **Spike before any implementation:** build a minimal facade module plus an opposite-side class that uses it, analyze with luau-lsp under BOTH solver modes, and prove: (a) calling a remote type-checks, (b) accessing any non-remote member is an analyzer error, (c) a shared file importing a facade works. Record the result in `docs/REPLICATION.md`. If any of these fails, stop and write the alternative design in `docs/DECISIONS.md` before continuing.
**Accept:** doc exists; no code yet needed.

### R1: Syntax, rules, IR
- [ ] Parse/validate `@remote` and its arguments; enforce rules 2.2; new diagnostics with tests; schema (`mint schema`) lists remotes; IR file emitted; cache invalidation.
**Accept:** error fixtures for every code in section 6 (code, line, column); IR golden test.

### R2: Validators and facade generation
- [ ] `RemoteEventBackend` trait + implementation: facade module, validators, stubs, handler registration epilogue (line-preserving for the class file; facade is wholly generated), `MintRemotes.luau`.
- [ ] Goldens for each type in section 4; analyzer clean in both solver modes.
**Accept:** generated Luau passes `luau-lsp` strict in both solvers; golden tests for validators.

### R3: Runtime `Net`
- [ ] `Net` server and client (section 3), `Services` additions, rate limiting, violation signal, timeout logic, stats; runtime copied by dependency closure only when the plugin is used.
- [ ] Lune tests with mocked `Players`, `ReplicatedStorage`, remotes: validation reject/accept, rate limit refill, extra arguments, handler error isolation, request/response success/timeout/failure, `to = player/all/except`, client wait race, double registration, PlayerRemoving cleanup, violation signal throttling, debug vs release behavior.
**Accept:** runtime test suite green; both solvers analyze `Net` clean.

### R4: Cross-side auto-import and loading
- [ ] Facade import rule (2.4) in the project loader/auto-import; `MINT1010`/`MINT1011`; existing side errors unchanged for other classes; registry/bootstrap integration (2.5); manifest cleanup for facade/`MintRemotes` outputs; `--target lune` support (relative requires) so end-to-end tests can run.
**Accept:** project test: server class with remotes called from a client class and a shared module; client referencing a non-remote member fails; Rojo mapping/sourcemap analysis passes under both solvers. Also assert: the client target's `out/` contains no path or `require` of any `@server` class (client `MintRemotes.load()` requires only `@client` classes; facades never require the real class).

### R5: Diagnostics, source maps, tooling
- [ ] `mint check` blames the `@remote func` line for facade/validator analyzer errors; `mint map` works on facade lines.
- [ ] Extension: grammar highlights `@remote(...)`, snippets (`remote`, `remote-request`, `remote-client`), schema-driven completion of remote names after `ClassName.` on the opposite side, `Mint: Map Roblox error` works for facade traces. Keep extension tests (Node) green; VSIX still packages.
**Accept:** check/map regression tests; extension tests.

### R6: Example and end-to-end
- [ ] Extend `examples/combat` (or add `examples/shop`): `Shop` (server, `Buy`, `GetPrice`), `Hud` (client, `ShowMessage`, `Announce`), client code calling both, shared `enum`/`struct` parameter. Lune end-to-end (mocked network wiring client and server through the mock remotes) in debug and release; Rojo build; `mint check` clean.
**Accept:** `scripts/check-all.sh` green.

### R7: Docs and Studio pack
- [ ] `docs/LANGUAGE.md` section, `docs/GETTING_STARTED.md` mention, regenerated `docs/ERRORS.md`.
- [ ] `docs/STUDIO_TODO.md` entries **S26 and up** and a runnable test pack (paste-ready server Script and LocalScript, expected output, what to report):
  - S26 client to server `Buy` happy path, argument echo;
  - S27 validation rejection (send a NaN, an over-long string, a wrong type using a raw `RemoteEvent` fired from a test LocalScript), violation signal output, no handler call report how many Net.Violation signals fired;
  - S28 rate limit (burst above the limit, then refill) report how many Net.Violation signals fired;
  - S29 server to client `player`, `all`, `except` with two clients (Studio "Start" with 2 players);
  - S30 request/response, timeout when the handler yields forever, handler error returns nil and server keeps running;
  - S31 client calling before the server registers (join race) and player joining/leaving mid-calls;
  - S32 debug call-site error for invalid arguments and traceback line mapping to the `.mint` file;
  - S33 `UnreliableRemoteEvent` if implemented (payload limit behavior);
  - S34 performance sanity: 1k calls/second for 10 seconds, server frame time.
  - S35 a player leaves while `invokeServer` is pending: no leaked threads, no error on the server, rate-limit table entry cleaned (`Net.stats()`);
  - S36 violation flood: an exploiter-style loop firing invalid calls for 10 seconds; `Net.Violation` must be throttled (report signal count and server frame time).
**Accept:** docs consistent with behavior; final `scripts/check-all.sh` green.

### R8 (optional, only if time remains after R7)
- [ ] `reliable = false` (`UnreliableRemoteEvent`), only if it analyzes clean with the shipped definitions snapshot.
- [ ] Debug-mode introspection: `Net.dump()` listing registered remotes and last violations.

---

## 9. Security checklist (verify each, with a test or a documented limitation)
1. The server never trusts the client's values: all parameters validated before the handler runs; `player` comes from the engine, never from arguments.
2. Handlers cannot be reached by names the compiler did not generate (the server ignores unknown remote instances; only registered handlers connect).
3. A malicious client cannot crash the server: validator errors, handler errors and oversized tables are contained; no unbounded loops over client-sized data (limits enforced before iteration).
4. Rate limiting is per player per remote and cannot be bypassed by calling a different remote (each has its own bucket; also provide an optional global per-player cap config `remoteRateGlobal`, default off, only if cheap to add).
5. Errors from server handlers are never sent back to the client.
6. Request/response cannot leak server errors or partially initialized values.
7. Document the known limits: no replay protection, no ordering guarantees across different remotes, remotes created at load (a late-loaded class registers late), exploiters can still fire any remote the server exposes, so the handler must still apply game rules (ownership, cooldowns, distance).

## 10. Round 2 hooks (design notes only, no code)
Keep the IR extensible for `@replicated` (field sync) and instance remotes: the IR remote entry may later carry `"scope": "static" | "instance"` and the module-level registry in `Net` must not assume statics only. Reserve the annotation name `@replicated` (still `MINT0121`/disabled). Required future decisions: network id allocation for objects, authority (server only), join snapshots, per-player interest filtering, replicated Destroy, and a buffer backend implementing the same trait.

## 11. Final checklist
`scripts/check-all.sh` green; docs/STUDIO_TODO.md also marks the pinned-version check passed on the owner machine (Rust 1.99.1, Lune 0.11.1, Rojo 7.7.1, luau-lsp 1.70.1). `docs/PROGRESS.md` has the replication summary and exact resume point; `docs/DECISIONS.md` has every deviation; `docs/STUDIO_TODO.md` has S26 and up in tiers; everything committed and pushed. Final reply: milestones done, anything not done, the first three Studio tests the owner should run.
