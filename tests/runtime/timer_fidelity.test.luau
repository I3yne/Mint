-- S19 fidelity: irregular engine-like frame pacing, a long hitch, and timers
-- created before the first frame, mid-run and around the hitch. Every case must
-- fire exactly once, never before its delay, and no later than the single frame
-- it was waiting on (0.45 s here is longer than any frame in the pacing below).
--
-- This is the headless counterpart of the Studio control test: Studio starves
-- Heartbeat for the first seconds of a session (gaps of 1-2 s, task.delay is
-- affected too), so the rule being pinned is "lateness is bounded by the frame
-- the timer lands on", not "lateness is a fixed small number".
local fs = require("@lune/fs")
local task = require("@lune/task")

local state = { now = 0, listener = nil }
local Services = (function()
    local chunk = assert(loadstring(fs.readFile("runtime/Services.luau"), "@Services"))
    setfenv(chunk, setmetatable({}, { __index = getfenv() }))
    return chunk()
end)()
Services.set("RunService", { Heartbeat = { Connect = function(_, callback)
    state.listener = callback
    return { Disconnect = function() state.listener = nil end }
end } })
local Timer = (function()
    local chunk = assert(loadstring(fs.readFile("runtime/Timer.luau"), "@Timer"))
    setfenv(chunk, setmetatable({
        script = { Parent = { Services = "Services" } },
        require = function(path)
            assert(path == "Services")
            return Services
        end,
        task = task,
        os = { clock = function() return state.now end },
        print = function() end,
    }, { __index = getfenv() }))
    return chunk()
end)()

-- `dt` handed to handlers deliberately disagrees with how far the clock moved:
-- it is scaled and jittered like an engine that reports a smoothed or clamped
-- step. A timer that trusts dt therefore drifts; a timer that reads the clock
-- does not. This is the Studio failure shape.
local dtScale, dtPhase = 0.62, 0
local function frame(clockDelta)
    state.now += clockDelta
    dtPhase += 1
    local reported = clockDelta * dtScale + ((dtPhase % 3) - 1) * 0.002
    if state.listener then state.listener(reported) end
    task.wait()
end

-- Deterministic jitter around 60 Hz, then one 0.4 s hitch, then 30 Hz frames.
local pacing = {}
for index = 1, 40 do
    table.insert(pacing, 1 / 60 + ((index % 5) - 2) * 0.001)
end
table.insert(pacing, 0.4)
for _ = 1, 20 do
    table.insert(pacing, 1 / 30)
end

local failures = 0
local function runCase(delay, label)
    local createdAt = state.now
    local firedAt, calls = nil, 0
    local handle = Timer.after(delay, function()
        calls += 1
        firedAt = state.now - createdAt
    end)
    local index = 1
    while not firedAt and state.now - createdAt < delay + 3 do
        frame(pacing[((index - 1) % #pacing) + 1])
        index += 1
    end
    handle:Cancel()
    if calls ~= 1 then
        print(("FAIL %-18s fired %d times"):format(label, calls))
        failures += 1
    elseif firedAt == nil or firedAt < delay then
        print(("FAIL %-18s requested %.2f fired %s"):format(label, delay, tostring(firedAt)))
        failures += 1
    else
        local late = firedAt - delay
        print(("%-18s requested %.2f fired %.3f late %.3f"):format(label, delay, firedAt, late))
        if late > 0.45 then
            print("  FAIL: later than the frame it was waiting on")
            failures += 1
        end
    end
end

-- The Studio script's actual shape: created before any frame has run.
runCase(0.5, "before first frame")
-- Frames already flowing.
frame(1 / 60)
runCase(0.5, "mid run")
runCase(0.1, "short")
runCase(2.0, "long")

-- A timer that is explicitly pending across the 0.4 s hitch.
do
    local createdAt = state.now
    local firedAt, calls = nil, 0
    local handle = Timer.after(0.5, function()
        calls += 1
        firedAt = state.now - createdAt
    end)
    while not firedAt and state.now - createdAt < 2 do
        frame(if state.now - createdAt < 0.45 then 1 / 60 else 0.4)
    end
    handle:Cancel()
    assert(calls == 1, "fired " .. calls .. " times across a hitch")
    assert(firedAt >= 0.5, "fired early across a hitch: " .. tostring(firedAt))
    assert(firedAt <= 0.95, "latency exceeded one long frame: " .. tostring(firedAt))
end

assert(failures == 0, failures .. " fidelity failures")
return true
