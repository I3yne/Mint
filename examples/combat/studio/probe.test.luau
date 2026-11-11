-- Headless run of the Studio probe against the real build output.
--
-- The probe's value is that it reports what really happened. This harness exists to
-- stop it reporting a *crash* as a result: the probe class is driven here exactly as
-- the server Script drives it, against the same generated files Rojo syncs.
--
-- What this cannot prove, and must not pretend to: one Lune state cannot be a server
-- and a second machine. Latency, chunking across real Heartbeat frames, and anything
-- about a second client are out of reach. What it does prove is the arithmetic the
-- probe asserts on: counts, ids, pooling, the auditor's warning count, and that the
-- instrumented writes it relies on produce no warning.
local fs = require("@lune/fs")
local task = require("@lune/task")

-- ---------------------------------------------------------------------------
-- Instance tree
-- ---------------------------------------------------------------------------
local function makeNode(className, nodeName)
    local node = {
        ClassName = className,
        Name = nodeName or className,
        children = {},
        _attributes = {},
    }
    node.OnClientEvent = {
        Connect = function(_, fn)
            if node.marker then print("DBG OnClientEvent connect on " .. node.marker) end
            node.clientEvent = fn
            return { Disconnect = function() node.clientEvent = nil end }
        end,
    }
    node.OnServerEvent = {
        Connect = function(_, fn)
            if node.marker then print("DBG OnServerEvent connect on " .. node.marker) end
            node.serverEvent = fn
            return { Disconnect = function() node.serverEvent = nil end }
        end,
    }
    node.FireServer = function(self, ...)
        -- Roblox prepends the calling player. The runtime indexes `players[player]`,
        -- so a nil here is a table-index error, not a silent drop.
        if self.serverEvent then self.serverEvent(self.firingPlayer, ...) end
    end
    node.FireAllClients = function(self, ...)
        node.fired = (node.fired or 0) + 1
        if self.clientEvent then self.clientEvent(...) end
    end
    node.FireClient = function(_, _, ...)
        node.fired = (node.fired or 0) + 1
        if node.clientEvent then
            if node.marker then
                local first = ...
                print("DBG FireClient -> clientEvent, nargs=", select("#", ...), "firstType=", type(...), "#ops=", type(...) == "table" and #(...) or -1)
            end
            node.clientEvent(...)
        end
    end
    function node:FindFirstChild(childName)
        for _, child in ipairs(self.children) do
            if child.Name == childName then
                return child
            end
        end
        return nil
    end
    function node:WaitForChild(childName)
        return self:FindFirstChild(childName)
    end
    -- `...SharedContent.Mint.Pool` is a field access in the generated prologue, so a
    -- child has to answer by name as well as through FindFirstChild.
    setmetatable(node, {
        __index = function(self, key)
            local ok, found = pcall(function()
                return self:FindFirstChild(key)
            end)
            if ok then
                return found
            end
            return nil
        end,
    })
    node.GetAttribute = function(self, key)
        return self._attributes[key]
    end
    node.SetAttribute = function(self, key, value)
        self._attributes[key] = value
    end
    return node
end

local storage = makeNode("ReplicatedStorage")
local SharedContent = makeNode("Folder", "SharedContent")
table.insert(storage.children, SharedContent)
local sharedMint = makeNode("Folder", "Mint")
table.insert(SharedContent.children, sharedMint)
local sharedServer = makeNode("Folder", "server")
table.insert(SharedContent.children, sharedServer)
local sharedShared = makeNode("Folder", "shared")
table.insert(SharedContent.children, sharedShared)
local sharedVendor = makeNode("Folder", "vendor")
table.insert(sharedMint.children, sharedVendor)

local remote = makeNode("RemoteEvent", "MintRemotes_Replication")
remote.marker = "the-one-in-the-folder"
local remoteFolder = makeNode("Folder", "MintRemotes")
table.insert(remoteFolder.children, remote)
table.insert(storage.children, remoteFolder)

local heartbeatHandlers = {}
local function newRunService(isServer)
    return {
        IsServer = function() return isServer end,
        IsClient = function() return not isServer end,
        Heartbeat = {
            Connect = function(_, fn)
                table.insert(heartbeatHandlers, fn)
                return {
                    Disconnect = function()
                        for index, handler in ipairs(heartbeatHandlers) do
                            if handler == fn then
                                table.remove(heartbeatHandlers, index)
                                return
                            end
                        end
                    end,
                }
            end,
        },
    }
end
local players = {
    PlayerRemoving = { Connect = function() return { Disconnect = function() end } end },
    LocalPlayer = { Name = "ProbePlayer" },
}
local game = {
    GetService = function(_, name)
        if name == "ReplicatedStorage" then
            return storage
        elseif name == "RunService" then
            return newRunService(true)
        elseif name == "Players" then
            return players
        end
        error("unexpected service " .. name)
    end,
}

-- ---------------------------------------------------------------------------
-- Module loading
-- ---------------------------------------------------------------------------
-- Each module gets its own `Services` module table, because the runtime reads
-- `RunService:IsServer()` once at load; the class modules get the *same* Services as
-- the runtime they will register into, which is what Roblox does too.
local function newServices()
    local chunk = assert(loadstring(fs.readFile("out/shared/Mint/Services.luau"), "@Services"))
    setfenv(chunk, setmetatable({}, { __index = getfenv() }))
    local module = chunk()
    module.set("ReplicatedStorage", storage)
    module.set("RunService", newRunService(true))
    module.set("Players", players)
    return module
end

local Services = newServices()

-- One sentinel per generated file, placed in the folder its require path names, so
-- `script.Parent.Signal`, `script.Parent.Enemy` and `SharedContent.Mint.Pool` all
-- resolve to the right file.
local sentinelFile = {}
local sentinelParent = {}
local function sentinel(parent, nodeName, file)
    local node = makeNode("ModuleScript", nodeName)
    node.file = file
    node.Parent = parent
    table.insert(parent.children, node)
    sentinelFile[node] = file
    sentinelParent[node] = parent
    return node
end

sentinel(sharedMint, "Pool", "out/shared/Mint/Pool.luau")
sentinel(sharedMint, "Object", "out/shared/Mint/Object.luau")
sentinel(sharedMint, "Maid", "out/shared/Mint/Maid.luau")
sentinel(sharedMint, "Mint", "out/shared/Mint/Mint.luau")
sentinel(sharedMint, "MintSchedule", "out/shared/Mint/MintSchedule.luau")
sentinel(sharedMint, "Scheduler", "out/shared/Mint/Scheduler.luau")
sentinel(sharedMint, "Signal", "out/shared/Mint/Signal.luau")
-- `Replication.luau` requires `script.Parent.Services`; that child has to exist in
-- the folder or the runtime cannot load at all.
sentinel(sharedMint, "Replication", "out/shared/Mint/Replication.luau")
sentinel(sharedMint, "Services", "out/shared/Mint/Services.luau")
sentinel(sharedVendor, "SignalPlus", "out/shared/Mint/vendor/SignalPlus.luau")
sentinel(sharedVendor, "Trove", "out/shared/Mint/vendor/Trove.luau")
sentinel(sharedShared, "CombatState", "out/shared/shared/CombatState.luau")
local serverServer = makeNode("Folder", "server")
local serverCode = makeNode("Folder", "ServerCode")
table.insert(serverCode.children, serverServer)
sentinel(serverServer, "Enemy", "out/server/server/Enemy.luau")
sentinel(serverServer, "StudioProbe", "out/server/server/StudioProbe.luau")

local loaded = {}
local function loadFile(file)
    if loaded[file] then
        return loaded[file]
    end
    if file == "out/shared/Mint/Services.luau" then
        loaded[file] = Services
        return Services
    end
    local chunk = assert(loadstring(fs.readFile(file), "@" .. file))
    local env = setmetatable({
        task = task,
        game = game,
        -- `script` is the module itself, so `script.Parent.X` resolves among its real
        -- siblings. One shared `script` makes Mint.luau's `script.Parent.Signal` look
        -- in the wrong folder and return nil.
        script = nil,
        Instance = { new = function(className) return makeNode(className) end },
        -- The generated field initializer for `position` uses `Vector3.zero`; the
        -- harness only has to make it a value the probe can compare.
        Vector3 = {
            zero = { X = 0, Y = 0, Z = 0 },
            new = function(x, y, z)
                return { X = x, Y = y, Z = z }
            end,
        },
        bit32 = bit32,
        warn = function(message)
            print("warn: " .. tostring(message))
        end,
        require = function(dependency)
            if type(dependency) == "table" then
                local target = sentinelFile[dependency]
                if target then
                    return loadFile(target)
                end
                return dependency
            end
            error("require(path) is not modelled: " .. tostring(dependency))
        end,
    }, { __index = getfenv() })
    -- Resolve `script` before running: the sentinel may not exist for a file loaded
    -- without one, in which case a bare namespace is enough.
    for node, file2 in pairs(sentinelFile) do
        if file2 == file then
            env.script = node
            break
        end
    end
    if env.script == nil then
        env.script = { Parent = sharedMint, GetAttribute = function() return true end }
    end
    setfenv(chunk, env)
    local value = chunk()
    loaded[file] = value
    return value
end

local Replication = loadFile("out/shared/Mint/Replication.luau")
local EnemyClass = loadFile("out/server/server/Enemy.luau")
local StudioProbe = loadFile("out/server/server/StudioProbe.luau")

-- ---------------------------------------------------------------------------
-- Checks
-- ---------------------------------------------------------------------------
local failures = 0
local function check(condition, message)
    if not condition then
        failures += 1
        print("FAIL: " .. message)
    end
end

Replication.setDebug(true)
-- Order matters and the wrong order fails silently: `reset()` clears `specs`, and
-- every `describe()` ran at module load. Resetting after the requires would leave
-- the runtime with no class definitions, so `register` returns early and
-- `stats.objects` stays 0 -- the probe would then report every count as FAIL for a
-- reason that has nothing to do with replication. Reset first, describe after.
Replication.reset()
for _, spec in ipairs({
    { id = 1004962635, name = "Enemy", fields = { "hp", "state", "position", "loot" } },
    { id = 3723433255, name = "StudioProbe", fields = { "phase", "live", "ticks" } },
}) do
    Replication.describe(spec.id, spec.name, spec.fields, 20)
end
Replication.start({ folder = "MintRemotes", chunk = 50 })

print("-- StudioProbe.mint --")
StudioProbe.Clear()
check(StudioProbe.Count() == 0, "Clear leaves an empty roster")
StudioProbe.Spawn(3)
check(StudioProbe.Count() == 3, "Spawn(3) yields 3, got " .. StudioProbe.Count())

StudioProbe.Damage(1, 40)
local damaged = 0
for _, record in StudioProbe.Roster() do
    if record.hp == 60 then
        damaged += 1
    end
end
check(damaged == 1, "Damage(1, 40) takes exactly one enemy to 60, got " .. damaged)

StudioProbe.instance():Publish("S39")
check(StudioProbe.instance().phase == "S39", "Publish sets phase")
check(StudioProbe.instance().live == 3, "Publish reports live=3, got " .. tostring(StudioProbe.instance().live))

local before = StudioProbe.Count()
StudioProbe.Despawn(2)
check(StudioProbe.Count() == before - 2, "Despawn(2) removes two")
StudioProbe.Clear()
StudioProbe.Spawn(5)
StudioProbe.Despawn(2)
check(StudioProbe.Count() == 3, "S40 arithmetic: 5 spawned, 2 destroyed, 3 live")

-- The 1000-object loop from S46, at a size the harness can finish.
StudioProbe.Clear()
StudioProbe.Spawn(100)
local started = os.clock()
for _ = 1, 20 do
    StudioProbe.Loop(100, 1)
end
local elapsed = os.clock() - started
local ticked = 0
for _, record in StudioProbe.Roster() do
    -- 20 passes of Tick is 20 decrements from 100.
    if record.hp == 80 then
        ticked += 1
    end
end
check(ticked == 100, "Loop reached all 100 with 20 ticks each, got " .. ticked)
print(string.format("Loop: 2000 writes in %.3fs (%.2f us/write)", elapsed, elapsed / 2000 * 1e6))

StudioProbe.Clear()
local churned = StudioProbe.Churn(10, 5)
-- Churn creates `count` and destroys `count` per round, so it ends empty and the
-- return value is the number created: 10 x 5.
check(churned == 50, "Churn(10, 5) creates 50, got " .. churned)
check(StudioProbe.Count() == 0, "and leaves the roster empty, got " .. StudioProbe.Count())

-- Pooling: the roster never hands out a stale record.
StudioProbe.Clear()
StudioProbe.Spawn(1)
local firstRecord = StudioProbe.Roster()[1]
StudioProbe.Despawn(1)
StudioProbe.Spawn(1)
local reusedRecord = StudioProbe.Roster()[1]
check(rawequal(firstRecord, reusedRecord), "the pool hands the same table back")
check(StudioProbe.Count() == 1, "and only one record is live after recycle")

-- ---------------------------------------------------------------------------
-- The auditor, which is what S41 and S44 assert on
-- ---------------------------------------------------------------------------
print("-- auditor --")
StudioProbe.Clear()
StudioProbe.Spawn(1)
local record = StudioProbe.Roster()[1]
local baseDesyncs = Replication.stats().desyncs
StudioProbe.Damage(1, 1)
Replication.flush()
-- The counter moves in `audit()`, not `flush()`: flush sends, audit compares the
-- shadow against the live value. Calling flush and reading `desyncs` yields the
-- number from the last audit, which is why the probe must audit explicitly.
Replication.audit()
check(
    Replication.stats().desyncs == baseDesyncs,
    "an instrumented write does not warn (desyncs " .. baseDesyncs .. " -> " .. Replication.stats().desyncs .. ")"
)
-- The alias, from outside the class: the deliberate uninstrumented write S41 wants.
local alias = record
alias.hp = 5
Replication.flush()
Replication.audit()
local afterAlias = Replication.stats().desyncs
check(afterAlias == baseDesyncs + 1, "the alias warns exactly once, got " .. (afterAlias - baseDesyncs))
Replication.audit()
check(Replication.stats().desyncs == afterAlias, "and not again on the next audit")

-- ---------------------------------------------------------------------------
-- The client half's surface
-- ---------------------------------------------------------------------------
print("-- client surface --")
-- A client is a second Services + a second Replication, as run.luau does it: the
-- registry must not be shared, or "the client saw it" would be a tautology.
local clientServices = (function()
    local chunk = assert(loadstring(fs.readFile("out/shared/Mint/Services.luau"), "@Services"))
    setfenv(chunk, setmetatable({}, { __index = getfenv() }))
    local module = chunk()
    module.set("ReplicatedStorage", storage)
    module.set("RunService", newRunService(false))
    module.set("Players", players)
    return module
end)()
local clientChunk = assert(loadstring(fs.readFile("out/shared/Mint/Replication.luau"), "@Replication"))
setfenv(clientChunk, setmetatable({
    script = { Parent = sentinelParent[sentinel(sharedMint, "Services2", "out/shared/Mint/Services.luau")] },
    require = function()
        return clientServices
    end,
    task = task,
    Instance = { new = function(className) return makeNode(className) end },
    bit32 = bit32,
    warn = function(message)
        print("client warn: " .. tostring(message))
    end,
}, { __index = getfenv() }))
local ClientReplication = clientChunk()
ClientReplication.reset()
-- Both classes: the snapshot is one batch and `apply` drops the *rest of the batch*
-- on a class key it does not know, so describing only Enemy would discard every op
-- after the StudioProbe create -- including the Enemy ones.
ClientReplication.describe(1004962635, "Enemy", { "hp", "state", "position", "loot" }, 20)
ClientReplication.describe(3723433255, "StudioProbe", { "phase", "live", "ticks" }, 20)
local seen = {}
ClientReplication.onEach(1004962635, function(replica)
    table.insert(seen, replica)
end)
-- `start` itself calls `sendReady`, so the player identity has to exist *before*
-- this line. Setting it afterwards leaves the first handshake with a nil player,
-- which the server indexes `players[...]` with -- a table-index error rather than a
-- quiet drop.
remote.firingPlayer = { Name = "ProbeClient", UserId = 1 }
ClientReplication.start({ folder = "MintRemotes" })
-- The snapshot only carries what the server has already created, so put some enemies
-- back after the last `Clear()`. Without this the client gets a batch of StudioProbe
-- records and `seen` stays empty -- which looks like a broken snapshot.
StudioProbe.Spawn(3)
Replication.flush()
-- The client sends Ready; the fake delivers it to the server's own event, which is
-- how the snapshot travels in one process. `firingPlayer` stands in for the player
-- Roblox would pass.
-- The server keeps its own OnServerEvent connection (installed by `start`); the
-- client's FireServer now reaches it with a real player, and the server answers with
-- FireClient, which this node feeds back into the client's OnClientEvent.
print("DBG storage has folder:", tostring(storage:FindFirstChild("MintRemotes") ~= nil))
print("DBG folder has remote:", tostring(remoteFolder:FindFirstChild("MintRemotes_Replication") ~= nil))
print("DBG serverEvent set:", tostring(remote.serverEvent ~= nil))
ClientReplication.sendReady()
task.wait(0.1)
-- `sendReady` retries on a timer (READY_ATTEMPTS at READY_INTERVAL); a second
-- delivery here proves the handshake is idempotent rather than relying on the
-- first one having landed before the server had anything to send.
remote.serverEvent(remote.firingPlayer)
task.wait(0.1)
print("DBG marker:", tostring(remote.marker), "fired:", tostring(remote.fired), "seen:", #seen, "clientEvent:", tostring(remote.clientEvent ~= nil), "clientOps:", ClientReplication.stats().ops)
check(#seen >= 1, "the client received a snapshot, got " .. #seen)

print(string.format(
    "stats: objects=%d ops=%d batches=%d desyncs=%d audits=%d",
    Replication.stats().objects,
    Replication.stats().ops,
    Replication.stats().batches,
    Replication.stats().desyncs,
    Replication.stats().audits
))
print(string.format("probe harness: %d failed", failures))
if failures > 0 then
    error("probe harness failed")
end
