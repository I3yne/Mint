--!strict
local TableUtil = {}

function TableUtil.clone<T>(source: { [any]: T }): { [any]: T }
    return table.clone(source)
end

function TableUtil.merge<T>(left: { [any]: T }, right: { [any]: T }): { [any]: T }
    local result = table.clone(left)
    for key, value in right do result[key] = value end
    return result
end

function TableUtil.freeze<T>(source: T): T
    return table.freeze(source :: any) :: any
end

function TableUtil.deepFreeze<T>(source: T): T
    local seen: { [any]: boolean } = {}
    local function visit(value: any)
        if type(value) ~= "table" or seen[value] then return end
        seen[value] = true
        for key, child in value do visit(key); visit(child) end
        if not table.isfrozen(value) then table.freeze(value) end
    end
    visit(source)
    return source
end

function TableUtil.deepClone<T>(source: T): T
    local copies: { [any]: any } = {}
    local function copy(value: any): any
        if type(value) ~= "table" then return value end
        if copies[value] then return copies[value] end
        local result = {}
        copies[value] = result
        for key, child in value do result[copy(key)] = copy(child) end
        return result
    end
    return copy(source)
end

return TableUtil
