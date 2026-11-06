-- S19: timers must be scheduled and compared on ONE monotonic clock, never fire
-- before the requested delay, and fire on the first frame at or after due.
-- Driven by a fake clock and a fake Heartbeat so every case is deterministic.
local fs = require("@lune/fs")
local task = require("@lune/task")

local function harness()
    local state = { now = 0, listeners = {}, connects = 0, disconnects = 0 }
    local Services = (function()
        local chunk = assert(loadstring(fs.readFile("runtime/Services.luau"), "@Services"))
        setfenv(chunk, setmetatable({}, { __index = getfenv() }))
        return chunk()
    end)()
    Services.set("RunService", { Heartbeat = { Connect = function(_, callback)
        state.connects += 1
        table.insert(state.listeners, callback)
        return { Disconnect = function()
            state.disconnects += 1
            for index, item in state.listeners do
                if item == callback then table.remove(state.listeners, index); break end
            end
        end }
    end } })
    local Timer = (function()
        local chunk = assert(loadstring(fs.readFile("runtime/Timer.luau"), "@Timer"))
        setfenv(chunk, setmetatable({
            script = { Parent = { Services = "Services" } },
            require = function(path) assert(path == "Services"); return Services end,
            task = task,
            -- The only clock the runtime may use. If Timer ever reads a different
            -- source (a cached frame time, a wall clock) these tests fail.
            os = { clock = function() return state.now end },
            print = function() end,
        }, { __index = getfenv() }))
        return chunk()
    end)()
    local function frame(dt)
        state.now += dt
        for _, listener in state.listeners do listener(dt) end
        task.wait()
    end
    return Timer, state, frame
end

-- 1. Created immediately after require, no startup involvement, irregular dt.
do
    local Timer, state, frame = harness()
    local fired, firedAt = 0, nil
    Timer.after(0.5, function() fired += 1; firedAt = state.now end)
    -- Deliberately uneven frames that sum past 0.5 before 0.5 s of clock time.
    frame(0.2)
    frame(0.2)
    assert(fired == 0, "must not fire while the clock is below the due time (dt sum = 0.4)")
    frame(0.05)
    assert(fired == 0, "must not fire at 0.45")
    frame(0.01)
    assert(fired == 0, "still below due (clock 0.46) - this is the early-fire regression")
    frame(0.06)
    assert(fired == 1, "fires on the first frame at or after due")
    assert(firedAt >= 0.5, "fired early: " .. tostring(firedAt))
end

-- 2. Frames whose dt disagrees with the clock: dt is tiny but the clock jumps.
do
    local Timer, state, frame = harness()
    local fired = 0
    Timer.after(0.5, function() fired += 1 end)
    -- Clock jumps straight past due while every dt is ~0. This is the old bug's
    -- shape: an implementation that trusts dt would never fire here.
    state.now = 0.49
    for _, listener in state.listeners do listener(0.0001) end
    task.wait()
    assert(fired == 0, "not due yet")
    state.now = 0.51
    for _, listener in state.listeners do listener(0.0001) end
    task.wait()
    assert(fired == 1, "an implementation must use the clock, not accumulated dt")
end

-- 3. The mirror case: dt sums far past due while the clock has not advanced.
do
    local Timer, state, frame = harness()
    local fired = 0
    Timer.after(0.5, function() fired += 1 end)
    for _ = 1, 100 do
        for _, listener in state.listeners do listener(0.02) end
        task.wait()
    end
    assert(fired == 0, "dt must not stand in for elapsed clock time")
    state.now = 0.5
    for _, listener in state.listeners do listener(0.02) end
    task.wait()
    assert(fired == 1, "fires exactly at due")
end

-- 4. Startup must not shift a timer's deadline. This drives a Mint-shaped
-- phase runner (handlers spawned, joined with task.wait on the same scheduler)
-- while the timer counts: the timer fires on the first frame at or after its own
-- deadline regardless of how long startup takes.
do
    local Timer, state, frame = harness()
    local firedAt = nil
    Timer.after(0.25, function() firedAt = state.now end)
    local phaseWaits = 0
    local function slowPhase()
        for _ = 1, 5 do
            phaseWaits += 1
            task.wait()
        end
    end
    task.spawn(function()
        local thread = task.spawn(slowPhase)
        while coroutine.status(thread) ~= "dead" do task.wait() end
    end)
    frame(0.2)
    assert(firedAt == nil, "the timer must still be pending during a slow startup")
    assert(phaseWaits > 0, "the phase runner should have yielded")
    frame(0.05)
    assert(firedAt ~= nil and firedAt >= 0.25, "a slow startup must not delay or advance the deadline")
    -- And a timer created after startup is finished behaves identically.
    firedAt = nil
    Timer.after(0.1, function() firedAt = state.now end)
    frame(0.09); assert(firedAt == nil)
    frame(0.02); assert(firedAt ~= nil and firedAt >= state.now - 0.02)
