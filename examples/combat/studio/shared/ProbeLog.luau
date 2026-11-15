--!strict
-- The client's output budget, and the per-check ring buffer it sends on a failure.
--
-- Why this exists: a client that printed every replica change put 61,001 lines of
-- `enemy N: X -> Y` into a 1000-object run, which buried the RESULT lines the owner
-- reads and made the Studio output unusable. The rule now is that a client prints a
-- bounded amount, and the detail that explains a FAIL travels to the server instead:
--
--   * one line when a check starts and one when it ends
--   * one settle line per `SETTLE_EVERY` seconds while waiting
--   * no per-replica line above `PER_REPLICA_LIMIT` objects: a count instead
--   * every line a check produces is also kept in a ring of the last `RING_SIZE`,
--     which the client sends to the server on FAIL or PARTIAL and the server prints
--     under that check
--
-- Pure: no `print`, no clock, no services. The caller decides where lines go, so the
-- caps can be tested on Lune with the same code Studio runs.

local ProbeLog = {}

ProbeLog.SETTLE_EVERY = 10
ProbeLog.PER_REPLICA_LIMIT = 20
ProbeLog.RING_SIZE = 50

export type Log = {
    ring: { string },
    emitted: number,
    suppressed: number,
}

function ProbeLog.new(): Log
    return { ring = {}, emitted = 0, suppressed = 0 }
end

--- Record one line. It always goes in the ring (the evidence for a FAIL), and it is
--- emitted only if `budget` allows. Returns true when the line was emitted.
function ProbeLog.line(log: Log, text: string, emit: boolean): boolean
    table.insert(log.ring, text)
    if #log.ring > ProbeLog.RING_SIZE then
        table.remove(log.ring, 1)
    end
    if emit then
        log.emitted += 1
    else
        log.suppressed += 1
    end
    return emit
end

--- Whether a per-replica line should print, given how many replicas the client holds.
--- Above the limit the caller prints one count instead of one line per replica.
function ProbeLog.perReplicaAllowed(count: number): boolean
    return count <= ProbeLog.PER_REPLICA_LIMIT
end

--- The most recent lines, oldest first, as a copy the caller can send.
function ProbeLog.tail(log: Log): { string }
    return table.clone(log.ring)
end

--- Start a fresh ring for a new check. Counters are kept across checks so a run's
--- total output is measurable.
function ProbeLog.resetRing(log: Log)
    log.ring = {}
end

return ProbeLog
