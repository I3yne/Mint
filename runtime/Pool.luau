--!strict
-- Class-private free list. Instances are initialized only when acquired.
export type Pool = { Take: (self: Pool) -> any, Put: (self: Pool, value: any) -> () }
local Pool = {}
function Pool.new(prewarm: number): Pool
    local available: {any} = table.create(prewarm)
    for _ = 1, prewarm do table.insert(available, {}) end
    local function take(_self: any): any
        local value = table.remove(available) or {}
        local previous: number = (rawget(value, "__mintGeneration") :: any) or 0
        local generation = previous + 1
        table.clear(value)
        rawset(value, "__mintGeneration", generation)
        return value
    end
    local function put(_self: any, value: any)
        local generation = rawget(value, "__mintGeneration")
        table.clear(value)
        rawset(value, "__mintGeneration", generation)
        rawset(value, "__destroyed", true)
        table.insert(available, value)
    end
    return { Take = take, Put = put }
end
return Pool
