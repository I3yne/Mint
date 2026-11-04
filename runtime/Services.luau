--!strict
-- Service access is centralized so non-Roblox tests can provide mocks.
local overrides: { [string]: any } = {}
local Services = {}

function Services.get(name: string): any
    local override = overrides[name]
    if override ~= nil then return override end
    return game:GetService(name)
end

function Services.set(name: string, value: any)
    overrides[name] = value
end

function Services.reset()
    table.clear(overrides)
end

return Services
