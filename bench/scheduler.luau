-- Run from the repository root with: tools/lune run bench/scheduler.luau
-- This measures dispatch with the real runtime and a mock RunService; not Studio performance.
local fs = require("@lune/fs")
local Services = require("../runtime/Services")
local callbacks = {}
local connections = {}
Services.set("RunService", setmetatable({}, { __index = function(_, event)
    return { Connect = function(_, callback)
        connections[event] = (connections[event] or 0) + 1
        callbacks[event] = callback
        return { Disconnect = function() end }
    end }
end }))
local chunk = assert(loadstring(fs.readFile("runtime/Scheduler.luau")))
setfenv(chunk, setmetatable({ script = { Parent = { Services = "Services" } }, require = function(path) assert(path == "Services"); return Services end }, { __index = getfenv() }))
local Scheduler = chunk()
local calls = 0
local class = { tick = function(_object, _dt) calls += 1 end }
local samples = 5
local frames = 100
print("instances,mode,median_ns_per_call,connections")
for _, count in { 1000, 10000, 50000 } do
    for _, mode in { "release", "debug" } do
        local event = mode .. count
        local batch = Scheduler.register(event, 1, class, "tick", mode == "debug", event)
        for _ = 1, count do Scheduler.add(batch, {}) end
        callbacks[event](1 / 60) -- warm up
        local timings = {}
        for _ = 1, samples do
            local start = os.clock()
            for _ = 1, frames do callbacks[event](1 / 60) end
            table.insert(timings, (os.clock() - start) * 1e9 / (count * frames))
        end
        table.sort(timings)
        assert(calls > 0 and connections[event] == 1)
        print(string.format("%d,%s,%.1f,%d", count, mode, timings[math.ceil(samples / 2)], connections[event]))
        while #batch.instances > 0 do Scheduler.removeAll(batch.instances[1]) end
    end
end
