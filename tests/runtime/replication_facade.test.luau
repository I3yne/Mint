-- Reproductions for the Studio session-A replication failures, in the order a
-- client hits them. Every case loads the *generated* facade the client actually
-- loads, through a fake Roblox tree, instead of calling `describe` by hand: the
-- existing e2e passes because it registers the spec itself and starts the runtime
-- in an order that hides both bugs.
--
-- Bug 1: a client cannot resolve *any* class key. The generated facade wraps
--        `onEach`/`getAll`/`getById`/`count` and never calls `describe`, and
--        `describe` is the only thing that fills `specs`, so the first Create of
--        any class is "unknown" and the rest of the batch is dropped. That is why
--        the client reports snapshot=false forever and Ready never fires.
-- Bug 1b: the unknown-key warning must name the key *and* the classes that are
--        known, must appear once per key, and must not cost the ops after it.
-- Bug 2: the facade's signals do not exist until `start`, so a Startup handler
--        that touches `Enemy.Added` gets nil and dies at 0.000 s of the phase.
local fs = require("@lune/fs")

local failures = 0
local checks = 0
local function check(condition: boolean, message: string)
    checks += 1
    if not condition then
        failures += 1
        print("FAIL: " .. message)
    end
end

local function makeInstance(className, name)
    local instance = {
        ClassName = className,
        Name = name or "",
        children = {},
        file = nil,
        sent = {},
    }
    function instance:FindFirstChild(childName)
        for _, child in self.children do
            if child.Name == childName then
                return child
            end
        end
        return nil
    end
    function instance:WaitForChild(childName)
        return self:FindFirstChild(childName)
    end
    instance.GetAttribute = function(_, key)
        return nil
    end
    function instance:add(child)
        table.insert(self.children, child)
        child.Parent = self
        return child
    end
    instance.GetAttribute = function() return nil end
    instance.OnServerEvent = {
        Connect = function(_, callback)
            instance.onServerEvent = callback
            return { Disconnect = function() end }
        end,
    }
    instance.OnClientEvent = {
        Connect = function(_, callback)
            instance.onClientEvent = callback
            return { Disconnect = function() end }
        end,
    }
    instance.FireClient = function(_, player, ops)
        table.insert(instance.sent, { player = player, ops = ops })
    end
    instance.FireServer = function(_, ...)
        if instance.onServerEvent then
            instance.onServerEvent(instance.lastPlayer)
        end
    end
    setmetatable(instance, {
        __index = function(self, key)
            -- `game.ReplicatedStorage`, `ReplicatedStorage.SharedContent`,
            -- `script.Parent.Mint`: the dot is the child lookup, as in Roblox.
            return self:FindFirstChild(key)
        end,
    })
    return instance
end

