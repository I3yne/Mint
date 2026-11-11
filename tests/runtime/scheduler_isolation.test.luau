-- Release-mode fault isolation must not let one broken instance silence its class.
local fs = require("@lune/fs")
local Services = (function()
    local chunk = assert(loadstring(fs.readFile("runtime/Services.luau")))
    return chunk()
end)()
local listener
Services.set("RunService", { Heartbeat = { Connect = function(_, fn)
    listener = fn
    return { Disconnect = function() end }
end } })
local warnings = {}
local chunk = assert(loadstring(fs.readFile("runtime/Scheduler.luau")))
setfenv(chunk, setmetatable({
    script = { Parent = { Services = "Services" } },
    require = function(path) assert(path == "Services"); return Services end,
    warn = function(message) table.insert(warnings, message) end,
}, { __index = getfenv() }))
local Scheduler = chunk()

local class = { tick = function(self, dt) self.Elapsed += dt end }
-- A pooled object whose table was cleared while its batch slot survived is the
-- realistic way one instance starts failing mid-run (``Elapsed`` becomes nil).
local stale = {}
local healthy = { Elapsed = 0 }
local batch = Scheduler.register("Heartbeat", 1, class, "tick", false, "Combatant")
Scheduler.add(batch, stale)
Scheduler.add(batch, healthy)

-- Frame 1: the batch pcall fails on the stale instance.
listener(0.1)
assert(healthy.Elapsed == 0, "the stale instance precedes the healthy one; frame 1 aborts")
assert(#warnings == 1, "one batch failure is reported")

-- From frame 2 on the batch runs in isolation mode: the healthy instance ticks
-- and the broken one is reported exactly once, not once per frame.
for _ = 1, 4 do listener(0.1) end
assert(math.abs(healthy.Elapsed - 0.4) < 1e-9, "healthy instances keep ticking: " .. tostring(healthy.Elapsed))
assert(#warnings == 2, "the broken instance is reported once, got " .. #warnings)

-- Removing the bad instance lets the batch recover its fast path.
Scheduler.removeAll(stale)
listener(0.1)
assert(math.abs(healthy.Elapsed - 0.5) < 1e-9, tostring(healthy.Elapsed))
assert(batch.failing == false, "a complete isolated pass restores the batch path")
assert(#warnings == 2, "recovery is silent")

-- A failure at the END of a batch must not re-run the instances that already ran
-- in that frame (that would double-apply gameplay effects).
do
    local counts = { first = 0, bad = 0 }
    local function tick(self, dt)
        if self.kind == "bad" then counts.bad += 1; error("boom") end
        counts[self.kind] = (counts[self.kind] or 0) + 1
    end
    local late = Scheduler.register("Heartbeat", 3, { tick = tick }, "tick", false, "Late")
    Scheduler.add(late, { kind = "first" })
    Scheduler.add(late, { kind = "bad" })
    listener(0.1)
    assert(counts.first == 1 and counts.bad == 1, ("no double execution: %d %d"):format(counts.first, counts.bad))
    listener(0.1)
    assert(counts.first == 2 and counts.bad == 2, "both instances run once per frame after the transition")
    Scheduler.removeAll(late.instances[1]); Scheduler.removeAll(late.instances[1])
end

-- Debug mode keeps per-instance isolation with a traceback and never poisons a batch.
local debugBatch = Scheduler.register("Heartbeat", 2, class, "tick", true, "DebugCombatant")
local debugHealthy = { Elapsed = 0 }
Scheduler.add(debugBatch, {}); Scheduler.add(debugBatch, { Elapsed = 0 }); Scheduler.add(debugBatch, debugHealthy)
listener(0.1)
assert(math.abs(debugHealthy.Elapsed - 0.1) < 1e-9, "debug isolates per instance")
assert(not debugBatch.failing, "debug batches never enter batch-isolation mode")

return true
