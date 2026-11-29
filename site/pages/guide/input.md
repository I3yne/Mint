# Input

## The problem

Input code tends to become one long function that compares key codes. Changing a key, or adding a gamepad button, means finding every comparison.

## The smallest solution

Name the action once; handle the action, not the key. Needs `plugins = input` in `mint.config`, and works on the client only.

```mint check id=controls plugins=input
--!strict
@client
className Controls

var Jumps: number = 0

func _init()
    Input.bind("Jump", { Enum.KeyCode.Space, Enum.KeyCode.ButtonA })
    Input.bind("Fire", { Enum.UserInputType.MouseButton1 }, true)
end

on Input.Jump(pressed: boolean)
    if pressed then
        Jumps += 1
    end
end

on Input.Fire(pressed: boolean)
    print("fire", pressed)
end
```

- `Input.bind(action, inputs)` gives an action its keys, mouse buttons or gamepad buttons. With `true` as the third argument, the engine also shows a touch button for the action on touch devices.
- `on Input.<Action>(pressed)` runs with `true` once per press and with `false` once when that press ends. Binding by itself fires nothing.
- `Input.rebind(action, inputs)` replaces the inputs, `Input.unbind(action)` removes the action. If the action is held at that moment, one release is fired first, so presses and releases always come in pairs.

The [Input reference](../reference/runtime/input) has the other functions.

## What it compiles to

```luau generated=controls
--!strict
local Input = require(script.Parent.Mint.Input); local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Maid = require(game:GetService("ReplicatedStorage").MintShared.Mint.Maid); local Controls = {} :: any; Controls.__index = Controls; Controls.__mint = true; Controls.Destroy = __mint_Object.Destroy; Controls.HasTag = __mint_Object.HasTag;




function Controls._init(self: ControlsInternal)
    Input.bind("Jump", { Enum.KeyCode.Space, Enum.KeyCode.ButtonA })
    Input.bind("Fire", { Enum.UserInputType.MouseButton1 }, true)
end

function Controls.__on_Input_Jump_0(self: ControlsInternal, pressed: boolean)
    if pressed then
        self.Jumps += 1
    end
end

function Controls.__on_Input_Fire_1(self: ControlsInternal, pressed: boolean)
    print("fire", pressed)
end
-- [mint] generated
export type Controls = { Jumps: number, Destroy: (self: Controls) -> (), HasTag: (self: Controls, tag: string) -> boolean, _init: (self: Controls) -> () }
type ControlsInternal = Controls & { maid: __mint_Maid.Maid }
function Controls.new(): Controls
    local self = (setmetatable({ Jumps = 0 } :: any, Controls) :: any) :: ControlsInternal
    self.maid = __mint_Maid.new() :: any
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((Input.Jump :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Controls.__on_Input_Jump_0(self, ...) end)
        self.maid:Connect((Input.Fire :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Controls.__on_Input_Fire_1(self, ...) end)
    end)
    return self
end
function Controls.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Controls or (type(mt) == "table" and mt.__parent == Controls)
end
function Controls.cast(obj: any): Controls?
    if Controls.is(obj) then return obj :: Controls end
    return nil
end
type ControlsClass = { new: () -> Controls, is: (obj: any) -> boolean, cast: (obj: any) -> Controls?, Destroy: (self: Controls) -> (), HasTag: (self: Controls, tag: string) -> boolean, _init: (self: Controls) -> () }
return Controls :: ControlsClass
```

## Watch for

- **Bind before you expect events.** An action without bindings never fires; that is not an error.
- **Client only.** A server or shared class cannot handle `on Input.…`:

```mint error=MINT0902 plugins=input
--!strict
@server
className ServerControls

on Input.Jump(pressed: boolean)
    print(pressed)
end
```

- **Action names are strings at `bind` and identifiers at `on`.** A typo in one of them makes an action that never fires. Keep the `bind` calls in one place.
- **A release is only sent for a press that was seen.** You never get `false` without a `true` before it.

## Verified

Covered by the tests of the gate and by a Lune test with a stand-in for the engine's action service. In Roblox Studio the owner ran the plugin on desktop, with a gamepad and in the mobile emulator, and counted presses and releases: they matched everywhere after one bug (releases without a press) was fixed. A real phone has not been tried. See the [verification status](../project/verification#input).
