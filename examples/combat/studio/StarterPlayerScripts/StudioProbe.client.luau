--!strict
-- Studio probe, client half. Runs in StarterPlayerScripts as a *LocalScript*.
--
-- Read state from here, never from the Command Bar. `Replication` is a module
-- instance and each script loads its own: the Command Bar has its own registry,
-- its own players table and no remote connection, so `Replication.stats()` there
-- answers zeros and `Enemy.count()` answers 0 -- which reads like a failure and is
-- not one. Everything this file reports is measured in a script that actually
-- received the batches.
--
-- Same output protocol as the server half:
--   RESULT S39: PASS|FAIL|PARTIAL <key=value ...>
--   MANUAL S##: <what a human has to do>
--   SKIP   S##: <why it could not run in this build>

local ReplicatedStorage = game:GetService("ReplicatedStorage")
local RunService = game:GetService("RunService")
local Players = game:GetService("Players")

-- The facade, not the class. A `@server` class compiles into the server half,
-- which a client cannot require at all; `mint build` writes the replica facade to
-- `out/shared/<the .mint file's folder below src>/<Class>Replica.luau` and Rojo
-- maps `out/shared` to `ReplicatedStorage.SharedContent`. Both paths below are
-- copied from a real build, not from memory.
local Shared = ReplicatedStorage:WaitForChild("SharedContent")
local Enemy = require(Shared.server.EnemyReplica)
local StudioProbe = require(Shared.server.StudioProbeReplica)
local Replication = require(Shared.Mint.Replication)

local player = Players.LocalPlayer
local Build = if Replication.isDebug() then "debug" else "release"

local function result(id: string, verdict: string, detail: string)
    print(string.format("RESULT %s: %s %s", id, verdict, detail))
end

local function manual(id: string, step: string)
    print(string.format("MANUAL %s: %s", id, step))
end

local function skip(id: string, why: string)
    print(string.format("SKIP %s: %s", id, why))
end

-- ---------------------------------------------------------------------------
-- Observation
-- ---------------------------------------------------------------------------
-- `onEach` fires for replicas that already exist as well as for later ones, which
-- makes it the only API that works whether the handler ran before or after the
-- snapshot. Every check below is driven from these two lists rather than from a
-- `task.wait` plus a count, so a slow snapshot shows up as a small count instead
-- of a passing guess.
local seen: { number } = {}
local removed: { number } = {}
local current: { [number]: any } = {}

Enemy.onEach(function(replica)
    if current[replica.Id] == nil then
        table.insert(seen, replica.Id)
        current[replica.Id] = replica
    end
end)

-- There is no `Enemy.onRemoved` on the facade: it exposes onEach/getAll/getById/
-- count and nothing else. Removal is a runtime signal keyed by class id, so it is
-- taken from `Replication.removed` with the class id the facade registers under.
-- From the build's own describe() call for Enemy, not from memory.
local ENEMY_CLASS = 1004962635
Replication.removed(ENEMY_CLASS, function(replica)
    table.insert(removed, replica.Id)
    current[replica.Id] = nil
end)

-- The probe's own replicated record: the server publishes which check is running
-- and how many objects it believes are live, so the client can compare two
-- independently-produced numbers instead of printing one twice.
local serverPhase = "?"
local serverLive = -1
local serverTicks = 0
StudioProbe.onEach(function(record)
    record.TicksChanged:Connect(function(value)
        serverTicks = value
    end)
    record.PhaseChanged:Connect(function(value)
        serverPhase = value
    end)
    record.LiveChanged:Connect(function(value)
        serverLive = value
    end)
    -- The first record may already carry values, and a Changed signal only fires on
    -- later writes.
    serverPhase = record.phase
    serverLive = record.live
    serverTicks = record.ticks
end)

-- ---------------------------------------------------------------------------
-- Helpers
-- ---------------------------------------------------------------------------
local function distinct(list: { number }): number
    local set = {}
    for _, id in ipairs(list) do
        set[id] = true
    end
    local count = 0
    for _ in pairs(set) do
        count += 1
    end
    return count
end

