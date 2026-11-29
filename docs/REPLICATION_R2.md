# Mint replication, Round 2: `@replicated`

This document describes replication of **instance fields** from server to client as
implemented in this tree. It extends [REPLICATION.md](REPLICATION.md) (Round 1,
`@remote`) and follows [MINT_REPLICATION_R2_PLAN.md](MINT_REPLICATION_R2_PLAN.md).

Where this document and the code disagree, the code is right and this document is a
bug. Each section says what is covered by a test, so a reader can tell a claim from a
measurement.

**Verification status.** The runtime (`runtime/Replication.luau`) is covered by
`tests/runtime/replication.test.luau`, 78 checks, including one that wires a real server
runtime to two real client runtimes over a player-addressed transport. The compiler side
has unit tests in `crates/mint-core/src/replication.rs` and
`crates/mint-core/src/body/replication.rs`, and integration tests in
`crates/mint-core/tests/replication*.rs` (32 in `replication_build.rs` alone).

Everything here was re-run at HEAD: `scripts/check-all.sh` exits 0 — 244 Rust tests,
fmt, clippy at `-D warnings`, both examples under `mint check`, Rojo, both luau-lsp
solver flags and the Lune scenario, in debug and release.

The two paragraphs above are the state when this document was first written (Round
2); the counts are of that time and are not kept current here.

**What that does not cover, and what has happened since.** Every runtime assertion
above runs in Lune against faked `RunService`, `Players` and `RemoteEvent`s. The §7
diagnostic table is covered by error fixtures (each code has one that asserts both the
code and the span). The *engine* behaviour (replication ordering of the RemoteEvent
itself, `WaitForChild` at startup, and whether a debug write raises at the caller's line
inside Studio rather than only in the harness) can only be seen in Roblox Studio, and
that is the owner's. When this was first written no Mint output had run in Studio. That
is no longer so, and the record is `docs/STUDIO_TODO.md`:

- Session A of the S39 to S48 pack (2026-11-04, two clients, debug) passed none of its
  planned sections and found four bugs that the headless tests had missed; each was
  fixed and got a headless test with a negative control. The pack was not recorded as
  re-run in full afterwards.
- The Round 3 sitting (2026-11-16) ran the replication of `examples/arena` in Studio
  with two clients in a debug build and one client in a release build: replicated
  Systems and bound views in step (S51), view clean-up (S52), late join (S53), two
  class rates (S56), a load of 40 objects (S58) and the registry after clean-up (S60).
- Never run in Studio: the same player leaving and joining again, a server that kicks a
  player, the replication measurement (S49), more than two clients.

## Security statement

**Every replicated field is visible to every client. Never replicate secrets.**

The server never accepts state from a client. The only client-to-server message is the
`Ready` handshake. The server reads nothing from it (the listener takes the player and
ignores every argument) and it is idempotent: `onReady` in `runtime/Replication.luau`
returns at once for a player it already tracks, so a player gets one snapshot however
often the message arrives. It is **not rate-limited by the server**: there is no counter
and no time window. The interval between repeats (3 s, 10 sends) is kept by the client's
own code, `Replication.sendReady`, which a hostile client need not run. A client that
never sends `Ready` receives nothing.

## 1. Declaring a replicated field

```
--!strict
@server
className Enemy

@replicated var hp: number = 100
@replicated var pos := Vector3.zero
@replicated var loot: {string} = {}
var aiTimer := 0                          -- not replicated
```

`@replicated` targets a `var` field of an instance class, or the class header for
options. It is not valid on a `static` field, a `private` field, a `@ready var`, a
function, or a class that is not `@server`; each of those has its own diagnostic
(see §7). A class that extends a replicated class is replicated too, and must be
server-side.

At most **32** replicated fields per class, counting inherited ones, because the wire
format uses a 32-bit field mask.

## 2. Which writes are captured

The compiler rewrites writes to replicated fields, the same way it rewrites reactive
ones: it inserts text at byte offsets and never reprints the body, so **line numbers
are preserved**. A diagnostic inside a generated file still points at the `.mint` line.

Captured forms:

