local fs = require("@lune/fs")
local process = require("@lune/process")
local root = assert(process.env.MINT_BINDING_FIXTURES)
local function load(source, env)
    local chunk = assert(loadstring(source))
    setfenv(chunk, setmetatable(env, { __index = getfenv() }))
    return chunk()
end
local function signal()
    local callbacks = {}
    return {
        Connect = function(_, fn)
            local holder = { fn = fn }; table.insert(callbacks, holder)
            return { Disconnect = function() holder.fn = nil end }
        end,
        Fire = function(_, ...) for _, holder in callbacks do if holder.fn then holder.fn(...) end end end,
        Destroy = function() table.clear(callbacks) end,
    }
end
local Signal = { new = signal }
local Object = load(fs.readFile("runtime/Object.luau"), {})
local Maid = { new = function()
    local connections = {}
    return {
        Connect = function(_, event, fn) local connection = event:Connect(fn); table.insert(connections, connection) end,
        Clean = function() for _, connection in connections do connection:Disconnect() end end,
    }
end }
local function client(mode, early)
    local trace, warnings = {}, {}
    local services = { get = function(name)
        if name == "RunService" then return { IsServer = function() return false end } end
        return {}
    end }
    local runtimeSource = fs.readFile("runtime/Replication.luau")
    if process.env.MINT_BINDING_CONTROL == "debug-changed" then
        local count
        runtimeSource, count = string.gsub(runtimeSource, "local fieldSignal = replica%[name%]", "local fieldSignal = rawget(replica, name)")
        assert(count == 1)
    end
    local Replication = load(runtimeSource, {
        script = { Parent = { Services = "Services", Signal = "Signal" } },
        require = function(name) return assert(({ Services = services, Signal = Signal })[name]) end,
        warn = function(message) table.insert(warnings, message) end,
    })
    Replication.setDebug(mode == "Debug")
    local Binding = load(fs.readFile("runtime/Binding.luau"), { warn = function(message) table.insert(warnings, message) end })
    local Mint = load(fs.readFile("runtime/Mint.luau"), { script = { Parent = { Signal = "Signal" } }, require = function() return Signal end })
    local facadeText = fs.readFile(root .. "/Lune" .. mode .. "/EnemyReplica.luau")
    local class = assert(tonumber(string.match(facadeText, "local CLASS = (%d+)")))
    local facade = load(facadeText, {
        game = { GetService = function() return { SharedContent = { Mint = { Replication = "Replication" } } } end },
        require = function() return Replication end,
    })
    local moduleMap = { ["../shared/EnemyReplica"] = facade, ["../shared/Mint/Object"] = Object,
        ["../shared/Mint/Maid"] = Maid, ["../shared/Mint/Binding"] = Binding }
    local view = load(fs.readFile(root .. "/Lune" .. mode .. "/View.luau"), {
        require = function(name) return assert(moduleMap[name], name) end,
        task = { spawn = function(fn) fn() end },
        print = function(...) table.insert(trace, table.concat({...}, ":")) end,
    })
    local loader = load(fs.readFile(root .. "/Lune" .. mode .. "/MintRemotes.luau"), {
        require = function(name)
            return assert(({ ["./View"] = view, ["../shared/Mint/Binding"] = Binding, ["../shared/Mint/Mint"] = Mint })[name], name)
        end,
    })
    if early then Replication.apply({1, class, 11, 1, 0, 100}) end
    -- This represents a Startup handler before the replication runtime starts.
    loader.load(); loader.load()
    if not early then Replication.apply({1, class, 11, 1, 0, 100}) end
    assert(#Binding.liveViews() == 1 and trace[1] == "init:11")
    local replica = assert(facade.getById(11)); local destroyed = 0
    replica.Destroyed:Connect(function() destroyed += 1 end)
    Replication.apply({2, 11, 1, 0, 80})
    assert(trace[2] == "changed:80:100")
    if mode == "Debug" then assert(#Mint.leakReport() == 1 and Mint.leakReport()[1].class == "View") end
    Replication.apply({3, 11})
    assert(destroyed == 1 and trace[3] == "destroy:11" and #Binding.liveViews() == 0)
    for _, fn in replica.HpChanged._handlers do fn(50, 80) end
    assert(#trace == 3, "HpChanged disconnected after destroy")
    assert(#warnings == 0)
    return trace
end
for _, mode in { "Debug", "Release" } do
    client(mode, false); client(mode, false); client(mode, true)
end
print("generated bindings: two clients and late join passed")
