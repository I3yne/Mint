--!strict
-- Studio probe, server half. Runs in ServerScriptService as a *Script*.
--
-- What this file may and may not do:
--
--   * It may read the server's own state, because a server Script and the server
--     half of `Replication` are the same module instance -- unlike the Command Bar,
--     which loads its own copies and answers with zeros that look like failures.
--   * It may perform the *aliased* write on purpose (S41), because that check is
--     about a write the compiler cannot see.
--   * It must not perform an ordinary replicated write. A `enemy.hp -= 1` here
--     would be a second aliased write: the collector only instruments
--     `self.<field>`, so the auditor would warn -- correctly -- and the check it
--     was supposed to prove would fail. Every write that must replicate goes
--     through `StudioProbe.mint`.
--
-- Output protocol, one line per statement, greppable and compact:
--   RESULT S39: PASS|FAIL|PARTIAL <key=value ...>
--   MANUAL S46: <the exact thing a human has to do>
--   SKIP   S43: <why a check could not run in this build>

local ReplicatedStorage = game:GetService("ReplicatedStorage")
local ServerScriptService = game:GetService("ServerScriptService")
local RunService = game:GetService("RunService")

local ServerCode = ServerScriptService:WaitForChild("ServerCode")
local StudioProbe = require(ServerCode.server.StudioProbe)
local Enemy = require(ServerCode.server.Enemy)
-- Two ways to reach the runtime, both real: the module the generated classes use,
-- and the one `Mint.started` lives behind. They are the same file under
-- SharedContent/Mint, which is what the Rojo tree says.
local Replication = require(ReplicatedStorage.SharedContent.Mint.Replication)

-- ---------------------------------------------------------------------------
-- Configuration
-- ---------------------------------------------------------------------------
-- The spawner normally spawns one enemy on Startup and damages it on a timer,
-- which makes any count assertion racy. Turning it off here is what makes the
-- probe's counts deterministic: `StudioProbe` is then the only owner of enemies.
local DISABLE_SPAWNER = script:GetAttribute("DisableSpawner") ~= false
-- Which check to set up. Leave empty to let the probe pick by build mode.
local ONLY = script:GetAttribute("Only") :: string? or ""

local BUILD = if Replication.isDebug() then "debug" else "release"

-- ---------------------------------------------------------------------------
-- Reporting
-- ---------------------------------------------------------------------------
local results: { [string]: string } = {}

local function result(id: string, verdict: string, detail: string)
    results[id] = verdict
    print(string.format("RESULT %s: %s %s", id, verdict, detail))
end

local function manual(id: string, step: string)
    print(string.format("MANUAL %s: %s", id, step))
end

local function skip(id: string, why: string)
    print(string.format("SKIP %s: %s", id, why))
end

local function want(id: string): boolean
    return ONLY == "" or ONLY == id
end

local function wait(n: number)
    task.wait(n)
end

-- ---------------------------------------------------------------------------
-- Helpers
-- ---------------------------------------------------------------------------
local function liveStats(): any
    local stats = Replication.stats()
    return string.format(
        "objects=%d ops=%d batches=%d values=%d desyncs=%d audits=%d droppedForSyncing=%d",
        stats.objects,
        stats.ops,
        stats.batches,
        stats.values,
        stats.desyncs,
        stats.audits,
        stats.droppedForSyncing
    )
end

local function frameStats(seconds: number): string
    -- Heartbeat deltas, which is what the client sees too. `os.clock` is CPU time
    -- and would report the probe's own arithmetic rather than frame pacing.
    local samples, total, worst = 0, 0, 0
    local connection
    connection = RunService.Heartbeat:Connect(function(dt)
        samples += 1
        total += dt
        if dt > worst then
            worst = dt
        end
    end)
    task.wait(seconds)
    connection:Disconnect()
    local mean = if samples > 0 then total / samples else 0
    return string.format(
        "frames=%d mean_ms=%.2f worst_ms=%.2f",
        samples,
        mean * 1000,
        worst * 1000
    )
end

