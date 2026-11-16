# Replication: next decisions

Round 3 does **not** implement interest filtering, a buffer backend or unreliable
fields. Current replication sends reliable table payloads; it is not a security boundary
for secrets or client authority. Server-side validation remains necessary. Per-class
rates and per-class measurement reports are not yet implemented (D084).

## Measure before choosing

Measure idle and loaded on the same machine with silent clients at the target player,
object and field counts. Compare flush and client apply cost to the owner's frame budget,
and compare estimated traffic with Roblox Network stats. Owner-defined thresholds remain
to be established in Studio; do not infer a budget from sandbox timings. Build interest
filtering first when flush/apply exceeds the frame budget at the target object count, or
replication dominates traffic in Network stats. Consider buffer encoding when bandwidth
or serialization cost remains limiting after relevance has been addressed. Consider an
unreliable path only for frequently changing state that tolerates loss and reordering.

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
