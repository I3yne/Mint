local fs = require("@lune/fs")
local process = require("@lune/process")
local root = assert(process.env.MINT_OWNED_FIXTURES)
local trace = {}
local Signal = { new = function() return { Destroy = function() table.insert(trace, "signal cleanup") end } end }
local Maid = { new = function() return {
    Connect = function() end,
    Clean = function() table.insert(trace, "maid cleanup") end,
} end }
local function load(source, imports)
    local chunk = assert(loadstring(source))
    setfenv(chunk, setmetatable({ script = { Parent = { Signal = "Signal" } }, task = { spawn = function(fn) fn() end },
        print = function(value) table.insert(trace, value) end,
        require = function(name) return assert(imports[name], name) end,
    }, { __index = getfenv() }))
    return chunk()
end
local objectSource = fs.readFile("runtime/Object.luau")
if process.env.R4_OWNED_CONTROL == "1" then
    local n; objectSource, n = string.gsub(objectSource, "value:Destroy%(%)", "print('owned skipped')"); assert(n == 1)
end
local Object = load(objectSource, {})
local Mint = load(fs.readFile("runtime/Mint.luau"), { Signal = Signal })
local Pool = load(fs.readFile("runtime/Pool.luau"), {})
for _, mode in { "Debug", "Release" } do
    table.clear(trace)
    local dir = root .. "/" .. mode .. "/"
    local Inventory = load(fs.readFile(dir .. "Inventory.luau"), { ["./Mint/Object"] = Object })
    local Hero = load(fs.readFile(dir .. "Hero.luau"), { ["./Inventory"] = Inventory, ["./Mint/Object"] = Object, ["./Mint/Signal"] = Signal, ["./Mint/Maid"] = Maid })
    local Knight = load(fs.readFile(dir .. "Knight.luau"), { ["./Inventory"] = Inventory, ["./Hero"] = Hero, ["./Mint/Object"] = Object, ["./Mint/Maid"] = Maid })
    local hero, other = Hero.new(), Hero.new()
    assert(hero.inventory ~= other.inventory, "each host owns a fresh object")
    assert(hero:Add("potion", 7) == 7 and hero:Add("default") == 2, "delegate forwards arguments and defaults")
    hero:Destroy()
    assert(table.concat(trace, ",") == "host destroy,owned destroy,signal cleanup,maid cleanup", "owned destroy ordering: " .. table.concat(trace, ","))
    table.clear(trace)
    local knight = Knight.new()
    assert(knight:Add("item", 5) == 5 and knight.inventory ~= knight.extra)
    knight:Destroy()
    assert(table.concat(trace, ",") == "child destroy,host destroy,owned destroy,owned destroy,signal cleanup,maid cleanup", "inherited owned destroy ordering: " .. table.concat(trace, ","))
    table.clear(trace)
    local marker = load(fs.readFile(dir .. "Marker.luau"), {})
    local pooled = load(fs.readFile(dir .. "Pooled.luau"), { ["./Inventory"] = Inventory, ["./Marker"] = marker, ["./Mint/Object"] = Object, ["./Mint/Mint"] = Mint, ["./Mint/Pool"] = Pool })
    local first = pooled.new()
    local owned = first.inventory
    assert(first:Add("item") == 2)
    first:Destroy()
    assert(table.concat(trace, ",") == "pooled destroy,component destroy,owned destroy", "pooled owned cleanup order: " .. table.concat(trace, ","))
    table.clear(trace)
    local second = pooled.new()
    assert(second == first and second.inventory ~= owned, "pool reuse creates a fresh owned object")
    second:Destroy()
    assert(table.concat(trace, ",") == "pooled destroy,component destroy,owned destroy")
    other:Destroy()
end
print("generated owned fields and delegates passed")