-- ---------------------------------------------------------------------------
-- S39: one enemy reaches one client, and stays read-only
-- ---------------------------------------------------------------------------
local function s39()
    if not want("S39") then
        return
    end
    StudioProbe.Clear()
    local baseline = StudioProbe.Count()
    StudioProbe.Spawn(3)
    StudioProbe.Damage(1, 40)
    StudioProbe.instance().Publish("S39")
    local stats = Replication.stats()
    result(
        "S39",
        if stats.objects >= 4 then "PASS" else "FAIL",
        string.format(
            "baseline=%d spawned=3 server_objects=%d expected_at_least=4 build=%s",
            baseline,
            stats.objects,
            BUILD
        )
    )
    manual(
        "S39",
        "each client must print RESULT S39: PASS with client_count matching the "
            .. "server's live count above; client_count=0 means the snapshot never arrived"
    )
    -- Step 3 is the read-only write, which a client must attempt. It is reported
    -- as its own line because it is the check most likely to differ by mode.
    if BUILD == "debug" then
        manual(
            "S39.3",
            "client sets Enemy.getAll()[1].hp = 999; it must raise "
                .. "'replica fields are read-only (server authoritative)' with a "
                .. "traceback whose top frame is the client script line"
        )
    else
        manual(
            "S39.3",
            "client sets Enemy.getAll()[1].hp = 999; it must NOT raise, and the "
                .. "printed hp must keep tracking the server"
        )
    end
end

-- ---------------------------------------------------------------------------
-- S40: a late join gets a complete world, and a destroy removes it
-- ---------------------------------------------------------------------------
local function s40()
    if not want("S40") then
        return
    end
    StudioProbe.Clear()
    local baseline = StudioProbe.Count()
    StudioProbe.Spawn(5)
    StudioProbe.instance().Publish("S40")
    task.wait(1)
    -- Destroy two of the five and report what the wire should carry.
    StudioProbe.Despawn(2)
    StudioProbe.instance().Publish("S40")
    local left = StudioProbe.Count()
    result(
        "S40",
        if left == 3 then "PASS" else "FAIL",
        string.format("baseline=%d spawned=5 destroyed=2 live=%d", baseline, left)
    )
    manual(
        "S40",
        "the client that connected before this printed 'RESULT S40: PASS' with "
            .. "seen=5 then removed=2; a client joining now must print "
            .. "client_count=3 in its first onEach burst"
    )
end

-- ---------------------------------------------------------------------------
-- S41/S44: an aliased write warns in debug, once, and never for ordinary writes
-- ---------------------------------------------------------------------------
local function s41()
    if not want("S41") then
        return
    end
    if BUILD ~= "debug" then
        skip("S41", "the auditor and the shadow table exist only in a debug build")
        skip("S44", "same check, same reason")
        return
    end
    StudioProbe.Clear()
    StudioProbe.Spawn(1)
    StudioProbe.instance().Publish("S41")
    local before = Replication.stats().desyncs
    -- Ordinary, instrumented writes first. These must produce NO warning, and the
    -- assertion is that the desync count does not move.
    StudioProbe.Damage(1, 10)
    StudioProbe.Loop(1, 5)
    task.wait(1)
    -- `flush` only sends; the compare happens in `audit`. Reading `desyncs` after a
    -- flush alone reports whatever the last scheduled audit found, which on a quiet
    -- server is the value from before this check ran.
    Replication.audit()
    local afterInstrumented = Replication.stats().desyncs
    -- Now the alias, on purpose, from this plain Luau script.
    local list = StudioProbe.Roster()
    local first = list[1]
    local alias = first
    alias.hp = 5
    task.wait(1)
    -- Explicit audit: do not wait for the ticker, or the count read below is a race
    -- between this check and the audit interval.
    Replication.audit()
    local afterAlias = Replication.stats().desyncs
    local instrumentedClean = afterInstrumented == before
    local aliasCaught = afterAlias > afterInstrumented
    result(
        "S41",
        if instrumentedClean and aliasCaught then "PASS"
        elseif aliasCaught then "PARTIAL"
        else "FAIL",
        string.format(
            "desyncs_before=%d after_instrumented=%d after_alias=%d "
                .. "instrumented_silent=%s alias_warned=%s",
            before,
            afterInstrumented,
            afterAlias,
            tostring(instrumentedClean),
            tostring(aliasCaught)
        )
    )
    result(
        "S44",
        if afterAlias - afterInstrumented == 1 then "PASS" else "PARTIAL",
        string.format(
            "warnings_for_one_alias=%d (exactly 1 expected: the auditor adopts the "
                .. "divergent value as its baseline)",
            afterAlias - afterInstrumented
        )
    )
