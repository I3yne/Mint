-- Runtime descriptor primitives: flattened methods, per-instance fields and hooks.
local fs = require("@lune/fs")
local process = require("@lune/process")
local source = fs.readFile("runtime/Mint.luau")
if process.env.R3_COMPONENT_CONTROL == "1" then
    local count
    source, count = string.gsub(source, "for index = #components, 1, %-1 do", "for index = 1, #components do")
    assert(count == 1, "destroy-order control must apply once")
end
if process.env.R3_COMPONENT_SCHEDULE_CONTROL == "1" then
    local count
    source, count = string.gsub(source, "for event, callback in ownHandlers do(.-)table.insert%(list, callback%)", function(prefix) return "for event, callback in ownHandlers do" .. prefix .. "table.insert(list, 1, callback)" end)
    assert(count == 1, "scheduler-order control must apply once")
end
if process.env.R4_INTERFACE_CONTROL == "1" then
    local count
    source, count = string.gsub(source, 'table%.clone%(%(rawget%(host, "__implements"%) :: any%) or inherited or {}%)', '(rawget(host, "__implements") :: any) or inherited or {}')
    assert(count == 1, "interface marker isolation control must apply once")
end
local chunk = assert(loadstring(source))
setfenv(chunk, setmetatable({
    script = { Parent = { Signal = "Signal" } },
    require = function(name)
        assert(name == "Signal")
        return { new = function() return {} end }
    end,
}, { __index = getfenv() }))
local Mint = chunk()
local calls = {}
local leaf = {
    __methods = { Leaf = function(self) return self.x end },
    __scheduled = { Heartbeat = function(_, dt) table.insert(calls, "leaf tick " .. dt) end },
    __fields = function(self) self.x = {}; table.insert(self.x, 5); self.Damaged = {} end,
    __signalNames = {"Damaged"},
    __init = function(_, value) table.insert(calls, "leaf init " .. value) end,
    __connect = function() table.insert(calls, "leaf connect") end,
    __ready = function() table.insert(calls, "leaf ready") end,
    __destroy = function() table.insert(calls, "leaf destroy") end,
}
local parent = {
    __components = {leaf},
    __methods = { Parent = function(self) return self:Leaf()[1] end },
    __scheduled = { Heartbeat = function() table.insert(calls, "parent tick") end },
    __fields = function(self) self.y = self.x[1] + 1 end,
    __init = function() table.insert(calls, "parent init") end,
    __ready = function() table.insert(calls, "parent ready") end,
    __destroy = function() table.insert(calls, "parent destroy") end,
}
local host = Mint.class("Host", nil)
host.__methods = {}
Mint.use(host, parent)
assert(host.Leaf == leaf.__methods.Leaf and host.Parent == parent.__methods.Parent)
assert(host.__methods.Leaf == host.Leaf)
local a = setmetatable({}, host)
local b = setmetatable({}, host)
Mint.componentFields(host, a); Mint.componentFields(host, b)
assert(a:Parent() == 5 and a.y == 6 and a.x ~= b.x)
local signals = {}
Mint.componentSignals(host, a, signals)
assert(#signals == 1 and signals[1] == a.Damaged)
Mint.componentInit(host, a, 7); Mint.componentReady(host, a); Mint.componentDestroy(host, a)
assert(table.concat(calls, ",") == "leaf init 7,parent init,leaf connect,leaf ready,parent ready,parent destroy,leaf destroy")
table.clear(calls)
local scheduler = {
    register = function(event, _, class, slot, _, name)
        assert(event == "Heartbeat" and name == "Host")
        return { handler = class[slot], objects = {} }
    end,
    add = function(batch, object) table.insert(batch.objects, object) end,
}
local batches = Mint.componentSchedule(host, scheduler, false, "Host", { Heartbeat = function() table.insert(calls, "host tick") end })
assert(#batches == 1, "one batch per host and event")
Mint.componentJoin(scheduler, batches, a)
assert(batches[1].objects[1] == a)
batches[1].handler(a, 3)
assert(table.concat(calls, ",") == "leaf tick 3,parent tick,host tick")
local ok = pcall(Mint.use, host, { __methods = { Leaf = function() end } })
assert(not ok, "runtime must not silently replace a method")
local phaseHost = {}
local phaseTrace = {}
Mint.use(phaseHost, { __phases = { Shutdown = function() table.insert(phaseTrace, "component") end } })
Mint.componentPhases(phaseHost, "PhaseHost", { Shutdown = function() table.insert(phaseTrace, "host") end })
Mint.shutdownHandler("PhaseHost")()
assert(table.concat(phaseTrace, ",") == "component,host")
local interfaceParent = { __implements = { ParentContract = true } }
local interfaceChild = { __parent = interfaceParent }
Mint.implement(interfaceChild, { ChildContract = true })
Mint.use(interfaceChild, { __implements = { ComponentContract = true } })
assert(interfaceChild.__implements.ParentContract and interfaceChild.__implements.ChildContract and interfaceChild.__implements.ComponentContract)
assert(not interfaceParent.__implements.ChildContract and not interfaceParent.__implements.ComponentContract, "subclass markers must not mutate parent")
print("component descriptor primitives passed")
