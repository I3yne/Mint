--!strict
local Spring = require(script.Parent.Mint.Spring); local Timer = require(script.Parent.Mint.Timer); local TweenHelper = require(script.Parent.Mint.TweenHelper); local __mint_Object = require(script.Parent.Mint.Object); local Helpers = {} :: any; Helpers.__index = Helpers; Helpers.__mint = true; Helpers.Destroy = __mint_Object.Destroy; Helpers.HasTag = __mint_Object.HasTag;
function Helpers.Schedule(self: HelpersInternal, callback: () -> ()): Timer.Handle
    return Timer.after(0.5, callback)
end
function Helpers.MakeSpring(self: HelpersInternal): Spring.Spring<number>
    return Spring.critical(0, 100)
end
function Helpers.TweenPart(self: HelpersInternal, part: Instance, info: TweenInfo): Tween
    return TweenHelper.play(part, info, { Transparency = 1 })
end
-- [mint] generated
export type Helpers = { Destroy: (self: Helpers) -> (), HasTag: (self: Helpers, tag: string) -> boolean, Schedule: (self: Helpers, callback: () -> ()) -> Timer.Handle, MakeSpring: (self: Helpers) -> Spring.Spring<number>, TweenPart: (self: Helpers, part: Instance, info: TweenInfo) -> Tween }
type HelpersInternal = Helpers & {  }
function Helpers.new(): Helpers
    local self = (setmetatable({  } :: any, Helpers) :: any) :: HelpersInternal
    return self
end
function Helpers.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Helpers or (type(mt) == "table" and mt.__parent == Helpers)
end
function Helpers.cast(obj: any): Helpers?
    if Helpers.is(obj) then return obj :: Helpers end
    return nil
end
type HelpersClass = { new: () -> Helpers, is: (obj: any) -> boolean, cast: (obj: any) -> Helpers?, Destroy: (self: Helpers) -> (), HasTag: (self: Helpers, tag: string) -> boolean, Schedule: (self: Helpers, callback: () -> ()) -> Timer.Handle, MakeSpring: (self: Helpers) -> Spring.Spring<number>, TweenPart: (self: Helpers, part: Instance, info: TweenInfo) -> Tween }
return Helpers :: HelpersClass
