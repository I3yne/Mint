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
local function client(mode, early, wire)
    local trace, warnings = {}, {}
    local services = { get = function(name)
        if name == "RunService" then return { IsServer = function() return false end } end
        if name == "ReplicatedStorage" and wire then return wire.storage end
        return {}
    end }
    local runtimeSource = fs.readFile("runtime/Replication.luau")
    if process.env.MINT_BINDING_CONTROL == "debug-changed" then
        local count
        runtimeSource, count = string.gsub(runtimeSource, "local fieldSignal = replica%[name%]", "local fieldSignal = rawget(replica, name)")
        assert(count == 1)
    end
    if process.env.MINT_BINDING_CONTROL == "ready" then
        local count
        runtimeSource, count = string.gsub(runtimeSource, "        Replication.sendReady%(%)", "        -- omitted Ready")
        assert(count == 1)
    end
    local Replication = load(runtimeSource, {
        script = { Parent = { Services = "Services", Signal = "Signal" } },
        require = function(name) return assert(({ Services = services, Signal = Signal })[name]) end,
        warn = function(message) table.insert(warnings, message) end,
        task = { spawn = function(fn) assert(coroutine.resume(coroutine.create(fn))) end, wait = function() coroutine.yield() end },
    })
    Replication.setDebug(mode == "Debug")
    local bindingSource = fs.readFile("runtime/Binding.luau")
    if process.env.MINT_BINDING_CONTROL == "cleanup" then
        local count
        bindingSource, count = string.gsub(bindingSource, "if entry.view then\n                local ok", "if false and entry.view then\n                local ok")
        assert(count == 1)
    end
    local Binding = load(bindingSource, { warn = function(message) table.insert(warnings, message) end })
    local Mint = load(fs.readFile("runtime/Mint.luau"), {
        script = { Parent = { Signal = "Signal" } }, require = function() return Signal end,
        task = { spawn = function(fn) fn() end, wait = function() end }, time = os.clock,
    })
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
    if wire then
        loader.load() -- Startup: register before Replication.start sends Ready.
        assert(#Binding.liveViews() == 0)
        Replication.start({ folder = "MintRemotes" })
        return { replication = Replication, binding = Binding, trace = trace, facade = facade, class = class, warnings = warnings }
    end
    if early then
        Replication.apply({1, class, 11, 1, 0, 100})
        Mint.registerPhase("Startup", "ViewStartup", function()
            loader.load()
            assert(trace[1] == "init:11", "existing replica creates view inside Startup")
        end)
        Mint.runPhases(1)
    else
        loader.load()
    end
    loader.load()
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
-- A server runtime and three independent clients exchange real CREATE/UPDATE/
-- DESTROY messages through a mock RemoteEvent, including Ready and late snapshot.
local function wireScenario(mode)
    local serverReady
    local callbacks = {}
    local remote = { OnServerEvent = { Connect = function(_, fn) serverReady = fn; return { Disconnect = function() end } end } }
    function remote:FireClient(player, ops) assert(callbacks[player], "client listener installed before Ready"); callbacks[player](ops) end
    local folder = { FindFirstChild = function() return remote end }
    local storage = { FindFirstChild = function() return folder end }
    local heartbeat = { Connect = function() return { Disconnect = function() end } end }
    local services = { get = function(name)
        if name == "RunService" then return { IsServer = function() return true end, Heartbeat = heartbeat } end
        if name == "ReplicatedStorage" then return storage end
        return {}
    end }
    local server = load(fs.readFile("runtime/Replication.luau"), {
        script = { Parent = { Services = "Services", Signal = "Signal" } },
        require = function(name) return assert(({Services = services, Signal = Signal})[name]) end,
        warn = function(message) error(message) end,
    })
    local facadeText = fs.readFile(root .. "/Lune" .. mode .. "/EnemyReplica.luau")
    local key = assert(tonumber(string.match(facadeText, "local CLASS = (%d+)")))
    server.setDebug(mode == "Debug"); server.describe(key, "Enemy", {"hp"}, 20); server.start({folder = "MintRemotes", audit = 0})
    local class = { __repId = key, __repName = "Enemy" }
    local object = setmetatable({ hp = 100 }, class)
    server.register(object)
    local function connect()
        local player = {}
        local clientRemote = {
            OnClientEvent = { Connect = function(_, fn) callbacks[player] = fn; return { Disconnect = function() callbacks[player] = nil end } end },
            FireServer = function() serverReady(player) end,
        }
        local clientFolder = { FindFirstChild = function() return clientRemote end }
        local clientStorage = { FindFirstChild = function() return clientFolder end }
        return client(mode, false, { storage = clientStorage })
    end
    local alice, bob = connect(), connect()
    server.flush()
    for _, state in {alice, bob} do assert(state.trace[1] == "init:1" and #state.binding.liveViews() == 1) end
    local mark = server.mark(class); object.hp = 80; mark(object, 0); server.flush()
    for _, state in {alice, bob} do assert(state.trace[2] == "changed:80:100") end
    local late = connect()
    assert(late.trace[1] == "init:1" and late.facade.getById(1).hp == 80)
    local destroyed = 0
    late.facade.getById(1).Destroyed:Connect(function() destroyed += 1 end)
    server.unregister(object); server.flush()
    for _, state in {alice, bob, late} do assert(#state.binding.liveViews() == 0 and state.trace[#state.trace] == "destroy:1") end
    assert(destroyed == 1, "late replica Destroyed fires")
end
for _, mode in { "Debug", "Release" } do wireScenario(mode) end
print("generated bindings: two clients and late join passed")
