--!nonstrict
-- S51 real-script harness adapted from the combat session harness. Runs the
-- generated arena bootstrap and actual Studio probe scripts in separate server
-- and client worlds over a virtual clock and a one-frame-delayed mock wire.
-- Environment controls exercise a slow client, a departing client, and missing
-- score/replica-signal mutations; this is not a substitute for Studio.

local fs = require("@lune/fs")
local process = require("@lune/process")

-- Session A had two clients, Session B one. CLIENTS (default 2) picks the session.
local CLIENT_COUNT = tonumber(process.env.CLIENTS or "") or 2

-- Model each churn operation taking 101 ms; clients and server share only
-- virtual wall time, not a verdict timer.
local DT = if process.env.S59_SLOW_STEP == "1" then 0.001 else 1 / 30
local now = 0
local currentWorld = nil
local threads = {}
local deliveries = {}
local worlds = {}
local redErrors = 0
local probeDone = false
local output = {}
local spawnNow
local defer

local function say(line)
    print(line)
    table.insert(output, line)
    if string.find(line, "PROBE done", 1, true) or string.find(line, "PROBE SUMMARY END", 1, true) then
        probeDone = true
    end
end

-- ---------------------------------------------------------------------------
-- Signals: Roblox-shaped. Handlers run in their own thread, in their own world.
-- ---------------------------------------------------------------------------
local function newSignal()
    local signal = { _conns = {} }
    function signal.Connect(self, fn)
        local conn = { fn = fn, world = currentWorld, Connected = true }
        table.insert(self._conns, conn)
        return {
            Connected = true,
            Disconnect = function(handle)
                handle.Connected = false
                conn.Connected = false
            end,
        }
    end
    function signal.Once(self, fn)
        local handle
        handle = self:Connect(function(...)
            handle.Disconnect(handle)
            fn(...)
        end)
        return handle
    end
    function signal.Wait(self)
        local fired, arguments = false, nil
        self:Once(function(...)
            arguments = table.pack(...)
            fired = true
        end)
        while not fired do
            task.wait()
        end
        return table.unpack(arguments, 1, arguments.n)
    end
    function signal.Fire(self, ...)
        for _, conn in ipairs(table.clone(self._conns)) do
            if conn.Connected then
                -- spawnThread runs the handler immediately, like Roblox event handlers.
                _G.__spawnNow(conn.world, conn.fn, ...)
            end
        end
    end
    return signal
end

-- ---------------------------------------------------------------------------
-- Threads and the frame loop
-- ---------------------------------------------------------------------------
local function runThread(th, ...)
    local previous = currentWorld
    currentWorld = th.world
    local ok, wake = coroutine.resume(th.co, ...)
    currentWorld = previous
    if not ok then
        redErrors += 1
        say(string.format("RED ERROR [%s]: %s", th.world and th.world.name or "harness", tostring(wake)))
        return
    end
    if coroutine.status(th.co) == "dead" then
        return
    end
    -- A `task.wait` yields its wake time. A bare yield parks the thread (SignalPlus
    -- reuses threads this way) and only `spawnNow` may resume it, so it is not queued.
    if wake == nil then
        return
    end
    th.wake = wake
    table.insert(threads, th)
end

-- Every coroutine remembers the world it was made in, so a parked thread that is
-- resumed from the frame loop (where there is no current world) still runs in its own.
local threadWorld = setmetatable({}, { __mode = "k" })
spawnNow = function(world, fn, ...)
    -- SignalPlus hands `task.spawn` a thread it has already made; resume that thread.
    local co = if type(fn) == "thread" then fn else coroutine.create(fn)
    local owner = threadWorld[co] or world
    threadWorld[co] = owner
    local th = { co = co, world = owner, wake = now }
    runThread(th, ...)
end
_G.__spawnNow = spawnNow

defer = function(world, fn, ...)
    table.insert(deliveries, { world = world, fn = fn, args = table.pack(...) })
end

