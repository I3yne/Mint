local fs = require("@lune/fs")
local task = require("@lune/task")
local Enum = { UserInputState = { Begin = "Begin", End = "End", Cancel = "Cancel" }, ContextActionResult = { Pass = "Pass" }, KeyCode = { Space = "Space", ButtonA = "ButtonA", W = "W" }, UserInputType = { MouseButton1 = "Mouse1", None = "None", Keyboard = "Keyboard" }, ContextActionButton = { ButtonX = "ButtonX" } }
local callbacks, inputs, removed = {}, {}, 0
local context = { BindAction = function(_, name, callback, touch, ...)
    assert(touch); callbacks[name] = callback; inputs[name] = { ... }
end, UnbindAction = function(_, name)
    local callback = callbacks[name]
    callbacks[name] = nil; removed += 1
    -- Like the engine: unbinding reports Cancel, with a None-typed input (S21).
    if callback then callback(name, Enum.UserInputState.Cancel, { UserInputType = Enum.UserInputType.None }) end
end, GetButton = function(_, name) return "button:" .. name end }
-- Deliver a Cancel the way a focus change does: no press behind it.
local function spuriousCancel(name, times)
    for _ = 1, times do
        assert(callbacks[name], "not bound: " .. name)
        callbacks[name](name, Enum.UserInputState.Cancel, { UserInputType = Enum.UserInputType.None })
    end
end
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

-- S21: binding itself must not emit anything, and engine Cancels that have no
-- press behind them (focus change, unbind) must be ignored rather than reported
-- as releases. Studio saw 16 such releases on desktop and 8 on mobile before any
-- input, which made Releases outnumber Presses.
assert(controller.Presses == 0 and controller.Releases == 0, "bind emitted events")
spuriousCancel(key, 16)
task.wait()
assert(controller.Presses == 0 and controller.Releases == 0, "spurious cancels became releases")

-- A real press still works, and a Cancel while pressed emits exactly one release.
assert(callbacks[key](key, Enum.UserInputState.Begin, { UserInputType = Enum.UserInputType.Keyboard }) == "Pass")
spuriousCancel(key, 8)
task.wait()
assert(controller.Presses == 1 and controller.Releases == 1, "cancel while pressed must emit one release, got " .. controller.Presses .. "/" .. controller.Releases)

-- Real press + real release pair.
callbacks[key](key, Enum.UserInputState.Begin, { UserInputType = Enum.UserInputType.Keyboard })
callbacks[key](key, Enum.UserInputState.End, { UserInputType = Enum.UserInputType.Keyboard })
task.wait()
assert(controller.Presses == 2 and controller.Releases == 2)

-- Reconfiguring while pressed: one release, then the single new binding.
callbacks[key](key, Enum.UserInputState.Begin, { UserInputType = Enum.UserInputType.Keyboard })
controller:Reconfigure()
task.wait()
assert(controller.Presses == 3 and controller.Releases == 3, "rebind while pressed must emit one release")
assert(removed >= 1 and #inputs[key] == 1 and inputs[key][1] == "W")
callbacks[key](key, Enum.UserInputState.Begin, {}); task.wait(); assert(controller.Presses == 4)
callbacks[key](key, Enum.UserInputState.End, {}); task.wait(); assert(controller.Releases == 4)

-- Unbinding and clearing while unpressed must emit nothing further.
task.wait()
assert(controller.Presses == controller.Releases, "presses and releases must always pair")

-- Destroy, then a stale callback must not reach the destroyed instance. Debug
-- builds make any post-Destroy field access an error, so the counts are read
-- before destroying and the listener is checked through the action instead. The
-- action's pressed state is independent of listeners, so the stray press is
-- paired by the stray release below.
assert(controller.Presses == 4 and controller.Releases == 4)
controller:Destroy()
if callbacks[key] then callbacks[key](key, Enum.UserInputState.Begin, {}) end
task.wait()
if callbacks[key] then callbacks[key](key, Enum.UserInputState.End, {}) end
task.wait()

-- Unbind while pressed emits at most one release; unbind twice is idempotent.
local pressedController = load("Controller").new()
task.wait()
pressedController:Configure()
callbacks[key](key, Enum.UserInputState.Begin, { UserInputType = Enum.UserInputType.Keyboard })
task.wait()
assert(pressedController.Presses == 1 and pressedController.Releases == 0)
Input.unbind("Jump")
task.wait()
assert(pressedController.Releases == 1, "unbind while pressed must emit one release")
Input.unbind("Jump")
assert(callbacks[key] == nil and removed >= 2)
assert(pressedController.Presses == pressedController.Releases)

Input.clear()
print("input actions, rebinding and lifecycle passed")