-- One fake DataModel per case. `file` on a node is the disk file `require` loads
-- from it, so a generated facade's `require(game:GetService(...).…Replication)`
-- reaches the same runtime instance the test holds.
local function makeWorld(isServer: boolean, debug: boolean)
    local state = { warnings = {}, logs = {} }

    local Services
    do
        local chunk = assert(loadstring(fs.readFile("runtime/Services.luau"), "@Services"))
        setfenv(chunk, setmetatable({}, { __index = getfenv() }))
        Services = chunk()
    end

    local ReplicatedStorage = makeInstance("ReplicatedStorage", "ReplicatedStorage")
    Services.set("ReplicatedStorage", ReplicatedStorage)
    local heartbeat = {}
    Services.set("RunService", {
        IsServer = function() return isServer end,
        IsClient = function() return not isServer end,
        Heartbeat = {
            Connect = function(_, callback)
                table.insert(heartbeat, callback)
                return { Disconnect = function() end }
            end,
        },
    })
    Services.set("Players", {
        PlayerRemoving = { Connect = function() return { Disconnect = function() end } end },
        LocalPlayer = { Name = "Test" },
        GetPlayers = function() return {} end,
    })

    -- The layout a `mint build` emits, as Rojo sees it.
    local SharedContent = ReplicatedStorage:add(makeInstance("Folder", "SharedContent"))
    local Mint = SharedContent:add(makeInstance("Folder", "Mint"))
    local shared = SharedContent:add(makeInstance("Folder", "shared"))
    local server = SharedContent:add(makeInstance("Folder", "server"))
    Mint:add(makeInstance("ModuleScript", "Replication")).file = "runtime/Replication.luau"
    Mint:add(makeInstance("ModuleScript", "Services")).file = "runtime/Services.luau"
    Mint:add(makeInstance("ModuleScript", "Signal")).file = "runtime/Signal.luau"
    Mint:add(makeInstance("ModuleScript", "Object")).file = "runtime/Object.luau"
    Mint:add(makeInstance("ModuleScript", "Mint")).file = "runtime/Mint.luau"
    -- `MintSchedule` is generated per project rather than shipped in `runtime/`.
    Mint:add(makeInstance("ModuleScript", "MintSchedule")).file =
        "examples/combat/out/shared/Mint/MintSchedule.luau"
    Mint:add(makeInstance("ModuleScript", "Scheduler")).file = "runtime/Scheduler.luau"
    Mint:add(makeInstance("ModuleScript", "Maid")).file = "runtime/Maid.luau"
    local vendor = Mint:add(makeInstance("Folder", "vendor"))
    vendor:add(makeInstance("ModuleScript", "SignalPlus")).file = "vendor/signalplus/source/init.luau"
    shared:add(makeInstance("ModuleScript", "CombatState")).file = "examples/combat/out/shared/shared/CombatState.luau"
    server:add(makeInstance("ModuleScript", "EnemyReplica")).file =
        "examples/combat/out/shared/server/EnemyReplica.luau"
    server:add(makeInstance("ModuleScript", "StudioProbeReplica")).file =
        "examples/combat/out/shared/server/StudioProbeReplica.luau"

    local cache = {}
    local function load(node)
        if type(node) ~= "table" or node.ClassName ~= "ModuleScript" then
            error("require of a non-module: " .. tostring(node and node.Name))
        end
        if cache[node] then
            return cache[node]
        end
        local chunk = assert(loadstring(fs.readFile(node.file), "@" .. node.file))
        local env = setmetatable({
            script = node,
            game = {
                GetService = function(_, serviceName)
                    if serviceName == "ReplicatedStorage" then
                        return ReplicatedStorage
                    end
                    return Services.get(serviceName)
                end,
            },
            require = load,
            -- SignalPlus hands `task.spawn` a *thread*, not a function, so the
            -- fake has to resume whatever it is given.
            task = {
                spawn = function(fn, ...)
                    if type(fn) == "thread" then
                        return coroutine.resume(fn, ...)
                    end
                    return coroutine.resume(coroutine.create(fn), ...)
                end,
                defer = function(fn, ...)
                    if type(fn) == "thread" then
                        return coroutine.resume(fn, ...)
                    end
                    return coroutine.resume(coroutine.create(fn), ...)
                end,
                wait = function() end,
                delay = function() end,
            },
            bit32 = bit32,
            warn = function(message)
                table.insert(state.warnings, tostring(message))
            end,
            Instance = { new = function(className) return makeInstance(className, "") end },
        }, { __index = getfenv() })
        setfenv(chunk, env)
        local value = chunk()
        cache[node] = value
        return value
    end

    -- A node in the generated tree, by module name under `Mint/`. The client
    -- modules require these directly, so an end-to-end case needs the real ones.
    local function hub(name)
        return load(Mint:FindFirstChild(name))
    end

    return {
        state = state,
        tree = ReplicatedStorage,
        Replication = load(Mint:FindFirstChild("Replication")),
        require = load,
        hub = hub,
        -- Load a generated file that lives outside the tree table, as
        -- `mint build` wrote it to disk.
        requireFile = function(path)
            local node = makeInstance("ModuleScript", path)
            node.file = path
            return load(node)
        end,
        facade = function(className)
            return load(server:FindFirstChild(className))
        end,
        flush = function()
            for _, callback in heartbeat do
                callback()
            end
        end,
    }
end

