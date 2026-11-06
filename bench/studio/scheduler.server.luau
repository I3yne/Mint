-- Paste into a Script in a separate Studio test place containing the built
-- examples/combat tree. Sync examples/combat first; run in an isolated place,
-- since Services is mocked temporarily.
--
-- Paths (verified against the built tree — there is no ServerCode.Mint):
--   ReplicatedStorage.SharedContent.Mint.Services    runtime service access
--   ReplicatedStorage.SharedContent.Mint.Scheduler   shared Scheduler module
-- Both live under the shared root, because the Scheduler is shared code and
-- ServerCode only contains the generated server classes and bootstrap.
--
-- Timing note: Studio starves Heartbeat for the first ~3 s of a Play session
-- (task.delay is affected too), so the script settles before measuring.
--!strict

local SETTLE_SECONDS = 5
local FIND_TIMEOUT = 10

-- WaitForChild has two failure modes: an Instance that never appears, and an
-- existing Instance whose *child module* never appears. Both must fail loudly
-- with the missing path rather than either throwing an opaque "Infinite yield
-- possible" or silently hanging, so each hop names itself.
local function child(parent: Instance, name: string, path: string): any
    local found = parent:WaitForChild(name, FIND_TIMEOUT)
    if not found then
        error(string.format(
            "Mint bench: missing '%s' after %d s. Sync examples/combat first so that %s exists (the built tree has no ServerCode.Mint; the Scheduler is shared).",
            path, FIND_TIMEOUT, path
        ), 0)
    end
    return found
end

local ReplicatedStorage = game:GetService("ReplicatedStorage")
local shared = child(ReplicatedStorage, "SharedContent", "ReplicatedStorage.SharedContent")
local MintRoot = child(shared, "Mint", "ReplicatedStorage.SharedContent.Mint")
local Services = require(child(MintRoot, "Services", "ReplicatedStorage.SharedContent.Mint.Services"))
local Scheduler = require(child(MintRoot, "Scheduler", "ReplicatedStorage.SharedContent.Mint.Scheduler"))

-- Let the engine settle: the first seconds of a Play session have 1-2 s
-- Heartbeat gaps, which would make every per-call number here meaningless.
task.wait(SETTLE_SECONDS)

local callbacks = {} :: {[string]: (...any) -> ()}
local connections = {} :: {[string]: number}
Services.set("RunService", setmetatable({}, { __index = function(_, event: string)
    return { Connect = function(_, callback)
        connections[event] = (connections[event] or 0) + 1
        callbacks[event] = callback
        return { Disconnect = function() end }
    end }
end }))

local calls = 0
local class = { tick = function(_object: any, _dt: number) calls += 1 end }
print(string.format("settled %d s; instances,mode,median_ns_per_call,connections", SETTLE_SECONDS))

for _, count in { 1000, 10000, 50000 } do
    for _, mode in { "release", "debug" } do
        local event = mode .. count
        local batch = Scheduler.register(event, 1, class, "tick", mode == "debug", event)
        for _ = 1, count do Scheduler.add(batch, {}) end
        callbacks[event](1 / 60)
        local timings = {}
        for _ = 1, 5 do
            local start = os.clock()
            for _ = 1, 100 do callbacks[event](1 / 60) end
            table.insert(timings, (os.clock() - start) * 1e9 / (count * 100))
        end
        table.sort(timings)
        assert(calls > 0 and connections[event] == 1)
        print(string.format("%d,%s,%.1f,%d", count, mode, timings[3], connections[event]))
        -- Feed every instance back through the public API rather than editing the
        -- batch table, so internal bookkeeping stays consistent.
        while #batch.instances > 0 do Scheduler.remove(batch, batch.instances[1]) end
    end
end

Services.reset()
print("scheduler bench complete")