-- Roblox's `task`, on the virtual clock. Lune's own `task` would really sleep.
task = {}
function task.wait(seconds)
    local started = now
    coroutine.yield(now + math.max(seconds or DT, DT))
    return now - started
end
function task.spawn(fn, ...)
    spawnNow(currentWorld, fn, ...)
end
function task.defer(fn, ...)
    defer(currentWorld, fn, ...)
end
function task.delay(seconds, fn, ...)
    local args = table.pack(...)
    spawnNow(currentWorld, function()
        task.wait(seconds)
        fn(table.unpack(args, 1, args.n))
    end)
end

local function step()
    now += DT
    local queue = deliveries
    deliveries = {}
    for _, d in ipairs(queue) do
        spawnNow(d.world, d.fn, table.unpack(d.args, 1, d.args.n))
    end
    local due = threads
    threads = {}
    for _, th in ipairs(due) do
        -- A kicked client's world is gone: its threads stop with it, as its process would.
        if th.world and th.world.dead then
            -- dropped
        elseif th.wake <= now + 1e-9 then
            runThread(th)
        else
            table.insert(threads, th)
        end
    end
    for _, world in ipairs(worlds) do
        if not world.dead then
            world.heartbeat:Fire(DT)
        end
    end
end

-- ---------------------------------------------------------------------------
-- The fake Instance tree
-- ---------------------------------------------------------------------------
local function isInstance(value)
    return type(value) == "table" and rawget(value, "ClassName") ~= nil
end

local methods = {}

function methods.FindFirstChild(self, name)
    for _, child in ipairs(rawget(self, "_children")) do
        if child.Name == name then
            return child
        end
    end
    return nil
end

function methods.WaitForChild(self, name, timeout)
    local deadline = if timeout then now + timeout else math.huge
    local found = methods.FindFirstChild(self, name)
    while found == nil and now < deadline do
        task.wait(DT)
        found = methods.FindFirstChild(self, name)
    end
    return found
end

function methods.GetChildren(self)
    return table.clone(rawget(self, "_children"))
end

function methods.GetAttribute(self, key)
    return rawget(self, "_attrs")[key]
end

function methods.SetAttribute(self, key, value)
    rawget(self, "_attrs")[key] = value
end

function methods.IsA(self, class)
    return rawget(self, "ClassName") == class
end

function methods.Destroy(self)
    self.Parent = nil
end

local function attach(child, parent)
    if parent == nil then
        return
    end
    table.insert(rawget(parent, "_children"), child)
end

local function detach(child)
    local parent = rawget(child, "_parent")
    if parent == nil then
        return
    end
    local children = rawget(parent, "_children")
    for index, candidate in ipairs(children) do
        if candidate == child then
            table.remove(children, index)
            break
        end
    end
    rawset(child, "_parent", nil)
end

local InstanceMT = {}
InstanceMT.__index = function(self, key)
    if key == "Parent" then
        return rawget(self, "_parent")
    end
    local method = methods[key]
    if method ~= nil then
        return method
    end
    return methods.FindFirstChild(self, key)
end
InstanceMT.__newindex = function(self, key, value)
    if key == "Parent" then
        detach(self)
        rawset(self, "_parent", value)
        attach(self, value)
    else
        rawset(self, key, value)
    end
end

local function newInstance(class, name, parent)
    local inst = setmetatable({ ClassName = class, Name = name, _children = {}, _attrs = {} }, InstanceMT)
    if class == "RemoteEvent" then
        rawset(inst, "OnServerEvent", newSignal())
        rawset(inst, "OnClientEvent", newSignal())
    end
    if parent ~= nil then
        inst.Parent = parent
    end
    return inst
end

-- A RemoteEvent is one object; the sender is the world that is running the call.
methods.FireServer = function(self, ...)
    local sender = currentWorld.player
    local server = worlds.server
    defer(server, function(...)
        self.OnServerEvent:Fire(sender, ...)
    end, ...)
