-- S21: ContextActionService Cancel handling must never fake a release.
--
-- Studio reported a burst of `pressed == false` events with no matching press
-- right after Configure. The engine calls a bound handler for reasons other than
-- a real input: Cancel on unbind/rebase, on focus loss, and with an input of
-- Enum.UserInputType.None. Every emitted release must pair with an earlier press.
local fs = require("@lune/fs")
local task = require("@lune/task")

local Enum = {
    UserInputState = { Begin = "Begin", End = "End", Cancel = "Cancel" },
    ContextActionResult = { Pass = "Pass" },
    UserInputType = { None = "None", Keyboard = "Keyboard", MouseButton1 = "MouseButton1" },
    KeyCode = { Space = "Space", W = "W", ButtonA = "ButtonA" },
}

-- A ContextActionService mock that behaves like the engine where it matters:
-- unbinding calls the handler with Cancel, and a Cancel arrives with a
-- UserInputType.None input.
local function newContext()
    local bindings = {}
    local context = {}
    function context.BindAction(_, name, callback, touch, ...)
        bindings[name] = { callback = callback, inputs = { ... }, touch = touch }
    end
    function context.UnbindAction(_, name)
        local binding = bindings[name]
        if not binding then return end
        bindings[name] = nil
        -- The engine reports Cancel on the way out.
        binding.callback(name, Enum.UserInputState.Cancel, { UserInputType = Enum.UserInputType.None })
    end
    function context.GetButton(_, name)
        -- Like the engine: there is only a button when touch was requested.
        local binding = bindings[name]
        return if binding and binding.touch then "button:" .. name else nil
    end
    -- Test helpers: drive a real press/release through the bound handler.
    function context.press(name, inputType)
        assert(bindings[name], "action is not bound: " .. name)
        bindings[name].callback(name, Enum.UserInputState.Begin, { UserInputType = inputType or Enum.UserInputType.Keyboard })
    end
    function context.release(name, inputType)
        assert(bindings[name], "action is not bound: " .. name)
        bindings[name].callback(name, Enum.UserInputState.End, { UserInputType = inputType or Enum.UserInputType.Keyboard })
    end
    -- Focus loss / engine-initiated cancel with no input.
    function context.cancel(name, input)
        assert(bindings[name], "action is not bound: " .. name)
        bindings[name].callback(name, Enum.UserInputState.Cancel, input or { UserInputType = Enum.UserInputType.None })
    end
    function context.bound(name)
        return bindings[name] ~= nil
    end
    return context
end

local Services = require("../../runtime/Services")

-- Minimal Signal with the API the plugin uses. The real module is SignalPlus,
-- which is only vendored into a built project, so a stand-in keeps this test
-- standalone while still exercising real listener dispatch and disconnection.
local function newSignalModule()
    local function new()
        local listeners = {}
        local signal = {}
        function signal.Connect(_, callback)
            local item = { callback = callback, active = true }
            table.insert(listeners, item)
            return {
                Disconnect = function()
                    item.active = false
                end,
            }
        end
        function signal.Fire(_, ...)
            for _, item in listeners do
                if item.active then item.callback(...) end
            end
        end
        function signal.Destroy()
            for _, item in listeners do item.active = false end
            table.clear(listeners)
        end
        return signal
    end
    return { new = new }
end

local function loadInput(print_)
    local chunk = assert(loadstring(fs.readFile("plugins/input/Input.luau"), "@Input"))
    setfenv(chunk, setmetatable({
        __MINT_REQUIRE_Services__ = Services,
        __MINT_REQUIRE_Signal__ = newSignalModule(),
        Enum = Enum,
        print = print_ or function() end,
    }, { __index = getfenv() }))
    return chunk()
end

local function counter()
    local counts = { presses = 0, releases = 0, none = 0 }
    local function connect(signal, label)
        signal:Connect(function(pressed, input)
            if pressed then
                counts.presses += 1
            else
                counts.releases += 1
                if input == nil or input.UserInputType == Enum.UserInputType.None then
                    counts.none += 1
                end
            end
            assert(counts.releases <= counts.presses, label .. ": a release without a press (releases " .. counts.releases .. ", presses " .. counts.presses .. ")")
        end)
    end
    return counts, connect
end

-- 1. Binding must emit nothing at all. This is the Studio burst.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local counts, connect = counter()
    connect(Input.Jump, "bind")
    Input.bind("Jump", { Enum.KeyCode.Space, Enum.UserInputType.MouseButton1 }, true)
    task.wait()
    assert(counts.presses == 0 and counts.releases == 0, "bind emitted events")
    -- And the trace gate exists but is off by default.
    assert(type(Input.setTrace) == "function")
end

