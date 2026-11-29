# The replication model

How `@replicated` fields get from the server to the clients. For how to use them, see [Replicated fields](../guide/replicated-fields). For what this does and does not protect, see [Replication and security](./security).

## One direction

State goes from the server to the clients, never back. The only message a client sends for replication is "ready", which carries no data. A client that wants to change something calls a [remote](../guide/remotes), and the server decides.

## Objects, ids, classes

- Every object of a replicated class gets an id when it is created: a positive integer chosen by the server. Ids are never reused within a server session. A pooled object that is destroyed and reused gets a new id, so an update for the old life of the object can never land on the new one.
- A client holds a *replica* per object: a table with the id and the replicated fields. Replicas are read-only; in a debug build a write raises an error, in a release build it changes only that client's copy until the next update overwrites it.
- A replicated System has no objects: there is one value per field, and clients read it through the System's name.

## What is sent, and when

The server keeps a list of changes and sends them in batches, `replicationRate` times per second (default 20; a class can set its own rate).

| Operation | When | Content |
|---|---|---|
| create | the first flush after `new` | the class, the id and the current value of every replicated field, so what `_init` and `_ready` assigned is included |
| update | a flush after a field changed | the id and the fields that changed |
| destroy | after `Destroy` | the id |

An object that is created and destroyed between two flushes is never sent.

A changed field is sent whole. For a number that is the number; for a table it is the entire table, every time. Keep replicated tables small.

Everything travels on one reliable, ordered `RemoteEvent`. There is no prediction, no rollback and no interpolation.

## Which writes are seen

The compiler finds writes to replicated fields in your code and marks the field as changed at that place: plain and compound assignments, writes to a member or an index of the field, and `table.insert` and `table.remove` on it. A plain assignment is compared first, so assigning the same value sends nothing.

Two kinds of write cannot be found by reading the source: a write through another name for the same table, and a write from ordinary Luau outside the class. For the first, call `replicate(field)` after the change. In a debug build an audit compares, every `replicationAudit` seconds, what was sent with what the fields hold, and warns once per class and field. **In a release build nothing detects such a write**: the clients keep the old value.

## Joining

1. When a client has finished start-up it sends "ready" ten times, three seconds apart, because the server may not be listening yet at the first one. The server acts on the first and ignores the rest.
2. The server sends a snapshot: a create operation for every live object, from the current values, in chunks of `replicationSnapshotChunk` objects per frame, then a marker that the snapshot is complete.
3. Changes made during the snapshot to objects the client does not have yet are not sent separately; the snapshot carries the current value.

On the client, the fields of a replica are set before its `Added` signal fires, and the signals of a batch fire after the whole batch has been applied. A handler never sees half of an update.

## Limits

- Every client receives every replicated object. There is no filtering by distance, team or ownership.
- At most 32 replicated fields per class, inherited ones included.
- Field types are those a remote can carry: numbers, strings, booleans, `Vector2`, `Vector3`, `CFrame`, `Color3`, shared enums and structs, and optionals and arrays of these.
- Components cannot declare replicated fields.

## What is verified

The runtime logic is covered by headless tests in Lune, where the network is a stand-in. In Roblox Studio, the project's owner ran replicated Systems, client views, two classes with different rates and a late join with two clients, on the `arena` example. In a later sitting a late-joining client was reported to see only its own objects; that observation is recorded as open, not resolved. See the [verification status](../project/verification).
