# Replication: `@remote`

This is the design as implemented. It covers the round-1 scope in
`MINT_REPLICATION_PLAN.md`: typed, validated network calls between a `@server`
class and a `@client` class, with a shared generated facade so each side calls a
remote with ordinary method syntax.

Everything here is decided; `DECISIONS.md` D056 onward records why, and how to
change each choice. What this round deliberately does **not** do — and the four
seams a later round would build on — is in §9a, so the limits are read as part
of the design rather than discovered one at a time.

## 1. What exists

`@remote` on a **`static func`** in a class with an explicit `@server` or
`@client` side declares a network call. The class side decides the direction:

| Class side | Direction | Handler runs on | Callable from |
|---|---|---|---|
| `@server` | client to server | the server | client code, through `ShopRemotes` |
| `@client` | server to client | the client | server code, through `HudRemotes` |

```mint
--!strict
@server
className Shop

static var Prices: {[string]: number} = {}

@remote
static func Buy(player: Player, itemId: string, count: number)
    -- `player` is the sender, supplied by the engine. Never trust the rest.
end

@remote(timeout = 5)
static func GetPrice(player: Player, itemId: string): number
    return Prices[itemId] or 0
end
```

```mint
@client
className Hud

@remote(to = player)
static func ShowMessage(text: string)
    -- runs on one client when the server calls Hud.ShowMessage(target, text)
end

@remote(to = all)
static func Announce(text: string) end

@remote(to = except)
static func PlayerJoined(name: string) end
```

Call sites never mention the transport:

```mint
-- client code
Shop.Buy("sword", 1)                     -- fire and forget
local price = Shop.GetPrice("sword")     -- yields; number?, nil on timeout

-- server code
Hud.ShowMessage(player, "Welcome")       -- to = player: target first
Hud.Announce("Round start")              -- to = all: no target
Hud.PlayerJoined(excluded, "Bob")        -- to = except: skipped player first
```

The first argument of a client-to-server handler is always `player: Player`, and
it is never sent over the wire: the engine supplies the real sender, so a client
cannot spoof it. The generated stub omits it, which is why the call reads
`Shop.Buy("sword", 1)` rather than `Shop.Buy(player, ...)`.

## 2. The facade (why opposite-side calls are safe)

Normally a client file cannot reference a `@server` class (MINT0901) and vice
versa. Remotes need an exception that does not weaken that rule, so for every
class that declares remotes the compiler generates a **shared facade module**:

```
out/shared/<dir>/ShopRemotes.luau
```

The facade contains the typed stubs, the validators, and the per-remote
metadata. Its **exported type contains only the remote functions**. When a
client file writes `Shop.Buy(...)`, the auto-import binds `Shop` to
`ShopRemotes`, and the analyzer then enforces the rest:

- calling a remote type-checks, including argument and return types;
- touching anything that is not a remote (`Shop.Prices`, `Shop.new()`) is an
  analyzer error, and the compiler also reports `MINT1010` for the simple
  `Class.Member` pattern so the error appears without opening `out/`;
- using the class as a *type* from the opposite side is `MINT1011`.

The facade never requires the class module and never requires a data module from
a one-sided side, so there is no import cycle: it depends only on shared data and
the runtime `Net`.

The R0 spike below is what proved this holds in the analyzer rather than only in
theory.

## 3. Runtime `Net`

`runtime/Net.luau` is a shared module. All Roblox access goes through
`Services`, so Lune tests can substitute fakes.

Server side:

- one `RemoteEvent` per event remote, one `RemoteFunction` per request remote,
  named by qualified name (`Shop.Buy`), inside `ReplicatedStorage.MintRemotes`;
  the instance is parented only after its connection exists, so a client never
  finds a remote that cannot answer;
- `Net.handle(spec, fn)` wraps the handler in this order — **rate limit, then
  validate, then `pcall`** — so a rejected call never reaches user code and a
  user error never reaches the client;
- violations (rate exceeded, validation failed) fire `Net.Violation`, which the
  game may use for its own policy. Mint never kicks anyone.

Client side:

