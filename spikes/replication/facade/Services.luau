--!strict
local overrides: { [string]: any } = {}
local Services = {}
function Services.get(name: string): any
    return overrides[name] or (game :: any):GetService(name)
end
function Services.set(name: string, value: any)
    overrides[name] = value
end
return Services