end

-- 5. Timer.every keeps a fixed rate on the clock, never a catch-up storm.
do
    local Timer, state, frame = harness()
    local firings = 0
    local handle = Timer.every(0.1, function() firings += 1 end)
    frame(0.1); assert(firings == 1)
    frame(0.1); assert(firings == 2)
    -- A long frame must not fire the callback many times at once.
    state.now = state.now + 1.0
    for _, listener in state.listeners do listener(1.0) end
    task.wait()
    assert(firings == 3, "one callback per frame at most, got " .. firings)
    handle:Cancel()
    assert(#state.listeners == 0 and state.disconnects == 1)
end

-- 6. Cancel before due never fires; a zero-second timer fires on the next frame only.
do
    local Timer, state, frame = harness()
    local fired = 0
    local handle = Timer.after(0.5, function() fired += 1 end)
    handle:Cancel()
    frame(1.0)
    assert(fired == 0, "a cancelled timer must never fire")
    assert(#state.listeners == 0, "the last cancel disconnects Heartbeat")
    Timer.after(0, function() fired += 1 end)
    frame(0.016)
    assert(fired == 1)
end

-- 7. A chain of zero-delay timers advances one link per frame rather than
-- recursing inside a single frame (no latency storm, no stack growth).
do
    local Timer, state, frame = harness()
    local depth = 0
    local function again()
        depth += 1
        if depth < 10 then Timer.after(0, again) end
    end
    Timer.after(0.1, again)
    frame(0.1)
    assert(depth == 1, "one link per frame, got " .. depth)
    for _ = 1, 12 do frame(1 / 60) end
    assert(depth == 10, "the chain completes one link per frame, got " .. depth)
end

-- 8. Timers created from inside a firing callback start their own countdown.
do
    local Timer, state, frame = harness()
    local outer, inner = 0, 0
    Timer.after(0.1, function()
        outer += 1
        Timer.after(0.1, function() inner += 1 end)
    end)
    frame(0.1)
    assert(outer == 1 and inner == 0, "a nested timer must not fire in the same frame")
    frame(0.05)
    assert(inner == 0)
    frame(0.05)
    assert(inner == 1, "the nested timer fires one delay after it was created")
end

-- 9. Studio's startup behaviour, pinned. Studio starves Heartbeat for the first
-- seconds of a Play session (observed gaps of 1-2 s; task.delay is affected the
-- same way), so a timer created then cannot fire on time. The rule is that this
-- only ever DELAYS it: the callback still runs exactly once, at the first frame
-- at or after the deadline, however long that frame takes to arrive. This case
-- is also the reason S19 measures after Play settles.
do
    local Timer, state, frame = harness()
    local firedAt, calls = nil, 0
    local createdAt = state.now
    Timer.after(0.5, function()
        calls += 1
        firedAt = state.now - createdAt
    end)
    -- A starved scheduler: one frame every ~2 s, twice.
    frame(1.95)
    assert(calls == 0 or firedAt >= 0.5, "a starved frame must not fire before the deadline")
    if calls == 0 then frame(1.95) end
    assert(calls == 1, "the callback must run exactly once despite the starved frames")
    assert(firedAt >= 0.5, "fired before its 0.5 s deadline: " .. tostring(firedAt))
    -- It must not fire again, and a timer created after the starvation behaves
    -- normally (the "settled" case the owner measured).
    frame(2.0)
    assert(calls == 1, "a one-shot timer fired twice")
    local settledAt = nil
    local settledStart = state.now
    Timer.after(0.5, function() settledAt = state.now - settledStart end)
    for _ = 1, 31 do frame(1 / 60) end
    assert(settledAt ~= nil, "a timer created after the starvation did not fire")
    assert(settledAt >= 0.5 and settledAt <= 0.5 + 2 / 60, "settled lateness should be a frame or two: " .. tostring(settledAt))
end

return true
