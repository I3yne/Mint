--!strict
-- Studio probe, client half. Runs in StarterPlayerScripts as a *LocalScript*.
--
-- Read state from here, never from the Command Bar. `Replication` is a module and
-- each script loads its own: the Command Bar has its own registry and no remote
-- connection, so `Replication.stats()` there answers zeros and `Enemy.count()`
-- answers 0 -- which reads as a failure and is not one.
--
-- This script takes part in a lockstep conversation rather than sleeping and hoping:
--
--   Prepare S## -> connect this check's listeners, reply Armed S##
--   (the server acts, then watches its own state)
--   Collect S## -> measure, reply Result S##, print the local view
--
-- "Ready" is not "the script started". It means all of: the game loaded, Mint
-- started, the replication client finished its first snapshot, and 15 s of healthy
-- frames have passed with no hitch longer than 0.1 s in the last 10. A client that
-- says Ready early makes every later check flaky in a way that looks like a
-- replication bug, so the bar is deliberately high and it is reported while waiting.

local ReplicatedStorage = game:GetService("ReplicatedStorage")
local RunService = game:GetService("RunService")
local Players = game:GetService("Players")

-- The facade, not the class: a `@server` class compiles into the server half, which
-- a client cannot require at all. `mint build` writes the replica facade to
-- `out/shared/<the .mint file's folder under src>/<Class>Replica.luau`, and Rojo maps
-- `out/shared` to `ReplicatedStorage.SharedContent`. Both paths are copied from a
-- real build.
local Shared = ReplicatedStorage:WaitForChild("SharedContent")
local EnemyModule = require(Shared.server.EnemyReplica)
local Enemy = EnemyModule
--- The record shape the facade's `onEach` hands out. The facade exports it; it does
--- not export a type called `Replica`, so naming it here is what makes the map below
--- type-check.
type EnemyReplica = EnemyModule.EnemyReplica
local StudioProbe = require(Shared.server.StudioProbeReplica)
local Replication = require(Shared.Mint.Replication)
local Mint = require(Shared.Mint.Mint)
local ProbeBus = require(ReplicatedStorage:WaitForChild("StudioProbeShared").ProbeBus)
local ProbeSettle = require(ReplicatedStorage:WaitForChild("StudioProbeShared").ProbeSettle)
-- The output budget and the per-check ring (studio/shared/ProbeLog.luau, Lune-tested).
local ProbeLog = require(ReplicatedStorage:WaitForChild("StudioProbeShared").ProbeLog)
local clientLog = ProbeLog.new()

local player = Players.LocalPlayer

-- S47b: the designated leaver. The server sets the attribute on the second client to
-- join; nothing happens on any other client. Once the replica count shows the join
-- snapshot is partly delivered (1 to 519 of 520), this client kicks itself. Roblox
-- allows `LocalPlayer:Kick()` from a LocalScript: only the local client is removed.
task.spawn(function()
    local deadline = os.clock() + 20
    while not player:GetAttribute("MintS47bLeave") and os.clock() < deadline do
        task.wait(0.1)
    end
    if not player:GetAttribute("MintS47bLeave") then
        return
    end
    local limit = os.clock() + 60
    while os.clock() < limit do
        local count = Enemy.count()
        if count >= 1 and count < 520 then
            print(string.format("S47b: leaving mid-snapshot at replicas=%d of 520", count))
            player:Kick("S47b: probe client left mid-snapshot on purpose")
            return
        end
        task.wait(0.02)
    end
    print("S47b: never saw a partial snapshot, so this client did not leave")
end)

