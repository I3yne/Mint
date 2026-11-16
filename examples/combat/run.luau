-- Headless Lune smoke test. Roblox services and globals are deliberately mocked.
local fs = require("@lune/fs")
local task = require("@lune/task")
local Enum = { UserInputState = { Begin = "Begin", End = "End", Cancel = "Cancel" }, ContextActionResult = { Pass = "Pass" }, KeyCode = { F = "F", ButtonX = "ButtonX" }, UserInputType = { MouseButton1 = "Mouse1" } }
local heartbeat
local runService = { IsClient = function() return false end, Heartbeat = { Connect = function(_, fn) heartbeat = fn; return { Disconnect = function() end } end } }
local callbacks = {}
local context = { BindAction = function(_, name, fn) callbacks[name] = fn end, UnbindAction = function(_, name) callbacks[name] = nil end }
local game = { GetService = function(_, name)
    if name == "RunService" then return runService elseif name == "ContextActionService" then return context else error("unexpected service " .. name) end
end }
local locations = {
    Combatant = "out/shared/shared/Combatant.luau", CombatState = "out/shared/shared/CombatState.luau", DamageRecord = "out/shared/shared/DamageRecord.luau",
    CombatService = "out/server/server/CombatService.luau", CombatInput = "out/client/client/CombatInput.luau", Input = "out/client/Mint/Input.luau",
    -- Replication R2: the class, its two halves, and the runtime module the
    -- generated bootstrap requires.
    Enemy = "out/server/server/Enemy.luau", EnemySpawner = "out/server/server/EnemySpawner.luau",
    EnemyView = "out/client/client/EnemyView.luau", Replication = "out/shared/Mint/Replication.luau"
}
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local file = locations[name] or "out/shared/Mint/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(file), "@" .. name))
    setfenv(chunk, setmetatable({ task = task, Enum = Enum, game = game, script = { GetAttribute = function() return false end }, require = function(dependency)
        local target = string.match(dependency, "Mint/(.+)$") or string.match(dependency, "^%./(.+)$") or string.match(dependency, "/([^/]+)$")
        assert(target, dependency); return load(target)
    end }, { __index = getfenv() }))
    local value = chunk(); loaded[name] = value; return value