end
methods.FireClient = function(self, player, ...)
    local message = (...)
    if process.env.ARENA_PROBE_LEAVE == "1" and player.Name == "Player2" and type(message) == "table" and message.kind == "Prepare" then
        player:Kick("arena harness leaving during check")
        return
    end
    defer(player.world, function(...)
        for _, conn in ipairs(table.clone(self.OnClientEvent._conns)) do
            if conn.Connected and conn.world == player.world then spawnNow(conn.world, conn.fn, ...) end
        end
    end, ...)
end

-- ---------------------------------------------------------------------------
-- Build the tree from the project's shape
-- ---------------------------------------------------------------------------
local function walk(parent, dir)
    for _, entry in ipairs(fs.readDir(dir)) do
        local path = dir .. "/" .. entry
        if fs.isDir(path) then
            walk(newInstance("Folder", entry, parent), path)
        elseif string.match(entry, "%.luau$") then
            local base = string.gsub(entry, "%.luau$", "")
            -- Read now, on the main thread: Lune's fs yields the calling coroutine to its
            -- own runtime, which would take the thread away from this scheduler.
            local source = fs.readFile(path)
            if process.env.ARENA_PROBE_CONTROL == "no-once" and string.find(path, "out/shared/Mint/Replication.luau", 1, true) then
                local n; source, n = string.gsub(source, "Once = function%(_, fn: %(any, any%) %-> %(%)%)", "NoOnce = function(_, fn: (any, any) -> ())"); assert(n == 1)
            elseif process.env.ARENA_PROBE_CONTROL == "no-narrow" and string.find(path, "out/server/ProbeNarrow.luau", 1, true) then
                local n; source, n = string.gsub(source, "return value%.marker", "return 0"); assert(n == 1)
            elseif process.env.ARENA_PROBE_CONTROL == "no-rate" and string.find(path, "out/shared/Mint/Replication.luau", 1, true) then
                local n; source, n = string.gsub(source, "if not record%.destroyed and due and not due%[record%.class%.id%] then", "if false then"); assert(n == 1)
            elseif process.env.ARENA_PROBE_CONTROL == "no-trace" and string.find(path, "out/server/ProbeMixin.luau", 1, true) then
                local n; source, n = string.gsub(source, 'S55 component traceback', 'wrong component error'); assert(n == 1)
            elseif process.env.ARENA_PROBE_CONTROL == "no-owned" and string.find(path, "out/server/ProbeOwned.luau", 1, true) then
                local n; source, n = string.gsub(source, '"owned.destroy"', '"owned.skipped"'); assert(n == 1)
            elseif process.env.ARENA_PROBE_CONTROL == "no-ready" and string.find(path, "out/server/ProbeLifecycleBase.luau", 1, true) then
                local n; source, n = string.gsub(source, "ProbeLifecycleBase%.ready = true", "ProbeLifecycleBase.ready = false"); assert(n == 1)
            elseif process.env.ARENA_PROBE_CONTROL == "shutdown-order" and string.find(path, "out/server/ProbeLifecycleDependent.luau", 1, true) then
                local n; source, n = string.gsub(source, 'ProbeLifecycleBase%.Record%("dependent"%)', 'ProbeLifecycleBase.Record("wrong")'); assert(n == 1)
            elseif process.env.ARENA_PROBE_CONTROL == "no-remove" and string.find(path, "out/server/WaveSystem.luau", 1, true) then
                local n; source, n = string.gsub(source, "if enemy then enemy:Destroy%(%) end", "if enemy then print('removal omitted') end"); assert(n == 1)
            elseif process.env.ARENA_PROBE_CONTROL == "no-score" and string.find(path, "out/server/ScoreSystem.luau", 1, true) then
                local n; source, n = string.gsub(source, "ScoreSystem%.score %+= amount", "ScoreSystem.score += 0"); assert(n == 1)
            end
            if string.match(base, "%.server$") then
                local inst = newInstance("Script", (string.gsub(base, "%.server$", "")), parent)
                inst.file, inst.source = path, source
            elseif string.match(base, "%.client$") then
                local inst = newInstance("LocalScript", (string.gsub(base, "%.client$", "")), parent)
                inst.file, inst.source = path, source
            else
                local inst = newInstance("ModuleScript", base, parent)
                inst.file, inst.source = path, source
            end
        end
    end
