--!nonstrict
-- Studio Session A, rehearsed: the REAL server probe and the REAL client probe, two
-- client worlds, the REAL generated `out/` modules and the REAL runtime, on a mock
-- network and a virtual clock. Nothing about the probe is re-implemented here.
--
-- The earlier protocol harness mocked the protocol and so could not see four bugs
-- that only appear when the probe's own handlers run against the real replication
-- stack. This harness is the thing that does.
--
-- What is faithful:
--   * the Rojo mapping, read from `studio.project.json`'s shape: `out/shared` is
--     ReplicatedStorage.SharedContent, `out/server` is ServerScriptService.ServerCode,
--     `out/client` is StarterPlayer.StarterPlayerScripts.ClientCode, `studio/shared`
--     is ReplicatedStorage.StudioProbeShared; `Foo.server.luau` is a Script, `Foo.luau`
--     a ModuleScript; `require` of an Instance loads its file once per world
--   * every `require` and every `script` is per world, as in Studio: each client has
--     its own Replication, its own Mint and its own `Players.LocalPlayer`
--   * RemoteEvent delivery is one frame late, and `OnServerEvent` carries the sender
--   * Heartbeat fires every frame in every world with the frame's dt
--   * handlers run in their own threads and may yield (`task.wait`)
--
-- What is simulated, and why it is not a lie about the bugs:
--   * the clock is virtual, so 15 s of settling takes no wall time
--   * the bootstrap runs after the probe by default. Studio's real order is not
--     fixed, and the race is only visible when the probe reads first; that order is
--     the one session A reported. `BOOT_DELAY` changes it.
--
-- Output: the probes' own lines, prefixed with the world name, and the RESULT lines
-- the harness then asserts on. Environment variables: ONLY (check ids),
-- BOOT_DELAY (seconds, default 0.2), LIMIT (virtual seconds, default 900).

local fs = require("@lune/fs")
local process = require("@lune/process")

-- Session A had two clients, Session B one. CLIENTS (default 2) picks the session.
local CLIENT_COUNT = tonumber(process.env.CLIENTS or "") or 2

