-- Runtime descriptor primitives: flattened methods, per-instance fields and hooks.
local fs = require("@lune/fs")
local source = fs.readFile("runtime/Mint.luau")
if require("@lune/process").env.R3_COMPONENT_CONTROL == "1" then
    local count
    source, count = string.gsub(source, "for index = #components, 1, %-1 do", "for index = 1, #components do")
    assert(count == 1, "destroy-order control must apply once")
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
local ok = pcall(Mint.use, host, { __methods = { Leaf = function() end } })
assert(not ok, "runtime must not silently replace a method")
print("component descriptor primitives passed")
