local fs = require("@lune/fs")
local task = require("@lune/task")
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local path = if name == "Helpers" then "out/shared/Helpers.luau" else "out/shared/Mint/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    setfenv(chunk, setmetatable({ task = task, script = {}, require = function(path)
        local dep = string.match(path, "Mint/(.+)$") or string.match(path, "^%./(.+)$")
        assert(dep, path); return load(dep)
    end }, { __index = getfenv() }))
    local result = chunk(); loaded[name] = result; return result
end
local Services = load("Services")
local listener, connections = nil, 0
Services.set("RunService", { Heartbeat = { Connect = function(_, fn) listener = fn; connections += 1; return { Disconnect = function() end } end } })
local played = 0
local tween = { Play = function() played += 1 end, Cancel = function() end }
Services.set("TweenService", { Create = function() return tween end })
local object = load("Helpers").new()
local count = 0
local handle = object:Schedule(function() count += 1 end)
assert(connections == 1)
listener(0.5); task.wait(); assert(count == 1)
handle:Cancel()
local spring = object:MakeSpring(); spring.Target = 1
for _ = 1, 120 do spring:Step(1 / 120) end
assert(spring.Position > 0.99)
assert(object:TweenPart({}, {}) == tween and played == 1)
print("generated builtin imports passed")