-- 2. Cancel on an unpressed action emits nothing (focus loss, engine cancel).
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local counts, connect = counter()
    connect(Input.Jump, "unpressed cancel")
    Input.bind("Jump", { Enum.KeyCode.Space })
    context.cancel("__mint_input_Jump")
    context.cancel("__mint_input_Jump", nil)
    task.wait()
    assert(counts.presses == 0 and counts.releases == 0, "cancel on an unpressed action must emit nothing")
end

-- 3. Cancel while pressed emits exactly one release and clears the state.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local counts, connect = counter()
    connect(Input.Jump, "pressed cancel")
    Input.bind("Jump", { Enum.KeyCode.Space })
    context.press("__mint_input_Jump")
    context.cancel("__mint_input_Jump")
    context.cancel("__mint_input_Jump")
    task.wait()
    assert(counts.presses == 1 and counts.releases == 1, "pressed then cancelled must emit one pair")
    -- A real press still works afterwards.
    context.press("__mint_input_Jump"); context.release("__mint_input_Jump")
    assert(counts.presses == 2 and counts.releases == 2)
end

-- 4. Rebind while pressed emits at most one release, and the new binding works.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local counts, connect = counter()
    connect(Input.Jump, "rebind")
    Input.bind("Jump", { Enum.KeyCode.Space })
    context.press("__mint_input_Jump")
    assert(counts.presses == 1 and counts.releases == 0)
    Input.rebind("Jump", { Enum.KeyCode.W })
    task.wait()
    assert(counts.presses == 1 and counts.releases == 1, "rebind while pressed must emit one release")
    assert(#Input.getBindings("Jump") == 1)
    context.press("__mint_input_Jump"); assert(counts.presses == 2)
    context.release("__mint_input_Jump"); assert(counts.releases == 2)
end

-- 5. Unbind and clear while pressed emit at most one release each, never more.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local counts, connect = counter()
    connect(Input.Jump, "unbind while pressed")
    Input.bind("Jump", { Enum.KeyCode.Space })
    context.press("__mint_input_Jump")
    Input.unbind("Jump")
    Input.unbind("Jump") -- idempotent
    task.wait()
    assert(counts.presses == 1 and counts.releases == 1, "unbind while pressed must emit one release")
    assert(not context.bound("__mint_input_Jump"))

    local context2 = newContext()
    Services.set("ContextActionService", context2)
    local Input2 = loadInput()
    local counts2, connect2 = counter()
    connect2(Input2.Fire, "clear while pressed")
    Input2.bind("Fire", { Enum.KeyCode.Space })
    context2.press("__mint_input_Fire")
    Input2.clear()
    Input2.clear() -- idempotent
    task.wait()
    assert(counts2.presses == 1 and counts2.releases == 1, "clear while pressed must emit one release")
    assert(not context2.bound("__mint_input_Fire"))
end

-- 6. A double release can never produce a second event.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local counts, connect = counter()
    connect(Input.Jump, "double release")
    Input.bind("Jump", { Enum.KeyCode.Space })
    context.press("__mint_input_Jump")
    context.release("__mint_input_Jump")
    context.release("__mint_input_Jump")
    context.cancel("__mint_input_Jump")
    task.wait()
    assert(counts.presses == 1 and counts.releases == 1, "duplicate End/Cancel must not emit extra releases")
end

-- 7. Two keys held at once still pair: a second Begin releases the first press.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local counts, connect = counter()
    connect(Input.Jump, "two keys")
    Input.bind("Jump", { Enum.KeyCode.Space, Enum.UserInputType.MouseButton1 })
    context.press("__mint_input_Jump", Enum.UserInputType.Keyboard)
    context.press("__mint_input_Jump", Enum.UserInputType.MouseButton1)
    context.release("__mint_input_Jump", Enum.UserInputType.MouseButton1)
    context.release("__mint_input_Jump", Enum.UserInputType.MouseButton1)
    task.wait()
    assert(counts.presses == 2 and counts.releases == 2, "two held keys must stay paired")
    assert(counts.none == 0, "no release may report a None input type")
end

-- 8. A release with no input reports the input of the press that it ends, so
--    consumers never see a bare nil after a real press.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local seen = {}
    Input.bind("Jump", { Enum.KeyCode.Space })
    Input.Jump:Connect(function(pressed, input)
        table.insert(seen, { pressed = pressed, inputType = input and input.UserInputType })
    end)
    local held = { UserInputType = Enum.UserInputType.Keyboard }
    context:GetButton("__mint_input_Jump")
    context.press("__mint_input_Jump")
    -- Cancel with no input object at all (the engine's None case).
    context.cancel("__mint_input_Jump", nil)
    task.wait()
    assert(#seen == 2, "expected a press and one release")
    assert(seen[1].pressed == true and seen[2].pressed == false)
    assert(seen[2].inputType == Enum.UserInputType.Keyboard, "release should carry the press input, got " .. tostring(seen[2].inputType))
    assert(held ~= nil)
end

-- 9. Trace is off by default and, when a debug build enables it, names each
--    handler call with its action, state and input type (S21 step 1).
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local captured = {}
    local quiet = loadInput()
    quiet.bind("Jump", { Enum.KeyCode.Space })
    context.press("__mint_input_Jump")
    context.cancel("__mint_input_Jump")
    task.wait()
    assert(#captured == 0, "trace must be off until a debug build enables it")

    local context2 = newContext()
    Services.set("ContextActionService", context2)
    local traced = loadInput(function(message)
        table.insert(captured, message)
    end)
    traced.setTrace(true)
    traced.bind("Jump", { Enum.KeyCode.Space })
    context2.press("__mint_input_Jump")
    context2.cancel("__mint_input_Jump")
    task.wait()
    local joined = table.concat(captured, "\n")
    assert(string.find(joined, "[mint input] handler", 1, true), joined)
    assert(string.find(joined, "action=Jump", 1, true), joined)
    assert(string.find(joined, "state=Begin", 1, true), joined)
    assert(string.find(joined, "state=Cancel", 1, true), joined)
    assert(string.find(joined, "pressed=true", 1, true), joined)
end

-- 10. Cancel with a nil input object on an unpressed action emits nothing, and
--     the trace says why it was ignored (the Studio burst shape).
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local captured = {}
    local Input = loadInput(function(message)
        table.insert(captured, message)
    end)
    Input.setTrace(true)
    local counts, connect = counter()
    connect(Input.Jump, "nil cancel")
    Input.bind("Jump", { Enum.KeyCode.ButtonA })
    for _ = 1, 16 do
        context.cancel("__mint_input_Jump", nil)
    end
    task.wait()
    assert(counts.presses == 0 and counts.releases == 0, "16 nil cancels must emit nothing")
    local joined = table.concat(captured, "\n")
    assert(string.find(joined, "ignore", 1, true), joined)
    assert(string.find(joined, "reason=not-pressed", 1, true), joined)
    -- Exactly the Studio shape: 16 handler calls, zero events.
    local calls = 0
    for _ in string.gmatch(joined, "handler action=Jump", 1) do
        calls += 1
    end
    if calls ~= 16 then
        error("expected 16 traced handler calls, got " .. calls .. " in:\n" .. joined)
    end
end

-- 11. Rebinding without a touchButton argument must preserve the previous one,
--     and rebinding with one must update it (S21 relies on both).
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    Input.bind("Jump", { Enum.KeyCode.Space }, true)
    Input.rebind("Jump", { Enum.KeyCode.W })
    assert(Input.touchButton("Jump") == "button:__mint_input_Jump", "rebind must keep the touch-button setting")
    Input.rebind("Jump", { Enum.KeyCode.W }, false)
    assert(Input.touchButton("Jump") == nil, "an explicit touchButton=false must turn the button off")
    assert(#Input.getBindings("Jump") == 1)
    -- getBindings returns a copy: mutating it must not change the binding.
    local copy = Input.getBindings("Jump")
    table.clear(copy)
    assert(#Input.getBindings("Jump") == 1)
end

-- 12. Re-entrancy: a listener may call back into Input from inside a release,
--     including clear() itself. Nothing may traverse a mutating table.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    local counts, connect = counter()
    connect(Input.Jump, "reentrant clear")
    Input.bind("Jump", { Enum.KeyCode.Space })
    Input.Jump:Connect(function(pressed)
        if not pressed then
            -- Clear from inside the release. With a snapshot this is safe and
            -- the outer clear continues without revisiting Jump.
            Input.clear()
        end
    end)
    context.press("__mint_input_Jump")
    context.cancel("__mint_input_Jump")
    task.wait()
    assert(counts.presses == 1 and counts.releases == 1, "reentrant clear lost or duplicated an event")
end

-- 13. A listener rebinding from inside an unbind's release keeps the new binding.
do
    local context = newContext()
    Services.set("ContextActionService", context)
    local Input = loadInput()
    Input.bind("Jump", { Enum.KeyCode.Space }, true)
    local rebound = false
    Input.Jump:Connect(function(pressed)
        if not pressed and not rebound then
            rebound = true
            Input.bind("Jump", { Enum.KeyCode.W }, true)
        end
    end)
    context.press("__mint_input_Jump")
    Input.unbind("Jump")
    task.wait()
    assert(rebound, "the listener should have rebound")
    assert(#Input.getBindings("Jump") == 1, "a rebind from inside the release must survive unbind")
    assert(Input.getBindings("Jump")[1] == Enum.KeyCode.W)
end

print("input cancel handling passed")
return true
