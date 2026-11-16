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
-- "virtual" only under the Lune harness, whose os.clock does not advance inside a
-- flush. Absent in Studio, where os.clock is real CPU time.
local RUNTIME_LUNE_VIRTUAL: boolean = (script:GetAttribute("ClockKind") :: string?) == "virtual"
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
-- S47b is opt-in: it runs only when the session names it in `Only`. A full run has two
-- clients that must both stay, so the self-kick must never happen by default.
local function optedIn(id: string): boolean
    if ONLY == "" then
        return false
    end
    for token in ONLY:gmatch("[^,]+") do
        if token:gsub("%s", "") == id then
            return true
        end
    end
    return false
end
local joinOrder = 0
-- The S47b leaver is the second client to join. The server names it here, before the
-- client reads its attribute, and tells the protocol to expect it to go.
local s47bLeaver: string? = nil
local s47bLeft = false
local function attach(player: Player)
    playerByName[player.Name] = player
    local entry = protocol.add(player.Name)
    ;(entry :: any).player = player
    readiness.joined(player.Name)
    joinOrder += 1
    if wanted("S48") then
        player:SetAttribute("MintS48Registry", true)
    end
    if optedIn("S47b") and joinOrder == 2 and s47bLeaver == nil then
        s47bLeaver = player.Name
        player:SetAttribute("MintS47bLeave", true)
        protocol.expectLeave(player.Name)
    end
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
--- Heartbeat intervals over `seconds`, in ms between Heartbeats (wall clock), the
--- same method the clients use, so the server's idle and loaded numbers are
--- comparable with each other and with the clients'.
local function heartbeatIntervals(seconds: number): { frames: number, mean_ms: number, worst_ms: number }
    local samples, total, worst = 0, 0, 0
    local connection = RunService.Heartbeat:Connect(function(dt: number)
        samples += 1
        total += dt
        if dt > worst then
            worst = dt
        end
    end)
    task.wait(seconds)
    connection:Disconnect()
    return {
        frames = samples,
        mean_ms = if samples > 0 then total / samples * 1000 else 0,
        worst_ms = worst * 1000,
    }