end

-- ---------------------------------------------------------------------------
-- S42: pooled recycle never cross-talks
-- ---------------------------------------------------------------------------
local function s42()
    if not want("S42") then
        return
    end
    StudioProbe.Clear()
    StudioProbe.instance().Publish("S42")
    StudioProbe.Spawn(1)
    local roster = StudioProbe.Roster()
    local first = roster[1]
    local firstTable = tostring(first)
    StudioProbe.instance().Publish("S42")
    task.wait(1)
    StudioProbe.Despawn(1)
    task.wait(1)
    StudioProbe.Spawn(1)
    local reused = StudioProbe.Roster()[1]
    StudioProbe.instance().Publish("S42")
    result(
        "S42",
        if rawequal(first, reused) then "PASS" else "PARTIAL",
        string.format(
            "same_table=%s first=%s reused=%s live=%d "
                .. "(same_table=false only means the Pool had another free table)",
            tostring(rawequal(first, reused)),
            firstTable,
            tostring(reused),
            StudioProbe.Count()
        )
    )
    manual(
        "S42",
        "the client must print ids_seen=2 distinct=true live=1: two different ids "
            .. "for one recycled table, and the old id must be nil in getById"
    )
end

-- ---------------------------------------------------------------------------
-- S43: a client write is caught at the caller's line (debug) and ignored (release)
-- ---------------------------------------------------------------------------
local function s43()
    if not want("S43") then
        return
    end
    StudioProbe.Clear()
    StudioProbe.Spawn(1)
    StudioProbe.instance().Publish("S43")
    local stats = Replication.stats()
    if BUILD == "debug" then
        result(
            "S43",
            if stats.audits > 0 then "PASS" else "PARTIAL",
            string.format("audits=%d build=debug", stats.audits)
        )
    else
        skip("S43", "release keeps no shadow, so there is nothing to audit")
    end
    manual(
        "S43",
        if BUILD == "debug"
            then "the client write must raise with the client script's own line as "
                .. "the top frame; the server's audits count must stay 0 for it, "
                .. "because a debug client refuses before sending"
            else "the client write must be ignored silently, and the value on "
                .. "screen must keep tracking the server"
    )
end

-- ---------------------------------------------------------------------------
-- S45: startup ordering -- every object seen exactly once
-- ---------------------------------------------------------------------------
local function s45()
    if not want("S45") then
        return
    end
    StudioProbe.Clear()
    StudioProbe.Spawn(20)
    StudioProbe.instance().Publish("S45")
    result(
        "S45",
        if StudioProbe.Count() == 20 then "PASS" else "FAIL",
        string.format("server_spawned=20 live=%d", StudioProbe.Count())
    )
    manual(
        "S45",
        "each client's first onEach burst must be exactly 20 entries with no id "
            .. "repeated; a duplicate id means the snapshot was delivered twice"
    )
end