end

local function buildTree()
    local root = newInstance("DataModel", "game")
    local replicated = newInstance("ReplicatedStorage", "ReplicatedStorage", root)
    local serverScriptService = newInstance("ServerScriptService", "ServerScriptService", root)
    local starterPlayer = newInstance("StarterPlayer", "StarterPlayer", root)
    local starterScripts = newInstance("StarterPlayerScripts", "StarterPlayerScripts", starterPlayer)

    walk(newInstance("Folder", "SharedContent", replicated), "out/shared")
    walk(newInstance("Folder", "StudioProbeShared", replicated), "../combat/studio/shared")
    walk(newInstance("Folder", "ServerCode", serverScriptService), "out/server")
    local clientCode = newInstance("Folder", "ClientCode", starterScripts)
    walk(clientCode, "out/client")

    local probe = newInstance("Script", "ArenaProbe", serverScriptService)
    probe.file = "studio/ArenaProbe.server.luau"
    probe.source = fs.readFile(probe.file)
    if process.env.S59_SLOW_STEP == "1" then
        local n; probe.source, n = string.gsub(probe.source, "Wave.RemoveFirst%(%)%s*; Wave.Spawn%(%)", "Wave.RemoveFirst(); Wave.Spawn(); task.wait(0.101)"); assert(n == 1, "101ms per-operation model did not apply")
    end
    if process.env.ARENA_PROBE_CONTROL == "no-population" then
        local n; probe.source, n = string.gsub(probe.source, "local population = 40", "local population = 39"); assert(n == 1)
    elseif process.env.ARENA_PROBE_CONTROL == "no-churn" then
        local n; probe.source, n = string.gsub(probe.source, "churned %+= 1", "churned += 0"); assert(n == 1)
    elseif process.env.ARENA_PROBE_CONTROL == "no-cleanup" then
        local n; probe.source, n = string.gsub(probe.source, 'Wave.Reset%(%); registry%("cleanup"%)', 'registry("cleanup")'); assert(n == 1)
    elseif process.env.ARENA_PROBE_CONTROL == "no-final" then
        local n; probe.source, n = string.gsub(probe.source, 'sample%(string.format%("final t=%%ds", math.floor%(churnWindow%)%)%)', 'print("final sample omitted")'); assert(n == 1)
    elseif process.env.ARENA_PROBE_CONTROL == "strict-churn" then
        local n; probe.source, n = string.gsub(probe.source, "churnWindow %* 10 %* 0%.95", "churnWindow * 10 * 1"); assert(n == 1)
    end
    probe:SetAttribute("ExpectedClients", CLIENT_COUNT)
    probe:SetAttribute("DisableSpawner", true)
    probe:SetAttribute("Only", process.env.ONLY or "")
    -- S48: how long the churn runs before the probe reports done (0 = Studio behaviour).
    probe:SetAttribute("S59Window", tonumber(process.env.S59_WINDOW or "") or 600)
    probe:SetAttribute("S48Window", tonumber(process.env.S48_WINDOW or "") or 0)
    probe:SetAttribute("CheckLimit", 60)
    probe:SetAttribute("WaitReport", 10)
    -- Lune's os.clock is virtual: it does not advance inside one flush, so the flush
    -- cost reads 0 here. Studio does not set this, so the probe reports real os.clock.
    probe:SetAttribute("ClockKind", "virtual")

    local clientProbe = newInstance("LocalScript", "ArenaProbe", starterScripts)
    clientProbe.file = "studio/ArenaProbe.client.luau"
    clientProbe.source = fs.readFile(clientProbe.file)
    if process.env.ARENA_PROBE_CONTROL == "all-views" then
        local n; clientProbe.source, n = string.gsub(clientProbe.source, "return countViews%(EnemyView, id%)", "return #Binding.liveViews()"); assert(n == 1, "all-views mutation target changed")
    elseif process.env.ARENA_PROBE_CONTROL == "no-idle" then
        local n; clientProbe.source, n = string.gsub(clientProbe.source, "idleFrameMs = if frames > 0 then total %* 1000 / frames else 0", "idleFrameMs = 0"); assert(n == 1)
    end

    return {
        root = root,
        replicated = replicated,
        serverScriptService = serverScriptService,
        starterScripts = starterScripts,
        clientCode = clientCode,
        probe = probe,
        clientProbe = clientProbe,
    }
