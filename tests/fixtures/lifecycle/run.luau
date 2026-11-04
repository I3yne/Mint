local fs = require("@lune/fs")
local task = require("@lune/task")
local Object = require("./out/shared/Mint/Object")
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local chunk = assert(loadstring(fs.readFile("out/shared/" .. name .. ".luau"), "@" .. name))
    local env = { task = task, require = function(path)
        if path == "./Mint/Object" then return Object end
        if path == "./Base" then return load("Base") end
        error("unexpected dependency " .. path)
    end }
    setfenv(chunk, setmetatable(env, { __index = getfenv() }))
    local result = chunk()
    loaded[name] = result
    return result
end
local Child = load("Child")
local child = Child.new()
task.wait()
assert(table.concat(child.order, ",") == "init,ready", table.concat(child.order, ","))
assert(Object.is(child))
child:Destroy()
assert(table.concat(child.order, ",") == "init,ready,child,parent", table.concat(child.order, ","))
child:Destroy()
assert(#child.order == 4)
print("lifecycle hook runtime passed")
