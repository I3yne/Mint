-- Paste into a Script in a separate Studio test place containing Mint runtime modules.
-- Sync examples/combat first; run in an isolated place, since Services is mocked temporarily.
--!strict
local MintRoot = game:GetService("ReplicatedStorage"):WaitForChild("SharedContent"):WaitForChild("Mint")
local Services = require(MintRoot:WaitForChild("Services"))
local serverMint = game:GetService("ServerScriptService"):WaitForChild("ServerCode"):WaitForChild("Mint")
local Scheduler = require(serverMint:WaitForChild("Scheduler"))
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
print("instances,mode,median_ns_per_call,connections")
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
        while #batch.instances > 0 do Scheduler.removeAll(batch.instances[1]) end
    end
end
Services.reset()