end

-- ---------------------------------------------------------------------------
-- Worlds: one per machine. Each has its own module cache and its own services.
-- ---------------------------------------------------------------------------
local players = { list = {}, PlayerAdded = newSignal(), PlayerRemoving = newSignal() }
function players.GetPlayers(_self)
    return table.clone(players.list)
end

local tree = buildTree()

local function emit(world, ...)
    local parts = {}
    for index = 1, select("#", ...) do
        parts[index] = tostring((select(index, ...)))
    end
    say(string.format("[%s] %s", world.name, table.concat(parts, " ")))
end

local function newWorld(name, isServer, player)
    local world = { name = name, isServer = isServer, player = player, cache = {}, heartbeat = newSignal() }
    worlds[name] = world
    table.insert(worlds, world)

    local runService = {
        Heartbeat = world.heartbeat,
        RenderStepped = newSignal(),
        IsServer = function()
            return world.isServer
        end,
        IsClient = function()
            return not world.isServer
        end,
        IsStudio = function()
            return true
        end,
    }
    local playersService = setmetatable({ LocalPlayer = player }, { __index = players })
    local actionService = { BindAction = function() end, UnbindAction = function() end }
    local services = {
        ContextActionService = actionService,
        UserInputService = {},
        ReplicatedStorage = tree.replicated,
        ServerScriptService = tree.serverScriptService,
        StarterPlayer = tree.root.StarterPlayer,
        Players = playersService,
        RunService = runService,
    }
    world.game = setmetatable({}, {
        __index = {
            GetService = function(_, service)
                return services[service]
            end,
            BindToClose = function(_, fn) world.shutdown = fn end,
            IsLoaded = function()
                return true
            end,
        },
    })
    return world
end

-- Lune keeps the standard library out of `_G`, so the probe environment is given the
-- Luau globals explicitly. Roblox scripts see these same names.
local STD = {
    table = table, string = string, math = math, coroutine = coroutine, bit32 = bit32,
    utf8 = utf8, debug = debug, pcall = pcall, xpcall = xpcall, error = error,
    assert = assert, select = select, pairs = pairs, ipairs = ipairs, next = next,
    type = type, tostring = tostring, tonumber = tonumber, setmetatable = setmetatable,
    getmetatable = getmetatable, rawget = rawget, rawset = rawset, rawequal = rawequal,
    rawlen = rawlen, unpack = table.unpack,
    -- Roblox's opaque userdata stand-in; the vendored Trove uses it as a marker.
    newproxy = function()
        return setmetatable({}, {})
    end,
}

