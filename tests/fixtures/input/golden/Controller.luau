--!strict
local Input = require(script.Parent.Mint.Input); local __mint_Object = require(game:GetService("ReplicatedStorage").SharedContent.Mint.Object); local __mint_Maid = require(game:GetService("ReplicatedStorage").SharedContent.Mint.Maid); local Controller = {} :: any; Controller.__index = Controller; Controller.__mint = true; Controller.Destroy = __mint_Object.Destroy; Controller.HasTag = __mint_Object.HasTag;



function Controller.__on_Input_Jump_0(self: ControllerInternal, pressed: boolean)
    if pressed then
        self.Presses += 1
    else
        self.Releases += 1
    end
end
function Controller.Configure(self: ControllerInternal)
    local inputs: {EnumItem} = { Enum.KeyCode.Space, Enum.UserInputType.MouseButton1, Enum.KeyCode.ButtonA }
    Input.bind("Jump", inputs, true)
end
function Controller.Reconfigure(self: ControllerInternal)
    Input.rebind("Jump", { Enum.KeyCode.W })
end
-- [mint] generated
export type Controller = { Presses: number, Releases: number, Destroy: (self: Controller) -> (), HasTag: (self: Controller, tag: string) -> boolean, Configure: (self: Controller) -> (), Reconfigure: (self: Controller) -> () }
type ControllerInternal = Controller & { maid: __mint_Maid.Maid }
function Controller.new(): Controller
    local self = (setmetatable({ Presses = 0, Releases = 0 } :: any, Controller) :: any) :: ControllerInternal
    self.maid = __mint_Maid.new() :: any
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((Input.Jump :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Controller.__on_Input_Jump_0(self, ...) end)
    end)
    return self
end
function Controller.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Controller or (type(mt) == "table" and mt.__parent == Controller)
end
function Controller.cast(obj: any): Controller?
    if Controller.is(obj) then return obj :: Controller end
    return nil
end
type ControllerClass = { new: () -> Controller, is: (obj: any) -> boolean, cast: (obj: any) -> Controller?, Destroy: (self: Controller) -> (), HasTag: (self: Controller, tag: string) -> boolean, Configure: (self: Controller) -> (), Reconfigure: (self: Controller) -> () }
return Controller :: ControllerClass
