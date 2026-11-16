-- Static and instance batches share one connection, order and isolation policy.
local fs = require("@lune/fs")
local process = require("@lune/process")
local source = fs.readFile("runtime/Scheduler.luau")
if process.env.R3_STATIC_CONTROL == "1" then
    local old = "local ok, message = (pcall :: any)(staticHandler, ...)"
    local replacement = "local ok, message = true, staticHandler(...)"
    local count
    source, count = string.gsub(source, old:gsub("([^%w])", "%%%1"), function() return replacement end)
    assert(count == 1, "static scheduler negative control must apply exactly once")
end
for _, debugMode in { false, true } do
    local Services = assert(loadstring(fs.readFile("runtime/Services.luau")))()
    local listener
    local connections = 0
    Services.set("RunService", { Heartbeat = { Connect = function(_, fn)
        connections += 1
        listener = fn
        return { Disconnect = function() end }
    end } })
    local warnings = {}
    local chunk = assert(loadstring(source))
    setfenv(chunk, setmetatable({
        script = { Parent = { Services = "Services" } },
        require = function(path) assert(path == "Services"); return Services end,
        warn = function(message) table.insert(warnings, message) end,
    }, { __index = getfenv() }))
    local Scheduler = chunk()
    local calls = {}
    local batch = Scheduler.register("Heartbeat", 2, { tick = function(_, dt)
        table.insert(calls, "instance:" .. dt)
    end }, "tick", debugMode, "Instance")
    Scheduler.add(batch, {})
    local static = Scheduler.registerStatic("Heartbeat", 1, function(dt)
        table.insert(calls, "static:" .. dt)
    end, debugMode, "Static")
    Scheduler.registerStatic("Heartbeat", 3, function() error("static failure") end, debugMode, "Broken")
    Scheduler.registerStatic("Heartbeat", 4, function() table.insert(calls, "after") end, debugMode, "After")
    assert(static.instances == nil, "static handlers must not allocate instance lists")
    assert(connections == 1, "one event connection for mixed batches")
    listener(7)
    assert(table.concat(calls, ",") == "static:7,instance:7,after", "rank order and error isolation")
    assert(#warnings == 1 and string.find(warnings[1], "static failure", 1, true), "error is reported")
    Scheduler.configure({ Heartbeat = { Instance = 1, Static = 2, Broken = 3, After = 4 } })
    table.clear(calls)
    listener(8)
    assert(table.concat(calls, ",") == "instance:8,static:8,after", "configured order")
    assert(#warnings == 2, "each failing static call reports")
    local ok = pcall(Scheduler.add, static, {})
    assert(not ok, "static batches cannot accept instances")
end
return true
