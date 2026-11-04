--!strict
local Mint = {}

function Mint.class(name: string, parent: any?): any
    local class = { __name = name, __mint = true }
    class.__index = class
    if parent then
        class.__parent = parent
        for key, value in parent.__methods or {} do class[key] = value end
    end
    return class
end

return Mint