-- ---------------------------------------------------------------------------
-- Bug 1: requiring a facade must make its class known to the runtime
-- ---------------------------------------------------------------------------
print("-- bug 1: a required facade registers its class --")
do
    local world = makeWorld(false, true)
    local Replication = world.Replication
    Replication.reset()
    Replication.setDebug(true)
    Replication.start({ folder = "MintRemotes", chunk = 50 })

    -- Exactly what the client bootstrap does, in its order.
    local Enemy = world.facade("EnemyReplica")
    local StudioProbe = world.facade("StudioProbeReplica")

    local seen = 0
    Replication.onEach(1004962635, function()
        seen += 1
    end)
    -- CREATE = 1, classKey, objId, mask, nilMask, v1..vn. mask=1 is field 1 (hp).
    Replication.apply({ 1, 1004962635, 1, 1, 0, 100 })
    check(seen == 1, "a Create for Enemy resolves after its facade is required, got " .. seen)
    check(Enemy.count() == 1, "and the facade counts it, got " .. Enemy.count())

    -- The probe's class: no client .mint file references it at all.
    Replication.apply({ 1, 3723433255, 2, 1, 0, "S39" })
    check(StudioProbe.count() == 1, "a Create for StudioProbe also resolves, got " .. StudioProbe.count())
    check(#world.state.warnings == 0, "no warnings, got " .. #world.state.warnings .. ": " .. table.concat(world.state.warnings, " | "))
end

-- ---------------------------------------------------------------------------
-- Bug 1b: unknown key names itself and the known classes, once per key
-- ---------------------------------------------------------------------------
print("-- bug 1b: unknown key is named, listed, and survivable --")
do
    local world = makeWorld(false, true)
    local Replication = world.Replication
    Replication.reset()
    Replication.setDebug(true)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    local Enemy = world.facade("EnemyReplica")

    -- An unknown class, then a known one, in the same batch: skipping the
    -- unknown op must leave the known one intact.
    Replication.apply({ 1, 999999, 9, 1, 0, 5, 1, 1004962635, 10, 1, 0, 100 })
    -- ...and the same unknown key again: the warning must not repeat.
    Replication.apply({ 1, 999999, 11, 1, 0, 6 })

    check(#world.state.warnings >= 1, "an unknown key warns")
    local message = world.state.warnings[1] or ""
    check(message:find("999999", 1, true) ~= nil, "the message names the key: " .. message)
    check(message:find("Enemy", 1, true) ~= nil, "and lists a class it does know: " .. message)
    check(#world.state.warnings == 1, "the same key warns once, got " .. #world.state.warnings .. ": " .. table.concat(world.state.warnings, " | "))
    -- The runtime keeps the last few problems so a stuck client can report them: a
    -- probe that only says `blocked_on=snapshot` cannot distinguish "slow" from
    -- "impossible", and Output has scrolled by the time anyone looks.
    local issues = Replication.issues()
    check(#issues >= 1, "the runtime records the issue for reporting, got " .. #issues)
    check(
        issues[#issues] ~= nil and issues[#issues]:find("999999", 1, true) ~= nil,
        "and the recorded line names the key: " .. tostring(issues[#issues])
    )
    check(#issues <= 3, "the history is bounded to 3, got " .. #issues)
    check(Enemy.count() == 1, "the known Create after it still lands, got " .. Enemy.count())
end

-- ---------------------------------------------------------------------------
-- Bug 2: the facade's signals exist at load time, before `start`
-- ---------------------------------------------------------------------------
print("-- bug 2: signals are usable from a Startup handler --")
do
    local world = makeWorld(false, true)
    local Replication = world.Replication
    Replication.reset()
    Replication.setDebug(true)

    -- Load the facade and touch every signal *before* the runtime starts. This is
    -- the ordering a `[startup]` handler runs in: facades are required, the
    -- handler connects, and only afterwards does the bootstrap call start().
    local Enemy = world.facade("EnemyReplica")

    local connections = {}
    -- The class surface: `Added`, `Removed`, and one `<Field>Changed` per field.
    -- `Destroyed`/`hpChanged` are *per replica* and are checked below, on a real
    -- replica, which is also where `EnemyView` connects them.
    local signalsExist = true
    for _, signalName in
        { "Added", "Removed", "HpChanged", "StateChanged", "PositionChanged", "LootChanged" }
    do
        local signal = Enemy[signalName]
        if signal == nil then
            signalsExist = false
        end
        check(signal ~= nil, "Enemy." .. signalName .. " exists before start")
        if signal ~= nil then
            local ok, connection = pcall(function()
                return signal:Connect(function() end)
            end)
            check(ok, "Enemy." .. signalName .. ":Connect works before start: " .. tostring(connection))
            if ok then
                table.insert(connections, { name = signalName, connection = connection })
            end
        end
    end
    local okOnEach = pcall(function()
        return Enemy.onEach(function() end)
    end)
    check(okOnEach, "Enemy.onEach works before start")

    Replication.start({ folder = "MintRemotes", chunk = 50 })
    for _, entry in connections do
        entry.connection:Disconnect()
    end
    Replication.apply({ 1, 1004962635, 1, 1, 0, 100 })
    check(Enemy.count() == 1, "and the object still replicated, got " .. Enemy.count())

    -- The per-replica surface `EnemyView` connects inside `onEach`: `Destroyed`
    -- and `<Field>Changed`, both present on a replica a batch created.
    local replica = Enemy.getAll()[1]
    check(replica ~= nil, "getAll returns the replica")
    if replica then
        local okDestroyed, destroyed = pcall(function()
            return replica.Destroyed:Connect(function() end)
        end)
        check(okDestroyed, "replica.Destroyed:Connect works: " .. tostring(destroyed))
        local okHp, hp = pcall(function()
            return replica.HpChanged:Connect(function() end)
        end)
        check(okHp, "replica.HpChanged:Connect works: " .. tostring(hp))
    end

    -- The class signals fire after the whole batch, so a handler sees a
    -- consistent world. Guarded: with the signals removed the connects above
    -- already reported, and raising here would abort the harness instead of
    -- letting it print which assertion failed.
    if signalsExist then
        local added, removed, changed = 0, 0, 0
        Enemy.Added:Connect(function()
            added += 1
        end)
        Enemy.Removed:Connect(function()
            removed += 1
        end)
        Enemy.HpChanged:Connect(function()
            changed += 1
        end)
        Replication.apply({ 1, 1004962635, 2, 1, 0, 50 })
        check(added == 1, "class Added fires once, got " .. added)
        Replication.apply({ 2, 2, 1, 0, 75 })
        check(changed == 1, "class <Field>Changed fires on update, got " .. changed)
        Replication.apply({ 3, 2 })
        check(removed == 1, "class Removed fires on destroy, got " .. removed)
    end
end

-- ---------------------------------------------------------------------------
-- The Studio ordering, end to end: run the *generated* `EnemyView` Startup handler
-- before the runtime starts
-- ---------------------------------------------------------------------------
-- This is the exact shape session A failed in, and the reason the earlier tests are
-- not enough: they connect signals themselves. Here the caller is the generated
-- `EnemyView.__on_Startup_0`, which does what the .mint source says -- `onEach` plus
-- `Added`, `Removed`, `count()` -- and it runs before `Replication.start`, exactly as
-- `Mint.runPhases` runs it in the bootstrap. `EnemyView:37` was
-- `Enemy.Added:Connect(...)` and it raised `attempt to index nil with 'Connect'`.
print("-- the generated EnemyView Startup handler, before start --")
do
    local world = makeWorld(false, true)
    local Replication = world.Replication
    Replication.reset()
    Replication.setDebug(true)

    -- Load the generated client module. It requires the facade, `Object`, `Mint` and
    -- `MintSchedule`, so the fake tree gets them; only the facade matters here.
    local Mint = world.hub("Mint")
    local Object = world.hub("Object")
    local Schedule = world.hub("MintSchedule")
    local EnemyView = world.requireFile("examples/combat/out/client/client/EnemyView.luau")

    -- `pcall` and a reported check, not an uncaught error: with the signals removed
    -- the handler raises `attempt to index nil with 'Connect'` at `EnemyView:37`,
    -- and a raise here would abort the harness before it could say which assertion
    -- failed. That is the difference between "the gate caught it" and "the gate
    -- crashed", and the control script greps for the assertion.
    local ran, problem = pcall(function()
        -- `runPhases` would call this; calling it directly keeps the ordering explicit.
        EnemyView.__on_Startup_0()
    end)
    check(
        ran,
        "the Startup handler runs before Replication.start: " .. tostring(problem)
    )
    if not ran then
        -- Nothing below can work if the handler never connected, so stop this case.
        ran = false
    end

    if ran then
        -- Once the runtime starts, the handler's connections are already in place and
        -- a batch reaches them. This is what session A never got to.
        Replication.start({ folder = "MintRemotes", chunk = 50 })
        Replication.apply({ 1, 1004962635, 1, 1, 0, 100 })
        check(EnemyView.Count() == 1, "and its count() sees the replica, got " .. tostring(EnemyView.Count()))
        local ids = EnemyView.Ids()
        check(#ids == 1 and ids[1] == 1, "and Ids() lists the replica id")
        check(EnemyView.Find(1) ~= nil, "and Find() resolves it")
        check(EnemyView.Find(2) == nil, "and Find() misses an id that does not exist")
    end
    local _ = Mint and Object and Schedule
end

print(string.format("facade harness: %d failed (%d assertions)", failures, checks))
if failures > 0 then
    error("facade harness failed")
end
