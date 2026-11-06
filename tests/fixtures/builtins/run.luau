-- Generated builtin imports, driven through a fake clock so timing assertions are
-- deterministic (timers use one monotonic clock, never accumulated frame dt).
local fs = require("@lune/fs")
local task = require("@lune/task")
local now = 0
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local path = if name == "Helpers" then "out/shared/Helpers.luau" else "out/shared/Mint/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    local globals = {
        task = task,
        script = {},
        os = { clock = function() return now end },
        require = function(path)
            local dep = string.match(path, "Mint/(.+)$") or string.match(path, "^%./(.+)$")
            assert(dep, path); return load(dep)
        end,
    }
    setfenv(chunk, setmetatable(globals, { __index = getfenv() }))
    local result = chunk(); loaded[name] = result; return result
end
local Services = load("Services")
local listener, connections = nil, 0
Services.set("RunService", { Heartbeat = { Connect = function(_, fn) listener = fn; connections += 1; return { Disconnect = function() end } end } })
local played = 0
local tween = { Play = function() played += 1 end, Cancel = function() end }
Services.set("TweenService", { Create = function() return tween end })
local object = load("Helpers").new()
local function advance(seconds)
    now += seconds
    listener(seconds)
    task.wait()
end
local count, firedAt = 0, nil
local handle = object:Schedule(function() count += 1; firedAt = now end)
assert(connections == 1)
-- The requested delay is 0.5 s: a 0.4 s frame must not fire it (regression guard
-- for the Studio early-fire report), and the next frame at 0.5 must.
advance(0.4); assert(count == 0, "fired before the requested 0.5s delay")
advance(0.1); assert(count == 1, "must fire on the first frame at or after due")
assert(firedAt and firedAt >= 0.5, "fired early at " .. tostring(firedAt))
handle:Cancel()
local spring = object:MakeSpring(); spring.Target = 1
for _ = 1, 120 do spring:Step(1 / 120) end
assert(spring.Position > 0.99)
assert(object:TweenPart({}, {}) == tween and played == 1)
print("generated builtin imports passed")