local function clientStats(): string
    local stats = Replication.stats()
    return string.format(
        "client_count=%d seen=%d distinct_seen=%d removed=%d live=%d server_live=%d phase=%s",
        Enemy.count(),
        #seen,
        distinct(seen),
        #removed,
        Enemy.count(),
        serverLive,
        serverPhase
    )
end

--- Wait until `count()` reaches `target`, or give up. Returns the final count.
local function awaitCount(target: number, seconds: number): number
    local deadline = os.clock() + seconds
    while Enemy.count() < target and os.clock() < deadline do
        task.wait(0.1)
    end
    return Enemy.count()
end

--- Wait until the cycle counter grows, so "the snapshot finished" is a fact
--- rather than an assumption about timing.
local function awaitTicks(from: number, seconds: number): number
    local deadline = os.clock() + seconds
    while serverTicks <= from and os.clock() < deadline do
        task.wait(0.1)
    end
    return serverTicks
end

-- ---------------------------------------------------------------------------
-- S39: one enemy reaches one client, and stays read-only
-- ---------------------------------------------------------------------------
local function s39()
    local before = serverTicks
    awaitTicks(before, 5)
    local count = awaitCount(3, 10)
    result(
        "S39",
        if count >= 3 and distinct(seen) == #seen then "PASS"
        elseif count > 0 then "PARTIAL"
        else "FAIL",
        clientStats()
    )
    -- Step 2: the values are the server's current values, not the initializers.
    local any = Enemy.getAll()[1]
    if any ~= nil then
        print(
            string.format(
                "S39 values: hp=%s type_hp=%s state=%s position=%s",
                tostring(any.hp),
                type(any.hp),
                tostring(any.state),
                tostring(any.position)
            )
        )
    end
    -- Step 3: the read-only write. Done here, in a script that really received the
    -- replica, so the traceback names a real line.
    local first = Enemy.getAll()[1]
    if first == nil then
        skip("S39.3", "no replica to write to")
        return
    end
    local before_hp = first.hp
    local ok, err = pcall(function()
        first.hp = 999
    end)
    if Build == "debug" then
        result(
            "S39.3",
            if ok then "FAIL" else "PASS",
            string.format(
                "raised=%s hp_before=%s hp_after=%s message=%s",
                tostring(not ok),
                tostring(before_hp),
                tostring(first.hp),
                tostring(err)
            )
        )
        manual(
            "S39.3",
            "the raise above must have a traceback whose top frame is this script's "
                .. "line, not Replication.luau -- expand the error in Output to confirm"
        )
    else
        result(
            "S39.3",
            if ok and first.hp == before_hp then "PASS" else "FAIL",
            string.format(
                "raised=%s hp_before=%s hp_after=%s (release must ignore the write)",
                tostring(not ok),
                tostring(before_hp),
                tostring(first.hp)
            )
        )
    end
end

-- ---------------------------------------------------------------------------
-- S40: a destroy removes a replica, and getAll agrees
-- ---------------------------------------------------------------------------
local function s40()
    local count = awaitCount(3, 10)
    local removedBefore = #removed
    awaitTicks(serverTicks, 5)
    -- The server destroyed two objects one second in; give the batch time to land.
    local deadline = os.clock() + 10
    while #removed == removedBefore and os.clock() < deadline do
        task.wait(0.1)
    end
    local gone = #removed - removedBefore
    local dangling = 0
    for _, id in ipairs(removed) do
        if Enemy.getById(id) ~= nil then
            dangling += 1
        end
    end
    result(
        "S40",
        if gone >= 1 and dangling == 0 and Enemy.count() == count - gone then "PASS"
        elseif gone >= 1 and dangling == 0 then "PARTIAL"
        else "FAIL",
        string.format(
            "removed=%d count_before=%d count_now=%d dangling_in_getById=%d %s",
            gone,
            count,
            Enemy.count(),
            dangling,
            clientStats()
        )
    )
end

