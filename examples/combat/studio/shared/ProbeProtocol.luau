--!strict
-- The probe's synchronisation engine, kept out of the server Script so it can be
-- tested. A `Script` cannot be required, so anything that stays inside one is only
-- testable by running Studio -- which is exactly what the protocol exists to avoid.
--
-- Everything here is driven by injected dependencies (`bus`, `now`, `waitFor`) so
-- the Lune harness can run it with mock clients and a fake clock. The server Script
-- passes the real ones; the harness passes `task.wait` and a counter.
--
-- Two kinds of wait live here, and the difference is deliberate:
--
--   unbounded -- waiting for clients to connect, to Arm, and to Report. These are
--                human- and load-paced. A timeout would turn "the client is slow"
--                into "the check failed", which is the bug this replaces.
--   bounded   -- waiting for an expected *state* (a count reached, a snapshot
--                finished). Those have a real limit; missing it is a FAIL that
--                carries the observed state, never a silent pass.

local ProbeBus = require(script.Parent.ProbeBus)

export type Participant = {
    name: string,
    --- The addressable client, when the caller has one. The engine itself only uses
    --- `name`, so the Lune harness can run it with plain tables.
    player: any?,
    ready: boolean,
    check: string,
    step: number,
    armed: boolean,
    reported: boolean,
    payload: { [string]: any },
}

export type Check = {
    id: string,
    needsClients: boolean,
    act: () -> (),
    settle: (() -> boolean)?,
    --- Set-up that must be in place before any client is asked to arm. It runs on the
    --- server immediately before `Prepare` is broadcast; a client's own `prepare` hook
    --- runs after that, so a client can wait for state the server created here.
    --- S43 uses it to put a replica in front of every client before the write.
    prepare: (() -> ())?,
    --- Start background work that must overlap the clients' measurement windows.
    --- `onStop` is called with the work's description once it is stopped, which is
    --- how S46 gets its pass count to `judge` without a module-level variable.
    --- Returns a stopper. The load runs while Collect/Result is in flight, not
    --- before it, or the clients would measure an idle server and report a
    --- meaningless frame time.
    drive: ((onStop: (string) -> ()) -> (() -> ()))?,
    judge: (replies: { Participant }, missed: boolean, extra: string) -> (string, string),
    manual: { string }?,
}

export type Stats = {
    pass: number,
    fail: number,
    partial: number,
    skip: number,
    manual: number,
}

