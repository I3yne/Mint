--!strict
export type Hit = {
    name: string,
    dmg: number,
    note: string?,
}
-- [mint] generated
local Hit = {}
function Hit.new(name: string, dmg: (number)?, note: (string?)?): Hit
    if dmg == nil then dmg = 5 end
    if note == nil then note = nil end
    return { name = name, dmg = dmg :: number, note = note :: string? }
end
function Hit.clone(value: Hit): Hit
    return table.clone(value)
end
return Hit