end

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
    local startedAt = os.clock()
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
                "window_s=%.2f passes=%d writes=%d frames=%d mean_ms=%.2f worst_ms=%.2f",
                os.clock() - startedAt,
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
-- S46 passes when the loaded frame time is within this multiple of the idle frame
-- time. The margin is generous on purpose: this is a regression tripwire for the
-- flush cost, not a benchmark, and Studio's own scheduling adds noise.
local RATIO_LIMIT = 3.0
local s46Idle: { frames: number, mean_ms: number, worst_ms: number }? = nil
local s46IdleFlush: { [string]: number }? = nil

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
        local baseline = { audits = 0, desyncs = 0, issues = 0 }
        local serverHpBefore = -1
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
                baseline = { audits = stats.audits, desyncs = stats.desyncs, issues = #Replication.issues() }
                serverHpBefore = StudioProbe.Roster()[1].hp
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
                local errors = #Replication.issues() - baseline.issues
                -- Release: the server's own value must be what it was before the
                -- client wrote. A client write that reached the server would change it.
                local serverHpAfter = StudioProbe.Roster()[1].hp
                local serverUnchanged = serverHpAfter == serverHpBefore
                local serverOk = StudioProbe.Count() == 1 and desyncs == 0 and not missed
                    and (BUILD == "debug" or (serverUnchanged and audits == 0 and errors == 0))
                local verdict, detail = agree(replies, serverOk)
                -- Each reason is named, so a FAIL says which sub-criterion broke.
                local reason = "ok"
                if StudioProbe.Count() ~= 1 then
                    reason = "count"
                elseif desyncs ~= 0 then
                    reason = "desync"
                elseif not serverUnchanged then
                    reason = "server_value_changed"
                elseif audits ~= 0 or errors ~= 0 then
                    reason = "server_logged"
                end
                return verdict,
                    string.format(
                        "%s build=%s server_ok_basis=%s server_hp_before=%d server_hp_after=%d server_unchanged=%s server_audits_delta=%d server_desyncs_delta=%d server_errors_delta=%d reason=%s client_readonly=%s client_local_after_write=%s client_first_user_frame=%s",
                        detail,
                        BUILD,
                        if BUILD == "debug" then "desync_delta" else "server_value_and_logs",
                        serverHpBefore,
                        serverHpAfter,
                        tostring(serverUnchanged),
                        audits,
                        desyncs,
                        errors,
                        reason,
                        perClient(replies, "readonly"),
                        perClient(replies, "local_after_write"),
                        perClient(replies, "first_user_frame")
                    )
            end,
            manual = {
                if BUILD == "debug"
                    then "the raise's top frame must be the client script line, and the server must log no audit for it"
                    else "RESULT says the client's local value diverges until the next update of that field; the next S43b check shows the server value on the client",
            },
        })
    end

    -- S43b: the server's next update of the same field overwrites the client's local
    -- write. Only meaningful in release, where the client's replica is writable. In
    -- debug the write was refused, so there is nothing to overwrite and it is skipped.
    if wanted("S43b") and BUILD == "release" then
        local expectedHp = -1
        table.insert(checks, {
            id = "S43b",
            needsClients = true,
            -- No prepare and no Spawn: S43b must act on the same replica S43 wrote to.
            -- Clearing or spawning here would give the client a fresh, never-written
            -- enemy, and the overwrite would be untested. Only the replica S43 left is
            -- valid for this check; it is the only one whose local write it can
            -- overwrite.
            act = function()
                -- The server changes the field the client wrote to, then publishes.
                StudioProbe.Damage(1, 7)
                expectedHp = StudioProbe.Roster()[1].hp
                StudioProbe.instance():Publish("S43b")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 1
            end,
            judge = function(replies: { ProbeProtocol.Participant }, missed: boolean): (string, string)
                local verdict, detail = agree(replies, StudioProbe.Count() == 1 and not missed)
                local clientSeen = perClient(replies, "shown_hp")
                -- The client shows the server's value only if every client reports
                -- the expected number after the overwrite.
                local shownOk = true
                for _, entry in ipairs(replies) do
                    if tostring(entry.payload.shown_hp) ~= tostring(expectedHp) then
                        shownOk = false
                    end
                end
                if not shownOk then
                    verdict = "FAIL"
                end
                return verdict,
                    string.format(
                        "%s build=%s server_hp=%d client_shown_hp=%s overwrite=%s",
                        detail,
                        BUILD,
                        expectedHp,
                        clientSeen,
                        if shownOk then "shown" else "stale"
                    )
            end,
            manual = {
                "RESULT says the client shows the server value after the overwrite (the local write from S43 is gone)",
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
                "S47 is not a leave test: a client that leaves mid-snapshot is S47b (opt-in, "
                    .. "two clients); the 520-object chunked snapshot here is the stand-in for "
                    .. "a late join -- do not record it as a rejoin test",
                "wait until the server prints READY (or WAITING) before closing or rejoining a "
                    .. "client, or the run you are testing never started",
            },
        })
    end

    if optedIn("S47b") then
        table.insert(checks, {
            id = "S47b",
            needsClients = true,
            act = function()
                -- The leaver goes on its own (LocalPlayer:Kick). Wait for it, with a bound,
                -- so the post-leave changes are made only after the drop has happened.
                -- A local copy: the analyzer does not narrow the mutable upvalue across the loop.
                local leaver = s47bLeaver
                for _ = 1, 240 do
                    if leaver == nil or protocol.hasLeft(leaver) then
                        break
                    end
                    task.wait(0.25)
                end
                s47bLeft = leaver ~= nil and protocol.hasLeft(leaver)
                -- After the leave: destroy the 520 snapshot world, create 3, damage 1.
                StudioProbe.Clear()
                StudioProbe.Spawn(3)
                StudioProbe.Damage(1, 40)
                StudioProbe.instance():Publish("S47b")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 3
            end,
            judge = function(replies, missed): (string, string)
                local stats = Replication.stats()
                local agreed, detail = ProbeProtocol.agree(replies, StudioProbe.Count() == 3 and not missed)
                local reasons: { string } = {}
                if not s47bLeft then
                    table.insert(reasons, string.format("leaver-did-not-leave observed=stayed expected=left"))
                end
                if stats.droppedWhileSyncing < 1 then
                    table.insert(reasons, string.format("leave-not-mid-snapshot observed=droppedWhileSyncing=%d expected>=1", stats.droppedWhileSyncing))
                end
                if stats.trackedPlayers ~= 1 then
                    table.insert(reasons, string.format("state-not-dropped observed=tracked=%d expected=1", stats.trackedPlayers))
                end
                local verdict = agreed
                if verdict == "PASS" and #reasons > 0 then
                    verdict = "PARTIAL"
                end
                if #reasons > 0 then
                    detail = string.format("%s reason=%s", detail, table.concat(reasons, "; "))
                end
                return verdict,
                    string.format(
                        "%s left=%s tracked=%d syncing=%d dropped_while_syncing=%d",
                        detail,
                        tostring(s47bLeft),
                        stats.trackedPlayers,
                        stats.syncingPlayers,
                        stats.droppedWhileSyncing
                    )
            end,
            manual = {
                "S47b leaves the leaver by its own LocalPlayer:Kick after its replica count "
                    .. "is between 1 and 519; the server cannot kick it, by design",
            },
        })
    end

    if wanted("S46") then
        table.insert(checks, {
            id = "S46",
            needsClients = true,
            -- The idle baseline is measured by the server before the load starts, with
            -- the same method the loaded window uses. The judge compares loaded with
            -- idle; an absolute frame time is not the test, since Studio throttling
            -- varies by machine.
            act = function()
                StudioProbe.Clear()
                StudioProbe.Spawn(1000)
                StudioProbe.instance():Publish("S46")
            end,
            settle = function(): boolean
                return StudioProbe.Count() == 1000
            end,
            -- Runs after settle and before the load, so the idle window measures the
            -- settled 1000-object world with nothing else running.
            drive = function(onStop: (string) -> ()): () -> ()
                Replication.takeFlushWindow()
                s46Idle = heartbeatIntervals(4)
                s46IdleFlush = Replication.takeFlushWindow()
                return startLoad(onStop)
            end,
            judge = function(replies, missed, extra): (string, string)
                -- `passes` is parsed out of the stop report so the pass threshold is
                -- applied to a measured number, not to a variable the load wrote.
                local passes = tonumber(string.match(extra, "passes=(%d+)") or "0") or 0
                local loadFlush = Replication.takeFlushWindow()
                local idle = s46Idle or { frames = 0, mean_ms = 0, worst_ms = 0 }
                local idleFlush = s46IdleFlush or { flushes = 0, meanMicros = 0, maxMicros = 0, dirtyPerFlush = 0, valuesPerFlush = 0 }
                -- Ratio of loaded to idle mean frame time. Above RATIO_LIMIT the load
                -- is slowing the server down by more than the margin allows.
                local ratio = if idle.mean_ms > 0 then (tonumber(string.match(extra, "mean_ms=([%d%.]+)")) or 0) / idle.mean_ms else 0
                local slowOk = ratio > 0 and ratio <= RATIO_LIMIT
                local verdict, detail =
                    agree(replies, StudioProbe.Count() == 1000 and passes >= 60 and slowOk and not missed)
                return verdict,
                    string.format(
                        "%s objects=1000 idle_vs_loaded: idle_frames=%d idle_mean_ms=%.2f idle_worst_ms=%.2f loaded_mean_ms=%s loaded_ratio=%.2f limit=%.1f | %s | flush_idle: flushes=%d mean_us=%.1f max_us=%.1f dirty=%.0f values=%.0f | flush_loaded: flushes=%d mean_us=%.1f max_us=%.1f dirty=%.0f values=%.0f | flush_cost_clock=%s server_units=ms_between_server_heartbeats client_units=ms_between_client_heartbeats client_mean_ms=%s build=%s",
                        detail,
                        idle.frames,
                        idle.mean_ms,
                        idle.worst_ms,
                        string.match(extra, "mean_ms=([%d%.]+)") or "?",
                        ratio,
                        RATIO_LIMIT,
                        extra,
                        idleFlush.flushes,
                        idleFlush.meanMicros,
                        idleFlush.maxMicros,
                        idleFlush.dirtyPerFlush,
                        idleFlush.valuesPerFlush,
                        loadFlush.flushes,
                        loadFlush.meanMicros,
                        loadFlush.maxMicros,
                        loadFlush.dirtyPerFlush,
                        loadFlush.valuesPerFlush,
                        -- Lune's os.clock is the virtual clock, which does not advance
                        -- inside one flush, so its flush numbers read 0. Studio's
                        -- os.clock is real CPU time. Say which one this run measured.
                        if RUNTIME_LUNE_VIRTUAL then "virtual_zero_see_bench" else "os.clock",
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

-- S47b: the world exists before any client is ready, so the leaver's join snapshot is
-- 11 chunks at 50 and it can leave while that snapshot is still in progress.
if optedIn("S47b") then
    StudioProbe.Clear()
    StudioProbe.Spawn(520)
    print("PROBE S47b: prepared 520 objects before any client is ready (11 chunks at 50)")
end

if #lockstep > 0 then
    if EXPECTED_CLIENTS > 0 then
        protocol.awaitClients()
    end
    for _, check in ipairs(lockstep) do
        protocol.run(check)
    end
end

-- S48 is a MANUAL session. It churns 10 objects a second (destroy 10, create 10) through
-- the pool, and prints the registry sizes so a leak shows in the Output window without the
-- Developer Console: the server line here, and a `REGISTRY S48` line in each client's Output.
-- `S48Window` (seconds, default 0 = run until Stop) exists so the offline harness can run
-- the churn for a bounded time; Studio leaves it at 0.
if wanted("S48") then
    StudioProbe.Clear()
    StudioProbe.Spawn(10)
    StudioProbe.instance():Publish("S48")
    protocol.record("S48", "MANUAL", string.format("prepared live=%d churn=10/s", StudioProbe.Count()))
    local EnemyClass = require(ServerCode.server.Enemy)
    local churned = 0
    local function registry(label: string)
        local stats = Replication.stats()
        print(
            string.format(
                "REGISTRY S48 %s server roster=%d live_objects=%d tracked_players=%d syncing_players=%d pooled_available=%d churned=%d",
                label,
                StudioProbe.Count(),
                stats.objects,
                stats.trackedPlayers,
                stats.syncingPlayers,
                -- __pool is emitted by codegen for pooled classes and is not in the Luau type.
                (EnemyClass :: any).__pool:Available(),
                churned
            )
        )
    end
    registry("start")
    task.spawn(function()
        local elapsed = 0
        while true do
            task.wait(1)
            elapsed += 1
            StudioProbe.Clear()
            StudioProbe.Spawn(10)
            churned += 10
            if elapsed % 60 == 0 then
                registry(string.format("t=%dm", elapsed // 60))
            end
        end
    end)
    local window = (script:GetAttribute("S48Window") :: number?) or 0
    if window > 0 then
        task.wait(window)
        registry(string.format("t=%ds (window end)", window))
    end
    protocol.manual(
        "MANUAL S48: leave this session running for 10 minutes. The REGISTRY S48 lines print at "
            .. "start and every minute; the last one before you press Stop is the end. roster is the "
            .. "Enemy objects the probe holds; live_objects is every replicated object, which is "
            .. "roster plus 1 (the StudioProbe singleton). roster, live_objects, tracked_players and "
            .. "pooled_available must stay flat while churned climbs by 10/s. A rising live_objects "
            .. "or pooled_available is the leak."
    )
end

-- ---------------------------------------------------------------------------
-- The block the owner pastes
-- ---------------------------------------------------------------------------
for _, line in ipairs(protocol.summary()) do
    print(line)
end
print("PROBE done; paste the PROBE SUMMARY block, plus any red errors")
