--!strict
-- Studio probe, server half. Runs in ServerScriptService as a *Script*.
--
-- This file wires the real Roblox objects to the engine in `ProbeProtocol`, which
-- is where the synchronisation actually lives. A `Script` cannot be required, so
-- anything left in here is only testable by pressing Play -- and the protocol
-- exists precisely to stop the pack depending on that.
--
-- Synchronisation is a conversation, not a set of sleeps. Two fixed waits cannot
-- both be right: a client that loads in 2 s and one that loads in 25 s need
-- different numbers, and a sleep long enough for the slow one wastes 20 s of every
-- fast run while still being a guess. So the server waits (unbounded) for
-- `ExpectedClients` clients to settle, then each check is lockstep:
--
--   Prepare -> every participant Arms -> server acts -> server polls its own state
--   (bounded) -> Collect -> participants Report -> aggregate -> one RESULT line.
--
-- What this file may write: only reads and the one deliberate alias in S41. Every
-- replicated write that must replicate, or must stay silent, goes through
-- StudioProbe.mint, because the collector instruments `self.<field>` and nothing
-- else -- a write through a loop local here would itself be an alias, and the
-- auditor would warn (correctly) about the test's own scaffolding.

local ReplicatedStorage = game:GetService("ReplicatedStorage")
local ServerScriptService = game:GetService("ServerScriptService")
local RunService = game:GetService("RunService")
local Players = game:GetService("Players")

local ServerCode = ServerScriptService:WaitForChild("ServerCode")
local StudioProbe = require(ServerCode.server.StudioProbe)
local Replication = require(ReplicatedStorage.SharedContent.Mint.Replication)
local Mint = require(ReplicatedStorage.SharedContent.Mint.Mint)
local Shared = ReplicatedStorage:WaitForChild("StudioProbeShared")
local ProbeBus = require(Shared.ProbeBus)
local ProbeProtocol = require(Shared.ProbeProtocol)

-- ---------------------------------------------------------------------------
-- Configuration -- attributes on this Script, so nothing is edited in source
-- ---------------------------------------------------------------------------
-- `ExpectedClients` is the one number that must match the session. It is read before
-- anything else and printed in the first line, so a mismatch is visible immediately
-- rather than as a mysterious hang.
--- Set `ExpectedClients` on this Script in Studio's Properties panel: Rojo 7.7
--- cannot express Attributes in a project file, so it cannot be shipped here.
--- Sessions A=2, B=1, C=1. The default of 2 is session A, so the common case works
--- with no setup, and the value is printed either way.
local EXPECTED_CLIENT_ATTRIBUTE = script:GetAttribute("ExpectedClients")
local EXPECTED_CLIENTS: number = (EXPECTED_CLIENT_ATTRIBUTE :: number?) or 2
-- The spawner spawns on Startup and again on a timer, which makes every count
-- assertion racy. The probe owns the enemies instead.
local DISABLE_SPAWNER: boolean = script:GetAttribute("DisableSpawner") ~= false
--- "" runs every check this build can run; "S39,S41" runs just those.
local ONLY: string = (script:GetAttribute("Only") :: string?) or ""
--- Per-check limit for waits that watch for an expected state. Generous but finite:
--- exceeding it is a FAIL carrying the observed state, never a quiet pass.
local CHECK_LIMIT: number = (script:GetAttribute("CheckLimit") :: number?) or 60
--- How often the "still waiting" line repeats.
local WAIT_REPORT: number = (script:GetAttribute("WaitReport") :: number?) or 10

-- Which build these *files* are, from a module `mint build` regenerates on every
-- run. This is the independent fact; `Replication.isDebug()` is the runtime's own
-- flag. Session A printed `build=release debug=true`, which is impossible from a
-- single coherent build -- the pair only disagrees when Studio is serving an
-- `out/` from a different build than the one the owner thinks they ran.
local BuildInfo = require(
    ReplicatedStorage:WaitForChild("SharedContent"):WaitForChild("MintBuildInfo")
)
local BUILD: string = BuildInfo.mode
-- Read after Mint has started, never at load. The bootstrap calls `setDebug` and
-- `start`, and this script runs on its own schedule: reading at load gave
-- `debug=false` on a debug build (session A). See `awaitMintStarted`.
local RUNTIME_DEBUG: boolean = false

