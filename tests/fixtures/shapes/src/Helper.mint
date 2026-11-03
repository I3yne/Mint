--!strict
className Helper
local SCALE = 3
local function double(value: number): number
    return value * 2
end
var x: number = double(SCALE)
func Get(): number
    return x
end