-- S48: this client's own replica count, once a minute, in its Output. A leak on the client
-- side shows here without the Developer Console. Runs only when the server sets the attribute.
task.spawn(function()
    local deadline = os.clock() + 20
    while not player:GetAttribute("MintS48Registry") and os.clock() < deadline do
        task.wait(0.5)
    end
    if not player:GetAttribute("MintS48Registry") then
        return
    end
    local elapsed = 0
    print(string.format("REGISTRY S48 start client replicas=%d", Enemy.count()))
    while true do
        task.wait(1)
        elapsed += 1
        if elapsed % 60 == 0 then
            print(string.format("REGISTRY S48 t=%dm client replicas=%d", elapsed // 60, Enemy.count()))
        end
    end
end)
-- Which build these *files* are, from the module `mint build` regenerates every
-- run, versus what the loaded runtime believes. The pair is the whole point: one
-- of them is a fact about the files Rojo synced, the other about the module that
-- executed, and a stale or mixed `out/` makes them disagree (D089).
local BuildInfo = require(
    ReplicatedStorage:WaitForChild("SharedContent"):WaitForChild("MintBuildInfo")
)
local Build: string = BuildInfo.mode
-- Read after Mint has started (see below), never at load: the bootstrap sets the flag
-- and this script runs on its own schedule. Reading here gave `debug=false` on a debug
-- build, which is the session-A BUILD MISMATCH that was not a mismatch.
local runtimeDebug: boolean = false

-- ---------------------------------------------------------------------------
-- Settle criteria -- all four are reported, so a slow client is legible
-- ---------------------------------------------------------------------------
-- The settle policy lives in `ProbeSettle` so it can be tested on Lune: the
-- session-A bug was a policy threshold in a LocalScript, which no test could reach.
local HEALTHY_STREAK = ProbeSettle.STREAK
--- How often to print progress while settling.
-- One settle line per ProbeLog.SETTLE_EVERY seconds, as the owner asked (10 s).
local SETTLE_REPORT = ProbeLog.SETTLE_EVERY
--- How often to tell the server what is blocking, while blocked.
local PROGRESS_REPORT = 10

-- ---------------------------------------------------------------------------
-- Observation
-- ---------------------------------------------------------------------------
local seen: { number } = {}
local removed: { number } = {}
local current: { [number]: EnemyReplica } = {}

Enemy.onEach(function(replica)
    if current[replica.Id] == nil then
        table.insert(seen, replica.Id)
        current[replica.Id] = replica
    end
end)

-- There is no `Enemy.onRemoved` on the facade: it exposes onEach/getAll/getById/
-- count and nothing else. Removal is a runtime signal keyed by class id, so it is
-- taken from `Replication.removed` with the id the facade registers under -- copied
-- from the generated `describe(...)` call, not guessed.
local ENEMY_CLASS = 1004962635

-- Per-replica `Destroyed`, connected for every replica the class ever holds. `onEach`
-- covers the replicas that exist now and every later arrival through `Added`, so a
-- replica created after this script started is observed from its first moment.
local destroyedLog: { number } = {}
Enemy.onEach(function(replica)
    replica.Destroyed:Connect(function(gone)
        table.insert(destroyedLog, gone.Id)
    end)
end)
Replication.removed(ENEMY_CLASS, function(replica)
    table.insert(removed, replica.Id)
    current[replica.Id] = nil
end)

-- The probe's own record: the server publishes the phase and its live count, so the
-- client can compare two independently produced numbers instead of printing one twice.
local serverPhase = "?"
local serverLive = -1
StudioProbe.onEach(function(record)
    record.PhaseChanged:Connect(function(value: string)
        serverPhase = value
    end)
    record.LiveChanged:Connect(function(value: number)
        serverLive = value
    end)
    serverPhase = record.phase
    serverLive = record.live
end)

local function distinct(list: { number }): number
    local set: { [number]: boolean } = {}
    for _, id in ipairs(list) do
        set[id] = true
    end
    local count = 0
    for _ in pairs(set) do
        count += 1
    end
    return count
end

-- ---------------------------------------------------------------------------
-- The bus
-- ---------------------------------------------------------------------------
-- The server creates the remote, and a client's LocalScript can run first: the two
-- halves start in the same frame, and nothing orders them. `remote(false)` does not
-- create and does not wait, so calling it once would let the client bail on frame 1
-- and report "no bus" for a bus that appears a frame later. Wait for it, with a
-- bounded limit and a clear message, because a genuinely missing remote is a
-- different problem from a slow one.
local bus = ProbeBus.remote(false)
if bus == nil then
    local folder = ReplicatedStorage:WaitForChild("MintStudioProbe", 30)
    if folder == nil then
        warn(
            "PROBE: no MintStudioProbe folder after 30s -- is Rojo serving studio.project.json? "
                .. "The client cannot take part without it."
        )
        return
    end
    local remote = folder:WaitForChild("ProbeBus", 15)
    if remote == nil then
        warn("PROBE: MintStudioProbe exists but has no ProbeBus remote; the server half did not run")
        return
    end
    bus = remote
end

-- Past the guard above, `bus` cannot be nil, but the type still says it can. One
-- cast here keeps every later `bus:FireServer` clean.
local wire: RemoteEvent = bus :: RemoteEvent

--- Send on the probe's own bus. The kind is the `Kind` union, not `string`, so a
--- typo in a message name is a type error rather than a silently ignored packet.
local function send(kind: ProbeBus.Kind, check: string, step: number, payload: { [string]: any }?)
    wire:FireServer(ProbeBus.message(kind, check, step, payload))
end

-- ---------------------------------------------------------------------------
-- Settle: the server does not start until this has passed
-- ---------------------------------------------------------------------------
--- Wall clock, not the frame delta. `dt` is the frame budget the engine measured;
--- `os.clock` is what a person experienced, and a stalled window reports a large
--- `dt` for a *single* frame however long the process was actually frozen.
local lastFrameAt = os.clock()

local frameState = { healthyFor = 0, worstFrame = 0 }

local heartbeat = RunService.Heartbeat:Connect(function(dt: number)
    local nowClock = os.clock()
    local gap = nowClock - lastFrameAt
    lastFrameAt = nowClock
    -- The worse of the two. `dt` is the engine's own frame budget; the wall-clock
    -- delta catches a suspended process that the engine resumed with a normal dt.
    ProbeSettle.frame(frameState, math.max(dt, gap))
end)

--- `Mint.started` flips once the client's Mint runtime has run its startup phases.
--- Requiring the module is not the same thing: a client can hold the object for
--- frames before `started` is true, and every scheduled handler is queued until it
--- is. Mirrors the same check in `Mint.after` (Mint.luau:111).
local function mintStarted(): boolean
    return (Mint :: any).started == true
end

local function awaitedSnapshot(): boolean
    -- "First snapshot finished" is either the explicit SNAPSHOT_DONE (which the
    -- runtime does not expose as a signal) or the observable consequence: the probe's
    -- own record arrived and carries a phase, which only happens after the server has
    -- published one and the client has applied the batch that carried it.
    if Enemy.count() > 0 then
        return true
    end
    return serverPhase ~= "?" and serverLive >= 0
end

local announced = 0
local progression = 0
local snapshotAt: number? = nil
local lastBlocking: string? = nil
local settleStartedAt = os.clock()

while true do
    local nowClock = os.clock()
    local loaded = game:IsLoaded()
    local started = mintStarted()
    local snapshot = awaitedSnapshot()
    if snapshot and snapshotAt == nil then
        -- The minimum and the streak start at (snapshot done), not at script start:
        -- a client that spent 30 s receiving a 520-object world has not been idle.
        snapshotAt = nowClock
        frameState.healthyFor = 0
        frameState.worstFrame = 0
        lastFrameAt = nowClock
    end

    local verdict = ProbeSettle.evaluate({
        loaded = loaded,
        mint = started,
        snapshot = snapshot,
        snapshotAt = snapshotAt,
        now = nowClock,
        healthyFor = frameState.healthyFor,
        worstFrame = frameState.worstFrame,
    })
    lastBlocking = verdict.blockedOn
    if verdict.settled then
        break
    end

    if nowClock - announced >= SETTLE_REPORT then
        announced = nowClock
        print(
            string.format(
                "PROBE client settling: t=%.1fs loading=%s mint=%s snapshot=%s healthy=%.1fs/%.0fs "
                    .. "blocked_on=%s worst_frame_ms=%.0f",
                nowClock - settleStartedAt,
                tostring(loaded),
                tostring(started),
                tostring(snapshot),
                frameState.healthyFor,
                HEALTHY_STREAK,
                tostring(lastBlocking),
                frameState.worstFrame * 1000
            )
        )
    end
    -- While blocked, tell the server which criterion it is. The server prints it
    -- only if this client stays blocked past its own limit; a client that settles
    -- normally costs one message every 10 s and nothing else.
    if nowClock - progression >= PROGRESS_REPORT then
        progression = nowClock
        -- The last few problems the runtime logged. `blocked_on=snapshot` alone does
        -- not say whether the snapshot is slow or impossible; an unknown class key
        -- does, and Output has scrolled past it by the time anyone looks.
        local issues = Replication.issues()
        send("Progress", "", 0, {
            blocked_on = tostring(lastBlocking),
            t = string.format("%.1f", nowClock - settleStartedAt),
            loaded = tostring(loaded),
            mint = tostring(started),
            snapshot = tostring(snapshot),
            -- Flat and length-limited: the wire carries values, and the server
            -- prints at most these three.
            issues = table.concat(issues, " | "),
        })
        if #issues > 0 then
            print(string.format("PROBE client settling: last %d issue(s): %s", #issues, table.concat(issues, " | ")))
        end
    end
    task.wait(0.25)
end
heartbeat:Disconnect()
print(
    string.format(
        "PROBE client settle done: t=%.1fs snapshot_done_at=%.1fs quiet=%.1fs",
        os.clock() - settleStartedAt,
        (snapshotAt or settleStartedAt) - settleStartedAt,
        os.clock() - (snapshotAt or settleStartedAt)
    )
)

-- Startup is complete, so the flag is now real. Read it, compare it with the build
-- the files say they are, and say which side this is.
runtimeDebug = Replication.isDebug()
local mismatch = ProbeSettle.buildMismatch(BuildInfo.mode, runtimeDebug)
if mismatch then
    warn(mismatch .. " (client " .. player.Name .. ", side=client)")
end

print(
    string.format(
        "PROBE client ready: player=%s build=%s debug=%s mint=%s settle=%.1fs "
            .. "loaded=%s started=%s snapshot=%s",
        player.Name,
        Build,
        tostring(runtimeDebug),
        BuildInfo.mintVersion,
        os.clock() - settleStartedAt,
        tostring(game:IsLoaded()),
        tostring(mintStarted()),
        tostring(awaitedSnapshot())
    )
)
send("Ready", "", 0, {
    build = Build,
    debug = tostring(runtimeDebug),
    mint = BuildInfo.mintVersion,
    settle = string.format("%.1f", os.clock() - settleStartedAt),
})

-- ---------------------------------------------------------------------------
-- Per-check handlers
-- ---------------------------------------------------------------------------
-- One handler per check id. Each returns the payload to report. A check with no
-- handler still replies Armed and Result so the server's lockstep cannot hang: a
-- silent client would look like a slow one forever.
type Measured = { [string]: any }

local handlers: { [string]: () -> Measured } = {}
-- What each check needs in place before this client arms. Runs after the server's own
-- `prepare` and before `Armed`, so the server only acts once every client is ready.
local prepares: { [string]: () -> () } = {}
-- Counts taken when a client arms: a check's observations are the ones after these.
local armedMarks = { removed = 0, destroyed = 0 }
-- S43 needs a replica before it writes; this records whether one arrived in time.
local prepareReason = ""
-- S46's idle baseline, measured before the load starts.
local idleBaseline: Measured? = nil

-- A small helper so every check measures "did we reach N" the same way: poll the
-- observable state with a finite limit, and report the observed number either way.
local function awaitCount(target: number, seconds: number): number
    local deadline = os.clock() + seconds
    while Enemy.count() < target and os.clock() < deadline do
        task.wait(0.05)
    end
    return Enemy.count()
end

--- Ids in the same format the server uses to compare them: sorted, comma-joined.
local function idList(ids: { number }): string
    if #ids == 0 then
        return "none"
    end
    local copy = table.clone(ids)
    table.sort(copy)
    return table.concat(copy, ",")
end

--- Everything after `mark` in a log, as its own list.
local function since(log: { number }, mark: number): { number }
    local out = {}
    for index = mark + 1, #log do
        table.insert(out, log[index])
    end
    return out
end

--- Frame intervals over `seconds`, in milliseconds between consecutive Heartbeats.
--- That is wall-clock time: a frame's interval includes everything that frame did, and
--- under Studio throttling it is the throttle, not the work.
local function frameIntervals(seconds: number): Measured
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
        mean_ms = string.format("%.2f", if samples > 0 then total / samples * 1000 else 0),
        worst_ms = string.format("%.2f", worst * 1000),
    }
end

--- What this client observed of the check's destroys, since it armed. Reported as
--- sets, so the server can compare them with the ids it destroyed. Nothing here
--- assumes what should have happened.
local function destroyReport(): Measured
    -- One frame of slack so a destroy the server sent just before Collect has landed.
    task.wait(0.5)
    local removedIds = since(removed, armedMarks.removed)
    local destroyedIds = since(destroyedLog, armedMarks.destroyed)
    local seen: { [number]: boolean } = {}
    local union: { number } = {}
    for _, id in ipairs(removedIds) do
        if not seen[id] then
            seen[id] = true
            table.insert(union, id)
        end
    end
    for _, id in ipairs(destroyedIds) do
        if not seen[id] then
            seen[id] = true
            table.insert(union, id)
        end
    end
    local stillResolves: { number } = {}
    for _, id in ipairs(union) do
        if Enemy.getById(id) ~= nil then
            table.insert(stillResolves, id)
        end
    end
    local live = Enemy.count()
    print(
        string.format(
            "PROBE client observed: destroyed(per replica)=%s removed(class)=%s still_resolves(getById)=%s live=%d",
            idList(destroyedIds),
            idList(removedIds),
            idList(stillResolves),
            live
        )
    )
    return {
        verdict = if #removedIds > 0 and #stillResolves == 0 and live >= 0 then "PASS" else "FAIL",
        removed_ids = idList(removedIds),
        destroyed_ids = idList(destroyedIds),
        dangling_ids = idList(stillResolves),
        live = live,
    }
end

--- The frames of a traceback, one string each, with indentation removed. The first line
--- is the message, and Lune and Studio differ on whether a "stack traceback:" header
--- follows it, so both are handled: the frames start after the header when there is
--- one, and after the message when there is not.
local function frames(trace: string): { string }
    local lines: { string } = {}
    for line in string.gmatch(trace, "[^\n]+") do
        table.insert(lines, line)
    end
    local first = 2
    for index, line in ipairs(lines) do
        if string.find(line, "stack traceback:", 1, true) then
            first = index + 1
            break
        end
    end
    local out = {}
    for index = first, #lines do
        table.insert(out, (string.gsub(lines[index], "^%s+", "")))
    end
    return out
end

handlers.S39 = function(): Measured
    local count = awaitCount(3, 30)
    -- The read-only write is part of S39 and belongs here: it must run in a script
    -- that really owns a replica, so the traceback names a real line.
    local first = Enemy.getAll()[1]
    local readonly = "no-replica"
    local hpBefore = "?"
    local hpAfter = "?"
    if first ~= nil then
        hpBefore = tostring(first.hp)
        local ok = pcall(function()
            first.hp = 999
        end)
        hpAfter = tostring(first.hp)
        -- Debug: the guard must refuse. Release: plain tables, so a local write is
        -- allowed and does not raise (docs/REPLICATION_R2.md). The local value is
        -- reported but not judged; the server's value is.
        if Build == "debug" then
            readonly = if ok then "NOT-REFUSED" else "refused"
        else
            readonly = if ok then "local-write" else "raised"
        end
    end
    local verdict = if count >= 3 and distinct(seen) == #seen
        then "PASS"
        elseif count > 0 then "PARTIAL"
        else "FAIL"
    -- In debug a write that was not refused is a failure. In release it is allowed.
    if readonly == "NOT-REFUSED" or readonly == "raised" then
        verdict = "FAIL"
    end
    -- Name the first sub-criterion that broke, so a FAIL says why. Each reason is
    -- checked in the order the verdict above reads them.
    local reason, observed, expected = "", "", ""
    if count < 3 then
        reason, observed, expected = "arrived", tostring(count), "3"
    elseif distinct(seen) ~= #seen then
        reason, observed, expected = "duplicates", tostring(#seen - distinct(seen)), "0"
    elseif readonly == "NOT-REFUSED" then
        reason, observed, expected = "readonly", readonly, "refused"
    elseif readonly == "raised" then
        reason, observed, expected = "write", readonly, "no error (release tables are writable)"
    end
    return {
        verdict = verdict,
        client_count = count,
        seen = #seen,
        distinct_seen = distinct(seen),
        readonly = readonly,
        hp_before = hpBefore,
        hp_after = hpAfter,
        reason = reason,
        observed = observed,
        expected = expected,
    }
end

handlers.S40 = function(): Measured
    local count = awaitCount(5, 30)
    return { verdict = if count >= 5 then "PASS" else "FAIL", seen = #seen, client_count = count }
end

prepares.S43 = function()
    local deadline = os.clock() + 30
    while Enemy.count() < 1 and os.clock() < deadline do
        task.wait(0.05)
    end
    if Enemy.count() < 1 then
        prepareReason = string.format("no replica arrived before Armed (waited 30 s; client count %d)", Enemy.count())
    else
        prepareReason = ""
    end
    print(string.format("PROBE client S43 prepare: count=%d reason=%s", Enemy.count(), if prepareReason == "" then "none" else prepareReason))
end

prepares.S46 = function()
    idleBaseline = frameIntervals(4)
end

handlers.S40b = function(): Measured
    return destroyReport()
end

handlers.S42 = function(): Measured
    local count = awaitCount(1, 30)
    return { verdict = if count == 1 then "PASS" else "FAIL", ids_seen = distinct(seen), client_count = count }
end

handlers.S42b = function(): Measured
    return destroyReport()
end

handlers.S42c = function(): Measured
    local count = awaitCount(1, 30)
    -- The recycle must arrive as a *new* id, so the distinct total grows while the
    -- live count stays 1: two Creates, one live at a time.
    local ids = distinct(seen)
    local verdict = if count == 1 and ids >= 2 then "PASS" elseif count == 1 then "PARTIAL" else "FAIL"
    return { verdict = verdict, distinct_ids = ids, client_count = count }
end

handlers.S43 = function(): Measured
    if prepareReason ~= "" then
        return {
            verdict = "FAIL", readonly = "no-replica", reason = "prepare",
            observed = prepareReason, expected = "a replica before the write",
        }
    end
    local first = Enemy.getAll()[1]
    if first == nil then
        return {
            verdict = "FAIL", readonly = "no-replica", reason = "replica",
            observed = "none", expected = "a replica before the write",
        }
    end
    local before = tostring(first.hp)
    -- The write, inside a message handler so the traceback is taken where it happened.
    local raised: { message: string, trace: string }? = nil
    local ok = xpcall(function()
        first.hp = 999
    end, function(err)
        raised = { message = tostring(err), trace = debug.traceback(tostring(err), 2) }
    end)
    local after = tostring(first.hp)
    if Build == "debug" then
        if ok or raised == nil then
            return {
                verdict = "FAIL", readonly = "NOT-REFUSED", before = before, after = after,
                reason = "readonly", observed = "write accepted", expected = "raised",
            }
        end
        local message = (raised :: { message: string, trace: string }).message
        local trace = frames((raised :: { message: string, trace: string }).trace)
        local top = trace[1] or "none"
        -- The guard is a metamethod, so its own frame is always the top one; the frame
        -- that matters to the owner is the first one outside the runtime.
        local userFrame = "none"
        for _, frame in ipairs(trace) do
            if not string.find(frame, "Replication", 1, true) then
                userFrame = frame
                break
            end
        end
        local hasReadOnly = string.find(message, "read-only", 1, true) ~= nil
        local fromProbe = string.find(userFrame, "StudioProbe", 1, true) ~= nil
        print(
            string.format(
                "PROBE client S43 raise: message=%s | top_frame=%s | first_user_frame=%s",
                message,
                top,
                userFrame
            )
        )
        local passed = hasReadOnly and fromProbe
        return {
            verdict = if passed then "PASS" else "FAIL",
            readonly = "refused",
            read_only_in_message = tostring(hasReadOnly),
            top_frame = top,
            first_user_frame = userFrame,
            before = before,
            after = after,
            reason = if passed then "" elseif not hasReadOnly then "message" else "frame",
            observed = if passed then "" elseif not hasReadOnly then message else userFrame,
            expected = if passed then "" elseif not hasReadOnly then "read-only error" else "a StudioProbe frame",
        }
    end
    -- Release keeps client replicas as plain tables (docs/REPLICATION_R2.md): a write
    -- from a client is allowed to change the local value and is never sent to the
    -- server. So the write passes as long as it does not raise. The local value is
    -- printed and returned, but it is not the criterion: the server's value is, and
    -- the server checks that itself through the probe channel.
    local passed = ok
    print(string.format("PROBE client S43 release write: local after write=%s (server is not told)", after))
    return {
        verdict = if passed then "PASS" else "FAIL",
        readonly = if ok then "local-write" else "raised",
        before = before,
        after = after,
        local_after_write = after,
        -- Release does not raise, so there is no user frame to report. Said, not left nil.
        first_user_frame = "none (release write does not raise)",
        reason = if passed then "" else "write",
        observed = if passed then "" else "raised",
        expected = if passed then "" else "no error (release tables are writable)",
    }
end

-- S43b: after the server overwrote the field, this client reads the value on its own
-- replica. Release only (the server does not run S43b in debug).
handlers.S43b = function(): Measured
    local count = awaitCount(1, 30)
    local first = Enemy.getAll()[1]
    -- The server's overwrite is a network update, so it lands after this handler
    -- starts. Wait until the replica stops showing the local write from S43 (999)
    -- or the limit passes. Reading once would race the update and report the stale
    -- value as if it were the answer.
    local deadline = os.clock() + 10
    while first ~= nil and tostring(first.hp) == "999" and os.clock() < deadline do
        task.wait(0.05)
    end
    local shown = if first ~= nil then tostring(first.hp) else "none"
    return {
        verdict = if count == 1 and first ~= nil then "PASS" else "FAIL",
        client_count = count,
        shown_hp = shown,
        reason = if count == 1 and first ~= nil then "" elseif count == 0 then "arrived" else "replica",
        observed = if count == 1 and first ~= nil then "" else tostring(count),
        expected = if count == 1 and first ~= nil then "" else "1",
    }
end

handlers.S45 = function(): Measured
    local count = awaitCount(20, 30)
    local duplicates = #seen - distinct(seen)
    local verdict = if count == 20 and duplicates == 0
        then "PASS"
        elseif count > 0 then "PARTIAL"
        else "FAIL"
    return { verdict = verdict, client_count = count, duplicates = duplicates }
end

handlers.S47 = function(): Measured
    -- Ready spam: fire the handshake far more often than the runtime does, for 5 s,
    -- while the 520-object snapshot is still arriving. The server must stay
    -- responsive and create no duplicate replica.
    local fired = 0
    local spamUntil = os.clock() + 5
    task.spawn(function()
        while os.clock() < spamUntil do
            Replication.sendReady()
            fired += 1
            task.wait(0.05)
        end
    end)
    local count = awaitCount(520, 60)
    while os.clock() < spamUntil do
        task.wait(0.05)
    end
    local duplicates = #seen - distinct(seen)
    local verdict = if count >= 520 and duplicates == 0
        then "PASS"
        elseif count > 0 then "PARTIAL"
        else "FAIL"
    return {
        verdict = verdict,
        ready_sends = fired,
        client_count = count,
        duplicates = duplicates,
        server_live = serverLive,
    }
end

handlers.S47b = function(): Measured
    -- The remaining client after the other client's self-kick: it must see the snapshot
    -- world go (520 -> 3) and each new object arrive exactly once.
    local count = awaitCount(3, 30)
    local ids: { number } = {}
    for _, replica in Enemy.getAll() do
        table.insert(ids, replica.Id)
    end
    local duplicates = #ids - distinct(ids)
    local verdict = if count == 3 and duplicates == 0
        then "PASS"
        elseif count > 0 then "PARTIAL"
        else "FAIL"
    return {
        verdict = verdict,
        client_count = count,
        duplicates = duplicates,
        reason = if verdict == "PASS" then "none" else "view",
        observed = string.format("count=%d duplicates=%d", count, duplicates),
        expected = "count=3 duplicates=0",
    }
end

handlers.S46 = function(): Measured
    local count = awaitCount(1000, 60)
    -- The server is driving 20 Hz of instrumented writes while this measures, which
    -- is the point: the client's frame time is measured under the load it must show.
    -- Nothing is printed here: the numbers go back in the payload and the server
    -- prints them side by side with the idle baseline.
    local loaded = frameIntervals(4)
    local baseline = idleBaseline or { frames = 0, mean_ms = "n/a", worst_ms = "n/a" }
    return {
        verdict = if count >= 1000 then "PASS" elseif count > 0 then "PARTIAL" else "FAIL",
        client_count = count,
        frames = loaded.frames,
        mean_ms = loaded.mean_ms,
        worst_ms = loaded.worst_ms,
        idle_frames = baseline.frames,
        idle_mean_ms = baseline.mean_ms,
        idle_worst_ms = baseline.worst_ms,
        units = "ms_between_heartbeats",
    }
end

-- ---------------------------------------------------------------------------
-- The lockstep loop
-- ---------------------------------------------------------------------------
-- Which check this client is currently armed for. A Prepare for a different check
-- replaces it; a duplicate for the same check+step is ignored, so a retransmitted
-- message cannot double-measure.
local armedCheck, armedStep = "", 0


wire.OnClientEvent:Connect(function(raw: any)
    local message = ProbeBus.accept(raw)
    if message == nil then
        return
    end

    local kind: ProbeBus.Kind = message.kind
    if kind == "Prepare" then
        armedCheck, armedStep = message.check, message.step
        ProbeLog.resetRing(clientLog)
        local startLine = string.format("PROBE client: prepare %s step=%d", message.check, message.step)
        print(startLine)
        ProbeLog.line(clientLog, startLine, true)
        armedMarks = { removed = #removed, destroyed = #destroyedLog }
        local hook = prepares[message.check]
        if hook ~= nil then
            hook()
        end
        send("Armed", message.check, message.step)
        return
    end

    if kind == "Collect" then
        if message.check ~= armedCheck or message.step ~= armedStep then
            -- A Collect for a check this client never armed for. Reporting would
            -- attribute these numbers to the wrong step.
            print(string.format("PROBE client: ignoring stale collect %s step=%d", message.check, message.step))
            return
        end
        local handler = handlers[message.check]
        local measured: Measured
        if handler then
            measured = handler()
        else
            measured = { verdict = "PARTIAL", note = "no-client-handler" }
        end
        local resultLine = string.format("RESULT %s: %s %s", message.check, measured.verdict, ProbeBus.format(measured))
        print(resultLine)
        ProbeLog.line(clientLog, resultLine, true)
        -- A FAIL or PARTIAL carries the last lines this client produced for the check,
        -- so the server can print the evidence under that check. A PASS carries none:
        -- the budget is for the failures, not the successes.
        -- Flat, as the bus requires: one string, lines joined with " | " (the same
        -- form `issues` uses). The server splits it back into lines to print.
        if measured.verdict ~= "PASS" then
            measured.tail = table.concat(ProbeLog.tail(clientLog), " | ")
        end
        send("Result", message.check, message.step, measured)
        return
    end

    if kind == "Abort" then
        print(string.format("PROBE client: server aborted %s", message.check))
        armedCheck, armedStep = "", 0
    end
end)

print(string.format("PROBE client start: player=%s build=%s", player.Name, Build))