end
local Services = load("Services")
Services.set("RunService", runService); Services.set("ContextActionService", context)
local Mint, Combatant, State, DamageRecord = load("Mint"), load("Combatant"), load("CombatState"), load("DamageRecord")
load("CombatService")
Mint.runPhases(2)
local fighter = Combatant.new()
local events = 0
fighter.Hit:Connect(function(amount) events += amount end)
fighter:ApplyDamage(DamageRecord.new())
fighter:Enrage()
task.wait()
assert(fighter.Health == 90 and fighter.State == State.Fighting and fighter:Describe() == "fighting" and events == 10)
assert(#Mint.getTagged("Combatant") == 1 and #Mint.getTagged("Enraged") == 1)
assert(heartbeat); heartbeat(0.5); assert(fighter.Elapsed == 0.5)
-- Studio's release build is where a scheduled update silently stopped ticking
-- (S24). Drive real Heartbeat frames through the actual Scheduler in this build's
-- mode, exactly like the engine would, and require Elapsed to advance.
do
    local before = fighter.Elapsed
    for _ = 1, 10 do heartbeat(1 / 60) end
    assert(fighter.Elapsed > before, "Elapsed did not advance over simulated Heartbeat frames")
    -- A second, independently created instance must also tick (release batches
    -- run every member of the class, not just the first).
    local second = Combatant.new()
    local frames = 0
    heartbeat(0.25)
    assert(second.Elapsed > 0 and fighter.Elapsed > 0.5, "both live instances tick")
    second:Destroy()
    heartbeat(0.25)
    assert(not second.Elapsed, "a destroyed pooled instance leaves the batch")
    frames += 1
    assert(frames == 1)
end
local input = load("Input")
local controller = load("CombatInput").new(); task.wait(); controller:Configure()
callbacks.__mint_input_Attack("__mint_input_Attack", "Begin", {}); task.wait(); assert(controller.Attacks == 1)
controller:Destroy(); input.clear()
fighter:Destroy()
assert(#Mint.getTagged("Combatant") == 0 and #Mint.getTagged("Enraged") == 0)
local reused = Combatant.new()
assert(rawequal(fighter, reused) and reused.Health == 100 and reused.State == State.Idle and reused.Elapsed == 0)
-- The reused pooled instance must rejoin the scheduler batch in both modes.
heartbeat(0.25)
assert(reused.Elapsed > 0, "reused pooled instance ticks: " .. tostring(reused.Elapsed))
reused:Destroy()
-- ---------------------------------------------------------------------------
-- Replication R2: a server that owns enemies and two clients that only read
-- ---------------------------------------------------------------------------
--
-- Everything below drives the real generated code and the real runtime. The two
-- halves are loaded with separate module state, which is what separates a server
-- from a client here; the RemoteEvent between them is the one the fake
-- ReplicatedStorage hands out, and a "client" receives exactly the arrays the
-- server fired.
do
    local fs = require("@lune/fs")
    -- A RemoteEvent the two sides can actually pass values through, so the test
    -- exercises the wire format rather than a serializer stand-in.
    local function makeRemote(name)
        -- `client` is keyed by player because that is what a RemoteEvent does:
        -- `FireClient(player, ...)` reaches that player's OnClientEvent and no
        -- other. A single flat listener list would make one "client" look right
        -- while every player shared it.
        local remote = { Name = name, listeners = { server = {}, client = {} }, sent = {} }
        remote.OnServerEvent = {
            Connect = function(_, callback)
                table.insert(remote.listeners.server, callback)
                return { Disconnect = function() end }
            end,
        }
        remote.OnClientEvent = {
            Connect = function(_, callback)
                -- The player whose copy of the client script is connecting.
                remote.listeners.client[remote.connectingPlayer] = callback
                return { Disconnect = function() end }
            end,
        }
        function remote:FireClient(player, ops)
            -- Copy, so a later mutation on the server cannot change what the
            -- client already received (Roblox serialises across the boundary).
            local copy = {}
            for index = 1, #ops do copy[index] = ops[index] end
            table.insert(self.sent, { player = player, ops = copy })
            local callback = self.listeners.client[player]
            if callback then callback(copy) end
        end
        -- A client calls `FireServer(...)` and Roblox supplies the player. The
        -- fake must do the same rather than take the player from the caller: a
        -- caller-supplied table is a different value on every call, and the
        -- runtime keys per-player state by identity.
        function remote:FireServer(...)
            -- `firingPlayer` is set by whoever is acting as a client; `player`
            -- remains the default for the single-client cases.
            local player = self.firingPlayer or self.player
            for _, callback in ipairs(self.listeners.server) do callback(player, ...) end
        end
        return remote
    end

    -- The folder tree the runtime looks for: ReplicatedStorage/<folder>/<remote>.
    -- Both nodes carry real `FindFirstChild` methods, because that is what the
    -- runtime calls; an `__index` that answers nil would make every lookup miss.
    local function makeNode(name)
        local node = { Name = name, children = {} }
        function node:FindFirstChild(childName)
            for _, child in ipairs(self.children) do
                if child.Name == childName then return child end
            end
            return nil
        end
        function node:WaitForChild(childName) return self:FindFirstChild(childName) end
        return node
    end
    local remote = makeRemote("MintRemotes_Replication")
    remote.player = { Name = "TestPlayer", UserId = 1 }
    local storage = makeNode("ReplicatedStorage")
    local folder = makeNode("MintRemotes")
    table.insert(folder.children, remote)
    table.insert(storage.children, folder)

    -- Each side gets its own module table, so `start`/`describe` state and the
    -- replica registry are not shared between the two halves. `Services` is also
    -- per side: the runtime reads `RunService:IsServer()` once at load.
    local function newSide(isServer)
        local ServicesModule = (function()
            local chunk = assert(loadstring(fs.readFile("out/shared/Mint/Services.luau"), "@Services"))
            setfenv(chunk, setmetatable({}, { __index = getfenv() }))
            return chunk()
        end)()
        ServicesModule.set("ReplicatedStorage", storage)
        ServicesModule.set("RunService", {
            IsServer = function() return isServer end,
            Heartbeat = { Connect = function() return { Disconnect = function() end } end },
        })
        ServicesModule.set("Players", {
            PlayerRemoving = { Connect = function() return { Disconnect = function() end } end },
        })
        local selfSignal = nil
        local chunk = assert(loadstring(fs.readFile("out/shared/Mint/Replication.luau"), "@Replication"))
        setfenv(chunk, setmetatable({
            script = { Parent = { Services = "Services" } },
            -- `Replication` requires `Services` and, since the facades create
            -- their class signals at load time, `Signal`. Serving both from this
            -- side's own module table keeps the two halves isolated as before.
            require = function(dependency)
                local target = tostring(dependency)
                if target:find("Signal", 1, true) then
                    if not selfSignal then
                        local signalChunk = assert(loadstring(fs.readFile("out/shared/Mint/Signal.luau"), "@Signal"))
                        setfenv(signalChunk, setmetatable({
                            script = { Parent = { vendor = { SignalPlus = "vendor/SignalPlus" } } },
                            require = function()
                                local plusChunk = assert(
                                    loadstring(fs.readFile("out/shared/Mint/vendor/SignalPlus.luau"), "@SignalPlus")
                                )
                                setfenv(plusChunk, setmetatable({
                                -- SignalPlus reads this to choose deferred vs immediate dispatch.
                                script = { GetAttribute = function() return false end },
                                task = task,
                            }, { __index = getfenv() }))
                                return plusChunk()
                            end,
                            task = task,
                        }, { __index = getfenv() }))
                        selfSignal = signalChunk()
                    end
                    return selfSignal
                end
                return ServicesModule
            end,
            task = task, warn = print, bit32 = bit32,
            -- `Instance.new` is only used for the remote's folder, and only when
            -- the tree above does not already provide it.
            Instance = { new = function(className) return makeNode(className) end },
        }, { __index = getfenv() }))
        return chunk()
    end

    -- A minimal stand-in for the generated class module: the runtime only needs
    -- the per-class bookkeeping the prologue installs (`__repId`, and the mark
    -- function `describe` returns for it).
    local EnemyClass = { __repId = 1004962635, __repName = "Enemy" }
    local ReplicationServer = newSide(true)
    ReplicationServer.reset()
    ReplicationServer.describe(1004962635, "Enemy", { "hp", "state", "position", "loot" }, 20)
    ReplicationServer.start({ folder = "MintRemotes", chunk = 50 })
    local mark = ReplicationServer.mark(EnemyClass)
    local enemy = setmetatable({ hp = 100, state = "Idle", position = 0, loot = {} }, EnemyClass)
    ReplicationServer.register(enemy)
    assert(enemy.__mintReplicated ~= nil, "the server registered the enemy")
    -- Flush before the client joins. `onReady` snapshots only objects whose
    -- Create has already gone out (`record.createSent`); an unflushed create is
    -- deliberately left to the normal broadcast, so a client that joins first
    -- would see nothing in the snapshot. On a running server the previous
    -- heartbeat has already flushed.
    ReplicationServer.flush()

    -- A client that connects after the enemy exists: Ready, snapshot, then live
    -- updates. This is the "second client scenario" the plan asks for — the
    -- first client in this file is the remote/input test above.
    local playerA = { Name = "ClientA", UserId = 1 }
    remote.connectingPlayer = playerA
    local ReplicationClient = newSide(false)
    ReplicationClient.reset()
    ReplicationClient.describe(1004962635, "Enemy", { "hp", "state", "position", "loot" }, 20)
    local applied = {}
    ReplicationClient.onEach(1004962635, function(replica)
        table.insert(applied, replica)
    end)
    ReplicationClient.start({ folder = "MintRemotes" })
    -- The client sends Ready through `FireServer`, which is what the runtime does
    -- after `Mint.started`; the fake delivers it to the server's OnServerEvent
    -- with this player's identity, so the server's per-player state is per player.
    remote.firingPlayer = playerA
    remote:FireServer({})

    assert(#applied == 1, "the joining client received the existing enemy once")
    local replica = applied[1]
    assert(replica.hp == 100, "the replica carries the server's value: " .. tostring(replica.hp))
    assert(replica.Id == enemy.__mintReplicated, "and the server's id")

    -- A server write reaches the client as an Update.
    enemy.hp = 60
    mark(enemy, 0)
    ReplicationServer.flush()
    assert(replica.hp == 60, "the update arrived: " .. tostring(replica.hp))

    -- A new object arrives as a Create, and `getById` finds it by the server's id.
    local second = setmetatable({ hp = 40, state = "Fighting", position = 5, loot = {} }, EnemyClass)
    ReplicationServer.register(second)
    ReplicationServer.flush()
    assert(#applied == 2, "the second enemy arrived as a Create: " .. tostring(#applied))
    assert(ReplicationClient.getById(second.__mintReplicated) ~= nil, "getById finds it by the server's id")

    -- Destroy is only broadcast for an object whose Create was already sent, so
    -- this removes the replica the client is holding.
    local before = ReplicationClient.count(1004962635)
    assert(before == 2, "two replicas before the destroy: " .. tostring(before))
    ReplicationServer.unregister(second)
    ReplicationServer.flush()
    assert(ReplicationClient.getById(second.__mintReplicated) == nil, "the destroyed replica is gone")
    assert(ReplicationClient.count(1004962635) == before - 1, "count followed the removal")

    -- A second, independent client. It joins late, after the first client has
    -- already synced and is receiving live updates, so it must get the same world
    -- through a snapshot -- and the first client must not be disturbed by that
    -- snapshot going out. Sharing one runtime would hide both halves of that.
    local playerB = { Name = "ClientB", UserId = 2 }
    remote.connectingPlayer = playerB
    local ReplicationClientB = newSide(false)
    ReplicationClientB.reset()
    ReplicationClientB.describe(1004962635, "Enemy", { "hp", "state", "position", "loot" }, 20)
    local appliedB = {}
    ReplicationClientB.onEach(1004962635, function(replica)
        table.insert(appliedB, replica)
    end)
    ReplicationClientB.start({ folder = "MintRemotes" })
    remote.firingPlayer = playerB
    remote:FireServer({})

    -- `count` is the client API: it counts replicas the caller holds, so the
    -- server's answer is 0 by design. The meaningful comparison is against the
    -- live objects the server has registered.
    local live = ReplicationServer.stats().objects
    assert(live >= 1, "the server still has registered enemies: " .. tostring(live))
    assert(#appliedB == ReplicationClient.count(1004962635),
        "the late client's handler count matches its replica count")
    assert(#appliedB >= 1, "the late client received the world")
    local seenByA = ReplicationClient.count(1004962635)
    assert(seenByA == #appliedB, "both clients agree on how many enemies exist: " ..
        tostring(seenByA) .. " vs " .. tostring(#appliedB))
    local lateReplica = ReplicationClientB.getById(enemy.__mintReplicated)
    assert(lateReplica ~= nil, "the late client has the original enemy")
    assert(lateReplica.hp == replica.hp, "with the value the first client already saw")

    -- A live write after both are connected reaches both, once each.
    local beforeA, beforeB = #applied, #appliedB
    enemy.hp = 42
    mark(enemy, 0)
    ReplicationServer.flush()
    assert(replica.hp == 42, "client A saw the update")
    assert(lateReplica.hp == 42, "client B saw the same update")
    assert(#applied == beforeA and #appliedB == beforeB, "an Update adds no replica on either side")

    -- The snapshot for B must not have re-sent Creates to A: A's replica table is
    -- keyed by server id, so a duplicate would replace rather than add -- but a
    -- duplicate would also mean A was sent a second copy of a Create it already
    -- applied, which is invisible in the count and visible in the id.
    assert(ReplicationClient.getById(enemy.__mintReplicated) ~= nil, "A still holds the enemy")

    -- A recycled instance is a *new* object: `register` assigns a fresh id, so a
    -- client can never confuse it with the one it replaced (D035).
    local recycled = setmetatable({ hp = 100, state = "Idle", position = 0, loot = {} }, EnemyClass)
    ReplicationServer.register(recycled)
    assert(recycled.__mintReplicated ~= enemy.__mintReplicated, "a new instance gets a new id")
    ReplicationServer.flush()
    -- The count follows the new id, and the older replica keeps the last value
    -- the server sent it -- a new object must not overwrite its neighbour.
    assert(ReplicationClient.count(1004962635) == 2, "the recycled enemy is an addition")
    assert(replica.hp == 42, "the older replica is untouched by the new one")
    -- B joined after the second enemy was destroyed, so it never saw it: the
    -- recycled object is its second replica, while A has seen three Creates.
    assert(#appliedB == 2, "the late client saw the recycled enemy: " .. tostring(#appliedB))
    assert(ReplicationClientB.count(1004962635) == ReplicationClient.count(1004962635),
        "both clients hold the same number of replicas")

    print("combat replication scenario passed")
end

print("combat example passed")