local function makeEnv(world, inst)
    local osLib = setmetatable({
        clock = function()
            return now
        end,
    }, { __index = os })
    -- `_G` in Roblox is one table shared by the scripts of one peer (the
    -- server, or one client). Debug class modules record their facts in it
    -- (R9 M2).
    world.shared = world.shared or {}
    local env = {
        _G = world.shared,
        script = inst,
        game = world.game,
        task = task,
        os = osLib,
        time = function() return now end,
        print = function(...)
            emit(world, ...)
        end,
        warn = function(...)
            emit(world, "WARN", ...)
        end,
        wait = function(seconds)
            return task.wait(seconds)
        end,
        typeof = function(value)
            if isInstance(value) then
                return "Instance"
            end
            if type(value) == "table" and rawget(value, "X") ~= nil then
                return "Vector3"
            end
            return type(value)
        end,
        Enum = { UserInputType = { MouseButton1 = "mouse", None = "none" }, KeyCode = { ButtonR2 = "r2", ButtonY = "y", R = "r" }, UserInputState = { Begin = "begin", End = "end", Cancel = "cancel" }, ContextActionResult = { Sink = "sink" } },
        Enum = {
            PartType = { Ball = "Ball" },
            TextXAlignment = { Left = "Left" },
            UserInputType = { MouseButton1 = "mouse", None = "none" },
            KeyCode = { ButtonR2 = "r2", ButtonY = "y", R = "r" },
            UserInputState = { Begin = "begin", End = "end", Cancel = "cancel" },
            ContextActionResult = { Sink = "sink" },
        },
        UDim2 = { new = function(...) return table.pack(...) end },
        Color3 = { new = function(...) return table.pack(...) end },
        Vector3 = {
            new = function(x, y, z)
                local value = { X = x, Y = y, Z = z }
                function value:Lerp(target, alpha)
                    return setmetatable({ X = self.X + (target.X - self.X) * alpha, Y = self.Y + (target.Y - self.Y) * alpha, Z = self.Z + (target.Z - self.Z) * alpha }, getmetatable(self))
                end
                local mt
                mt = {
                    __index = function(self, key)
                        if key == "Magnitude" then return math.sqrt(self.X * self.X + self.Y * self.Y + self.Z * self.Z) end
                        if key == "Dot" then return function(a, b) return a.X * b.X + a.Y * b.Y + a.Z * b.Z end end
                    end,
                    __add = function(a, b) return setmetatable({ X = a.X + b.X, Y = a.Y + b.Y, Z = a.Z + b.Z }, mt) end,
                    __sub = function(a, b) return setmetatable({ X = a.X - b.X, Y = a.Y - b.Y, Z = a.Z - b.Z }, mt) end,
                    __mul = function(a, b) if type(a) == "number" then a, b = b, a end; return setmetatable({ X = a.X * b, Y = a.Y * b, Z = a.Z * b }, mt) end,
                }
                return setmetatable(value, mt)
            end,
        },
        Instance = {
            new = function(class, parent)
                return newInstance(class, class, parent)
            end,
        },
        require = function(target)
            return requireModule(world, target)
        end,
    }
    return setmetatable(env, { __index = STD })
end

function requireModule(world, target)
    if not isInstance(target) then
        error("require of a non-instance: " .. tostring(target))
    end
    if world.cache[target] ~= nil then
        return world.cache[target]
    end
    local chunk = assert(loadstring(target.source, "@" .. target.file))
    setfenv(chunk, makeEnv(world, target))
    local value = chunk()
    world.cache[target] = value
    return value
end

-- A script runs as its own thread in its own world.
local function scriptBody(world, inst)
    local chunk = assert(loadstring(inst.source, "@" .. inst.file))
    setfenv(chunk, makeEnv(world, inst))
    return chunk
end

-- ---------------------------------------------------------------------------
-- The session: one server, two clients. Server probe first, as in the failing run.
-- ---------------------------------------------------------------------------
local server = newWorld("server", true, nil)
local clients = {}
-- A fake Player: attributes are real (the server sets one, the client reads it), and
-- `Kick` is the client's own exit. Only the calling client is removed, as Roblox does.
local function cloneFolder(source, parent)
    local clone = newInstance("Folder", source.Name, parent)
    for _, child in methods.GetChildren(source) do
        local copy = newInstance(child.ClassName, child.Name, clone)
        copy.file, copy.source = child.file, child.source
        if #methods.GetChildren(child) > 0 then cloneFolder(child, copy) end
    end
    return clone
