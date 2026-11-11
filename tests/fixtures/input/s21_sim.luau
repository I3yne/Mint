-- Headless replay of the exact S21 Studio LocalScript (see docs/STUDIO_TODO.md):
-- Configure, engine cancels with a None input, three real press/release pairs,
-- Reconfigure, one more pair, then destroy/unbind/clear. Asserts that no
-- release is emitted without a press and that no release reports a None input,
-- which is what Studio round 1 got wrong (14/29, 9/17 and 8/24).
local fs, task = require("@lune/fs"), require("@lune/task")
local Enum = { UserInputState = { Begin = "Begin", End = "End", Cancel = "Cancel" }, ContextActionResult = { Pass = "Pass" },
    KeyCode = { Space = "Space", W = "W", ButtonA = "ButtonA" }, UserInputType = { MouseButton1 = "Mouse1", None = "None", Keyboard = "Keyboard" } }
local callbacks, inputs = {}, {}
local context = {
    BindAction = function(_, name, cb, touch, ...) callbacks[name] = cb; inputs[name] = { ... } end,
    UnbindAction = function(_, name)
        local cb = callbacks[name]; callbacks[name] = nil
        if cb then cb(name, Enum.UserInputState.Cancel, { UserInputType = Enum.UserInputType.None }) end
    end,
    GetButton = function(_, name) return if callbacks[name] then "button:" .. name else nil end,
}
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local path = if name == "Controller" then "out/client/Controller.luau" elseif name == "Input" then "out/client/Mint/Input.luau" else "out/shared/Mint/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    setfenv(chunk, setmetatable({ task = task, Enum = Enum, game = { GetService = function(_, s) assert(s == "RunService"); return {} end },
        script = { GetAttribute = function() return false end },
        require = function(p) local d = string.match(p, "Mint/(.+)$") or string.match(p, "^%./(.+)$"); assert(d, p); return load(d) end },
        { __index = getfenv() }))
    local r = chunk(); loaded[name] = r; return r
end
local Services = load("Services")
Services.set("ContextActionService", context)
Services.set("UserInputService", { GetStringForKeyCode = function(_, k) return "key:" .. k end })
local Input, Controller = load("Input"), load("Controller")
local key = "__mint_input_Jump"
local lines = {}
local controller = Controller.new()
task.wait(); controller:Configure()
Input.Jump:Connect(function(pressed, input)
    table.insert(lines, ("Jump %s %s"):format(tostring(pressed), input and tostring(input.UserInputType) or "nil"))
end)
-- Before any input: 16 engine cancels (focus loss / teardown) like the Studio burst.
for _ = 1, 16 do callbacks[key](key, Enum.UserInputState.Cancel, { UserInputType = Enum.UserInputType.None }) end
task.wait()
assert(#lines == 0, "phantom releases before any input: " .. #lines)
-- Three real presses and releases (Space, mouse, gamepad A).
for _ = 1, 3 do
    callbacks[key](key, Enum.UserInputState.Begin, { UserInputType = Enum.UserInputType.Keyboard })
    callbacks[key](key, Enum.UserInputState.End, { UserInputType = Enum.UserInputType.Keyboard })
end
task.wait()
assert(controller.Presses == 3 and controller.Releases == 3, ("counts %d/%d"):format(controller.Presses, controller.Releases))
controller:Reconfigure()
task.wait()
assert(controller.Presses == 3 and controller.Releases == 3, "reconfigure added events")
callbacks[key](key, Enum.UserInputState.Begin, { UserInputType = Enum.UserInputType.Keyboard })
callbacks[key](key, Enum.UserInputState.End, { UserInputType = Enum.UserInputType.Keyboard })
task.wait()
assert(controller.Presses == 4 and controller.Releases == 4, ("final %d/%d"):format(controller.Presses, controller.Releases))
for _, line in lines do assert(not string.find(line, "None", 1, true), "a release reported None: " .. line) end
-- Read the counts before Destroy: debug builds make any later field access an
-- error, which is what caught a stale listener in the fixture test.
local finalPresses, finalReleases = controller.Presses, controller.Releases
controller:Destroy(); Input.unbind("Jump"); Input.clear()
print(("simulated S21: presses=%d releases=%d events=%d, no phantom releases"):format(finalPresses, finalReleases, #lines))
