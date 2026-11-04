--!strict
-- Client action maps; one ContextActionService binding per action, not per listener.
local Services = __MINT_REQUIRE_Services__
local Signal = __MINT_REQUIRE_Signal__
local Input: any = {}
type Action = { signal: any, inputs: {any}, bound: boolean, touchButton: boolean }
local actions: {[string]: Action} = {}
local function getAction(name: string): Action
    assert(type(name) == "string" and name ~= "", "action name must be non-empty")
    local action = actions[name]
    if not action then
        action = { signal = Signal.new(), inputs = {}, bound = false, touchButton = false }
        actions[name] = action
    end
    return action
end
local function actionKey(name: string): string
    return "__mint_input_" .. name
end
function Input.bind(name: string, inputs: {any}, touchButton: boolean?): any
    assert(rawget(Input, name) == nil, "action name conflicts with Input API")
    assert(#inputs > 0, "an action needs at least one input")
    local action = getAction(name)
    local context = Services.get("ContextActionService")
    if action.bound then context:UnbindAction(actionKey(name)) end
    action.inputs = table.clone(inputs)
    if touchButton ~= nil then action.touchButton = touchButton end
    action.bound = true
    context:BindAction(actionKey(name), function(_action: string, state: any, input: any): any
        if state == Enum.UserInputState.Begin then action.signal:Fire(true, input)
        elseif state == Enum.UserInputState.End or state == Enum.UserInputState.Cancel then action.signal:Fire(false, input) end
        return Enum.ContextActionResult.Pass
    end, action.touchButton, table.unpack(action.inputs))
    return action.signal
end
function Input.rebind(name: string, inputs: {any}, touchButton: boolean?): any
    return Input.bind(name, inputs, touchButton)
end
function Input.unbind(name: string)
    local action = actions[name]
    if not action or not action.bound then return end
    Services.get("ContextActionService"):UnbindAction(actionKey(name))
    action.bound = false
    table.clear(action.inputs)
end
function Input.getBindings(name: string): {any}
    return table.clone(getAction(name).inputs)
end
function Input.touchButton(name: string): any
    return Services.get("ContextActionService"):GetButton(actionKey(name))
end
function Input.keyLabel(key: any): string
    return Services.get("UserInputService"):GetStringForKeyCode(key)
end
function Input.clear()
    for name, action in actions do
        if action.bound then Services.get("ContextActionService"):UnbindAction(actionKey(name)) end
        action.signal:Destroy()
    end
    table.clear(actions)
end
setmetatable(Input, { __index = function(_self: any, key: string): any
    return getAction(key).signal
end })
return Input :: any