end
local function mockVector(x, y, z)
    local value = { X = x, Y = y, Z = z }
    local mt = {}
    mt.__index = function(self, key)
        if key == "Magnitude" then return math.sqrt(self.X * self.X + self.Y * self.Y + self.Z * self.Z) end
        if key == "Dot" then return function(a, b) return a.X * b.X + a.Y * b.Y + a.Z * b.Z end end
    end
    mt.__add = function(a, b) return setmetatable({ X = a.X + b.X, Y = a.Y + b.Y, Z = a.Z + b.Z }, mt) end
    mt.__sub = function(a, b) return setmetatable({ X = a.X - b.X, Y = a.Y - b.Y, Z = a.Z - b.Z }, mt) end
    return setmetatable(value, mt)
end
local function newPlayer(index)
    local attributes = {}
    local rootPart = { Position = mockVector(0, 0, 0) }
    local character = { FindFirstChild = function(_, name) if name == "HumanoidRootPart" then return rootPart end; return nil end }
    local player = { Name = "Player" .. index, UserId = index, attributes = attributes, Character = character }
    player.PlayerGui = newInstance("PlayerGui", "PlayerGui")
    player.PlayerScripts = newInstance("PlayerScripts", "PlayerScripts")
    cloneFolder(tree.clientCode, player.PlayerScripts)
    function player.WaitForChild(self, name)
        assert(name == "PlayerGui" or name == "PlayerScripts", "unexpected Player child " .. tostring(name))
        return self[name]
    end
    function player.GetAttribute(_self, name)
        return attributes[name]
    end
    function player.SetAttribute(_self, name, value)
        attributes[name] = value
    end
    function player.Kick(self, message)
        if process.env.S47B_CONTROL == "stay" then
            -- Negative control: the leaver is told to go but does not. S47b must not PASS.
            say(string.format("[%s] KICK SUPPRESSED (negative control): %s", self.Name, tostring(message)))
            return
        end
        say(string.format("[%s] KICK: %s", self.Name, tostring(message)))
        self.kicked = message
        self.world.dead = true
        for index, candidate in ipairs(players.list) do
            if candidate == self then
                table.remove(players.list, index)
                break
            end
        end
        -- The server learns of it on its own thread, as it would from the engine.
        table.insert(deliveries, {
            world = worlds.server,
            fn = function()
                players.PlayerRemoving:Fire(self)
            end,
            args = table.pack(),
        })
    end
    return player
end

for index = 1, CLIENT_COUNT do
    local player = newPlayer(index)
    player.world = newWorld("Player" .. index, false, player)
    player.world.player = player
    table.insert(clients, player)
end

local bootDelay = tonumber(process.env.BOOT_DELAY or "") or 0.2
local limit = tonumber(process.env.LIMIT or "") or 900

-- Mint's bootstrap lives in each side's folder; it configures and starts Replication.
local function bootstrap(world, folder, delay)
    local inst = folder:FindFirstChild("MintBootstrap")
    if inst == nil then
        error("no MintBootstrap in " .. world.name)
    end
    spawnNow(world, function()
        task.wait(delay or bootDelay)
        scriptBody(world, inst)()
    end)
end

spawnNow(server, function()
    scriptBody(server, tree.probe)()
end)
bootstrap(server, tree.serverScriptService.ServerCode)

table.insert(deliveries, {
    world = server,
    fn = function()
        for _, player in ipairs(clients) do
            if process.env.ONLY == "S53" and process.env.ARENA_PROBE_EARLY ~= "1" and player.Name == "Player2" then
                spawnNow(server, function() task.wait(25); table.insert(players.list, player); players.PlayerAdded:Fire(player) end)
            else
                table.insert(players.list, player)
                players.PlayerAdded:Fire(player)
            end
        end
    end,
    args = table.pack(),
})

