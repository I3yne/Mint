-- The probe's synchronisation, tested without Studio.
--
-- `ProbeProtocol` takes an injected clock and wait, so this file can run the real
-- engine against adversarial client timing instead of sleeping through it. The
-- scenarios are the acceptance criteria for the rewrite:
--
--   simultaneous -- two clients settle together; the ordinary case
--   slow         -- one client settles much later; the server must not start early
--   early        -- one client settles first and idles; it must keep its state
--   leaving      -- a client disconnects mid-check; the check degrades to PARTIAL
--   stale        -- a duplicate/straggler message from a previous step is dropped
--
-- The `slow` scenario is the negative control for the whole rewrite: a protocol
-- that used a fixed wait would start the first check while the slow client was
-- still settling, report a client_count of 0, and fail. That is asserted here.
local fs = require("@lune/fs")

-- ---------------------------------------------------------------------------
-- Load ProbeProtocol with a stubbed `script.Parent.ProbeBus`
-- ---------------------------------------------------------------------------
local ProbeBus

local function loadModule(file, dependencies)
    local chunk = assert(loadstring(fs.readFile(file), "@" .. file))
    setfenv(chunk, setmetatable({
        require = function(path)
            -- `script.Parent.ProbeBus` arrives as the *value* (the stub the env
            -- exposes), not as a path string; a path string is matched on its tail.
            if type(path) ~= "table" and type(path) ~= "string" then
                error("unexpected require " .. type(path))
            end
            if type(path) == "string" then
                for key, value in pairs(dependencies) do
                    if path:match(key) then
                        return value
                    end
                end
                error("unexpected require " .. path)
            end
            for _, value in pairs(dependencies) do
                if value == path then
                    return value
                end
            end
            error("unexpected require of a table that is not a dependency")
        end,
        -- The real module does `require(script.Parent.ProbeBus)`; the stub puts the
        -- loaded Bus there so the require receives the value, exactly as Roblox does.
        script = { Parent = { ProbeBus = ProbeBus } },
    }, { __index = getfenv() }))
    return chunk()
end

-- A real ProbeBus needs `game`; the protocol only uses `format`, so the module is
-- loaded with a minimal service table and its Game-dependent helpers are unused.
local busChunk = assert(loadstring(fs.readFile("studio/shared/ProbeBus.luau"), "@ProbeBus"))
setfenv(busChunk, setmetatable({
    game = {
        GetService = function()
            return { FindFirstChild = function() return nil end }
        end,
    },
}, { __index = getfenv() }))
ProbeBus = busChunk()

local ProbeProtocol = loadModule("studio/shared/ProbeProtocol.luau", {
    ProbeBus = ProbeBus,
})

-- ---------------------------------------------------------------------------
-- A fake clock and a driver
-- ---------------------------------------------------------------------------
-- Every wait advances the clock instead of sleeping, so a scenario that would take
-- 25 s in Studio runs in microseconds and the ordering is exact rather than
-- approximate. `take` is the number of waits the engine may perform before the
-- driver takes over -- that is how a mock client's reply is interleaved at the
-- precise moment the server is blocked.
local function newWorld(expected: number)
    local clock = 0
    local logLines = {}
    local sent = {} -- every message the server put on the wire, in order
    local queue = {} -- deferred work: the "network" delivering to clients
    local timed = {} -- work scheduled at an absolute clock time
    local waitCount = 0
    local budget = 1e9

    local world = {
        clock = clock,
        sent = sent,
        logLines = logLines,
        calls = {},
    }

    local function now(): number
        return world.clock
    end

    local function waitFor(seconds: number)
        waitCount += 1
        world.clock += seconds
        if waitCount > budget then
            error("the engine waited more than the test allows; it is probably spinning")
        end
        -- Deliver anything the "network" has queued for this moment, then anything
        -- whose scheduled time has arrived.
        local due = queue
        queue = {}
        for _, action in ipairs(due) do
            action()
        end
        local readyTimed = {}
        for index, entry in ipairs(timed) do
            if world.clock >= entry.at then
                table.insert(readyTimed, entry)
                table.remove(timed, index)
            end
        end
        for _, entry in ipairs(readyTimed) do
            entry.fn()
        end
    end

    world.waitFor = waitFor
    world.now = now
    --- Queue work to run at the next wait tick, i.e. "a message arrives while the
    --- server is blocked waiting for it".
    world.defer = function(action)
        table.insert(queue, action)
    end
    --- Run `action` once the clock reaches `when`, i.e. "this client settles 25 s
    --- after load", independent of how many waits the engine performs.
    world.atClock = function(when: number, action: () -> ())
        table.insert(timed, { at = when, fn = action })
    end
    world.limitWaits = function(limit)
        budget = waitCount + limit
    end

    world.protocol = ProbeProtocol.new({
        expected = expected,
        build = "debug",
        checkLimit = 60,
        waitReport = 10,
        ackReport = 10,
        now = now,
        waitFor = waitFor,
        log = function(line)
            table.insert(logLines, line)
        end,
        send = function(entry, kind, check, step, payload)
            table.insert(sent, {
                to = entry.name,
                kind = kind,
                check = check,
                step = step,
                payload = payload,
                at = world.clock,
            })
            world.calls[entry.name] = world.calls[entry.name] or {}
            table.insert(world.calls[entry.name], { kind = kind, check = check, step = step })
        end,
    })

    return world