- `fireServer` / `invokeServer` stubs; in **debug** the stub validates before
  sending and raises at the call site, so the Studio traceback points at the
  caller's `.mint` line;
- `invokeServer` implements its own timeout by counting slices of `task.wait`
  and returning `nil` when they run out — a timed-out call may still run on the
  server, which is documented. It never resumes the caller: a watcher publishes
  the result and the caller collects it on its own wake-up, because resuming a
  thread parked in the task library is an error on Roblox (D064). The first of
  {reply, timeout} wins, so a late reply cannot overwrite a returned result;
- handlers wait for their remote with `WaitForChild` (never a busy loop).

## 4. Types and validators

Generated inline per parameter, in this order, with no table allocation for
scalars:

| Type | Check |
|---|---|
| `number` | `type == "number"`, finite (rejects NaN), optional min/max |
| `string` | `type == "string"`, `#v <= maxLen` |
| `boolean` | `type == "boolean"` |
| `Vector2`/`Vector3`/`CFrame`/`Color3` | `typeof`, every component finite; `Color3` in [0, 1] |
| Mint `enum` | membership in the enum's values |
| Mint `struct` | table, no metatable, **exact** field set (`hasExactFields` walks the keys and compares the count, so an extra key is rejected, not just a missing one), each field recursively |

A metatable cannot cross a remote: Roblox's own documentation says "if a table has a metatable, all of the metatable information is lost in the transfer". So the `no metatable` check can only ever fire on the **sending** side, before serialization — which means it fires on a client in debug mode and never on the server. A client that sends `setmetatable({...}, {})` in release delivers a plain table that passes every server check. This is not a hole to close (the metatable is dropped, so nothing dangerous arrives); it is a reason not to treat the metatable case as a server-side security test. See D068.
| `T?` | `nil` or `T` |
| `{T}` | array shape only, `#v <= maxCount`, each element |
| `Instance` | **rejected** (`MINT1004`): send an id and look it up |

Depth is limited, so a cyclic or deeply nested declared type is a compile error
rather than a runtime surprise.

## 5. IR

One project-wide IR, written to `.mint/remotes.ir.json` and included in
`mint schema`. Generated code comes only from the IR, through a
`RemoteEventBackend` trait, so a buffer backend can be added without changing
syntax. The numeric `id` exists only in the IR file and the schema — never in
generated Luau, so adding a remote does not rewrite unrelated classes.

## 6. Loading

A class with remotes must load even if nothing `require`s it, because loading is
what registers its handlers. Each side gets `out/<side>/MintRemotes.luau` whose
`load()` requires exactly the remote-handler classes of that side; the generated
bootstrap calls it before the first startup phase. With `bootstrap = false` the
user calls it — documented in `LANGUAGE.md`.

A server-to-client remote is a special case: its *handler* is on the client, so
nothing on the server calls `Net.handle` for it, and `Net.fireClient` looks the
instance up by name and drops the message when it is missing. The server loader
therefore also requires the facade of a class whose remotes all point away from
the server — that facade call runs `Net.declare(spec)`, which creates the remote
instance on the server only. Without it every server-to-client remote would be
silently dead. `Net.declare` is a no-op outside the server, so the client can
require the same module safely.

## 7. Configuration

```
plugins = replication
remoteBackend = remoteevent      -- `buffer` errors as not implemented yet
remoteFolder = MintRemotes         -- emitted as Net.setFolderName by the loader
remoteRate = 30                  -- calls per window, per player, per remote
remoteWindow = 1
remoteMaxString = 200
remoteMaxArray = 64
remoteTimeout = 10
```

## 8. Security checklist

| # | Property | How it holds |
|---|---|---|
| 1 | The server never trusts client values | every parameter validated before the handler; `player` comes from the engine |
| 2 | Only compiler-generated names reach handlers | only registered names connect; unknown instances are never read |
| 3 | A client cannot crash the server | validation, `pcall` isolation, and limits enforced before iteration |
| 4 | Rate limits are per player per remote | one token bucket per (remote, player), weakly keyed and cleaned on `PlayerRemoving` |
| 5 | Server handler errors never return to the client | `xpcall` result is discarded; a request returns `nil`; in debug the server warns `[mint net] <Remote> handler error: <message>` followed by the traceback frames, with the message appearing once (D069) |
| 6 | Requests cannot leak partial values | the handler's return is passed through only on success |

