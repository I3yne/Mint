-- Execute real compiler-produced descriptors using real Mint.use primitives.
local fs = require("@lune/fs")
local process = require("@lune/process")
local root = assert(process.env.MINT_COMPONENT_BUILD_FIXTURES)
local function fakeSignal()
    return { new = function()
        return { calls = {}, Fire = function(self, ...) table.insert(self.calls, {...}) end }
    end }
end
local Signal = fakeSignal()
local function loadModule(source, imports)
    local chunk = assert(loadstring(source))
    setfenv(chunk, setmetatable({
        script = { Parent = { Signal = "Signal" } },
        require = function(name)
            if name == "Signal" or string.find(name, "Signal", 1, true) then return Signal end
            return assert(imports[name], "missing import " .. tostring(name))
        end,
    }, { __index = getfenv() }))
    return chunk()
end
local Mint = loadModule(fs.readFile("runtime/Mint.luau"), {})
for _, mode in { "Debug", "Release" } do
    local innerSource = fs.readFile(root .. "/" .. mode .. "/Inner.luau")
    if process.env.R3_COMPONENT_CONTROL == "1" then
        local count
        innerSource, count = string.gsub(innerSource, "%.HpChanged:Fire", ".HpChanged:Ignore")
        assert(count == 1, "reactive mutation must apply once")
    end
    local inner = loadModule(innerSource, {})
    local outer = loadModule(fs.readFile(root .. "/" .. mode .. "/Outer.luau"), { ["./Inner"] = inner })
    local host = Mint.class("Host", nil)
    Mint.use(host, outer)
    local first = setmetatable({}, host)
    local second = setmetatable({}, host)
    Mint.componentFields(host, first)
    Mint.componentFields(host, second)
    local signals = {}
    Mint.componentSignals(host, first, signals)
    assert(#signals == 1 and signals[1] == first.HpChanged)
    assert(first:Read() == 100 and second:Read() == 100)
    first:Hit()
    assert(first:Read() == 99 and second:Read() == 100)
    assert(#first.HpChanged.calls == 1 and first.HpChanged.calls[1][1] == 99 and first.HpChanged.calls[1][2] == 100)
    assert(#second.HpChanged.calls == 0)
end
print("generated component descriptors passed in both modes")