| Form | Example | Effect |
|---|---|---|
| assignment | `hp = 1` | compare for scalars, mark dirty |
| compound | `hp += 1` | same |
| in-place index | `loot[#loot + 1] = "gold"` | mark dirty |
| in-place member | `pos.x = 4` | mark dirty |
| mutating call | `table.insert(loot, "gem")` | mark dirty |
| explicit | `replicate(loot)` | mark dirty |

Scalars are compared and mark dirty only when the value changed. Tables are marked
dirty on every write form and the whole value is sent, because comparing a table
would cost more than sending it.

**Not captured, by construction:** writes through an alias (`local e = self; e.hp =
1`), writes from another class, and writes from code the compiler does not see (for
example the Command Bar). These are undetectable in release. Debug builds carry a
**desync auditor** that compares live values against a shadow of the last value sent
and warns once per `(class, field)`.

Multi-assignment involving a replicated field (`hp, x = 1, 2`) is rejected with
MINT1207 rather than instrumented, matching `reactive`'s existing limit.

## 3. Lifecycle

- `Enemy.new()` assigns the next id and registers the object. The Create op is built
  at the next flush from the **current** values, so values assigned in `_init` and
  `_ready` are included and only one Create is sent.
- `Destroy()` queues a Destroy op and unregisters. Destroying before the first flush
  cancels the Create — nothing is sent.
- Ids increase monotonically and are **never reused**. A pooled object that is
  recycled gets a Destroy for its old id and a Create with a new one, so a client
  never applies an update meant for a previous life of that object.
- Writes before registration and writes after `Destroy` are ignored.

## 4. Wire format

One `RemoteEvent`, one flat array argument per batch. Flat arrays are used because a
buffer backend can replace this transport later without changing the semantics: the
same ops, the same field masks, just varints instead of tables.

```
CREATE = 1, classKey, objId, mask, nilMask, v1..vn
UPDATE = 2, objId, mask, nilMask, v1..vn
DESTROY = 3, objId
SNAPSHOT_DONE = 4
```

`mask` has a bit set per replicated field included in this op. `nilMask` is the subset
of those bits whose value is `nil`; those slots are **omitted from the array**, because
a `nil` inside an array truncates it in Luau. Values follow in field-index order.

`classKey` is a stable 32-bit FNV-1a hash of the class's qualified name. It is *not*
an index into a sorted list: a sorted index would change the generated files of
unrelated classes whenever a class is added, and Round 1 forbids that churn.