Known limits are listed once, in [§9a](#9a-known-limitations-and-the-round-2-hooks),
rather than restated here where the two copies would drift. The three that
change how a handler must be written:

- an exploiter can still fire any remote the server exposes, so **handlers must
  enforce game rules** — ownership, cooldown, distance — because validation only
  checks types and bounds, not intent;
- a class loaded late registers late, so a remote is not necessarily handled on
  the first frame;
- there is no replay protection and no ordering guarantee across different
  remotes.

## 9. Optional extras

**`reliable = false`** puts that remote on an `UnreliableRemoteEvent`. It is for
state that is re-sent constantly and where a lost packet is better than a stale
one — a position update, a health bar. The generated facade, the validators and
the arity are identical; only the instance class changes, and `Net.handle`
picks it from the same `reliable` field the spec already carries. Verified to
analyze clean under both solvers and to pass the end-to-end harness; it is
opt-in per remote because dropping a message is a behaviour change, not a
tuning knob.

**`Net.dump()`** returns a sorted, human-readable report of every registered
remote — kind, rate, timeout and call/reject/error counts. It is what to paste
into a bug report; `Net.stats()` is the table form for code. Nothing in the
runtime calls it, so a release build that never uses it carries only the
function.

## 9a. Known limitations and the Round 2 hooks

Everything below is a **known limitation of the shipped feature**, written down
so it is a decision rather than a surprise. None of it is a Round 2 feature:
Round 2 has not been started.

### Known limitations

- **No replay protection, and no ordering guarantee across different remotes.**
  Two remotes have no relative order, so a handler that reads a value another
  remote just wrote must tolerate seeing it a frame later; do not build a
  cross-remote protocol that assumes otherwise. Mint adds no sequencing of its
  own on top of the transport. Nothing stops a captured payload being replayed,
  which is why a handler that cares must carry an idempotency key.
- **Validation is not authorisation.** It checks types and bounds; it cannot know
  whether this player may move that item. Handlers still enforce game rules —
  ownership, cooldown, distance — because an exploiter can fire any remote the
  server exposes.
- **A class loaded late registers late, and an early call waits.** A remote has
  no handler until its loader runs. A client that calls before the instance
  exists yields in `WaitForChild(spec.name, spec.timeout)` and raises
  `remote <Name> is not available` if it never appears — the call is never
  silently dropped, and a client is never left busy-waiting. A *server* that is
  called before its handler is registered has nothing to receive it, so a class
  must load before a client can rely on it.
- **A request returns `nil` for three different failures** — timeout, validation
  failure and handler error — deliberately, so a handler cannot be probed for
  the difference. The cost is that a caller cannot retry only on timeout; a
  request that must be retried should carry an idempotency key.
- **A late request is not cancelled.** A timed-out `invokeServer` still runs on
  the server; the client just stops waiting. Handlers should be idempotent or
  guard on a request id.
- **Rate limits are per (remote, player) and in-process.** They are a
  misbehaving-client guard, not a resource guarantee: a client with many remote
  ids still consumes a token from each bucket.
- **`rejected` on the server counts only what the server saw.** In debug the
  client validates first, so a bad payload is rejected before it leaves and the
  server's counter stays 0. `rejected 1` needs a release build (S38).
- **Vendor typing.** Unchanged Trove and SignalPlus report upstream analyzer
  warnings; they are not patched to silence them (S16, S17).
- **`read` is off by default** because Studio's solver rejects the modifier
  (D048); `read` is not emitted for Roblox targets.

### Round 2 hooks

These are the seams a second round would build on. Each exists in the code
today; none is reachable from a `.mint` file, so none changes behaviour yet.

| Hook | What exists now | What Round 2 would add |
|---|---|---|
| **IR `scope`** | `Remote` carries `class`, `file`, `line` and a sorted `id` (`MINT_REPLICATION_PLAN.md` §5). Nothing in the IR distinguishes a *project-wide* remote from a *class-local* one, because the unit today is always the class | a `scope` field, so a remote can be declared once and shared by classes instead of per class |
| **Network ids** | `Remote.id` is an index in sorted `qualifiedName` order, and it lives **only** in the IR file and the schema — never in generated Luau, deliberately: emitting it would rewrite unrelated classes whenever a remote was added and break incremental builds (the plan's own note in §5) | a stable id derived from the qualified name, so two builds of the same source agree and a remote can be addressed without its string name |
| **Reserved `@replicated`** | **Measured, not assumed.** With `plugins = replication`, `@replicated var Count: number = 0` **builds clean**, and the generated class differs from the same file without the annotation in nothing but one blank line: `Count` is an ordinary field in the exported type and the constructor, and no replication code exists. There is no replication code, no validator and no runtime behaviour. With the plugin disabled the same annotation is `MINT0121` "`@replicated` needs the replication plugin enabled". So the name is *accepted and inert*: writing it documents an intent the compiler does not act on | a real annotation for declaring a replicated data field, with its own sync codegen, validator and join snapshot |
| **Buffer backend** | `trait Backend` with `RemoteEventBackend` as the only implementation (`remote_backend.rs`); `BackendKind` documents `buffer` as reserved, and config rejects the value with "the buffer remote backend is not implemented yet". The plan lists it as a non-goal for this round and requires that the numeric `id` stay out of generated Luau so a backend can arrive later (§5, §22) | a `RemoteBufferBackend` implementing the same two `Backend` methods, plus the runtime side of a buffer transport |

The important property of the last row is that it is **already** a seam: the
generated facade calls `Net.fireServer` / `Net.invokeServer` and never touches
an instance, so a second transport changes the runtime and the backend, not
every call site nor the facades' shapes.

## 10. Spike result (R0)

`spikes/replication/` contains the throwaway proof, run by
`spikes/replication/run-spike.sh`:

- `facade/ShopRemotes.luau` — the facade shape, exporting only stubs;
- `facade/ClientCaller.luau` — opposite-side calls that must be clean;
- `facade/SharedUser.luau` — a shared module importing the facade;
- `negative/Neg.luau` — non-remote access and class-as-type, which must error.

Result under both solvers is recorded in section 10.

## 11. Spike findings

Run with `bash spikes/replication/run-spike.sh` (luau-lsp 1.70.1, the shipped
definitions snapshot, a `rojo sourcemap` of a real project). Both solvers were
exercised via `--flag:LuauSolverV2=true|false`.

| Claim | Old solver | New solver |
|---|---|---|
| (a) client calls `Shop.Buy` / `Shop.GetPrice` through the facade | clean | clean |
| (c) a **shared** module imports the facade and calls a stub | clean | clean |
| (b) `Shop.Prices` (non-remote field) | `TypeError: Key 'Prices' not found in table 'Facade'` | same |
| (b) `Shop.new()` (non-remote method) | `TypeError: Key 'new' not found in table 'Facade'` | same |
| (b) `local x: Shop` (class as a type) | `TypeError: Unknown type 'Shop'` | same |

Three findings worth keeping:

1. **The design holds.** Exporting a facade as an explicit `export type Facade`
   and casting the return (`return facade :: Facade`) makes every non-remote
   member a hard analyzer error, in both solvers, with no reliance on lint
   behaviour. The opposite-side call is fully typed, including the `number?`
   return.
2. **Requires need a sourcemap.** A `require` of a sibling module only resolves
   when luau-lsp is given `--sourcemap`; without one it reports `Unknown
   require: unsupported path` and then cascades into `Key 'X' not found in
   external type 'Instance'`. Mint always generates a sourcemap for `mint
   check`, so this constrains the *spike harness*, not the feature — but any
   test that analyzes generated facades must supply one.
3. **The old solver is stricter about the sourcemap path but not about the
   facade.** With the sourcemap present the two solvers agree exactly on all
   three negative cases, so there is no need to special-case either.

No fallback design is needed; R1 proceeds as planned.
