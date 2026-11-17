local fs = require("@lune/fs")
local process = require("@lune/process")
local root = assert(process.env.MINT_INTERFACE_FIXTURES)
local Signal = { new = function() return { Destroy = function() end } end }
local function load(source, imports)
    local chunk = assert(loadstring(source))
    setfenv(chunk, setmetatable({ script = { Parent = { Signal = "Signal" } }, task = { spawn = function(fn) fn() end }, require = function(name) return assert(imports[name], name) end }, { __index = getfenv() }))
    return chunk()
end
local Mint = load(fs.readFile("runtime/Mint.luau"), { Signal = Signal })
local Object = load(fs.readFile("runtime/Object.luau"), {})
for _, mode in { "Debug", "Release" } do
    local dir = root .. "/" .. mode .. "/"
    local interface = load(fs.readFile(dir .. "Damageable.luau"), { ["./Mint/Signal"] = Signal })
    local heroSource = fs.readFile(dir .. "Hero.luau")
    if process.env.R4_INTERFACE_MARKER_CONTROL == "1" then
        local n; heroSource, n = string.gsub(heroSource, '%["Damageable"%] = true', '["Damageable"] = false'); assert(n == 1)
    end
    local hero = load(heroSource, { ["./Damageable"] = interface, ["./Mint/Object"] = Object, ["./Mint/Mint"] = Mint, ["./Mint/Signal"] = Signal })
    local knight = load(fs.readFile(dir .. "Knight.luau"), { ["./Hero"] = hero, ["./Mint/Object"] = Object, ["./Mint/Mint"] = Mint })
    local instance = hero.new(); local child = knight.new()
    assert(interface.is(instance) and interface.is(child), "interface recognizes host and inherited host")
    assert(interface.cast(instance) == instance and interface.cast({}) == nil and not interface.is(nil))
    local living = load(fs.readFile(dir .. "Living.luau"), {})
    local layer = load(fs.readFile(dir .. "Layer.luau"), { ["./Living"] = living })
    local composedSource = fs.readFile(dir .. "Composite.luau")
    if process.env.R4_COMPONENT_INTERFACE_CONTROL == "1" then
        local n; composedSource, n = string.gsub(composedSource, '%["Damageable"%] = true', '["Damageable"] = false'); assert(n == 1)
    end
    local composite = load(composedSource, { ["./Layer"] = layer, ["./Damageable"] = interface, ["./Mint/Object"] = Object, ["./Mint/Mint"] = Mint, ["./Mint/Signal"] = Signal })
    local elite = load(fs.readFile(dir .. "Elite.luau"), { ["./Composite"] = composite, ["./Mint/Object"] = Object, ["./Mint/Mint"] = Mint })
    local composed, descendant = composite.new(), elite.new()
    assert(interface.is(composed) and interface.is(descendant), "component interface recognizes host and descendant")
    assert(interface.cast(descendant) == descendant)
    composed:Destroy(); descendant:Destroy()
    instance:Destroy(); child:Destroy()
end
print("generated interface host is/cast passed")