Batches larger than `replicationMaxBatchValues` are split **on op boundaries**, order
preserved (D074). Each op's length comes from its own header — `5 + popcount(mask &
~nilMask)` for a Create, `4 + ...` for an Update, 2 for a Destroy, 1 for
`SNAPSHOT_DONE` — so a receiver never has to look past one op to size it. An op is
never split: an Update's values follow a header whose mask is also in the array, so
half an Update cannot be read. A single op larger than the limit therefore goes whole,
which is the one case where a message can exceed the configured ceiling.

## 5. Joining

1. The client sends `Ready` after `Mint.started`, so gameplay code can connect to
   `Added` first. It sends `Ready` 10 times, 3 s apart, because the server listener
   may not exist yet on the first call. The sends do not stop when the first batch
   arrives; the server ignores every `Ready` after the first from a tracked player.
2. The server records the ids of objects that are alive **and already flushed** into
   a pending list, then sends them as CREATE ops read from *current* values, in chunks
   of `replicationSnapshotChunk` objects, one chunk per heartbeat, ending with
   `SNAPSHOT_DONE`. Objects created after the snapshot began reach the client through
   normal broadcast, so nothing is sent twice.
3. While a player is syncing, broadcast ops for objects not yet in that player's
   synced set are dropped: the later snapshot chunk carries the current value, or the
   object is gone and is skipped.

A client cannot skip an op of a class it does not know, so the generated client
bootstrap loads the spec of every replicated class eagerly.

## 6. Client API

The shared module for a class with remotes and/or replicated fields gains:

- `Added`, `Removed`, `Destroyed` signals;
- `onEach(fn)` — calls `fn` for existing replicas and for future ones;
- `getAll()`, `getById(id)`, `count()`;
- the **replica type**: `Id` plus the replicated fields, each with a
  `<Field>Changed(new, old)` signal, and no methods.

Signals fire **after the whole batch has been applied**, so a handler sees a
consistent world. `Added` fires after the replica's fields are fully set.

Replicas are read-only by design, in two layers:

- **The compiler** rejects a client write it can see (MINT1209): a write to a replicated
  field from `@client` code is a compile error.
- **The runtime** handles any write the compiler cannot see (through an alias, or a
  `Replication`-level call). It differs by build:
  - **Debug:** the write raises at the caller's line, with a traceback that names the
    `.mint` source. The auditor and the shadow table also run here.
  - **Release:** client replicas are **plain tables** (no proxy; the R2 decision). A
    write succeeds and changes only this client's copy. It is **never sent to the
    server**, and the server never reads client state, so the server's value does not
    change and no audit or error is logged. The local value diverges from the server
    until the server next updates that field, and that update overwrites it.

**Rule for client code:** never trust client memory for server state. A value a client
reads from a replica is the server's value only as of the last update the client
received. A client that needs the server to change something sends an intent with
`@remote`, and the server writes the field.

The probe's release checks (S43, S43b) assert this model: the write does not raise, the
server's value is unchanged, the server logs no audit or error, and after the server
changes the field again the client shows the server's value.

## 7. Diagnostics

| Code | Meaning |
|---|---|
| MINT1201 | `@replicated` on a non-`var`, static, private, or `@ready` member |
| MINT1202 | replicated class is not `@server` |
| MINT1203 | unsupported replicated field type |
| MINT1204 | more than 32 replicated fields, inherited included |
| MINT1205 | `@replicated` combined with `@ready` |
| MINT1206 | external write to a replicated field |
| MINT1207 | unsupported write form to a replicated field |
| MINT1208 | `replicate(...)` misuse |
| MINT1209 | client code writes a replica field |
| MINT1210 | reserved or colliding field/API name |
| MINT1211 | bad `@replicated(...)` arguments |
| MINT1212 | user code uses the reserved `__r` prefix |
| MINT1213 | two replicated classes share a `classKey` |
| MINT1214 | possible external write to a replicated field name (warning) |

External-write checks cover syntactically visible assignments (including compound
assignments and literal-string indices) through simple local or parameter receivers.
An explicitly typed replicated class produces MINT1206; an unknown/union receiver
with a matching field name produces the conservative MINT1214 warning. Lexically
shadowed locals and explicitly unrelated receiver types are distinguished. This is
not general alias, escape or interprocedural analysis: complex receiver expressions,
in-place mutation through a nested alias, and writes in plain Luau modules may still
escape. Use methods on the owning object; the debug auditor remains a fallback.


## 8. Limits

- **Secrets are public.** Every replicated field reaches every client.
- **No interest filtering.** Every client sees every object; a `relevantTo` hook is
  reserved but not implemented.
- **Alias writes are undetectable in release.** Use the debug auditor.
- **Whole-value tables.** Marking a struct or array dirty sends the entire value.
- **32 replicated fields per class**, inherited included.
- **Reliable, ordered, one RemoteEvent.** No prediction, no rollback, no
  client-authoritative fields.
- **Ids are server-session local.** 2^53 objects would be needed to overflow the
  counter, so overflow is not handled.

## 9. Hooks for later rounds

Design notes only, no code:

- **Interest filtering** — `relevantTo(player)` per class, making the IR `visibility`
  field an enum instead of `"all"`. The per-player filter used while a client is
  syncing is the seed for it.
- **Buffer backend** — a second `RemoteEventBackend` implementation. The flat wire
  format maps directly to varints and type-driven encoding.
- **Named singleton ids** — reserve a part of the id space.
- **Unreliable fields** — would need periodic full resynchronisation.

## 10. Configuration

```
replicationRate = 20              -- default flush rate in Hz, per-class override
replicationSnapshotChunk = 50     -- objects per snapshot message
replicationMaxBatchValues = 2000  -- split batches above this
replicationAudit = 5              -- debug only, seconds; 0 disables
```

These keys are part of the cache key, so changing one rebuilds.
