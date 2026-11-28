-- Round 9 M3: an error raised in a callback that Mint runs and catches is
-- reported with a Mint code, the `.mint` place, the VM's message whole and
-- once, the possible causes and the traceback of the raise. One section per
-- kind of entry point in `Scheduler`, `Mint` and `Binding` (`Net` is covered
-- in `net.test.luau`, which has the remote harness). Each kind is run three
-- times: wired as a debug build wires it, wired as a release build leaves it,
-- and wired to a report that itself fails.
--
-- Nothing below types an error text for the VM: the mistake is made for real
-- and the message is the one the VM gave.
local fs = require("@lune/fs")
local Explain = require("../../runtime/Explain")

local function check(condition: any, label: string)
    if not condition then error("FAIL: " .. label, 2) end
end
local function equal(actual: any, expected: any, label: string)
    if actual ~= expected then
        error(`FAIL: {label}:\nexpected {tostring(expected)}\ngot      {tostring(actual)}`, 2)
    end
end
local function count(text: string, part: string): number
    local found, from = 0, 1
    while true do
        local at, to = string.find(text, part, from, true)
        if at == nil then return found end
        found += 1
        from = (to :: number) + 1
    end
end

-- A stand-in for one class Mint built: `Tick` reads an optional field without
-- a check, and the facts say so, as the compiler would have written them.
local chunk = debug.info(1, "s")
local Mob = {}
Mob.__index = Mob
function Mob.Tick(self: any): string
    local name = self.target.Name
    return name
end
function Mob.new(): any
    return setmetatable({}, Mob)
end
local tickLine = debug.info(Mob.Tick, "l")
local function registerFacts()
    Explain.reset()
    Explain.register(chunk, {
        class = "Mob", file = "src/Mob.mint", side = "shared", lines = 400, parent = nil,
        fields = { target = "Mob?" },
        methods = { { "Tick", tostring(tickLine), tostring(tickLine + 3), "o", "target", tostring(tickLine + 1) } },
    } :: any)
end
registerFacts()
local raisedOk, raised = pcall(Mob.Tick, Mob.new())
check(not raisedOk, "Tick fails on an object without a target")
local message: string = raised
check(string.find(message, "attempt to index nil with 'Name'", 1, true) ~= nil, "the VM's message: " .. message)
local raiseFrame = chunk .. ":" .. tostring(tickLine + 1)
check(string.find(message, raiseFrame, 1, true) == 1, "the message starts with the place of the raise: " .. message)