-- The client probe starts 1.0 s in, after the runtime. S47b is the exception: its leaver
-- must watch for the snapshot from the start, as the real probe does, because a 520-object
-- snapshot (11 chunks, about 0.6 s here) can finish before a late probe begins to look.
local clientProbeDelay = if process.env.ONLY == "S47b" then 0.0 else 1.0
for _, player in ipairs(clients) do
    spawnNow(player.world, function()
        task.wait(if process.env.ONLY == "S53" and process.env.ARENA_PROBE_EARLY ~= "1" and player.Name == "Player2" then 26 else clientProbeDelay)
        scriptBody(player.world, tree.clientProbe)()
    end)
    -- A client's Ready is sent when its runtime starts. S47b's clients start only after the
    -- server has prepared its 520 objects and flushed them, as a real join does: a client
    -- joins a world that already exists. Otherwise its snapshot is the few objects so far.
    local delay = if process.env.ONLY == "S53" and process.env.ARENA_PROBE_EARLY ~= "1" and player.Name == "Player2" then 25.2 elseif process.env.ARENA_PROBE_SLOW == "1" and player.Name == "Player2" then 20 else bootDelay
    bootstrap(player.world, tree.starterScripts.ClientCode, delay)
end

-- The probe ends with "PROBE done". Stop there, or at the virtual limit.
while not probeDone and now < limit do
    step()
end

if not probeDone then
    say(string.format("HARNESS timeout: the probe had not finished by %.0f virtual seconds", now))
end
if probeDone and process.env.ONLY ~= "S53" and server.shutdown then
    spawnNow(server, server.shutdown)
    local deadline = now + 35
    while now < deadline do
        local found = false
        for _, line in output do if string.find(line, "RESULT S54-SHUTDOWN:", 1, true) then found = true; break end end
        if found then break end
        step()
    end
end
say(string.format("HARNESS end: %.1f virtual seconds, %d red error(s)", now, redErrors))

-- The RESULT lines, for the caller to assert on, keyed by check id and then by world.
-- A check's verdict is the server's; the per-client measured verdicts are kept too.
local results = {}
local byWorld = {}
local s47bLine = ""
for _, line in ipairs(output) do
    local world, id, verdict = string.match(line, "^%[(%S+)%] RESULT (%S+): (%S+)")
    if id then
        byWorld[world .. " " .. id] = verdict
        if world == "server" then
            results[id] = verdict
            if id == "S47b" then
                s47bLine = line
            end
        end
    end
end

local expectedVerdict = if process.env.ARENA_PROBE_LEAVE == "1" then "PARTIAL" else "PASS"
local checksOk = if process.env.ONLY == "L" then results.S54 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "M" then results.S58I == "PASS" and results.S58 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "P" then results.S51 == expectedVerdict and results.S52 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S53" then results.S53 == "PASS" elseif process.env.ONLY == "S64" then results.S64 == "PASS" elseif process.env.ONLY == "S63" then results.S63 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S62" then results.S62 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S61" then results.S61 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S51" then results.S51 == expectedVerdict and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S52" then results.S52 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S57" then results.S57 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S59" then results.S59 == expectedVerdict and results.S60 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S58" then results.S58I == "PASS" and results.S58 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S54" then results.S54 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S55" then results.S55 == "PASS" and results["S54-SHUTDOWN"] == "PASS" elseif process.env.ONLY == "S56" then results.S56 == "PASS" and results["S54-SHUTDOWN"] == "PASS" else results.S51 == expectedVerdict and results.S52 == "PASS" and results.S54 == "PASS" and results.S55 == "PASS" and results.S56 == "PASS" and results.S57 == "PASS" and results.S58I == "PASS" and results.S58 == "PASS" and results["S54-SHUTDOWN"] == "PASS"
if not probeDone or redErrors > 0 or not checksOk then
    say(string.format("HARNESS GATE FAIL: finished=%s errors=%d S51=%s", tostring(probeDone), redErrors, tostring(results.S51)))
    process.exit(1)
end
say("HARNESS GATE PASS")
