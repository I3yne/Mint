local fs = require("@lune/fs")
local task = require("@lune/task")
local Object = require("./out/shared/Mint/Object")
local vendorChunk = assert(loadstring(fs.readFile("out/shared/Mint/vendor/SignalPlus.luau")))
setfenv(vendorChunk, setmetatable({ task = task, script = { GetAttribute = function() return false end } }, { __index = getfenv() }))
local createSignal = vendorChunk()
local adapterChunk = assert(loadstring(fs.readFile("out/shared/Mint/Signal.luau")))
setfenv(adapterChunk, setmetatable({ require = function(path) assert(path == "./vendor/SignalPlus"); return createSignal end }, { __index = getfenv() }))
local Signal = adapterChunk()
local troveChunk = assert(loadstring(fs.readFile("out/shared/Mint/vendor/Trove.luau")))
setfenv(troveChunk, setmetatable({ game = { GetService = function() return {} end }, task = task }, { __index = getfenv() }))
local Trove = troveChunk()
local maidChunk = assert(loadstring(fs.readFile("out/shared/Mint/Maid.luau")))
setfenv(maidChunk, setmetatable({ require = function(path) assert(path == "./vendor/Trove"); return Trove end }, { __index = getfenv() }))
local Maid = maidChunk()
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local chunk = assert(loadstring(fs.readFile("out/shared/" .. name .. ".luau"), "@" .. name))
    local env = { task = task, require = function(path)
        if path == "./Mint/Object" then return Object end
        if path == "./Mint/Signal" then return Signal end
        if path == "./Mint/Maid" then return Maid end
        if path == "./Combatant" then return load("Combatant") end
        if path == "./Payload" then return load("Payload") end
        error("unexpected dependency " .. path)
    end }
    setfenv(chunk, setmetatable(env, { __index = getfenv() }))
    local result = chunk(); loaded[name] = result; return result
end
local Hero = load("Hero")
local emitter = { Ping = Signal.new() }
local first, second = Hero.new(emitter), Hero.new(emitter)
task.wait()
assert(first.Hit ~= second.Hit and first.Jumped ~= second.Jumped)
local count = 0
first.Hit:Connect(function(amount, reason) assert(reason == "test"); count += amount end)
first.Jumped:Once(function(height) count += height * 10 end)
first:HitNow(2)
first:Jump(3)
first:Jump(4)
emitter.Ping:Fire(2)
first.Refer:Fire(load("Payload").new())
task.wait()
assert(count == 32, tostring(count))
assert(first.total == 225 and second.total == 200, tostring(first.total) .. "," .. tostring(second.total))
local hit, jumped = first.Hit, first.Jumped
first:Destroy()
assert(getmetatable(hit) == nil and getmetatable(jumped) == nil)
second:HitNow(5)
emitter.Ping:Fire(1)
task.wait()
assert(count == 32)
assert(second.total == 355, tostring(second.total))
assert(first.total == 225, tostring(first.total))
second:Destroy()
emitter.Ping:Destroy()
print("generated signals and inherited cleanup passed")
