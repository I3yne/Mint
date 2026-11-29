# replication-measure

A measuring harness, not a game: one replicated class and two Studio scripts that count what replication costs.

```mint file=examples/replication-measure/src/MeasureObject.mint
--!strict
@server
@replicated(rate = 20)
className MeasureObject
@replicated var a: number = 0
@replicated var b: number = 0
@replicated var c: number = 0
func Tick(fields: number)
    a += 1
    if fields >= 2 then b += 1 end
    if fields >= 3 then c += 1 end
end
```

`Tick(fields)` changes one, two or three fields, so a run can vary how many objects exist, how many fields change per interval, and how often.

`studio/Measurement.server.luau` and `studio/Measurement.client.luau` drive the objects and read the traffic counters of the replication runtime.

## Why it exists

The headless tests count messages and values exactly, but they cannot say what the engine does with them: real bytes on the wire, and the time the server and clients spend. Those need Studio.

## Run it

```sh
mint build examples/replication-measure
rojo build examples/replication-measure/studio.project.json -o measure.rbxlx
```

## Verified

It builds and is type-checked by the gate. **The measurement has never been run in Studio**: the item is open in the project's records. The only traffic figures from Studio so far come from the arena probes (one release run with 40 enemies: about 147 operations and an estimated 5.9 kB per second). See [The replication model](../concepts/replication) and the [verification status](../project/verification#replication).