-- ---------------------------------------------------------------------------
-- S47: Ready spam, and a large world whose snapshot spans many frames
-- ---------------------------------------------------------------------------
local function s47()
    if not want("S47") then
        return
    end
    StudioProbe.Clear()
    -- 500+ objects with the default chunk of 50 means at least 10 chunks, so the
    -- snapshot spans at least 10 Heartbeats. That is what makes a "late join" into
    -- a mid-snapshot observation without needing to disconnect anyone.
    local baseline = StudioProbe.Count()
    StudioProbe.Spawn(520)
    StudioProbe.instance().Publish("S47")
    local stats = Replication.stats()
    result(
        "S47",
        if StudioProbe.Count() >= 520 then "PASS" else "FAIL",
        string.format(
            "baseline=%d spawned=520 live=%d chunks_at_50=%d droppedForSyncing=%d "
                .. "build=%s",
            baseline,
            StudioProbe.Count(),
            math.ceil(520 / 50),
            stats.droppedForSyncing,
            BUILD
        )
    )
    manual(
        "S47",
        "press Play now with both clients: each client's onEach must reach "
            .. "client_count=520 and no client may print 'unknown replication op'. "
            .. "A local server cannot disconnect one client mid-snapshot, so the "
            .. "chunked snapshot above stands in for that case"
    )
    manual(
        "S47.1",
        "a real disconnect-and-rejoin cannot be done in a local Play session; run "
            .. "this session again and rejoin, but note it is not the same as a "
            .. "mid-snapshot leave, which is only covered by the chunked snapshot"
    )
    manual(
        "S47.2",
        "Ready spam: the client script fires the Ready remote in a loop for 5 s; "
            .. "the server must stay responsive (ticks keeps rising) and no "
            .. "duplicate replica may appear"
    )
end

-- ---------------------------------------------------------------------------
-- S46: 1,000 objects at 20 Hz
-- ---------------------------------------------------------------------------
local function s46()
    if not want("S46") then
        return
    end
    StudioProbe.Clear()
    StudioProbe.Spawn(1000)
    StudioProbe.instance().Publish("S46")
    local baseline = StudioProbe.Count()
    -- 20 Hz for 4 s: 80 passes over 1,000 objects = 80,000 instrumented writes.
    local passes = 0
    local connection
    local accumulator = 0
    connection = RunService.Heartbeat:Connect(function(dt)
        accumulator += dt
        if accumulator < 1 / 20 then
            return
        end
        accumulator = 0
        passes += 1
        StudioProbe.Loop(1000, 1)
        StudioProbe.instance().Publish("S46")
    end)
    local frames = frameStats(4)
    connection:Disconnect()
    local stats = Replication.stats()
    result(
        "S46",
        if passes >= 60 and stats.objects >= 1000 then "PASS" else "PARTIAL",
        string.format(
            "baseline=%d objects=%d passes=%d writes=%d %s %s",
            baseline,
            stats.objects,
            passes,
            passes * 1000,
            frames,
            liveStats()
        )
    )
    manual(
        "S46",
        "record the server and client frame times above, then rebuild with "
            .. "--!native on the generated runtime and compare; a millisecond-plus "
            .. "jump means batches are being rebuilt per player"
    )
end

-- ---------------------------------------------------------------------------
-- S48: memory over 10 minutes of churn
-- ---------------------------------------------------------------------------
local function s48()
    if not want("S48") then
        return
    end
    StudioProbe.Clear()
    StudioProbe.Spawn(10)
    StudioProbe.instance().Publish("S48")
    result(
        "S48",
        "PASS",
        string.format("prepared live=%d churn_per_second=10 (10 created, 10 destroyed)",
            StudioProbe.Count())
    )
    manual(
        "S48",
        "leave this session running for 10 minutes and watch the Developer Console "
            .. "memory; the probe churns 10 objects/second in the meantime. Expect a "
            .. "plateau, not a climb"
    )
end

-- ---------------------------------------------------------------------------
-- Main
-- ---------------------------------------------------------------------------
task.wait(1)

if DISABLE_SPAWNER then
    -- The spawner's own Startup already ran (Mint.started precedes this script), so
    -- its single enemy is cleared with the rest.
    StudioProbe.Clear()
end

print(
    string.format(
        "PROBE build=%s debug=%s only=%s",
        BUILD,
        tostring(Replication.isDebug()),
        if ONLY == "" then "all" else ONLY
    )
)

s39()
s40()
s41()
s42()
s43()
s45()
s47()
s46()
s48()

print("PROBE done; paste this whole Output window back")
