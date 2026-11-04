local fs = require("@lune/fs")
local task = require("@lune/task")
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local path = if name == "ReactiveRunner" or name == "State" then "out/shared/" .. name .. ".luau" else "out/shared/Mint/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    setfenv(chunk, setmetatable({ task = task, script = { GetAttribute = function() return false end }, require = function(path)
        local name = string.match(path, "Mint/(.+)$") or string.match(path, "^%./(.+)$")
        assert(name, path)
        return load(name)
    end }, { __index = getfenv() }))
    local result = chunk(); loaded[name] = result; return result
end
local State, Class = load("State"), load("ReactiveRunner")
local obj = Class.new()
local count = 0
obj.StateChanged:Connect(function(new, old)
    assert(new == "Run" and old == "Idle")
    count += 1
end)
obj:Change(State.Run); obj:Change(State.Run)
task.wait()
assert(count == 1 and obj.state == "Run")
obj:Destroy()
print("reactive enum field passed")
