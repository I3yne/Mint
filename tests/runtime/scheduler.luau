local fs = require("@lune/fs")
local Services = require("../../runtime/Services")
local listener, connections = nil, 0
Services.set("RunService", { Heartbeat = { Connect = function(_, fn)
    connections += 1
    listener = fn
    return { Disconnect = function() end }
end } })
local warnings = {}
local chunk = assert(loadstring(fs.readFile("runtime/Scheduler.luau")))
setfenv(chunk, setmetatable({ script = { Parent = { Services = "Services" } }, require = function(path) assert(path == "Services"); return Services end, warn = function(message) table.insert(warnings, message) end }, { __index = getfenv() }))
local Scheduler = chunk()
local calls = {}
local classA = { tick = function(object, dt) table.insert(calls, object.name .. dt); if object.remove then Scheduler.removeAll(object) end end }
local classB = { tick = function(object, dt) table.insert(calls, object.name .. dt) end }
local a = Scheduler.register("Heartbeat", 1, classA, "tick", true, "A")
local b = Scheduler.register("Heartbeat", 2, classB, "tick", false, "B")
Scheduler.configure({ Heartbeat = { A = 2, B = 1 } })
local one, two, three = {name = "one", remove = true}, {name = "two"}, {name = "three"}
Scheduler.add(a, one); Scheduler.add(a, two); Scheduler.add(b, three)
assert(connections == 1)
one.__creationTrace = "trace-one"
local leak = Scheduler.leakReport()
assert(#leak == 2 and leak[1].object == one and leak[1].trace == "trace-one")
listener(7)
assert(table.concat(calls, ",") == "three7,one7,two7", table.concat(calls, ","))
assert(rawget(one, "__sidx_Heartbeat_A") == nil and rawget(two, "__sidx_Heartbeat_A") == 1)
table.clear(calls); listener(8)
assert(table.concat(calls, ",") == "three8,two8")
Scheduler.removeAll(two); Scheduler.removeAll(three)
assert(#Scheduler.leakReport() == 0)
local bad = Scheduler.register("Heartbeat", 3, { tick = function() error("bad") end }, "tick", true, "Bad")
Scheduler.add(bad, {}); Scheduler.add(bad, {})
listener(1)
assert(#warnings == 2)
Scheduler.removeAll(bad.instances[1]); Scheduler.removeAll(bad.instances[1])
local attempts = 0
local release = Scheduler.register("Heartbeat", 4, { tick = function() attempts += 1; error("release") end }, "tick", false, "Release")
local after = Scheduler.register("Heartbeat", 5, { tick = function() attempts += 100 end }, "tick", false, "After")
Scheduler.add(release, {}); Scheduler.add(release, {}); Scheduler.add(after, {})
listener(1)
assert(attempts == 101 and #warnings == 3)
print("scheduler ordering, swap-removal and isolation passed")
