--!strict
-- Client action maps; one ContextActionService binding per action, not per listener.
--
-- ContextActionService calls a bound handler for reasons other than the player
-- actually pressing or releasing a key: it reports Cancel when it unbinds an
-- action, when the window loses focus, or with an input of
-- Enum.UserInputType.None. Treating every Cancel as a release produced a burst
-- of `pressed == false` events with no matching press (S21: 16 on desktop and
-- gamepad, 8 on mobile before the player had touched anything).
--
-- The action therefore tracks whether it is currently pressed and only emits a
-- release for a press it has actually seen. Every emitted release is paired with
-- exactly one earlier press; a Cancel on an unpressed action emits nothing.
local Services = __MINT_REQUIRE_Services__
local Signal = __MINT_REQUIRE_Signal__
local Input: any = {}
type Action = {
    signal: any,
    inputs: { any },
    bound: boolean,
    touchButton: boolean,
    -- True between an observed Begin and the release that clears it.
    pressed: boolean,
    -- The input object of the press that is currently held, reported back on release.
    pressInput: any,
    -- Incremented by every bind/rebind. unbind and clear capture it before they
    -- fire a release, so a listener that re-binds from inside that release is
    -- detected (the table identity alone cannot tell, because bind reuses it).
    version: number,
}
local actions: { [string]: Action } = {}
local function getAction(name: string): Action
    assert(type(name) == "string" and name ~= "", "action name must be non-empty")
    local action = actions[name]
    if not action then
        action = {
            signal = Signal.new(),
            inputs = {},
            bound = false,
            touchButton = false,
            pressed = false,
            pressInput = nil,
            version = 0,
        }
        actions[name] = action
    end
    return action
end
local function actionKey(name: string): string
    return "__mint_input_" .. name
end

-- Debug builds call Input.setTrace(true) from the generated class epilogue that
-- imports Input; release builds never do, so the trace costs one boolean check.
local traceEnabled = false
function Input.setTrace(enabled: boolean)
    traceEnabled = enabled
end
local function describe(state: any, input: any): string
    local inputType = if input ~= nil and input.UserInputType ~= nil then tostring(input.UserInputType) else "nil"
    return "state=" .. tostring(state) .. "  type=" .. inputType
end
local function trace(message: string)
    if traceEnabled then print("[mint input] " .. message) end
end

-- Emit a release only for a press that is actually held. Returns true if this
-- call ended a press.
local function release(action: Action, input: any): boolean
    if not action.pressed then return false end
    action.pressed = false
    -- A Cancel carries either no input or one typed Enum.UserInputType.None.
    -- Neither describes the press being released, so report the press input
    -- instead; consumers then never see a bare/None release after a real press.
    local reported = input
    if reported == nil or reported.UserInputType == Enum.UserInputType.None then
        reported = action.pressInput
    end
    action.pressInput = nil
    action.signal:Fire(false, reported)
    return true
end

function Input.bind(name: string, inputs: { any }, touchButton: boolean?): any
    assert(rawget(Input, name) == nil, "action name conflicts with Input API")
    assert(#inputs > 0, "an action needs at least one input")
    local action = getAction(name)
    local context = Services.get("ContextActionService")
    if action.bound then
        -- Rebinding while the action is held: one release, then the old binding goes.
        if traceEnabled then trace("rebind  action=" .. name .. "  pressed=" .. tostring(action.pressed)) end
        if release(action, nil) and traceEnabled then trace("release action=" .. name .. "  reason=rebind") end
        context:UnbindAction(actionKey(name))
    end
    action.inputs = table.clone(inputs)
    if touchButton ~= nil then action.touchButton = touchButton end
    action.bound = true
    action.version += 1
    context:BindAction(actionKey(name), function(_binding: string, state: any, input: any): any
        if traceEnabled then
            trace("handler action=" .. name .. "  pressed=" .. tostring(action.pressed) .. "  " .. describe(state, input))
        end
        if state == Enum.UserInputState.Begin then
            if action.pressed then
                -- Already held (a second bound key went down): report the release
                -- of the first before this press so the pairs stay balanced.
                if traceEnabled then trace("release action=" .. name .. "  reason=rebegin") end
                release(action, action.pressInput)
            end
            action.pressed = true
            action.pressInput = input
            action.signal:Fire(true, input)
        else
            -- End and Cancel both release. Cancel on an unpressed action is the
            -- spurious case (unbind, focus change, UserInputType.None) and emits
            -- nothing at all.
            local ended = release(action, input)
            if traceEnabled and not ended then
                trace("ignore  action=" .. name .. "  reason=not-pressed")
            end
        end
        return Enum.ContextActionResult.Pass
    end, action.touchButton, table.unpack(action.inputs))
    return action.signal
end

function Input.rebind(name: string, inputs: { any }, touchButton: boolean?): any
    return Input.bind(name, inputs, touchButton)
end

function Input.unbind(name: string)
    local action = actions[name]
    if not action or not action.bound then return end
    -- Clear the flag before firing anything: a listener that re-enters unbind
    -- from inside the release below must find the action already unbound.
    action.bound = false
    local version = action.version
    if action.pressed then
        if traceEnabled then trace("release action=" .. name .. "  reason=unbind") end
        release(action, nil)
    end
    -- A listener may have re-bound the action from inside that release. The new
    -- binding then owns the ContextActionService entry, so leave it alone.
    if action.version ~= version then return end
    Services.get("ContextActionService"):UnbindAction(actionKey(name))
    table.clear(action.inputs)
end

function Input.getBindings(name: string): { any }
    return table.clone(getAction(name).inputs)
end

function Input.touchButton(name: string): any
    return Services.get("ContextActionService"):GetButton(actionKey(name))
end

function Input.keyLabel(key: any): string
    return Services.get("UserInputService"):GetStringForKeyCode(key)
end

function Input.clear()
    -- Releasing fires a signal, and a listener may therefore call back into
    -- Input (including clear). Iterate a snapshot and remove each action before
    -- anything is fired, so no traversal runs over a table being mutated.
    local names: { string } = {}
    for name in actions do table.insert(names, name) end
    for _, name in names do
        local action = actions[name]
        if action then
            actions[name] = nil
            action.bound = false
            local version = action.version
            if action.pressed then
                if traceEnabled then trace("release action=" .. name .. "  reason=clear") end
                release(action, nil)
            end
            -- A listener may have re-bound the action from inside the release
            -- above; that new binding owns the ContextActionService entry and
            -- a fresh signal, so clear() must leave both alone.
            if action.version == version then
                Services.get("ContextActionService"):UnbindAction(actionKey(name))
                action.signal:Destroy()
            end
        end
    end
end

setmetatable(Input, {
    __index = function(_self: any, key: string): any
        return getAction(key).signal
    end,
})
return Input :: any