local DT = 1 / 30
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
    if string.find(line, "PROBE done", 1, true) then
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
        local fired = false
        self:Once(function()
            fired = true
        end)
        while not fired do
            task.wait()
        end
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
    defer(player.world, function(...)
        self.OnClientEvent:Fire(...)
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
    walk(newInstance("Folder", "StudioProbeShared", replicated), "studio/shared")
    walk(newInstance("Folder", "ServerCode", serverScriptService), "out/server")
    walk(newInstance("Folder", "ClientCode", starterScripts), "out/client")

    local probe = newInstance("Script", "StudioProbe", serverScriptService)
    probe.file = "studio/ServerScriptService/StudioProbe.server.luau"
    probe.source = fs.readFile(probe.file)
    probe:SetAttribute("ExpectedClients", CLIENT_COUNT)
    probe:SetAttribute("DisableSpawner", true)
    probe:SetAttribute("Only", process.env.ONLY or "")
    -- S48: how long the churn runs before the probe reports done (0 = Studio behaviour).
    probe:SetAttribute("S48Window", tonumber(process.env.S48_WINDOW or "") or 0)
    probe:SetAttribute("CheckLimit", 60)
    probe:SetAttribute("WaitReport", 10)
    -- Lune's os.clock is virtual: it does not advance inside one flush, so the flush
    -- cost reads 0 here. Studio does not set this, so the probe reports real os.clock.
    probe:SetAttribute("ClockKind", "virtual")

    local clientProbe = newInstance("LocalScript", "StudioProbe", starterScripts)
    clientProbe.file = "studio/StarterPlayerScripts/StudioProbe.client.luau"
    clientProbe.source = fs.readFile(clientProbe.file)

    return {
        root = root,
        replicated = replicated,
        serverScriptService = serverScriptService,
        starterScripts = starterScripts,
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
    local services = {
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
    local env = {
        script = inst,
        game = world.game,
        task = task,
        os = osLib,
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
        Vector3 = {
            new = function(x, y, z)
                return { X = x, Y = y, Z = z }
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
local function newPlayer(index)
    local attributes = {}
    local player = { Name = "Player" .. index, UserId = index, attributes = attributes }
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
            table.insert(players.list, player)
            players.PlayerAdded:Fire(player)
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
        task.wait(clientProbeDelay)
        scriptBody(player.world, tree.clientProbe)()
    end)
    -- A client's Ready is sent when its runtime starts. S47b's clients start only after the
    -- server has prepared its 520 objects and flushed them, as a real join does: a client
    -- joins a world that already exists. Otherwise its snapshot is the few objects so far.
    bootstrap(player.world, tree.starterScripts.ClientCode, if process.env.ONLY == "S47b" then 3.0 else nil)
end

-- The probe ends with "PROBE done". Stop there, or at the virtual limit.
while not probeDone and now < limit do
    step()
end

if not probeDone then
    say(string.format("HARNESS timeout: the probe had not finished by %.0f virtual seconds", now))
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

-- The gate. A full run must finish, have no red error, and have every automated check
-- PASS (S48 is a MANUAL step by design). A focused run (`ONLY` set) skips checks on
-- purpose, so it is not held to the full list. A failure exits non-zero.
-- S41 needs a debug build (the auditor and shadow are debug-only), and S43b needs a
-- release build (the overwrite is only meaningful where a client write is allowed).
-- Each build expects the one that applies to it, and SKIP for the other.
-- The build is read from the same generated file the probe reads, so the gate and the
-- probe cannot disagree about which build ran.
local buildInfo = fs.readFile("out/shared/MintBuildInfo.luau")
local BUILD_MODE = string.match(buildInfo, 'mode = "(%a+)"') or "unknown"
local EXPECTED_PASS = { "S39", "S40", "S40b", "S42", "S42b", "S42c", "S43", "S45", "S46", "S47" }
if BUILD_MODE == "debug" then
    table.insert(EXPECTED_PASS, "S41")
elseif BUILD_MODE == "release" then
    table.insert(EXPECTED_PASS, "S43b")
end
local failures = {}
if not probeDone then
    table.insert(failures, "probe did not finish")
end
if redErrors > 0 then
    table.insert(failures, string.format("%d red error(s)", redErrors))
end
if not process.env.ONLY or process.env.ONLY == "" then
    for _, id in ipairs(EXPECTED_PASS) do
        if results[id] ~= "PASS" then
            table.insert(failures, string.format("%s is %s, expected PASS", id, tostring(results[id])))
        end
    end
    if results.S48 ~= "MANUAL" then
        table.insert(failures, string.format("S48 is %s, expected MANUAL", tostring(results.S48)))
    end
end
-- S47b (opt-in, `ONLY=S47b`, two clients). The normal gate is PASS. The negative control
-- (`S47B_CONTROL=stay`: the leaver never leaves) must NOT pass, and must say why.
if process.env.ONLY == "S47b" then
    if process.env.S47B_CONTROL == "stay" then
        if results.S47b == "PASS" then
            table.insert(failures, "S47b PASS under the stay control: the check cannot see a leaver that stayed")
        elseif not string.find(s47bLine, "leaver%-did%-not%-leave") then
            table.insert(failures, "S47b control did not name leaver-did-not-leave: " .. s47bLine)
        end
    elseif results.S47b ~= "PASS" then
        table.insert(failures, string.format("S47b is %s, expected PASS: %s", tostring(results.S47b), s47bLine))
    end
end
if #failures > 0 then
    say("HARNESS GATE FAIL: " .. table.concat(failures, "; "))
    process.exit(1)
end
say("HARNESS GATE PASS")

return {
    results = results,
    byWorld = byWorld,
    output = output,
    redErrors = redErrors,
    finished = probeDone,
}