-- What the build does to a runtime module in debug mode: the one hook line
-- becomes a binding to `Explain.caught`. `runtime_assets.rs` has the test that
-- the build writes a `require` there; here the same line is bound to `caught`
-- from the environment, so the module under test is otherwise the shipped one.
local HOOK = "-- [mint:explain-hook]"
local function source(path: string, wiring: string): string
    local text = fs.readFile(path)
    equal(count(text, HOOK), 1, path .. " has one hook line")
    if wiring == "release" then return text end
    local lines = string.split(text, "\n")
    local replaced = 0
    for index, line in lines do
        if string.sub(line, 1, 12) == "local caught" and string.sub(line, -#HOOK) == HOOK then
            lines[index] = "local caught = __caught " .. HOOK
            replaced += 1
        end
    end
    equal(replaced, 1, path .. ": the hook line was replaced")
    return table.concat(lines, "\n")
end

-- A report that fails: `Explain.caught` with facts the renderer cannot read.
local function breakFacts()
    Explain.reset()
    Explain.register(chunk, { class = "Mob", file = "src/Mob.mint", side = "shared", lines = 400, parent = nil, fields = {}, methods = 5 } :: any)
    check(not pcall(Explain.render, "MINT2001", "what", message, nil), "the renderer does fail on these facts")
end

type Loaded = { module: any, warnings: { string } }
local function load(path: string, wiring: string, extra: { [string]: any }): Loaded
    local warnings: { string } = {}
    local env: { [string]: any } = {
        warn = function(text: any) table.insert(warnings, tostring(text)) end,
        __caught = Explain.caught,
    }
    for key, value in extra do env[key] = value end
    local body = assert(loadstring(source(path, wiring), "@" .. path))
    setfenv(body, setmetatable(env, { __index = getfenv() }) :: any)
    return { module = body(), warnings = warnings }
end

-- The report every entry point must print in debug wiring.
local function expectReport(text: string, code: string, what: string, label: string)
    local lines = string.split(text, "\n")
    equal(lines[1], `[{code}] {what}`, label .. ": header")
    equal(lines[2], `  where: src/Mob.mint:{tickLine + 1}, in Mob.Tick`, label .. ": the .mint place")
    equal(lines[3], "  error: " .. message, label .. ": the VM's message, whole")
    equal(count(text, "attempt to index nil with 'Name'"), 1, label .. ": the message is printed once")
    equal(lines[4], "  possible causes (Mint cannot tell which applies; check each):", label .. ": causes are labelled possible")
    check(string.find(lines[5], "field `target`", 1, true) ~= nil and string.find(lines[5], "Mob?", 1, true) ~= nil, label .. ": the cause is the optional field: " .. lines[5])
    equal(lines[6], "  traceback:", label .. ": traceback header")
    -- The traceback is the one of the raise: its first frame is the line of
    -- `Tick` that failed, not a frame of the runtime module that caught it.
    check(string.find(lines[7], raiseFrame, 1, true) ~= nil, label .. ": the first frame is the raise: " .. tostring(lines[7]))
    check(string.find(text, "[^\x20-\x7e\n]") == nil, label .. ": plain ASCII")
    check(string.find(string.lower(text), "fix", 1, true) == nil, label .. ": no fix text")
end

-- Run one entry point in the three wirings. `run(wiring)` loads the module,
-- makes the callback fail once, and returns the warnings and whether the
-- callbacks after the failing one still ran.
local function kind(label: string, code: string, what: string, before: string, run: (wiring: string) -> ({ string }, boolean))
    print("entry points: " .. label)
    registerFacts()
    local debugWarnings, debugContinued = run("debug")
    equal(#debugWarnings, 1, label .. ", debug: one report for one error")
    expectReport(debugWarnings[1], code, what, label .. ", debug")
    check(debugContinued, label .. ", debug: the callbacks after the failing one still ran")

    local releaseWarnings, releaseContinued = run("release")
    equal(#releaseWarnings, 1, label .. ", release: one line for one error")
    equal(releaseWarnings[1], before .. message, label .. ", release: the text is the one printed before Round 9")
    check(releaseContinued, label .. ", release: the callbacks after the failing one still ran")

    breakFacts()
    local brokenWarnings, brokenContinued = run("debug")
    equal(#brokenWarnings, 1, label .. ", failing report: the error is still printed, once")
    check(string.find(brokenWarnings[1], before .. message, 1, true) == 1, label .. ", failing report: the text is the one printed without a report: " .. brokenWarnings[1])
    check(brokenContinued, label .. ", failing report: the callbacks after the failing one still ran")
    registerFacts()
end

-- 1. Scheduler: an instance handler (`on Heartbeat` in a class).
local function scheduler(wiring: string): (any, { string }, (number) -> ())
    local servicesBody = assert(loadstring(fs.readFile("runtime/Services.luau"), "@runtime/Services.luau"))
    local Services = servicesBody()
    local listener: any
    Services.set("RunService", { Heartbeat = { Connect = function(_: any, fn: any)
        listener = fn
        return { Disconnect = function() end }
    end } })
    local loaded = load("runtime/Scheduler.luau", wiring, {
        script = { Parent = { Services = "Services" } },
        require = function(path: any) assert(path == "Services"); return Services end,
    })
    return loaded.module, loaded.warnings, function(dt: number) listener(dt) end
end
kind("a class's frame handler", "MINT2001", "Mint scheduler: a Heartbeat handler of Mob raised an error", "Mint scheduler: ", function(wiring)
    local Scheduler, warnings, frame = scheduler(wiring)
    local ticks = 0
    local class = { Tick = function(self: any)
        if self.broken then Mob.Tick(self) end
        ticks += 1
    end }
    -- The batch is a debug batch exactly when the build is a debug build.
    local batch = Scheduler.register("Heartbeat", 1, class, "Tick", wiring == "debug", "Mob")
    local broken = setmetatable({ broken = true }, Mob)
    Scheduler.add(batch, broken)
    Scheduler.add(batch, {})
    frame(0.1)
    if wiring == "release" then
        -- Release runs a class under one pcall (D023): the first failure ends
        -- that frame for the class, and the next frame runs each instance
        -- separately. The broken instance is then named once more.
        equal(ticks, 0, "release: the frame of the failure stops at it")
        frame(0.1)
        equal(#warnings, 2, "release: the instance is named on the next frame")
        equal(warnings[2], "Mint scheduler: instance skipped in Mob: " .. message, "release: the second line, as before Round 9")
        table.remove(warnings, 2)
    end
    return warnings, ticks == 1
end)

-- 2. Scheduler: a static handler (`on Heartbeat` in a System or a singleton).
kind("a System's frame handler", "MINT2001", "Mint scheduler: a Heartbeat handler of Waves raised an error", "Mint scheduler: ", function(wiring)
    local Scheduler, warnings, frame = scheduler(wiring)
    local after = false
    Scheduler.registerStatic("Heartbeat", 1, function() Mob.Tick(Mob.new()) end, wiring == "debug", "Waves")
    Scheduler.registerStatic("Heartbeat", 2, function() after = true end, wiring == "debug", "Zone")
    frame(0.1)
    return warnings, after
end)

-- 3 to 5. Mint: a start phase handler, System startup, System shutdown.
local function mint(wiring: string): (any, { string })
    local taskFake = {
        spawn = function(fn: any, ...: any)
            local thread = coroutine.create(fn)
            assert(coroutine.resume(thread, ...))
            return thread
        end,
        wait = function() error("no callback of this test yields") end,
    }
    local loaded = load("runtime/Mint.luau", wiring, {
        script = { Parent = { Signal = "Signal" } },
        require = function(path: any)
            assert(path == "Signal")
            return { new = function() return { Fire = function() end, Once = function() end } end }
        end,
        task = taskFake,
        time = function() return 0 end,
    })
    return loaded.module, loaded.warnings
end
kind("a Startup handler", "MINT2002", "Mint Startup handler Mob.Startup raised an error", "Mint Startup handler Mob.Startup: ", function(wiring)
    local Mint, warnings = mint(wiring)
    local after = false
    Mint.registerPhase("Startup", "Mob.Startup", function() Mob.Tick(Mob.new()) end)
    Mint.registerPhase("Startup", "Zone.Startup", function() after = true end)
    Mint.registerPhase("PostStartup", "Zone.PostStartup", function() after = after and true end)
    Mint.runPhases(10)
    check(Mint.started, "startup completes although a handler failed")
    return warnings, after
end)
kind("a System's startup", "MINT2003", "Mint System startup: Waves raised an error", "Mint System startup Waves: ", function(wiring)
    local Mint, warnings = mint(wiring)
    local order = {}
    Mint.runSystemLayers({
        { { name = "Waves", run = function() Mob.Tick(Mob.new()) end }, { name = "Peer", run = function() table.insert(order, "peer") end } },
        { { name = "Dependent", run = function() table.insert(order, "dependent") end } },
    }, 10)
    return warnings, table.concat(order, ",") == "peer,dependent"
end)
kind("a System's shutdown", "MINT2004", "Mint System shutdown: Waves raised an error", "Mint System shutdown Waves: ", function(wiring)
    local Mint, warnings = mint(wiring)
    local order = {}
    local finished = Mint.runSystemShutdown({
        { { name = "First", run = function() table.insert(order, "first") end } },
        { { name = "Waves", run = function() Mob.Tick(Mob.new()) end }, { name = "Peer", run = function() table.insert(order, "peer") end } },
    }, 25)
    check(finished, "shutdown completes although a callback failed")
    return warnings, table.concat(order, ",") == "peer,first"
end)

-- 6 and 7. Binding: the constructor of a view, and its Destroy.
local function binding(wiring: string, View: any): ({ string }, (any) -> (), (any) -> ())
    local loaded = load("runtime/Binding.luau", wiring, {})
    local listeners = {}
    local facade = { onEach = function(fn: any)
        table.insert(listeners, fn)
        return { Disconnect = function() end }
    end }
    loaded.module.register(View, facade, "MobView")
    loaded.module.start()
    local removers: { [any]: () -> () } = {}
    local function appear(replica: any)
        replica.Destroyed = { Connect = function(_: any, fn: any)
            removers[replica] = function() fn(replica) end
            return { Disconnect = function() end }
        end }
        for _, listener in listeners do listener(replica) end
    end
    return loaded.warnings, appear, function(replica: any) removers[replica]() end
end
kind("the constructor of a bound view", "MINT2006", "Mint binding: the constructor of a MobView raised an error", "Mint binding constructor failed: ", function(wiring)
    local made = 0
    local View = { new = function(replica: any)
        if replica.broken then Mob.Tick(Mob.new()) end
        made += 1
        return { Destroy = function() end }
    end }
    local warnings, appear = binding(wiring, View)
    appear({ broken = true })
    appear({})
    return warnings, made == 1
end)
kind("Destroy of a bound view", "MINT2006", "Mint binding: Destroy of a MobView raised an error", "Mint binding destroy failed: ", function(wiring)
    local destroyed = 0
    local View = { new = function(replica: any)
        return { Destroy = function()
            if replica.broken then Mob.Tick(Mob.new()) end
            destroyed += 1
        end }
    end }
    local warnings, appear, remove = binding(wiring, View)
    local first, second = { broken = true }, {}
    appear(first)
    appear(second)
    remove(first)
    remove(second)
    return warnings, destroyed == 1
end)

-- An error Mint has no hints for goes through with the note, whole.
print("entry points: an unknown error keeps its message and says there are no hints")
do
    registerFacts()
    local Scheduler, warnings, frame = scheduler("debug")
    local customOk, custom = pcall(function() error("the wave table is empty") end)
    check(not customOk, "the custom error is raised")
    Scheduler.registerStatic("Heartbeat", 1, function() error("the wave table is empty") end, true, "Waves")
    frame(0.1)
    equal(#warnings, 1, "one report")
    local lines = string.split(warnings[1], "\n")
    equal(lines[1], "[MINT2001] Mint scheduler: a Heartbeat handler of Waves raised an error", "header")
    -- The raise is in this file outside every method of the facts: the place
    -- is the class, with no method.
    check(string.find(lines[2], "^  where: src/Mob%.mint:%d+, in class Mob$") ~= nil, "place: " .. lines[2])
    local text = string.match(custom, "^.-:%d+: (.*)$")
    check(string.find(lines[3], "^  error: .-:%d+: " .. text .. "$") ~= nil, "message whole: " .. lines[3])
    equal(lines[4], "  hints: none; Mint has no hints for this error", "no hints")
    equal(lines[5], "  traceback:", "traceback")
    check(string.find(warnings[1], "possible causes", 1, true) == nil, "no causes")
end

-- A value that is not a string (a table, a boolean) has no position: the
-- report has no place, the value as text, and no hints.
print("entry points: an error value that is not a string is still reported")
do
    registerFacts()
    for _, value in { { code = 7 } :: any, false :: any } do
        local Scheduler, warnings, frame = scheduler("debug")
        Scheduler.registerStatic("Heartbeat", 1, function() error(value) end, true, "Waves")
        frame(0.1)
        equal(#warnings, 1, "one report for " .. type(value))
        local lines = string.split(warnings[1], "\n")
        equal(lines[2], "  error: " .. tostring(value), "the value as text")
        equal(lines[3], "  hints: none; Mint has no hints for this error", "no hints")
    end
end

Explain.reset()
return true