-- ---------------------------------------------------------------------------
-- S42: pooled recycle never cross-talks
-- ---------------------------------------------------------------------------
local function s42()
    -- The server creates, destroys, then creates again from the pool. From here
    -- that must look like two Creates with two different ids, whatever table the
    -- server reused.
    local deadline = os.clock() + 12
    while distinct(seen) < 2 and os.clock() < deadline do
        task.wait(0.1)
    end
    local ids = distinct(seen)
    result(
        "S42",
        if ids >= 2 and Enemy.count() == 1 then "PASS" elseif ids >= 2 then "PARTIAL" else "FAIL",
        string.format(
            "ids_seen=%d distinct=%s live=%d ids=[%s]",
            ids,
            tostring(ids == #seen),
            Enemy.count(),
            table.concat(seen, ",")
        )
    )
end

-- ---------------------------------------------------------------------------
-- S45: startup ordering -- every object seen exactly once
-- ---------------------------------------------------------------------------
local function s45()
    local count = awaitCount(20, 15)
    result(
        "S45",
        if count == 20 and distinct(seen) == #seen then "PASS"
        elseif count > 0 then "PARTIAL"
        else "FAIL",
        string.format(
            "client_count=%d seen=%d distinct_seen=%d duplicate_ids=%d",
            count,
            #seen,
            distinct(seen),
            #seen - distinct(seen)
        )
    )
end

-- ---------------------------------------------------------------------------
-- S47: Ready spam, and a snapshot that spans many frames
-- ---------------------------------------------------------------------------
local function s47()
    -- Ready spam: fire the handshake far more often than the runtime does, for 5
    -- seconds. The server rate-limits it and the replica count must not move.
    local before = Enemy.count()
    local fired = 0
    local spamUntil = os.clock() + 5
    task.spawn(function()
        while os.clock() < spamUntil do
            Replication.sendReady()
            fired += 1
            task.wait(0.05)
        end
    end)
    -- While the spam runs, the 520-object snapshot from the server should still
    -- complete: chunks of 50 span at least 10 Heartbeats.
    local count = awaitCount(520, 45)
    while os.clock() < spamUntil do
        task.wait(0.1)
    end
    result(
        "S47",
        if count >= 520 and distinct(seen) == #seen then "PASS"
        elseif count > 0 then "PARTIAL"
        else "FAIL",
        string.format(
            "ready_sends=%d client_count=%d distinct_seen=%d duplicate_ids=%d "
                .. "removed=%d server_live=%d phase=%s",
            fired,
            count,
            distinct(seen),
            #seen - distinct(seen),
            #removed,
            serverLive,
            serverPhase
        )
    )
    manual(
        "S47.1",
        "a mid-snapshot disconnect cannot be produced in a local Play session; the "
            .. "520-object chunked snapshot above is the closest reproducible case. "
            .. "Do not record S47.1 as passing"
    )
end

-- ---------------------------------------------------------------------------
-- S46: client-side frame time under 1,000 objects
-- ---------------------------------------------------------------------------
local function s46()
    local count = awaitCount(1000, 45)
    local samples, total, worst = 0, 0, 0
    local deadline = os.clock() + 4
    local connection
    connection = RunService.Heartbeat:Connect(function(dt)
        samples += 1
        total += dt
        if dt > worst then
            worst = dt
        end
    end)
    while os.clock() < deadline do
        task.wait(0.1)
    end
    connection:Disconnect()
    local mean = if samples > 0 then total / samples else 0
    result(
        "S46",
        if count >= 1000 then "PASS" elseif count > 0 then "PARTIAL" else "FAIL",
        string.format(
            "client_count=%d frames=%d mean_ms=%.2f worst_ms=%.2f build=%s",
            count,
            samples,
            mean * 1000,
            worst * 1000,
            Build
        )
    )
    manual(
        "S46",
        "compare this client mean against the same session rebuilt with --!native; "
            .. "record both numbers"
    )
end

-- ---------------------------------------------------------------------------
-- Main
-- ---------------------------------------------------------------------------
print(
    string.format(
        "PROBE client build=%s debug=%s player=%s",
        Build,
        tostring(Replication.isDebug()),
        player.Name
    )
)

s39()
s40()
s42()
s45()
s47()
s46()

print("PROBE client done; paste the whole Output window back")