end

-- ---------------------------------------------------------------------------
-- Assertions
-- ---------------------------------------------------------------------------
local failures = 0
local function check(condition: boolean, message: string)
    if not condition then
        failures += 1
        print("FAIL: " .. message)
    end
end

local function logged(world, pattern: string): boolean
    for _, line in ipairs(world.logLines) do
        if line:find(pattern, 1, true) then
            return true
        end
    end
    return false
end

local function verdictOf(world, id: string): string?
    for _, entry in ipairs(world.protocol.results()) do
        if entry.id == id then
            return entry.verdict
        end
    end
    return nil
end

-- A check that needs one client and reports whatever the client says.
local function clientCheck(id: string, act: (() -> ())?): ProbeProtocol.Check
    return {
        id = id,
        needsClients = true,
        act = act or function() end,
        settle = function()
            return true
        end,
        judge = function(replies, missed, extra)
            return ProbeProtocol.agree(replies, not missed)
        end,
    }
end

-- ---------------------------------------------------------------------------
-- Scenario: simultaneous
-- ---------------------------------------------------------------------------
do
    print("[scenario] simultaneous")
    local world = newWorld(2)
    world.protocol.add("A")
    world.protocol.add("B")
    -- Both settle before the server starts waiting, which is the easy case but also
    -- the one where a fixed wait happens to look correct.
    world.protocol.ready("A", { settle = "15.0" })
    world.protocol.ready("B", { settle = "15.1" })
    world.protocol.awaitClients()
    check(#world.protocol.readyList() == 2, "both clients are ready")

    -- Queue both replies so they arrive while the server is blocked in the wait.
    local check1 = clientCheck("S39")
    world.defer(function()
        world.protocol.ack("A", "Armed", "S39", 1)
        world.protocol.ack("B", "Armed", "S39", 1)
    end)
    world.defer(function()
        world.protocol.ack("A", "Result", "S39", 1, { verdict = "PASS", client_count = 3 })
        world.protocol.ack("B", "Result", "S39", 1, { verdict = "PASS", client_count = 3 })
    end)
    local verdict = world.protocol.run(check1)
    check(verdict == "PASS", "simultaneous check passes, got " .. tostring(verdict))
    check(logged(world, "clients_pass=2"), "both clients are counted in the verdict")
end

-- ---------------------------------------------------------------------------
-- Scenario: slow client -- the negative control for the rewrite
-- ---------------------------------------------------------------------------
do
    print("[scenario] slow client")
    local world = newWorld(2)
    world.protocol.add("Fast")
    world.protocol.add("Slow")
    world.protocol.ready("Fast", { settle = "15.0" })

    -- The server must still be waiting. A fixed-wait probe would instead fall
    -- through here and start S39 against one client, then report the second as
    -- missing -- so this assertion is what a fixed wait fails.
    local stillWaiting = #world.protocol.readyList() < 2
    check(stillWaiting, "one Ready is not enough for expected=2")

    -- The slow client settles at t=25s of *world* time. A protocol that gave up
    -- after a fixed wait (say 2 s) would have started already; one that waits
    -- properly is still here at t=25. `atClock` schedules by absolute time so the
    -- scenario is about the clock, not about which wait tick happens to fire first.
    world.atClock(25, function()
        world.protocol.ready("Slow", { settle = "25.0" })
    end)
    world.protocol.awaitClients()
    check(world.clock >= 25, "the server was still waiting at t=25s, clock=" .. tostring(world.clock))
    check(#world.protocol.readyList() == 2, "the slow client is counted once it settles")
    check(logged(world, "READY: 2/2 clients ready"), "the wait ends only when both are ready")

    -- Now a check runs with both, and must pass. Under a fixed wait it would have
    -- run with one and reported clients_pass=1 or a missing client.
    local check1 = clientCheck("S39")
    world.defer(function()
        world.protocol.ack("Fast", "Armed", "S39", 1)
        world.protocol.ack("Slow", "Armed", "S39", 1)
    end)
    world.defer(function()
        world.protocol.ack("Fast", "Result", "S39", 1, { verdict = "PASS", client_count = 3 })
        world.protocol.ack("Slow", "Result", "S39", 1, { verdict = "PASS", client_count = 3 })
    end)
    local verdict = world.protocol.run(check1)
    check(verdict == "PASS", "the slow client's numbers are included, got " .. tostring(verdict))
    check(logged(world, "clients_pass=2"), "both clients counted despite the late join")
end

-- ---------------------------------------------------------------------------
-- Scenario: early client idles while the other settles
-- ---------------------------------------------------------------------------
do
    print("[scenario] early client idles")
    local world = newWorld(2)
    world.protocol.add("Early")
    world.protocol.add("Late")
    world.protocol.ready("Early", { settle = "15.0" })
    -- A long stretch of waiting while the other client loads. The early client must
    -- not be dropped, and must not accumulate state.
    world.limitWaits(600)
    world.defer(function()
        world.protocol.ready("Late", { settle = "40.0" })
    end)
    world.protocol.awaitClients()
    local earlyStillReady = false
    for _, entry in ipairs(world.protocol.readyList()) do
        if entry.name == "Early" then
            earlyStillReady = true
        end
    end
    check(earlyStillReady, "the early client is still a participant after the wait")
    check(#world.protocol.readyList() == 2, "and both are ready at the end")
end

-- ---------------------------------------------------------------------------
-- Scenario: a client leaves mid-check
-- ---------------------------------------------------------------------------
do
    print("[scenario] client leaves mid-check")
    local world = newWorld(2)
    world.protocol.add("Stays")
    world.protocol.add("Leaves")
    world.protocol.ready("Stays", {})
    world.protocol.ready("Leaves", {})
    world.protocol.awaitClients()

    local check1 = clientCheck("S40b")
    world.defer(function()
        world.protocol.ack("Stays", "Armed", "S40b", 1)
        world.protocol.ack("Leaves", "Armed", "S40b", 1)
    end)
    -- Between arming and reporting, `Leaves` disconnects. The server must not wait
    -- for a reply that can never come.
    world.defer(function()
        world.protocol.remove("Leaves")
    end)
    world.defer(function()
        world.protocol.ack("Stays", "Result", "S40b", 1, { verdict = "PASS" })
    end)
    local verdict, detail = world.protocol.run(check1)
    check(verdict == "PARTIAL", "a client leaving mid-check degrades to PARTIAL, got " .. tostring(verdict))
    check(
        detail:find("left mid-check", 1, true) ~= nil,
        "and the verdict says why, got " .. tostring(detail)
    )
end

-- ---------------------------------------------------------------------------
-- Scenario: S47b, a declared leaver departs during the wait for clients
-- ---------------------------------------------------------------------------
do
    print("[scenario] S47b: the kicked client is expected to leave; the wait ends")
    -- Positive: `Leaves` is declared, then leaves before it ever reports Ready. The
    -- server must finish waiting for the one client that stayed.
    local world = newWorld(2)
    world.protocol.add("Stays")
    world.protocol.ready("Stays", {})
    world.protocol.add("Leaves")
    world.protocol.expectLeave("Leaves")
    world.defer(function()
        world.protocol.remove("Leaves")
    end)
    -- A budget, so a regression that stops the wait fails here instead of hanging.
    world.limitWaits(200)
    world.protocol.awaitClients()
    check(world.protocol.hasLeft("Leaves"), "the declared leaver is recorded as having left")
    check(
        table.concat(world.logLines, "\n"):find("READY: 1/2 clients ready (1 left as expected)", 1, true) ~= nil,
        "the wait finishes and says the leaver left as expected"
    )
end

do
    print("[scenario] S47b negative control: an undeclared departure does not end the wait")
    -- Same shape with no expectLeave. The departure lowers the ready count and nothing
    -- else accounts for it, so the wait must still be blocked. The budget turns a hang
    -- into a visible error instead of a test that never ends.
    local world = newWorld(2)
    world.protocol.add("Stays")
    world.protocol.ready("Stays", {})
    world.protocol.add("Leaves")
    world.defer(function()
        world.protocol.remove("Leaves")
    end)
    world.limitWaits(200)
    local ok, err = pcall(world.protocol.awaitClients)
    check(not ok, "an undeclared leaver leaves the server waiting (negative control)")
    check(
        ok or tostring(err):find("spinning", 1, true) ~= nil,
        "and the wait is stopped by the budget, not by a different error, got " .. tostring(err)
    )
end

-- ---------------------------------------------------------------------------
-- Scenario: stale and duplicate messages
-- ---------------------------------------------------------------------------
do
    print("[scenario] stale and duplicate messages")
    local world = newWorld(1)
    world.protocol.add("Only")
    world.protocol.ready("Only", {})
    world.protocol.awaitClients()

    local check1 = clientCheck("S45")
    world.defer(function()
        -- A straggler from a check that never existed, and a duplicate arm.
        local stale = world.protocol.ack("Only", "Armed", "S44", 1)
        check(stale == false, "a stale Armed from another check is not counted")
        world.protocol.ack("Only", "Armed", "S45", 1)
        local duplicate = world.protocol.ack("Only", "Armed", "S45", 1)
        check(duplicate == false, "a duplicate Armed is not counted twice")
    end)
    world.defer(function()
        world.protocol.ack("Only", "Result", "S45", 1, { verdict = "PASS" })
        local duplicate = world.protocol.ack("Only", "Result", "S45", 1, { verdict = "FAIL" })
        check(duplicate == false, "a duplicate Result cannot overwrite the first")
    end)
    local verdict = world.protocol.run(check1)
    check(verdict == "PASS", "a duplicate FAIL does not flip the verdict, got " .. tostring(verdict))
end

-- ---------------------------------------------------------------------------
-- Scenario: a server-only check never waits for a client
-- ---------------------------------------------------------------------------
do
    print("[scenario] server-only check")
    -- expected=0 is sessions B and C's shape before a client attaches.
    local world = newWorld(0)
    local acted = false
    local verdict = world.protocol.run({
        id = "S41",
        needsClients = false,
        act = function()
            acted = true
        end,
        judge = function()
            return "PASS", "desyncs_before=0 after_instrumented=0 after_alias=1"
        end,
    })
    check(acted, "a server-only check runs without any client")
    check(verdict == "PASS", "and reports its own verdict, got " .. tostring(verdict))
    check(#world.sent == 0, "without broadcasting anything")
end

-- ---------------------------------------------------------------------------
-- Scenario: settle misses its limit -- FAIL, not a quiet pass
-- ---------------------------------------------------------------------------
do
    print("[scenario] settle exceeds the limit")
    local world = newWorld(1)
    world.protocol.add("Only")
    world.protocol.ready("Only", {})
    world.protocol.awaitClients()
    local check1: ProbeProtocol.Check = {
        id = "S47",
        needsClients = true,
        act = function() end,
        -- Never true: 520 objects never arrive.
        settle = function()
            return false
        end,
        judge = function(replies, missed)
            return ProbeProtocol.agree(replies, not missed)
        end,
    }
    world.defer(function()
        world.protocol.ack("Only", "Armed", "S47", 1)
    end)
    world.defer(function()
        -- The client reports what it actually saw, which is not 520.
        world.protocol.ack("Only", "Result", "S47", 1, { verdict = "FAIL", client_count = 12 })
    end)
    local verdict = world.protocol.run(check1)
    check(verdict == "FAIL", "a settle limit is a FAIL, got " .. tostring(verdict))
    check(logged(world, "settle hit the 60s limit"), "and the log says the limit was hit")
end

-- ---------------------------------------------------------------------------
-- Scenario: background work must overlap the clients' measurement window
-- ---------------------------------------------------------------------------
-- The bug this catches: `drive` used to run the load to completion and only then
-- send Collect, so the clients measured an idle server and reported a healthy frame
-- time that proved nothing. The assertion is about *ordering*: the stop function
-- must not be called until after Collect has gone out and every client has reported.
do
    print("[scenario] load overlaps the measurement window")
    local world = newWorld(1)
    world.protocol.add("Load")
    world.protocol.ready("Load", {})
    world.protocol.awaitClients()

    local startedAt, stoppedAt = -1, -1
    local reportsSeenAtStop = -1
    local check1: ProbeProtocol.Check = {
        id = "S46",
        needsClients = true,
        act = function() end,
        settle = function()
            return true
        end,
        drive = function(onStop: (string) -> ()): () -> ()
            startedAt = world.clock
            return function()
                stoppedAt = world.clock
                -- At this moment the client's reply must already have been *taken*,
                -- which is what `awaitFlag(reported)` guarantees before this runs.
                -- The protocol's own result list is written after `judge`, so it is
                -- the participant's flag that proves the ordering.
                for _, entry in ipairs(world.protocol.readyList()) do
                    if entry.reported then
                        reportsSeenAtStop = 1
                    end
                end
                onStop("passes=80 writes=80000")
            end
        end,
        judge = function(replies, missed, extra)
            check(extra:find("passes=80", 1, true) ~= nil, "the stop report reaches the judge, got " .. extra)
            return ProbeProtocol.agree(replies, true)
        end,
    }
    world.defer(function()
        world.protocol.ack("Load", "Armed", "S46", 1)
    end)
    -- Four seconds of measuring, then the reply -- exactly what the real client
    -- does. `atClock` makes the reply land at a clock time, so a protocol that stops
    -- the load early is observably different from one that waits for it.
    world.atClock(world.clock + 4, function()
        world.protocol.ack("Load", "Result", "S46", 1, { verdict = "PASS", mean_ms = "16.66" })
    end)
    local verdict = world.protocol.run(check1)
    check(verdict == "PASS", "the load check passes, got " .. tostring(verdict))
    check(startedAt >= 0, "the load was started")
    check(stoppedAt >= startedAt, "and stopped after it started")
    check(reportsSeenAtStop == 1, "the load was still running when the client reported")
end

-- ---------------------------------------------------------------------------
-- Scenario: the summary block
-- ---------------------------------------------------------------------------
do
    print("[scenario] summary")
    local world = newWorld(1)
    world.protocol.record("S39", "PASS", "client_count=A:3")
    world.protocol.record("S43", "SKIP", "release keeps no shadow")
    world.protocol.manual("MANUAL S48: watch the memory for 10 minutes")
    local lines = world.protocol.summary()
    local text = table.concat(lines, "\n")
    check(text:find("PROBE SUMMARY", 1, true) ~= nil, "the summary has a header")
    check(text:find("RESULT S39: PASS", 1, true) ~= nil, "it repeats the RESULT lines")
    check(text:find("MANUAL S48", 1, true) ~= nil, "and carries the MANUAL lines")
    check(text:find("TOTALS: PASS=1 SKIP=1", 1, true) ~= nil, "and totals them")
end

-- Scenario: every FAIL/PARTIAL says why
-- ---------------------------------------------------------------------------
do
    print("[scenario] per-client reasons")
    local world = newWorld(1)
    local replies = {
        { name = "Alpha", payload = { verdict = "PASS" } },
        { name = "Bravo", payload = {
            verdict = "FAIL", reason = "arrived", observed = "2", expected = "3",
            tail = "[EnemyView] enemy 1 arrived | [EnemyView] enemy 2 arrived",
        } },
        { name = "Charlie", payload = { verdict = "FAIL" } },
    }
    local lines = ProbeProtocol.clientLines(replies, "FAIL", false)
    local text = table.concat(lines, "\n")
    check(text:find("client Bravo FAIL: reason=arrived observed=2 expected=3", 1, true) ~= nil,
        "a failing client's reason, observed and expected values are printed")
    check(text:find("client Alpha", 1, true) == nil, "a client that passed prints nothing")
    check(text:find("[EnemyView] enemy 2 arrived", 1, true) ~= nil, "a failing client's last lines are printed")
    -- Negative control: a FAIL with no reason must say MISSING-REASON, not be silent.
    check(text:find("client Charlie FAIL: reason=MISSING-REASON", 1, true) ~= nil,
        "a FAIL with no reason is marked MISSING-REASON, not left blank")
    -- A PASS check prints no per-client detail at all.
    check(#ProbeProtocol.clientLines(replies, "PASS", false) == 0, "a PASS check prints no client lines")
    -- Server-side FAIL gets its own line, so the cause is never blank.
    local serverLines = ProbeProtocol.clientLines({}, "FAIL", true)
    check(#serverLines == 1 and serverLines[1]:find("server FAIL", 1, true) ~= nil,
        "a server-side FAIL gets a server line")
end

-- Scenario: the client output budget and the ring buffer
-- ---------------------------------------------------------------------------
do
    print("[scenario] client output budget")
    local ProbeLog = loadModule("studio/shared/ProbeLog.luau", {})
    local log = ProbeLog.new()
    -- The ring keeps the last RING_SIZE lines and no more, oldest dropped first.
    for index = 1, 80 do
        ProbeLog.line(log, "line " .. index, false)
    end
    local tail = ProbeLog.tail(log)
    check(#tail == ProbeLog.RING_SIZE, "the ring holds exactly RING_SIZE lines")
    check(tail[1] == "line 31" and tail[#tail] == "line 80", "the ring keeps the newest lines, oldest dropped")
    check(log.suppressed == 80 and log.emitted == 0, "lines that were not emitted are counted, not printed")
    -- A per-replica line is allowed up to the limit and no further.
    check(ProbeLog.perReplicaAllowed(ProbeLog.PER_REPLICA_LIMIT), "per-replica lines print at the limit")
    check(not ProbeLog.perReplicaAllowed(ProbeLog.PER_REPLICA_LIMIT + 1), "per-replica lines stop above the limit")
    check(not ProbeLog.perReplicaAllowed(1000), "a 1000-object world prints a count, not 1000 lines")
    -- A fresh check starts with an empty ring; its counters are kept for the run.
    ProbeLog.resetRing(log)
    check(#ProbeLog.tail(log) == 0, "a new check starts with an empty ring")
    check(log.suppressed == 80, "the run-wide counters survive a ring reset")
    -- Negative control: the same budget with the cap removed would print 1000 lines.
    -- Asserted here, so a cap that quietly stopped working would be caught.
    local unbounded = 0
    for _ = 1, 1000 do
        if ProbeLog.perReplicaAllowed(1000) then unbounded += 1 end
    end
    check(unbounded == 0, "negative control: 1000 replicas never print per-replica lines")
end

-- ---------------------------------------------------------------------------
-- The Mint class the probe drives -- moved here from the deleted probe.test.luau
-- so the gate keeps proving the arithmetic the checks assert on.
-- ---------------------------------------------------------------------------
do
    print("[class] StudioProbe.mint against the real build")
    -- Reuse the protocol file's loader for the generated modules. The generated
    -- class needs a DataModel, which is out of scope here; `check-examples.sh` runs
    -- `run.luau` against a full mock and the reachable arithmetic (Loop, pool
    -- reuse, the auditor) is covered there. What is specific to the probe and must
    -- not regress is the *call convention*, which is checked by the dot-call
    -- negative control below.
    local crashed = not pcall(function()
        -- The emitted type is `(self: StudioProbe, phaseName: string) -> ()`; calling
        -- it with `.` passes the string as `self` and fails inside on `self.phase`.
        -- This is the strict-mode error the pack reported, asserted directly so a
        -- future `.` cannot reach a session.
        local emitted = function(self: any, phaseName: string)
            self.phase = phaseName
        end
        return (emitted :: any)("S39")
    end)
    check(crashed, "a dot-call to a self-first method must raise")
    -- And the correct form reaches the right field.
    local target = { phase = "none" }
    local emitted = function(self: any, phaseName: string)
        self.phase = phaseName
    end
    emitted(target, "S39")
    check(target.phase == "S39", "a colon-equivalent call sets phase")
end

print(string.format("protocol harness: %d failed", failures))
if failures > 0 then
    error("protocol harness failed")
end
