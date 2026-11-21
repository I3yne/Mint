local fs = require("@lune/fs")
local warnings = {}
local chunk = assert(loadstring(fs.readFile("runtime/Binding.luau")))
setfenv(chunk, setmetatable({ warn = function(message) table.insert(warnings, message) end }, { __index = getfenv() }))
local Binding = chunk()
local listeners = {}
local function replica(id)
    local handlers = {}
    local object = { Id = id }
    object.Destroyed = { Connect = function(_, fn)
        local active = true
        table.insert(handlers, function() if active then fn(object) end end)
        return { Disconnect = function() active = false end }
    end }
    function object.remove() for _, handler in handlers do handler() end end
    return object
end
local existing = replica(1)
local facade = { onEach = function(fn)
    fn(existing)
    table.insert(listeners, fn)
    return { Disconnect = function() end }
end }
local made, destroyed = {}, {}
local View = { new = function(target)
    if target.Id == 3 then error("bad constructor") end
    table.insert(made, target.Id)
    return { Destroy = function() table.insert(destroyed, target.Id) end }
end }
Binding.register(View, facade)
Binding.register(View, facade)
assert(#made == 0)
Binding.start(); Binding.start()
assert(#made == 1 and made[1] == 1 and #listeners == 1)
local second = replica(2)
listeners[1](second); listeners[1](second)
assert(#made == 2 and #Binding.liveViews() == 2)
assert(#Binding.leakReport() == 2)
listeners[1](replica(3))
assert(#warnings == 1 and #Binding.liveViews() == 2)
second.remove(); second.remove(); existing.remove()
assert(#destroyed == 2 and #Binding.liveViews() == 0)
local more = replica(4)
listeners[1](more)
assert(#made == 3 and #Binding.liveViews() == 1)
-- Removal while a constructor is running must still dispose the eventual view.
local during = replica(5)
local raceFacade = { onEach = function(fn) fn(during); return { Disconnect = function() end } end }
local raceView = { new = function(target)
    target.remove()
    return { Destroy = function() table.insert(destroyed, target.Id) end }
end }
Binding.register(raceView, raceFacade)
assert(destroyed[#destroyed] == 5 and #Binding.liveViews() == 1)
print("binding runtime lifecycle passed")
