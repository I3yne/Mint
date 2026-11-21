# Replication: next decisions

Round 3 does **not** implement interest filtering, a buffer backend or unreliable
fields. Current replication sends reliable table payloads; it is not a security boundary
for secrets or client authority. Server-side validation remains necessary. Per-class
Heartbeat rates and measurement reports are implemented; Studio measurements are
still pending (the old D084 rate limitation is superseded).

## Measure before choosing

Measure idle and loaded on the same machine with silent clients at the target player,
object and field counts. Compare flush and client apply cost to the owner's frame budget,
and compare estimated traffic with Roblox Network stats. Owner-defined thresholds remain
to be established in Studio; do not infer a budget from sandbox timings. Build interest
filtering first when flush/apply exceeds the frame budget at the target object count, or
replication dominates traffic in Network stats. Consider buffer encoding when bandwidth
or serialization cost remains limiting after relevance has been addressed. Consider an
unreliable path only for frequently changing state that tolerates loss and reordering.

## Report semantics and approximation

`Replication.report()` returns the per-class rows also exposed as
`Replication.stats().classes`. `objects` is a current live-object/replica gauge;
ops, values and estimated bytes per second are totals since the last
`Replication.resetReport()` divided by elapsed wall time. Server counts each
actual player transmission, including snapshots and destroys; clients count
applied ops. Class `flushMicros` measures CPU time building object ops (not all
shared batching/transport overhead); `applyMicros` measures CPU time decoding
per-class operations (not deferred signal callbacks). Per-second variants divide
those totals by the window. For whole-flush costs use `takeFlushWindow()`.

Estimated payload bytes are **not Roblox wire bytes**: numbers/operation header
values 8, boolean 1, strings length plus 4, Vector2 8, Vector3/Color3 12, CFrame
48, and tables 4 plus recursive key/value estimates (maximum depth 8). No network
framing, compression or engine overhead is included; compare to Network stats.
`replicationReport = N` prints rows every N seconds only in debug; 0 disables it.
The counters remain available in release for controlled measurements. In Roblox,
rate windows use `time()` (wall time); headless environments without it fall back
to `os.clock`, so their per-second figures are not representative Studio results.
Per-class rates use accumulated Heartbeat delta; explicit `Replication.flush()`
is an immediate flush independent of that schedule. Destroy cancels an unsent
create and remains immediate after a sent create.

## Buffer design notes, not an implemented wire format

A candidate encoding uses f32x3 Vector3; CFrame position f32x3 plus a compressed
quaternion; enum indices; struct fields in IR order; length-prefixed strings; and a nil
mask. Per-field numeric precision would need an explicit IR/config option and documented
range/error behavior. The Ready handshake should carry protocol version and IR hash;
a mismatch must disable replication for that client with a clear error rather than apply
incompatible fields. These choices need measurements and compatibility tests first.

## Unreliable design notes

A possible UnreliableRemoteEvent path would use latest-wins values, per-stream sequence
numbers, periodic reliable resynchronization and a payload cap. It must handle loss,
reordering, wraparound, late joins and object destruction without resurrecting stale
state. None of this is built or measured yet.

`@replicated` with `@ready var` remains MINT1205: ready fields are initialized later
than registration/snapshot assumptions and are not supported by the current protocol.