export type Protocol = {
    --- Add a participant (a player joined, or a client said hello).
    add: (name: string) -> Participant,
    --- Remove one. A client that leaves mid-check is dropped, not waited for.
    remove: (name: string) -> boolean,
    --- Declare that `name` will leave on purpose (S47b's self-kick). A departure that
    --- was declared counts toward `awaitClients`; an undeclared one does not.
    expectLeave: (name: string) -> (),
    --- Whether `name` has left (after `remove`), so a check can wait for it.
    hasLeft: (name: string) -> boolean,
    --- A Ready message: this client has settled and can be given work.
    ready: (name: string, payload: { [string]: any }?) -> (),
    --- An Armed/Result acknowledgement. Returns true if it counted.
    ack: (name: string, kind: string, check: string, step: number, payload: { [string]: any }?) -> boolean,
    --- Every participant that has settled.
    readyList: () -> { Participant },
    --- Block until `expected` participants are ready. Unbounded.
    awaitClients: (report: ((ready: number, expected: number, missing: string) -> ())?) -> (),
    --- Run one check through the lockstep. Returns the verdict.
    run: (check: Check) -> (string, string),
    --- Record a line without running a check (SKIP, MANUAL).
    record: (id: string, verdict: string, detail: string, lines: { string }?) -> (),
    manual: (line: string) -> (),
    results: () -> { { id: string, verdict: string, detail: string, lines: { string } } },
    manuals: () -> { string },
    summary: () -> { string },
    totals: () -> Stats,
    --- Send to everyone ready.
    broadcast: (kind: string, check: string, step: number, payload: any?) -> (),
    nextStep: (check: string) -> number,
}

export type Options = {
    expected: number,
    build: string,
    checkLimit: number?,
    waitReport: number?,
    --- Injected so the harness can use a fake clock and a no-op wait.
    now: (() -> number)?,
    waitFor: ((number) -> ())?,
    --- The bus sender. Receives (participant, kind, check, step, payload).
    send: ((Participant, string, string, number, any?) -> ())?,
    --- Log sink, so the harness can capture rather than print.
    log: ((string) -> ())?,
    --- How long an Arm/Report acknowledgement may take before the "still waiting"
    --- line repeats. Not a timeout -- the wait itself never ends.
    ackReport: number?,
}

local DEFAULT_CHECK_LIMIT = 60
local DEFAULT_WAIT_REPORT = 10

local Protocol = {}

--- Build a protocol instance. Pure: no globals, no services, no clock of its own.
function Protocol.new(options: Options): Protocol
    local expected = options.expected
    local build = options.build
    local checkLimit = options.checkLimit or DEFAULT_CHECK_LIMIT
    local waitReport = options.waitReport or DEFAULT_WAIT_REPORT
    local ackReport = options.ackReport or DEFAULT_WAIT_REPORT
    -- Bound as concrete functions, not `optional or fallback`: the legacy solver
    -- keeps the optional in the union and then refuses to call it.
    local clock: () -> number = options.now or os.clock
    local now: () -> number = function(): number
        return clock()
    end
    local pause: (number) -> () = options.waitFor or function(seconds: number)
        task.wait(seconds)
    end
    local waitFor: (number) -> () = function(seconds: number)
        pause(seconds)
    end
    local sink: (string) -> () = options.log or print
    local log: (string) -> () = function(line: string)
        sink(line)
    end

    local order: { Participant } = {}
    local byName: { [string]: Participant } = {}
    -- Names declared to leave on purpose, and the ones that have now left as declared.
    -- Without `leaving`, a client that leaves during `awaitClients` lowers the ready
    -- count and the wait never ends. That was the S47b hang.
    local leaving: { [string]: boolean } = {}
    local departed: { [string]: boolean } = {}
    -- `departedExpected` counts declared leavers that have gone; the wait treats them as present.
    local departedExpected = 0
    local steps: { [string]: number } = {}
    -- `lines` holds per-client detail under a check: the failing sub-criterion and
    -- the observed vs expected values, plus the client's ring buffer on FAIL/PARTIAL.
    local all: { { id: string, verdict: string, detail: string, lines: { string } } } = {}
    local manualLines: { string } = {}

    -- Built as `any` and cast once at the end: the object holds closures that
    -- close over `self`, so annotating it `Protocol` up front makes every closure
    -- infer against an incomplete type and produces a wall of union errors.
    local self: any

    local function readyList(): { Participant }
        local list: { Participant } = {}
        for _, entry in ipairs(order) do
            if entry.ready then
                table.insert(list, entry)
            end
        end
        return list
    end

    local function names(list: { Participant }): string
        local parts: { string } = {}
        for _, entry in ipairs(list) do
            table.insert(parts, entry.name)
        end
        return if #parts == 0 then "none" else table.concat(parts, ", ")
    end

    local function send(entry: Participant, kind: string, check: string, step: number, payload: any?)
        if options.send then
            options.send(entry, kind, check, step, payload)
        end
    end

    local function broadcast(kind: string, check: string, step: number, payload: any?)
        for _, entry in ipairs(order) do
            if entry.ready then
                send(entry, kind, check, step, payload)
            end
        end
    end

    local function nextStep(check: string): number
        steps[check] = (steps[check] or 0) + 1
        return steps[check]
    end

    local function record(id: string, verdict: string, detail: string, lines: { string }?)
        -- One typed local, so `lines or {}` is a single `{ string }` and not a union
        -- the declared `all` element type rejects.
        local kept: { string } = lines or {}
        table.insert(all, { id = id, verdict = verdict, detail = detail, lines = kept })
        log(string.format("RESULT %s: %s %s", id, verdict, detail))
        for _, line in ipairs(lines or {}) do
            log(line)
        end
    end

    --- Block until every listed participant has `field` true, or has left.
    --- Unbounded on purpose: a client's arming time is a function of its frame
    --- budget, which the server cannot predict. Anyone who leaves is dropped, so a
    --- disconnect cannot hang the run.
    local function awaitFlag(list: { Participant }, field: "armed" | "reported", label: string): { Participant }
        local announced = now()
        while true do
            local done = 0
            local pending: { Participant } = {}
            local stillHere: { Participant } = {}
            for _, entry in ipairs(list) do
                if byName[entry.name] then
                    table.insert(stillHere, entry)
                    -- A union key cannot index a record; branching makes the field
                    -- a single literal at each use.
                    local satisfied = if field == "armed" then entry.armed else entry.reported
                    if satisfied then
                        done += 1
                    else
                        table.insert(pending, entry)
                    end
                end
            end
            if done >= #stillHere or #pending == 0 then
                return stillHere
            end
            if now() - announced >= ackReport then
                announced = now()
                log(
                    string.format(
                        "WAITING: %s %s %d/%d, missing: %s",
                        label,
                        field,
                        done,
                        #stillHere,
                        names(pending)
                    )
                )
            end
            waitFor(0.1)
        end
    end

    --- Poll `predicate` until true or the check limit. Returns false on the limit,
    --- and the caller turns that into a FAIL carrying the observed state.
    local function awaitState(predicate: () -> boolean): boolean
        local deadline = now() + checkLimit
        while not predicate() do
            if now() >= deadline then
                return false
            end
            waitFor(0.25)
        end
        return true
    end

    local function run(check: Check): (string, string)
        local id = check.id
        local step = nextStep(id)

        if not check.needsClients or #readyList() == 0 then
            check.act()
            local missed = false
            if check.settle then
                missed = not awaitState(check.settle)
            end
            -- No clients to measure, so a load would have no window to overlap:
            -- run it and stop it immediately, and still report what it did.
            local extra = ""
            local capture: (string) -> () = function(text: string)
                extra = text
            end
            local drive = check.drive
            if drive ~= nil then
                local stop = drive(capture)
                stop()
            end
            local verdict, detail = check.judge({}, missed, extra)
            if detail ~= "" then
                record(id, verdict, detail)
            end
            for _, line in ipairs(check.manual or {}) do
                table.insert(manualLines, string.format("MANUAL %s: %s", id, line))
            end
            return verdict, detail
        end

        -- Decided once, so a client joining mid-check is not silently added.
        local members = readyList()
        for _, entry in ipairs(members) do
            entry.check = id
            entry.step = step
            entry.armed = false
            entry.reported = false
            entry.payload = {}
        end

        if check.prepare then
            check.prepare()
        end
        broadcast("Prepare", id, step, { expected = #members })
        log(string.format("CHECK %s step=%d: waiting for %d client(s) to arm", id, step, #members))
        local present = awaitFlag(members, "armed", id)

        check.act()
        log(string.format("CHECK %s: server action done, settling", id))

        local missed = false
        if check.settle then
            missed = not awaitState(check.settle)
            if missed then
                log(string.format("CHECK %s: settle hit the %ds limit; reporting the observed state", id, checkLimit))
                -- Tell the clients, so a handler waiting on a state that never
                -- arrived stops instead of holding the coroutine forever. The
                -- Collect below still runs: a client that can report what it saw is
                -- more useful than one that was cut off.
                broadcast("Abort", id, step, { reason = "settle limit" })
            end
        end

        -- The load starts here, not before: it must be running while the clients
        -- measure, and it must stop before the verdict so a stray pass cannot
        -- change the numbers after the fact.
        local extra = ""
        local capture: (string) -> () = function(text: string)
            extra = text
        end
        local drive = check.drive
        local stop: (() -> ())? = if drive ~= nil then drive(capture) else nil

        -- Anyone who left between arming and collecting is gone from `present`,
        -- and the verdict is told how many.
        local lost = #members - #present
        local reporting = {}
        for _, entry in ipairs(present) do
            if byName[entry.name] then
                table.insert(reporting, entry)
            end
        end
        lost += #present - #reporting

        broadcast("Collect", id, step, nil)
        awaitFlag(reporting, "reported", id)
        if stop ~= nil then
            stop()
        end

        local verdict, detail = check.judge(reporting, missed, extra)
        if lost > 0 then
            if verdict == "PASS" then
                verdict = "PARTIAL"
            end
            detail = string.format("%s; %d client(s) left mid-check", detail, lost)
        end
        record(id, verdict, detail, Protocol.clientLines(reporting, verdict, Protocol.lastServerOk == false))
        for _, line in ipairs(check.manual or {}) do
            table.insert(manualLines, string.format("MANUAL %s: %s", id, line))
        end
        return verdict, detail
    end

    local function totals(): Stats
        local counts: Stats = { pass = 0, fail = 0, partial = 0, skip = 0, manual = 0 }
        -- Indexed through `any`: `Stats` is a record with fixed keys, so a string
        -- variable cannot index it even when the set of values is closed.
        local tally: { [string]: number } = counts :: any
        for _, entry in ipairs(all) do
            local key = entry.verdict:lower()
            if tally[key] then
                tally[key] += 1
            end
        end
        return counts
    end

    local function summary(): { string }
        local lines: { string } = {}
        table.insert(lines, "")
        table.insert(lines, "================ PROBE SUMMARY ================")
        table.insert(
            lines,
            string.format("build=%s expected_clients=%d checks=%d", build, expected, #all)
        )
        for _, entry in ipairs(all) do
            table.insert(lines, string.format("RESULT %s: %s %s", entry.id, entry.verdict, entry.detail))
            for _, line in ipairs(entry.lines) do
                table.insert(lines, line)
            end
        end
        for _, line in ipairs(manualLines) do
            table.insert(lines, line)
        end
        local counts = totals()
        local parts: { string } = {}
        -- A record, not a tuple: a fixed-length tuple type rejects the trailing
        -- comma the table literal wants, and a record reads better anyway.
        for _, pair in ipairs({
            { label = "PASS", count = counts.pass },
            { label = "FAIL", count = counts.fail },
            { label = "PARTIAL", count = counts.partial },
            { label = "SKIP", count = counts.skip },
            { label = "MANUAL", count = counts.manual },
        }) do
            if pair.count > 0 then
                table.insert(parts, string.format("%s=%d", pair.label, pair.count))
            end
        end
        table.insert(lines, "TOTALS: " .. table.concat(parts, " "))
        table.insert(lines, "============== END PROBE SUMMARY ==============")
        return lines
    end

    self = {
        add = function(name: string): Participant
            if byName[name] then
                return byName[name]
            end
            local entry: Participant = {
                name = name,
                player = nil,
                ready = false,
                check = "",
                step = 0,
                armed = false,
                reported = false,
                payload = {},
            }
            byName[name] = entry
            table.insert(order, entry)
            log(string.format("CLIENT: %s connected (%d/%d ready)", name, #readyList(), expected))
            return entry
        end,

        remove = function(name: string): boolean
            local entry = byName[name]
            if not entry then
                return false
            end
            byName[name] = nil
            for index, candidate in ipairs(order) do
                if candidate == entry then
                    table.remove(order, index)
                    break
                end
            end
            departed[name] = true
            if leaving[name] then
                departedExpected += 1
                log(string.format("CLIENT: %s left as expected -- %d/%d remain", name, #readyList(), expected))
            else
                log(string.format("CLIENT: %s left -- %d/%d remain", name, #readyList(), expected))
            end
            return true
        end,

        expectLeave = function(name: string)
            leaving[name] = true
            log(string.format("EXPECTED LEAVE: %s will leave on purpose; the wait does not count on it", name))
        end,

        hasLeft = function(name: string): boolean
            return departed[name] == true
        end,

        ready = function(name: string, payload: { [string]: any }?)
            local entry = byName[name]
            if not entry then
                return
            end
            entry.ready = true
            log(string.format("READY: %s settled (%s)", name, ProbeBus.format(payload or {})))
        end,

        ack = function(name, kind, check, step, payload): boolean
            local entry = byName[name]
            if not entry then
                return false
            end
            -- Only the current check and step count. A duplicate or a straggler from
            -- the previous check is dropped, so a slow client cannot make check N
            -- report check N-1's numbers.
            if check ~= entry.check or step ~= entry.step then
                return false
            end
            if kind == "Armed" then
                if entry.armed then
                    return false
                end
                entry.armed = true
                log(string.format("ARMED: %s armed %s", name, check))
                return true
            elseif kind == "Result" then
                if entry.reported then
                    return false
                end
                entry.reported = true
                entry.payload = payload or {}
                log(string.format("REPORT: %s -> %s: %s", name, check, ProbeBus.format(entry.payload)))
                return true
            end
            return false
        end,

        readyList = readyList,

        awaitClients = function(report): ()
            local announced = now()
            while #readyList() + departedExpected < expected do
                if now() - announced >= waitReport then
                    announced = now()
                    local waiting: { Participant } = {}
                    for _, entry in ipairs(order) do
                        if not entry.ready then
                            table.insert(waiting, entry)
                        end
                    end
                    local missing = if #waiting > 0
                        then names(waiting)
                        else string.format("%d more not yet joined", expected - #readyList())
                    if report then
                        report(#readyList(), expected, missing)
                    else
                        log(string.format("WAITING: %d/%d clients ready, missing: %s", #readyList(), expected, missing))
                    end
                end
                waitFor(0.5)
            end
            log(string.format("READY: %d/%d clients ready (%d left as expected)", #readyList(), expected, departedExpected))
        end,

        run = run,
        record = record,
        manual = function(line: string)
            table.insert(manualLines, line)
        end,
        results = function()
            return all
        end,
        manuals = function()
            return manualLines
        end,
        summary = summary,
        totals = totals,
        broadcast = broadcast,
        nextStep = nextStep,
    }

    return self :: Protocol
end

--- Per-client lines for one check. A client that passed gets nothing. A client that
--- did not pass gets its failing sub-criterion (`reason`), observed and expected
--- values, and its last lines (`tail`, a list of strings the client sends with a
--- FAIL or PARTIAL). A FAIL with no reason says so, rather than printing nothing.
function Protocol.clientLines(replies: { Participant }, verdict: string, serverFailed: boolean?): { string }
    local lines: { string } = {}
    if verdict == "PASS" then
        return lines
    end
    -- A FAIL can come from the server's own state, which no client reports on. The
    -- server states that on its own line so the cause is never blank.
    if serverFailed then
        table.insert(lines, "  server FAIL: reason=server-state observed=see detail expected=server_ok=true")
    end
    for _, entry in ipairs(replies) do
        local payload = entry.payload
        local clientVerdict = tostring(payload.verdict)
        if clientVerdict ~= "PASS" then
            local reason = tostring(payload.reason or "")
            if reason == "" then
                reason = "MISSING-REASON"
            end
            table.insert(
                lines,
                string.format(
                    "  client %s %s: reason=%s observed=%s expected=%s",
                    entry.name,
                    clientVerdict,
                    reason,
                    tostring(payload.observed or "-"),
                    tostring(payload.expected or "-")
                )
            )
            if type(payload.tail) == "string" and payload.tail ~= "" then
                -- Split on the separator the client joined with. Plain gmatch, so this
                -- runs the same on Lune and Roblox.
                local parts: { string } = {}
                for piece in string.gmatch(payload.tail .. " | ", "(.-) | ") do
                    table.insert(parts, piece)
                end
                table.insert(lines, string.format("  client %s last %d lines:", entry.name, #parts))
                for _, text in ipairs(parts) do
                    table.insert(lines, "    " .. text)
                end
            end
        end
    end
    return lines
end

--- Aggregate a check's per-client payloads. Passes only if the server's own state
--- and every client agree: one dissenter is a FAIL, because the point of the round
--- is agreement, not a majority.
function Protocol.agree(replies: { Participant }, serverOk: boolean): (string, string)
    -- One check is judged at a time, so one slot is enough; `new` reads it when it
    -- builds that check's per-client lines.
    Protocol.lastServerOk = serverOk
    local failed, partial, passing = 0, 0, 0
    for _, entry in ipairs(replies) do
        local verdict = tostring(entry.payload.verdict)
        if verdict == "FAIL" then
            failed += 1
        elseif verdict == "PARTIAL" then
            partial += 1
        else
            passing += 1
        end
    end
    if not serverOk or failed > 0 then
        return "FAIL",
            string.format(
                "server_ok=%s clients_pass=%d clients_partial=%d clients_fail=%d",
                tostring(serverOk),
                passing,
                partial,
                failed
            )
    end
    if partial > 0 then
        return "PARTIAL", string.format("server_ok=true clients_pass=%d clients_partial=%d", passing, partial)
    end
    return "PASS", string.format("server_ok=true clients_pass=%d", passing)
end

--- Per-client values as `name:value`, comma-separated, so the line diffs cleanly.
function Protocol.perClient(replies: { Participant }, key: string): string
    local parts: { string } = {}
    for _, entry in ipairs(replies) do
        table.insert(parts, string.format("%s:%s", entry.name, tostring(entry.payload[key])))
    end
    return if #parts == 0 then "-" else table.concat(parts, ",")
end

return Protocol