--- Wait for the bootstrap to finish starting Mint. Printed every 10 s so a stuck
--- server says what it is waiting for instead of going quiet.
local function awaitMintStarted()
    local waited = 0
    while (Mint :: any).started ~= true do
        task.wait(0.5)
        waited += 1
        if waited % 20 == 0 then
            print(string.format("PROBE server: waiting for Mint to start (%ds)", waited // 2))
        end
    end
end

--- The ids of the first `count` live enemies, read before they are destroyed: a
--- destroyed object's record is gone, so the id has to be taken first.
local function idsOf(count: number): { number }
    local ids = {}
    local roster = StudioProbe.Roster()
    for index = 1, math.min(count, #roster) do
        local id = Replication.idOf(roster[index])
        if id ~= nil then
            table.insert(ids, id)
        end
    end
    return ids
end

--- The same format the clients report, so the two can be compared as strings.
local function idList(ids: { number }): string
    if #ids == 0 then
        return "none"
    end
    local copy = table.clone(ids)
    table.sort(copy)
    return table.concat(copy, ",")
end

local function wanted(id: string): boolean
    if ONLY == "" then
        return true
    end
    for token in ONLY:gmatch("[^,]+") do
        if token:gsub("%s", "") == id then
            return true
        end
    end
    return false
end

-- ---------------------------------------------------------------------------
-- The bus and the engine
-- ---------------------------------------------------------------------------
local bus: RemoteEvent = ProbeBus.remote(true) :: RemoteEvent

local protocol = ProbeProtocol.new({
    expected = EXPECTED_CLIENTS,
    build = BUILD,
    checkLimit = CHECK_LIMIT,
    waitReport = WAIT_REPORT,
    send = function(entry: ProbeProtocol.Participant, kind: string, check: string, step: number, payload: any?)
        -- The participant carries its `Player` on the side; the engine only knows
        -- names, because a name is all the wire needs and all a log line shows.
        -- `player` is optional on the type so the Lune harness can pass plain
        -- tables, so a missing one is a real error here rather than a silent no-op.
        local player = entry.player :: Player
        bus:FireClient(player, ProbeBus.message(kind :: ProbeBus.Kind, check, step, payload))
    end,
})

-- ---------------------------------------------------------------------------
-- Readiness: who is connected, who has sent Ready, and what the rest are blocked on
-- ---------------------------------------------------------------------------
-- The server's job is to wait for a client that never becomes ready -- that is the
-- product behaviour under test, and turning it into a timeout would only test the
-- timeout. What it must not do is wait *silently*: session A spent several minutes
-- on "the check has not started" with two clients that were both stuck on a
-- replication bug the server could have named.
---
--- `CONNECTED_NOT_READY` is how long a joined client may take before the server
--- says which criterion it last reported. Generous (a real 520-object snapshot on a
--- throttled window is slow) but far below "the owner gives up".
local CONNECTED_NOT_READY = 60
local readiness = (function()
    --- name -> { joinedAt, readyAt, lastProgressAt, blockedOn, progress }
    local state: { [string]: any } = {}
    local reporter: thread? = nil

    local function describe(name: string): string
        local entry = state[name]
        if entry == nil then
            return "?"
        end
        local base = string.format(
            "blocked_on=%s t=%ss loaded=%s mint=%s snapshot=%s reported=%.0fs_ago",
            tostring(entry.blockedOn),
            tostring(entry.progress and entry.progress.t or "?"),
            tostring(entry.progress and entry.progress.loaded or "?"),
            tostring(entry.progress and entry.progress.mint or "?"),
            tostring(entry.progress and entry.progress.snapshot or "?"),
            os.clock() - entry.lastProgressAt
        )
        -- The client's last few runtime complaints, if it sent any. This is what
        -- turns "not ready" into "not ready, and here is the unknown class key".
        local issues = entry.progress and entry.progress.issues
        if type(issues) == "string" and issues ~= "" then
            return base .. " issues=[" .. issues .. "]"
        end
        return base
    end

    local function report(): ()
        local nowClock = os.clock()
        for name, entry in pairs(state) do
            if entry.readyAt == nil and nowClock - entry.joinedAt >= CONNECTED_NOT_READY then
                -- Once per client per interval: the point is a line a person can
                -- find, not a stream that buries the rest of Output.
                if nowClock - entry.lastReportedAt >= CONNECTED_NOT_READY then
                    entry.lastReportedAt = nowClock
                    warn(
                        string.format(
                            "PROBE: client %s connected %.0fs ago and has not sent Ready; %s",
                            name,
                            nowClock - entry.joinedAt,
                            describe(name)
                        )
                    )
                end
            end
        end
    end

    return {
        joined = function(name: string)
            state[name] = {
                joinedAt = os.clock(),
                readyAt = nil,
                lastProgressAt = os.clock(),
                lastReportedAt = 0,
                blockedOn = "not yet reported",
                progress = nil,
            }
            if reporter == nil then
                reporter = task.spawn(function()
                    while true do
                        task.wait(5)
                        report()
                    end
                end)
            end
        end,
        ready = function(name: string)
            local entry = state[name]
            if entry then
                entry.readyAt = os.clock()
            end
        end,
        progress = function(name: string, payload: ProbeBus.Payload?)
            local entry = state[name]
            if entry == nil or payload == nil then
                return
            end
            entry.lastProgressAt = os.clock()
            entry.blockedOn = payload.blocked_on
            entry.progress = payload
        end,
        --- What `Remove` reported, for the check that reads it.
        summary = function(): string
            local parts = {}
            for name, entry in pairs(state) do
                parts[#parts + 1] = string.format(
                    "%s:%s",
                    name,
                    if entry.readyAt then "ready" else "blocked(" .. tostring(entry.blockedOn) .. ")"
                )
            end
            table.sort(parts)
            return table.concat(parts, " ")
        end,
    }
end)()

--- Register a player with both the engine (by name, for the log and the wire) and
--- the bus send path (by name, for the address). The engine is deliberately
--- Player-free so the Lune harness can run it.
local playerByName: { [string]: Player } = {}
local function attach(player: Player)
    playerByName[player.Name] = player
    local entry = protocol.add(player.Name)
    ;(entry :: any).player = player
    readiness.joined(player.Name)
end

bus.OnServerEvent:Connect(function(player: Player, raw: any)
    local message = ProbeBus.accept(raw)
    if message == nil then
        return
    end
    local known: Player? = playerByName[player.Name]
    if known == nil then
        -- A message from a player the engine does not know: it arrived before the
        -- PlayerAdded connection, which is possible on the first frame.
        attach(player)
    end
    local kind: ProbeBus.Kind = message.kind
    if kind == "Ready" then
        readiness.ready(player.Name)
        protocol.ready(player.Name, message.payload)
    elseif kind == "Armed" or kind == "Result" then
        protocol.ack(player.Name, kind, message.check, message.step, message.payload)
    elseif kind == "Progress" then
        -- A client that is still settling. It names its blocking criterion so the
        -- readiness reporter below can print a cause instead of "not ready".
        readiness.progress(player.Name, message.payload)
    end
end)

Players.PlayerAdded:Connect(attach)
Players.PlayerRemoving:Connect(function(player: Player)
    playerByName[player.Name] = nil
    protocol.remove(player.Name)
end)


-- ---------------------------------------------------------------------------
-- Server-side state helpers
-- ---------------------------------------------------------------------------
local function liveKeys(): string
    local stats = Replication.stats()
    return ProbeBus.format({
        objects = stats.objects,
        ops = stats.ops,
        batches = stats.batches,
        values = stats.values,
        desyncs = stats.desyncs,
        audits = stats.audits,
        droppedForSyncing = stats.droppedForSyncing,
    })
end

-- ---------------------------------------------------------------------------
-- S46's load, kept apart so the check itself is just "did the load run"
-- ---------------------------------------------------------------------------
--- Start 20 Hz of instrumented writes and return a function that stops them and
--- describes what happened.
---
--- This returns a starter rather than doing the work, because the load has to be
--- running *while* the clients measure. A version that ran the load to completion
--- and then sent Collect would have the clients measuring an idle server, which
--- reports a healthy frame time and proves nothing.
local function startLoad(onStop: (string) -> ()): () -> ()
    local passes, samples, total, worst = 0, 0, 0, 0
    local since = 0
    local connection = RunService.Heartbeat:Connect(function(dt: number)
        samples += 1
        total += dt
        if dt > worst then
            worst = dt
        end
        since += dt
        if since >= 1 / 20 then
            since = 0
            passes += 1
            StudioProbe.Loop(1000, 1)
            StudioProbe.instance():Publish("S46")
        end
    end)
    return function(): ()
        connection:Disconnect()
        local mean = if samples > 0 then total / samples else 0
        onStop(
            string.format(
                "passes=%d writes=%d frames=%d mean_ms=%.2f worst_ms=%.2f (ms between Heartbeats, wall clock)",
                passes,
                passes * 1000,
                samples,
                mean * 1000,
                worst * 1000
            )
        )
    end
end

-- ---------------------------------------------------------------------------
-- The checks
-- ---------------------------------------------------------------------------
local function defineChecks(): { ProbeProtocol.Check }
    local checks: { ProbeProtocol.Check } = {}
    local agree = ProbeProtocol.agree

    --- Every client must have seen exactly the ids the server destroyed, through the
    --- per-replica `Destroyed` and the class `Removed`, and none may still resolve
    --- through `getById`. The clients report what they observed; the server compares
    --- that with what it destroyed, which is the only independent expectation.
    local function judgeDestroy(
        replies: { ProbeProtocol.Participant },
        missed: boolean,
        expected: { number },
        liveWant: number
    ): (string, string)
        local want = idList(expected)
        local clean = true
        local lines: { string } = {}
        for _, entry in ipairs(replies) do
            local p = entry.payload
            if p.removed_ids ~= want or p.destroyed_ids ~= want or p.dangling_ids ~= "none" then
                clean = false
            end
            table.insert(
                lines,
                string.format(
                    "%s removed=%s destroyed=%s dangling=%s",
                    entry.name,
                    tostring(p.removed_ids),
                    tostring(p.destroyed_ids),
                    tostring(p.dangling_ids)
                )
            )
        end
        local live = StudioProbe.Count()
        local verdict, detail = agree(replies, clean and live == liveWant and not missed)
        return verdict, string.format("%s expected=%s live=%d %s", detail, want, live, table.concat(lines, " | "))
    end
    local perClient = ProbeProtocol.perClient

    if wanted("S39") then
        table.insert(checks, {
            id = "S39",
            needsClients = true,
            act = function()
                StudioProbe.Clear()
                StudioProbe.Spawn(3)
                StudioProbe.Damage(1, 40)
                StudioProbe.instance():Publish("S39")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 3 and Replication.stats().objects >= 4
            end,
            judge = function(replies, missed): (string, string)
                local stats = Replication.stats()
                local verdict, detail =
                    agree(replies, StudioProbe.Count() == 3 and stats.objects >= 4 and not missed)
                return verdict,
                    string.format(
                        "%s server_live=%d server_objects=%d build=%s client_count=%s",
                        detail,
                        StudioProbe.Count(),
                        stats.objects,
                        BUILD,
                        perClient(replies, "client_count")
                    )
            end,
            manual = {
                "expand any raised error: its top frame must be the client script line, "
                    .. "never Replication.luau",
            },
        })
    end

    if wanted("S40") then
        table.insert(checks, {
            id = "S40",
            needsClients = true,
            act = function()
                StudioProbe.Clear()
                StudioProbe.Spawn(5)
                StudioProbe.instance():Publish("S40")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 5
            end,
            judge = function(replies, missed): (string, string)
                local verdict, detail = agree(replies, StudioProbe.Count() == 5 and not missed)
                return verdict,
                    string.format("%s live=%d seen=%s", detail, StudioProbe.Count(), perClient(replies, "seen"))
            end,
        })
        local expectedRemoved: { number } = {}
        table.insert(checks, {
            id = "S40b",
            needsClients = true,
            act = function()
                -- The ids first: a destroyed object's record is gone afterwards.
                expectedRemoved = idsOf(2)
                StudioProbe.Despawn(2)
                StudioProbe.instance():Publish("S40")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 3
            end,
            judge = function(replies, missed): (string, string)
                return judgeDestroy(replies, missed, expectedRemoved, 3)
            end,
            manual = {
                "a client joining now must get only the 3 live enemies; the two destroyed "
                    .. "ids must never appear in its first snapshot",
            },
        })
    end

    -- S41 is wholly server-side and captures its values so `judge` reports the real
    -- numbers rather than a second, inconsistent line.
    if wanted("S41") then
        if BUILD ~= "debug" then
            table.insert(checks, {
                id = "S41",
                needsClients = false,
                act = function() end,
                judge = function(_replies, _missed, _extra): (string, string)
                    return "SKIP", string.format(
                        "the auditor and the shadow table exist only in a debug build; "
                            .. "out/ says mode=%s and the runtime says debug=%s "
                            .. "(if this surprises you, either rebuild with --mode debug "
                            .. "or Rojo is serving a stale out/)",
                        BuildInfo.mode,
                        tostring(RUNTIME_DEBUG)
                    )
                end,
            })
        else
            local desyncBefore, desyncInstrumented, desyncAlias = 0, 0, 0
            table.insert(checks, {
                id = "S41",
                needsClients = false,
                act = function()
                    StudioProbe.Clear()
                    StudioProbe.Spawn(1)
                    StudioProbe.instance():Publish("S41")
                    desyncBefore = Replication.stats().desyncs
                    -- Instrumented writes first: these must stay silent.
                    StudioProbe.Damage(1, 10)
                    StudioProbe.Loop(1, 5)
                    Replication.flush()
                    -- The counter moves in `audit`, not `flush`: reading it after a
                    -- flush reports whatever the last scheduled audit found.
                    Replication.audit()
                    desyncInstrumented = Replication.stats().desyncs
                    -- Then the deliberate alias, from plain Luau: the only write in
                    -- this file the collector is supposed to miss.
                    local alias = StudioProbe.Roster()[1]
                    alias.hp = 5
                    Replication.flush()
                    Replication.audit()
                    desyncAlias = Replication.stats().desyncs
                end,
                judge = function(_replies, _missed, _extra): (string, string)
                    local silent = desyncInstrumented == desyncBefore
                    local warned = desyncAlias == desyncInstrumented + 1
                    local verdict = if silent and warned
                        then "PASS"
                        elseif desyncAlias > desyncInstrumented then "PARTIAL"
                        else "FAIL"
                    return verdict,
                        string.format(
                            "desyncs_before=%d after_instrumented=%d after_alias=%d "
                                .. "instrumented_silent=%s alias_warned=%s build=debug",
                            desyncBefore,
                            desyncInstrumented,
                            desyncAlias,
                            tostring(silent),
                            tostring(warned)
                        )
                end,
            })
        end
    end

    if wanted("S42") then
        table.insert(checks, {
            id = "S42",
            needsClients = true,
            act = function()
                StudioProbe.Clear()
                StudioProbe.Spawn(1)
                StudioProbe.instance():Publish("S42")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 1
            end,
            judge = function(replies, missed): (string, string)
                local verdict, detail = agree(replies, StudioProbe.Count() == 1 and not missed)
                return verdict, string.format("%s ids_seen=%s", detail, perClient(replies, "ids_seen"))
            end,
        })
        local expectedGone: { number } = {}
        table.insert(checks, {
            id = "S42b",
            needsClients = true,
            act = function()
                expectedGone = idsOf(1)
                StudioProbe.Despawn(1)
                StudioProbe.instance():Publish("S42")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 0
            end,
            judge = function(replies, missed): (string, string)
                return judgeDestroy(replies, missed, expectedGone, 0)
            end,
        })
        table.insert(checks, {
            id = "S42c",
            needsClients = true,
            act = function()
                StudioProbe.Spawn(1)
                StudioProbe.instance():Publish("S42")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 1
            end,
            judge = function(replies, missed): (string, string)
                local verdict, detail = agree(replies, StudioProbe.Count() == 1 and not missed)
                return verdict,
                    string.format(
                        "%s distinct_ids=%s live=%d (a pooled recycle is two ids on the wire)",
                        detail,
                        perClient(replies, "distinct_ids"),
                        StudioProbe.Count()
                    )
            end,
        })
    end

    if wanted("S43") then
        local baseline = { audits = 0, desyncs = 0 }
        table.insert(checks, {
            id = "S43",
            needsClients = true,
            prepare = function()
                -- A replica must exist on every client before any of them arms. The
                -- write is meaningless against an empty class, and the old answer
                -- "no-replica" came from a Collect that raced the first Create.
                StudioProbe.Clear()
                StudioProbe.Spawn(1)
                local stats = Replication.stats()
                baseline = { audits = stats.audits, desyncs = stats.desyncs }
            end,
            act = function()
                StudioProbe.instance():Publish("S43")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 1
            end,
            judge = function(replies, missed): (string, string)
                -- Both counters are DELTAS over this check. The auditor runs on a 5 s
                -- wall clock in debug, and `server_desyncs=1` in session A was carried
                -- over from S41, so an absolute value says nothing about this write.
                -- The criterion is the desync delta: the server's own state and shadow
                -- must not disagree because of anything this check did. The audit
                -- delta is printed, not judged: a client-side write never reaches the
                -- server's auditor, so an audit count cannot evidence it either way.
                local stats = Replication.stats()
                local audits = stats.audits - baseline.audits
                local desyncs = stats.desyncs - baseline.desyncs
                local serverOk = StudioProbe.Count() == 1 and desyncs == 0 and not missed
                local verdict, detail = agree(replies, serverOk)
                return verdict,
                    string.format(
                        "%s build=%s server_ok_basis=desync_delta server_audits_delta=%d server_desyncs_delta=%d client_readonly=%s",
                        detail,
                        BUILD,
                        audits,
                        desyncs,
                        perClient(replies, "readonly")
                    )
            end,
            manual = {
                if BUILD == "debug"
                    then "the raise's top frame must be the client script line, and the server must log no audit for it"
                    else "the write must be ignored silently and the value on screen must keep tracking the server",
            },
        })
    end

    if wanted("S45") then
        table.insert(checks, {
            id = "S45",
            needsClients = true,
            act = function()
                StudioProbe.Clear()
                StudioProbe.Spawn(20)
                StudioProbe.instance():Publish("S45")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 20
            end,
            judge = function(replies, missed): (string, string)
                local verdict, detail = agree(replies, StudioProbe.Count() == 20 and not missed)
                return verdict,
                    string.format("%s spawned=20 duplicates=%s", detail, perClient(replies, "duplicates"))
            end,
        })
    end

    if wanted("S47") then
        table.insert(checks, {
            id = "S47",
            needsClients = true,
            act = function()
                StudioProbe.Clear()
                -- 520 at the default chunk of 50 is 11 chunks, so the snapshot is
                -- observably spread over many frames -- the reproducible stand-in for
                -- a client that arrives mid-snapshot.
                StudioProbe.Spawn(520)
                StudioProbe.instance():Publish("S47")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 520
            end,
            judge = function(replies, missed): (string, string)
                local stats = Replication.stats()
                local verdict, detail = agree(replies, StudioProbe.Count() == 520 and not missed)
                return verdict,
                    string.format(
                        "%s spawned=520 chunks_at_50=11 droppedForSyncing=%d client_count=%s",
                        detail,
                        stats.droppedForSyncing,
                        perClient(replies, "client_count")
                    )
            end,
            manual = {
                "Ready spam: the client fires the Ready remote in a loop for 5 s during the "
                    .. "snapshot; the server must stay responsive and create no duplicate replica",
                "a mid-snapshot disconnect cannot be produced in a local Play session; the "
                    .. "520-object chunked snapshot is the stand-in -- do not record it as a rejoin test",
                "wait until the server prints READY (or WAITING) before closing or rejoining a "
                    .. "client, or the run you are testing never started",
            },
        })
    end

    if wanted("S46") then
        table.insert(checks, {
            id = "S46",
            needsClients = true,
            act = function()
                StudioProbe.Clear()
                StudioProbe.Spawn(1000)
                StudioProbe.instance():Publish("S46")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 1000
            end,
            drive = startLoad,
            judge = function(replies, missed, extra): (string, string)
                -- `fast_enough` is parsed out of the stop report so the threshold is
                -- applied to a measured number rather than to a variable the load
                -- wrote behind the judge's back.
                local passes = tonumber(string.match(extra, "passes=(%d+)") or "0") or 0
                local verdict, detail =
                    agree(replies, StudioProbe.Count() == 1000 and passes >= 60 and not missed)
                return verdict,
                    string.format(
                        "%s objects=1000 %s server_units=ms_between_server_heartbeats client_units=ms_between_client_heartbeats client_mean_ms=%s build=%s",
                        detail,
                        extra,
                        perClient(replies, "mean_ms"),
                        BUILD
                    )
            end,
        })
    end

    return checks
end

-- ---------------------------------------------------------------------------
-- Main
-- ---------------------------------------------------------------------------
-- The spawner's Startup has already run by the time this Script does, so its enemy
-- is cleared here; `DisableSpawner` stops the timer that would add more.
task.wait(0)
if DISABLE_SPAWNER then
    StudioProbe.Clear()
end

awaitMintStarted()
RUNTIME_DEBUG = Replication.isDebug()

-- One "which build is this" line, plus a hard statement when the two independent
-- facts disagree.
--
-- `BuildInfo.mode` is what `mint build` wrote. `RUNTIME_DEBUG` is what the loaded
-- `Replication` module believes. They come from different places on purpose: a
-- stale `out/` (Rojo synced yesterday's tree) or a mixed pair (a debug build whose
-- `shared/` was not overwritten) makes them disagree, and nothing else does.
if RUNTIME_DEBUG ~= BuildInfo.debug then
    warn(
        string.format(
            "BUILD MISMATCH (server): out/ says mode=%s (mint %s) but the loaded runtime has " ..
            "debug=%s. Studio is serving a stale or mixed build; rebuild and let Rojo " ..
            "resync before running a session.",
            BuildInfo.mode,
            BuildInfo.mintVersion,
            tostring(RUNTIME_DEBUG)
        )
    )
end
print(
    string.format(
        "PROBE build=%s debug=%s mint=%s expected_clients=%d only=%s",
        BuildInfo.mode,
        tostring(RUNTIME_DEBUG),
        BuildInfo.mintVersion,
        EXPECTED_CLIENTS,
        if ONLY == "" then "all" else ONLY
    )
)
print(
    string.format(
        "PROBE attributes: ExpectedClients=%s DisableSpawner=%s Only=%s CheckLimit=%ds WaitReport=%ds",
        if EXPECTED_CLIENT_ATTRIBUTE == nil
            then "(unset, defaulting to 2 -- set it in Studio for sessions B and C)"
            else tostring(EXPECTED_CLIENT_ATTRIBUTE),
        tostring(DISABLE_SPAWNER),
        if ONLY == "" then "(unset)" else ONLY,
        CHECK_LIMIT,
        WAIT_REPORT
    )
)
if EXPECTED_CLIENTS == 0 then
    print("PROBE note: ExpectedClients=0, so the run will not wait for any client")
end
print("PROBE state: " .. liveKeys())

for _, player in ipairs(Players:GetPlayers()) do
    attach(player)
end

local checks = defineChecks()
local early: { ProbeProtocol.Check } = {}
local lockstep: { ProbeProtocol.Check } = {}
-- The flag is read a second time, after everything above has run. A change here means
-- the runtime was still being configured when the first read happened.
if Replication.isDebug() ~= RUNTIME_DEBUG then
    warn(string.format("BUILD FLAG CHANGED (server): debug was %s and is now %s", tostring(RUNTIME_DEBUG), tostring(Replication.isDebug())))
    RUNTIME_DEBUG = Replication.isDebug()
end

for _, check in ipairs(checks) do
    if check.needsClients then
        table.insert(lockstep, check)
    else
        table.insert(early, check)
    end
end

-- Server-only checks first: they need no client, so a broken bus shows up as a
-- broken bus rather than as a check that never begins.
for _, check in ipairs(early) do
    protocol.run(check)
end

if #lockstep > 0 then
    if EXPECTED_CLIENTS > 0 then
        protocol.awaitClients()
    end
    for _, check in ipairs(lockstep) do
        protocol.run(check)
    end
end

-- S48 is a MANUAL session: it only sets the world up.
if wanted("S48") then
    StudioProbe.Clear()
    StudioProbe.Spawn(10)
    StudioProbe.instance():Publish("S48")
    protocol.record("S48", "MANUAL", string.format("prepared live=%d churn=10/s", StudioProbe.Count()))
    protocol.manual(
        "MANUAL S48: leave this session running for 10 minutes and watch the Developer "
            .. "Console memory; the probe churns 10 objects/second. Expect a plateau, not a climb."
    )
end

-- ---------------------------------------------------------------------------
-- The block the owner pastes
-- ---------------------------------------------------------------------------
for _, line in ipairs(protocol.summary()) do
    print(line)
end
print("PROBE done; paste the PROBE SUMMARY block, plus any red errors")
