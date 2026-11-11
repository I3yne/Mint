local fs = require("@lune/fs")
local task = require("@lune/task")
local roblox = require("@lune/roblox")
local Services = require("../../runtime/Services")
local listener, connects, disconnects = nil, 0, 0
Services.set("RunService", { Heartbeat = { Connect = function(_, callback)
    connects += 1; listener = callback
    return { Disconnect = function() disconnects += 1 end }
end } })
local cancelled, played = 0, 0
local tween = { Play = function() played += 1 end, Cancel = function() cancelled += 1 end }
Services.set("TweenService", { Create = function(_, instance, info, goals)
    assert(instance == "instance" and info == "info" and goals.alpha == 1)
    return tween
end })
local now = 0
-- Timer is clock-based (one monotonic source for due time and comparison), so it
-- receives a fake clock; the other helpers do not read the clock at all.
local function load(name, clock)
    local chunk = assert(loadstring(fs.readFile("runtime/" .. name .. ".luau")))
    local globals = { script = { Parent = { Services = "Services" } }, require = function(path) assert(path == "Services"); return Services end, task = task }
    if clock then globals.os = { clock = clock } end
    setfenv(chunk, setmetatable(globals, { __index = getfenv() }))
    return chunk()
end
local Timer, Spring, TweenHelper = load("Timer", function() return now end), load("Spring"), load("TweenHelper")
local function advance(seconds)
    now += seconds
    listener(seconds)
    task.wait()
end
local after, every, nested = 0, 0, 0
local once = Timer.after(1, function() after += 1; Timer.after(0, function() nested += 1 end) end)
local recurring = Timer.every(0.5, function() every += 1 end)
assert(connects == 1)
advance(0.5); assert(every == 1 and after == 0)
advance(0.5); assert(every == 2 and after == 1 and nested == 0)
advance(0.1); assert(nested == 1)
once:Cancel(); recurring:Destroy(); recurring:Cancel()
assert(disconnects == 1)
Timer.after(0, function() after += 1 end)
assert(connects == 2); advance(0); assert(after == 2 and disconnects == 2)
assert(not pcall(function() Timer.every(0, function() end) end))
local spring = Spring.critical(0, 100)
spring.Target = 10
for _ = 1, 120 do spring:Step(1 / 120) end
assert(spring.Position > 9.9 and spring.Position <= 10)
local vector = Spring.new(roblox.Vector3.new(0, 0, 0), 64, 16)
vector.Target = roblox.Vector3.new(1, 2, 3)
for _ = 1, 120 do vector:Step(1 / 120) end
assert((vector.Position - vector.Target).Magnitude < 0.02)
assert(not pcall(function() Spring.new(0, -1, 1) end))
local cleanup
local maid = { Add = function(_, callback) cleanup = callback end }
assert(TweenHelper.play("instance", "info", {alpha = 1}, maid) == tween and played == 1)
cleanup(); assert(cancelled == 1)
Services.reset()
print("timer, spring and tween helper runtime passed")
return true
