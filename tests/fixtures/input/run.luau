local fs = require("@lune/fs")
local task = require("@lune/task")
local Enum = { UserInputState = { Begin = "Begin", End = "End", Cancel = "Cancel" }, ContextActionResult = { Pass = "Pass" }, KeyCode = { Space = "Space", ButtonA = "ButtonA", W = "W" }, UserInputType = { MouseButton1 = "Mouse1" } }
local callbacks, inputs, removed = {}, {}, 0
local context = { BindAction = function(_, name, callback, touch, ...)
    assert(touch); callbacks[name] = callback; inputs[name] = { ... }
end, UnbindAction = function(_, name) callbacks[name] = nil; removed += 1 end, GetButton = function(_, name) return "button:" .. name end }
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local path = if name == "Controller" then "out/client/Controller.luau" elseif name == "Input" then "out/client/Mint/Input.luau" else "out/shared/Mint/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    setfenv(chunk, setmetatable({ task = task, Enum = Enum, game = { GetService = function(_, service) assert(service == "RunService"); return {} end }, script = { GetAttribute = function() return false end }, require = function(path)
        local dependency = string.match(path, "Mint/(.+)$") or string.match(path, "^%./(.+)$")
        assert(dependency, path); return load(dependency)
    end }, { __index = getfenv() }))
    local result = chunk(); loaded[name] = result; return result
end
local Services = load("Services")
Services.set("ContextActionService", context)
Services.set("UserInputService", { GetStringForKeyCode = function(_, key) return "key:" .. key end })
local Input = load("Input")
local controller = load("Controller").new()
task.wait()
controller:Configure()
local key = "__mint_input_Jump"
assert(#inputs[key] == 3 and Input.keyLabel("Space") == "key:Space" and Input.touchButton("Jump") == "button:" .. key)
local bindings = Input.getBindings("Jump"); table.clear(bindings); assert(#Input.getBindings("Jump") == 3)
assert(callbacks[key](key, "Begin", {}) == "Pass")
callbacks[key](key, "End", {})
task.wait()
assert(controller.Presses == 1 and controller.Releases == 1)
controller:Reconfigure()
assert(removed == 1 and #inputs[key] == 1 and inputs[key][1] == "W")
callbacks[key](key, "Begin", {}); task.wait(); assert(controller.Presses == 2)
controller:Destroy(); callbacks[key](key, "Begin", {}); task.wait()
Input.unbind("Jump"); assert(callbacks[key] == nil and removed == 2)
Input.clear()
print("input actions, rebinding and lifecycle passed")
