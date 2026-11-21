--!strict
local __mint_Signal = require("./Mint/Signal")
export type Damageable = { Hit: (self: Damageable, number) -> boolean, Died: __mint_Signal.Signal<string> }
local Damageable = {}
function Damageable.is(value: any): boolean
    if type(value) ~= "table" then return false end
    local class = getmetatable(value)
    return type(class) == "table" and ((rawget(class, "__implements") :: any) or {})["Damageable"] == true
end
function Damageable.cast(value: any): Damageable?
    return if Damageable.is(value) then value :: Damageable else nil
end
return Damageable
