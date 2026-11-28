-- P3/P4: `@replicated` runtime, server and client halves, plus the desync
-- auditor. Everything Roblox-specific is faked through `Services`, so the wire
-- format, the flush loop, the snapshot protocol and the replica API are all
-- driven deterministically and the assertions are about bytes on the wire
-- rather than about intent.
local fs = require("@lune/fs")
local process = require("@lune/process")

local failures = 0
local checks = 0
local function check(condition, message)
    checks += 1
    if not condition then
        failures += 1
        print("FAIL: " .. message)
    end
end

local function equal(actual, expected, message)
    check(actual == expected, string.format("%s (expected %s, got %s)", message, tostring(expected), tostring(actual)))
end

-- A fake Instance with the methods the runtime uses, and a `fire` that records
-- what was sent so a test can decode the batch array.
local function makeInstance(className, name)
    local instance = {
        ClassName = className,
        Name = name or "",
        _parent = nil,
        children = {},
        onServerEvent = nil,
        onClientEvent = nil,
        sent = {},
    }
    setmetatable(instance, {
        __index = function(self, key)
            if key == "Parent" then return rawget(self, "_parent") end
            return nil
        end,
        __newindex = function(self, key, value)
            if key == "Parent" then
                rawset(self, "_parent", value)
                if value then table.insert(value.children, self) end
            else
                rawset(self, key, value)
            end
        end,
    })
    function instance:FindFirstChild(childName)
        for _, child in self.children do
            if child.Name == childName then return child end
        end
        return nil
    end
    function instance:WaitForChild(childName) return self:FindFirstChild(childName) end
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
        table.insert(instance.sent, { server = true })
        if instance.onServerEvent then instance.onServerEvent(instance.lastPlayer) end
    end
    return instance
end

-- Load the runtime against a fake service set. `loadstring` + `setfenv` is the
-- same technique net.test.luau uses: the module is loaded as a fresh chunk with
-- its own `require`, `script`, `warn` and `task`, so module state cannot leak
-- between cases and every warning can be captured.
local function loadRuntime(isServer, debug, lint)
    local state = { warnings = {}, fired = {}, reports = {}, now = 0 }
    local Services = (function()
        local chunk = assert(loadstring(fs.readFile("runtime/Services.luau"), "@Services"))
        setfenv(chunk, setmetatable({}, { __index = getfenv() }))
        return chunk()
    end)()

    local ReplicatedStorage = makeInstance("ReplicatedStorage", "ReplicatedStorage")
    Services.set("ReplicatedStorage", ReplicatedStorage)

    local heartbeatCallbacks = {}
    Services.set("RunService", {
        IsServer = function() return isServer end,
        Heartbeat = {
            Connect = function(_, callback)
                table.insert(heartbeatCallbacks, callback)
                return { Disconnect = function() end }
            end,
        },
    })

    -- PlayerRemoving handlers are kept so a test can fire a departure at the runtime.
    state.removing = {}
    local players = {
        PlayerRemoving = {
            Connect = function(_, fn)
                table.insert(state.removing, fn)
                return { Disconnect = function() end }
            end,
        },
    }
    Services.set("Players", players)

    local Task = {
        spawn = function(fn, ...) return coroutine.resume(coroutine.create(fn), ...) end,
        wait = function() end,
        delay = function() end,
    }
    local warnFn = function(message)
        table.insert(state.warnings, message)
    end
    local Replication = (function()
        local runtimeText = fs.readFile("runtime/Replication.luau")
        if process.env.MINT_SINGLETON_E2E_MUTATION == "duplicate-changed" then
            local count
            runtimeText, count = string.gsub(runtimeText, 'if signal and %(type%(new%) == "table" or previous ~= new%) then', 'if signal then')
            assert(count == 1, "duplicate Changed mutation applies")
        end
        if lint then
            -- What a debug build does to the module (R9 M4): the line for
            -- runtime lints becomes a binding to `Explain.lint`.
            local replaced
            runtimeText, replaced = string.gsub(runtimeText, "\nlocal lint[^\n]*%-%- %[mint:lint%-hook%]\n", "\nlocal lint = __lint -- [mint:lint-hook]\n")
            assert(replaced == 1, "Replication.luau has one lint line")
        end
        local chunk = assert(loadstring(runtimeText, "@Replication"))
        setfenv(chunk, setmetatable({
            __lint = lint,
            script = { Parent = { Services = "Services", Signal = "Signal" } },
            -- `Replication` requires `Services` and `Signal` (the replica facade's
            -- class signals are created when the facade loads, D088).
            require = function(path)
                -- The harness's `script` is a table whose `Services`/`Signal` children
                -- are stand-in *values*, so a require can arrive as either the name the
                -- fake parent holds (`"Services"`) or that fake module table.
                local name = if type(path) == "table" then tostring(path.__name) else tostring(path)
                if name == "Services" or path == Services then
                    return Services
                end
                if name == "Signal" then
                    if not state.signal then
                        local signalChunk = assert(loadstring(fs.readFile("runtime/Signal.luau"), "@Signal"))
                        setfenv(signalChunk, setmetatable({
                            script = { Parent = { vendor = { SignalPlus = "vendor" } } },
                            require = function()
                                local plusChunk =
                                    assert(loadstring(fs.readFile("vendor/signalplus/source/init.luau"), "@SignalPlus"))
                                setfenv(plusChunk, setmetatable({
                                    script = { GetAttribute = function() return false end },
                                    -- SignalPlus hands `task.spawn` a *thread*, so the
                                    -- real one is required; the harness's Task stub
                                    -- above is for the runtime's scheduling calls.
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
                                    },
                                }, { __index = getfenv() }))
                                return plusChunk()
                            end,
                            task = task,
                        }, { __index = getfenv() }))
                        state.signal = signalChunk()
                    end
                    return state.signal
                end
                assert(false, "unexpected require " .. name)
            end,
            task = Task,
            time = function() return state.now end,
            print = function(message) table.insert(state.reports, message) end,
            warn = warnFn,
            -- Lune has no Instance global; the fake tree is what the runtime
            -- parents its remote into.
            Instance = { new = function(className) return makeInstance(className, "") end },
            bit32 = bit32,
        }, { __index = getfenv() }))
        return chunk()
    end)()

    Replication.setDebug(debug)
    -- Let tests reach the remote and fire the flush by hand; the Heartbeat
    -- callback list is what the runtime registered.
    state.replicatedStorage = ReplicatedStorage
    state.flush = function(dt)
        for _, callback in heartbeatCallbacks do callback(dt or 0.05) end
    end
    state.remote = function()
        local folder = ReplicatedStorage:FindFirstChild("MintRemotes")
        return folder and folder:FindFirstChild("MintRemotes_Replication")
    end
    state.warnings = state.warnings
    return Replication, state
end

print("replication runtime tests")
print("P3: server flush, coalescing and wire format")
do
    local Replication, env = loadRuntime(true, false)
    Replication.reset()
    Replication.setDebug(false)
    Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 2 })

    local class = { __repId = 7, __repName = "Enemy" }
    local mark = Replication.mark(class)
    check(type(mark) == "function", "mark returns a function")

    local object = setmetatable({ hp = 100, pos = 5 }, class)
    Replication.register(object)
    check(Replication.stats().objects == 1, "register counts the object")

    -- No player has sent Ready, so a flush reaches nobody.
    Replication.flush()
    equal(#env.replicatedStorage.children, 1, "the runtime creates one folder")
    local remote = env.replicatedStorage.children[1].children[1]
    check(remote ~= nil and remote.Name == "MintRemotes_Replication", "remote is named after the folder")

    -- A fresh registration is flushed as one Create carrying every field.
    Replication.flush()
    equal(#remote.sent, 0, "no player, no batch")
end

print("P3: create carries pristine values, update is coalesced")
do
    local Replication, env = loadRuntime(true, true)
    Replication.reset()
    Replication.setDebug(true)
    Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })

    local class = { __repId = 7, __repName = "Enemy" }
    local mark = Replication.mark(class)

    local player = {}
    local object = setmetatable({ hp = 100, pos = 5 }, class)
    -- Registration before the player is known: the object is new, so the Create
    -- is built at the next flush from current values.
    Replication.register(object)
    object.hp = 42
    mark(object, 0)

    local remote = env.replicatedStorage.children[1].children[1]
    -- Ready before any flush: the object is registered but its Create has not
    -- been sent, so it is *not* snapshot material (3.7.2). The player gets
    -- SNAPSHOT_DONE and will receive the object through the normal broadcast.
    remote.onServerEvent(player)
    equal(#remote.sent, 1, "Ready with nothing flushed sends one message")
    equal(remote.sent[1].ops[1], 4, "and that message is SNAPSHOT_DONE")

    -- The next flush builds the Create from *current* values, so the 42 written
    -- after registration rides the Create instead of being lost.
    Replication.flush()
    equal(#remote.sent, 2, "the flush sends the Create")
    local ops = remote.sent[2].ops
    equal(ops[1], 1, "the op is CREATE")
    equal(ops[2], 7, "the class key is the class id")
    equal(ops[4], 3, "both fields are in the mask")
    equal(ops[5], 0, "no nil fields")
    equal(ops[6], 42, "the Create carries the current value, not the initial one")
    equal(ops[7], 5, "and the untouched field")
end

print("P3: dirty bits coalesce into one Update per object")
do
    local Replication, env = loadRuntime(true, true)
    Replication.reset()
    Replication.setDebug(true)
    Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    local class = { __repId = 7, __repName = "Enemy" }
    local mark = Replication.mark(class)
    local object = setmetatable({ hp = 1, pos = 2 }, class)
    Replication.register(object)
    local remote = env.replicatedStorage.children[1].children[1]
    local player = {}
    remote.onServerEvent(player) -- the player is now synced
    Replication.flush() -- and the Create reaches it

    object.hp = 10
    mark(object, 0)
    object.hp = 20
    mark(object, 0)
    object.pos = 30
    mark(object, 1)
    Replication.flush()
    -- The last message is this flush's batch: the snapshot Create was sent
    -- before these writes, so the final message must be the Update.
    local ops = remote.sent[#remote.sent].ops
    equal(ops[1], 2, "one UPDATE op")
    equal(ops[3], 3, "both dirty fields are in one mask")
    equal(ops[4], 0, "no nils")
    equal(ops[5], 20, "the latest value wins")
    equal(ops[6], 30, "and the second field")
    equal(#ops, 6, "one Update, not three")
end

print("P3: a nil field uses nilMask and omits its slot")
do
    local Replication, env = loadRuntime(true, false)
    Replication.reset()
    Replication.describe(9, "Opt", { "a", "b" }, 20)
    Replication.start({ folder = "R", chunk = 50 })
    local class = { __repId = 9, __repName = "Opt" }
    local mark = Replication.mark(class)
    local object = setmetatable({ a = 1, b = 2 }, class)
    Replication.register(object)
    Replication.flush()
    local remote = env.replicatedStorage.children[1].children[1]
    local heldPlayer = {}
    remote.onServerEvent(heldPlayer)
    object.b = nil
    mark(object, 1)
    Replication.flush()
    local ops = remote.sent[#remote.sent].ops
    equal(ops[3], 2, "the dirty field is b")
    equal(ops[4], 2, "and it is in nilMask")
    equal(#ops, 4, "the nil slot is omitted, not written as nil")
end

print("P3: destroy before the first flush sends nothing")
do
    local Replication, env = loadRuntime(true, false)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    local class = { __repId = 7, __repName = "Enemy" }
    Replication.mark(class)
    local object = setmetatable({ hp = 1 }, class)
    Replication.register(object)
    Replication.unregister(object)
    Replication.flush()
    local remote = env.replicatedStorage.children[1].children[1]
    equal(#remote.sent, 0, "a create cancelled before any flush is never sent")
end

print("P3: a recycled object gets a new id")
do
    local Replication, env = loadRuntime(true, false)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    local class = { __repId = 7, __repName = "Enemy" }
    Replication.mark(class)
    local object = setmetatable({ hp = 1 }, class)
    Replication.register(object)
    local firstId = rawget(object, "__mintReplicated")
    Replication.flush()
    Replication.unregister(object)
    Replication.register(object)
    local secondId = rawget(object, "__mintReplicated")
    check(secondId ~= firstId, "a re-registered object gets a fresh id")
    check(secondId > firstId, "ids increase and are never reused")
end

print("P4: the client applies a batch after the whole batch is in")
do
    local Replication = loadRuntime(false, false)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp" }, 20)
    Replication.setDebug(false)
    local added = {}
    local changed = {}
    -- Replica signals are created lazily per field, so the test drives the
    -- class-level registries the facade wraps.
    Replication.apply({ 1, 7, 1, 1, 0, 100 })
    local replica = Replication.getById(1)
    check(replica ~= nil, "Create makes a replica")
    equal(replica.hp, 100, "the replica carries the value")
    equal(replica.Id, 1, "the replica carries its id")
    Replication.apply({ 2, 1, 1, 0, 200 })
    equal(replica.hp, 200, "Update writes the new value")
    Replication.apply({ 3, 1 })
    check(Replication.getById(1) == nil, "Destroy removes the replica")
end

print("P4: debug replicas reject writes at the caller")
do
    local Replication = loadRuntime(false, true)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp" }, 20)
    Replication.setDebug(true)
    Replication.apply({ 1, 7, 1, 1, 0, 100 })
    local replica = Replication.getById(1)
    local ok, message = pcall(function()
        replica.hp = 999
    end)
    check(not ok, "a write to a replica raises")
    check(
        tostring(message):find("read%-only") ~= nil,
        "the message says the field is read-only, got: " .. tostring(message)
    )
end

print("P5: the auditor warns once for an uninstrumented write")
do
    local Replication = loadRuntime(true, true)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    Replication.setDebug(true)
    local class = { __repId = 7, __repName = "Enemy" }
    Replication.mark(class)
    local object = setmetatable({ hp = 1 }, class)
    Replication.register(object)
    Replication.flush()
    -- A write that no instrumentation saw: this is exactly the alias case.
    object.hp = 99
    local first = Replication.audit()
    check(first >= 1, "the auditor finds the desync")
    local second = Replication.audit()
    equal(second, 0, "and warns once per class and field, not every pass")
    equal(Replication.stats().desyncs, 1, "the counter counts the warning once")
end

print("P5: release allocates no shadow and audits nothing")
do
    -- The auditor and the shadow copy are the two pieces of debug-only work on a
    -- replicated object. A release build must not do either, because a project
    -- that ships debug instrumentation by accident pays for it forever.
    local Replication = loadRuntime(true, false)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    Replication.setDebug(false)
    local class = { __repId = 7, __repName = "Enemy" }
    Replication.mark(class)
    local object = setmetatable({ hp = 1 }, class)
    Replication.register(object)
    equal(Replication.audit(), 0, "audit is a no-op in release")
    equal(Replication.stats().audits, 0, "and does not even count a pass")
    object.hp = 999 -- an uninstrumented write would be a desync in debug
    equal(Replication.audit(), 0, "a desync is not detected in release")
end

print("P5: a batch larger than the limit is split on op boundaries")
do
    local Replication, env = loadRuntime(true, false)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp" }, 20)
    -- A limit of 8 values holds exactly one Create of one field (5 header values
    -- plus 1), so two Creates must become two messages. An op is never split: a
    -- half-Create would be unparseable on the far side.
    Replication.start({ folder = "MintRemotes", chunk = 50, maxBatchValues = 8 })
    local class = { __repId = 7, __repName = "Enemy" }
    local mark = Replication.mark(class)
    local remote = env.replicatedStorage.children[1].children[1]
    local heldPlayer = {}
    remote.onServerEvent(heldPlayer)
    for index = 1, 2 do
        local object = setmetatable({ hp = index }, class)
        Replication.register(object)
    end
    Replication.flush()
    check(#remote.sent > 2, "two Creates over the limit became several messages")
    local creates = 0
    for _, message in ipairs(remote.sent) do
        local ops = message.ops
        if ops[1] == 1 then creates += 1 end
        check(#ops <= 8, "no message exceeds the value limit (" .. #ops .. ")")
    end
    equal(creates, 2, "each Create is still whole, in its own message")
end

print("P5b: UPDATE batches over the limit are split on op boundaries, never mid-op")
do
    -- The splitter used to read an UPDATE's mask from the id slot, so its op lengths
    -- were wrong. A wrong length only shows where a split lands inside an op, which
    -- depends on the limit, the object count and how many fields are dirty, so this
    -- sweeps all three. Every message must walk cleanly by the wire layout and end on
    -- an op boundary, and every UPDATE must arrive exactly once.
    for limit = 5, 13 do
        for count = 2, 5 do
            for dirtyFields = 1, 2 do
                local Replication, env = loadRuntime(true, false)
                Replication.reset()
                Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
                Replication.start({ folder = "MintRemotes", chunk = 50, maxBatchValues = limit })
                local class = { __repId = 7, __repName = "Enemy" }
                local mark = Replication.mark(class)
                local remote = env.replicatedStorage.children[1].children[1]
                local heldPlayer = {}
                remote.onServerEvent(heldPlayer)
                local objects = {}
                for index = 1, count do
                    local object = setmetatable({ hp = index, pos = index }, class)
                    Replication.register(object)
                    objects[index] = object
                end
                Replication.flush()
                remote.sent = {}
                for index, object in ipairs(objects) do
                    object.hp = 100 + index
                    mark(object, 0)
                    if dirtyFields == 2 then
                        object.pos = 200 + index
                        mark(object, 1)
                    end
                end
                Replication.flush()
                local label = string.format("limit=%d count=%d dirty=%d", limit, count, dirtyFields)
                local updates = 0
                for _, message in ipairs(remote.sent) do
                    local ops = message.ops
                    local index = 1
                    local walkOk = true
                    while index <= #ops do
                        if ops[index] ~= 2 then
                            walkOk = false
                            break
                        end
                        local effective = bit32.band(ops[index + 2], bit32.bnot(ops[index + 3]))
                        local bits = 0
                        for bit = 0, 31 do
                            if bit32.band(effective, bit32.lshift(1, bit)) ~= 0 then
                                bits += 1
                            end
                        end
                        index += 4 + bits
                        updates += 1
                    end
                    check(walkOk and index - 1 == #ops, label .. ": a message ends on an op boundary")
                    check(#ops <= math.max(limit, 4 + dirtyFields * 2), label .. ": no message exceeds the limit")
                end
                equal(updates, count, label .. ": each UPDATE arrives exactly once")
            end
        end
    end
end

print("P6: a flush splits the batch once, and every player receives the same pieces")
do
    -- Identity, not content: a per-player rebuild sends equal values in different
    -- tables, which a content check cannot tell from the shared split. The rebuild
    -- cost about a third of a flush at four players (bench, PROGRESS.md).
    local Replication, env = loadRuntime(true, false)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    local class = { __repId = 7, __repName = "Enemy" }
    local mark = Replication.mark(class)
    local remote = env.replicatedStorage.children[1].children[1]
    local first, second = {}, {}
    remote.onServerEvent(first)
    remote.onServerEvent(second)
    local objects = {}
    for index = 1, 1000 do
        local object = setmetatable({ hp = index, pos = index }, class)
        Replication.register(object)
        objects[index] = object
    end
    Replication.flush()
    for _, object in ipairs(objects) do
        object.hp = 500
        mark(object, 0)
        object.pos = 600
        mark(object, 1)
    end
    remote.sent = {}
    Replication.flush()
    local toFirst, toSecond = {}, {}
    for _, message in ipairs(remote.sent) do
        if message.player == first then
            table.insert(toFirst, message.ops)
        elseif message.player == second then
            table.insert(toSecond, message.ops)
        end
    end
    equal(#toFirst, #toSecond, "both players get the same number of pieces")
    check(#toFirst > 1, "the 1000-object batch is split into more than one piece")
    local shared = #toFirst == #toSecond
    for index = 1, #toFirst do
        if toFirst[index] ~= toSecond[index] then shared = false end
    end
    check(shared, "every piece is one table, shared by both players (split once per flush)")
end

print("P3: a syncing player's filtered batch keeps every Create intact")
do
    -- `filterFor` runs for a player still receiving its snapshot, and its output
    -- is parsed by `apply`, so a Create must survive it byte for byte. It used to
    -- read the id from the mask slot (`+3` rather than `+2`), so it stored
    -- `synced[mask]`, mistook the nilMask for the mask and the first value for the
    -- nilMask, and advanced 5 + popcount(garbage) values — landing past the Create
    -- and silently truncating the rest of the batch. Measured on this scenario:
    -- the old code sent 5 values for two Creates and dropped the second object
    -- entirely; the correct batch is 14.
    local Replication, env = loadRuntime(true, true)
    Replication.reset()
    Replication.setDebug(true)
    Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
    -- One chunk holds 50 objects, so 60 pending leaves the player syncing after
    -- the first chunk arrives.
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    local class = { __repId = 7, __repName = "Enemy" }
    for index = 1, 60 do
        Replication.register(setmetatable({ hp = index, pos = index }, class))
    end
    Replication.flush()
    local remote = env.replicatedStorage.children[1].children[1]
    local player = {}
    remote.onServerEvent(player)
    local afterReady = #remote.sent
    check(afterReady >= 1, "the snapshot sends at least one chunk")

    -- Two objects created while the player is still syncing: this batch reaches
    -- them only through the filter.
    local lateA = setmetatable({ hp = 99, pos = 77 }, class)
    local lateB = setmetatable({ hp = 55, pos = 66 }, class)
    Replication.register(lateA)
    Replication.register(lateB)
    Replication.flush()
    check(#remote.sent > afterReady, "the filtered batch is sent")
    local ops = remote.sent[#remote.sent].ops
    equal(#ops, 14, "both Creates survive the filter (2 x 5 header + 2 values)")
    equal(ops[1], 1, "the first op is a CREATE")
    equal(ops[2], 7, "the class key")
    equal(ops[3], lateA.__mintReplicated, "the first id, not the mask")
    check(bit32.band(ops[4], 3) == 3, "both fields are in the mask")
    equal(ops[5], 0, "no nil fields")
    equal(ops[6], 99, "the first value")
    equal(ops[7], 77, "the second value")
    -- The second Create is what the off-by-one dropped: it never appeared at all.
    equal(ops[8], 1, "the second op is also a CREATE")
    equal(ops[10], lateB.__mintReplicated, "with its own id")
    equal(ops[13], 55, "and its own values")
    equal(ops[14], 66, "including the last one")
end

print("P4d: Destroyed reaches its handlers in a debug build (the replica is a proxy)")
do
    -- P4 runs the release path, where the replica is the raw table. A debug build
    -- hands out a write-guard proxy, and `rawget(proxy, "Destroyed")` is nil there, so
    -- the per-replica handlers were never called. Session A's clients are debug, so
    -- the probe saw `destroyed=none` while `Removed` (class level) fired correctly.
    local Replication = loadRuntime(false, true)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    Replication.apply({ 1, 7, 1, 3, 0, 100, 5 })
    local replica = Replication.getById(1)
    check(replica ~= nil, "debug: the replica exists")
    local destroyed, removed = 0, 0
    replica.Destroyed:Connect(function(value)
        destroyed += 1
        check(value ~= nil and value.Id == 1, "debug: Destroyed passes the replica")
    end)
    Replication.removed(7, function()
        removed += 1
    end)
    Replication.apply({ 3, 1 })
    Replication.flush()
    equal(destroyed, 1, "debug: Destroyed fired once")
    equal(removed, 1, "debug: class Removed fired once")
    check(Replication.getById(1) == nil, "debug: the replica is gone from getById")
end

print("Replica signals support Once and cancellation for Trove")
for _, debugMode in { false, true } do
    local Replication = loadRuntime(false, debugMode)
    Replication.reset(); Replication.describe(7, "Enemy", { "hp" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    Replication.apply({ 1, 7, 1, 1, 0, 100 })
    local replica = Replication.getById(1)
    local changes, cancelled, destroyed = 0, 0, 0
    replica.HpChanged:Once(function() changes += 1 end)
    local connection = replica.HpChanged:Once(function() cancelled += 1 end)
    connection:Disconnect()
    replica.Destroyed:Once(function() destroyed += 1 end)
    Replication.apply({ 2, 1, 1, 0, 90 })
    Replication.apply({ 2, 1, 1, 0, 80 })
    Replication.apply({ 3, 1 })
    equal(changes, 1, "Once receives only the first change")
    equal(cancelled, 0, "disconnected Once receives nothing")
    equal(destroyed, 1, "Destroyed Once fires")
end

print("P4: Destroyed and per-field Changed reach their handlers")
do
    -- Both of these were documented and both were silently dead: `Destroyed`
    -- returned a handle and dropped the callback, and the `<Field>Changed` list was
    -- never created, so `applyValues` looked up nil and fired nothing. A probe built
    -- on them would have reported PASS for reasons unrelated to replication.
    local Replication = loadRuntime(false, false)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    Replication.apply({ 1, 7, 1, 3, 0, 100, 5 })
    local replica = Replication.getById(1)
    check(replica ~= nil, "the replica exists")

    local destroyed = 0
    replica.Destroyed:Connect(function(value)
        destroyed += 1
        check(value ~= nil, "Destroyed passes the replica")
    end)

    local changes = {}
    replica.HpChanged:Connect(function(new, old)
        table.insert(changes, { new = new, old = old })
    end)

    -- An Update is {UPDATE, id, mask, nilMask, values...} -- the id comes second.
    -- With hp in the mask (bit 0), the Changed signal fires with both values after
    -- the batch is applied.
    Replication.apply({ 2, 1, 1, 0, 90 })
    equal(#changes, 1, "HpChanged fired once")
    equal(changes[1].new, 90, "with the new value")
    equal(changes[1].old, 100, "and the old one")

    -- A field not in the mask must not fire: mask bit 1 is `pos`, so hp is untouched.
    Replication.apply({ 2, 1, 2, 0, 77 })
    equal(#changes, 1, "an untouched field fires nothing")

    -- Destroy fires both the replica's own handler and the class Removed list.
    local removed = 0
    Replication.removed(7, function() removed += 1 end)
    Replication.apply({ 3, 1 })
    equal(destroyed, 1, "Destroyed fired")
    equal(removed, 1, "and Removed fired too")
    check(Replication.getById(1) == nil, "the replica is gone")
end

print("P5: config overrides reach the runtime")
do
    local Replication, env = loadRuntime(true, false)
    Replication.reset()
    Replication.describe(7, "Enemy", { "hp" }, 20)
    Replication.start({ folder = "Custom", chunk = 7, rate = 5, maxBatchValues = 99, audit = 0 })
    local folder = env.replicatedStorage:FindFirstChild("Custom")
    check(folder ~= nil, "the folder name comes from the config")
end

print("P4: two clients see the same world through one transport")
do
    -- The other cases drive one side at a time. This wires a real server runtime
    -- to two real client runtimes over a transport that records what each player
    -- received, so the assertions are about two independent replica sets built
    -- from the same wire bytes -- which is the only way a per-player bug (leaking
    -- one player's filter, one player's snapshot position, one player's ids) can
    -- show up. `FireClient` was already player-addressed in the fake.
    local server, serverEnv = loadRuntime(true, true)
    server.reset()
    server.describe(7, "Enemy", { "hp", "pos" }, 20)
    server.start({ folder = "MintRemotes", chunk = 50 })
    local remote = serverEnv.replicatedStorage.children[1].children[1]

    local alice = { Name = "Alice", UserId = 1 }
    local bob = { Name = "Bob", UserId = 2 }

    -- Two independent client runtimes, each with its own replica table and its
    -- own remote instance. `start()` is what connects OnClientEvent, so a client
    -- that only calls `apply` by hand is not exercising the delivery path at all.
    local clients, clientRemotes = {}, {}
    for _, player in { alice, bob } do
        local client, clientEnv = loadRuntime(false, true)
        client.reset()
        client.describe(7, "Enemy", { "hp", "pos" }, 20)
        client.start({ folder = "MintRemotes", chunk = 50 })
        clients[player.Name] = client
        -- The client created its own remote under its own fake ReplicatedStorage;
        -- that instance is the one its OnClientEvent is connected to.
        clientRemotes[player.Name] = clientEnv.replicatedStorage.children[1].children[1]
        check(clientRemotes[player.Name].onClientEvent ~= nil, player.Name .. " connected OnClientEvent")
    end

    -- The transport: a batch addressed to one player reaches that player's
    -- OnClientEvent, exactly as FireClient would. `sendReady` already fired
    -- during each client's start, so it must be swallowed here.
    local delivered = { Alice = {}, Bob = {} }
    remote.FireClient = function(_, player, ops)
        local target = clientRemotes[player.Name]
        check(target ~= nil, "a batch was directed at a known player")
        table.insert(delivered[player.Name], ops)
        target.onClientEvent(ops)
    end

    local class = { __repId = 7, __repName = "Enemy" }
    local mark = server.mark(class)
    local a = setmetatable({ hp = 10, pos = 1 }, class)
    local b = setmetatable({ hp = 20, pos = 2 }, class)
    server.register(a)
    server.register(b)
    server.flush()

    -- Both join before anything is broadcast, so both get the snapshot. The
    -- clients already sent Ready during their own start(); join them now that the
    -- transport is wired.
    remote.onServerEvent(alice)
    remote.onServerEvent(bob)
    -- The runtime only snapshots flushed objects; the pending broadcast from
    -- register+flush above has already been sent, so nothing is left pending.
    server.flush()

    for _, name in { "Alice", "Bob" } do
        local replica = clients[name].getById(a.__mintReplicated)
        check(replica ~= nil, name .. " received the first object")
        check(replica.hp == 10, name .. " has the first object's value")
        check(clients[name].getById(b.__mintReplicated) ~= nil, name .. " received the second")
    end

    -- A broadcast after both are ready reaches both, and each applies it once.
    -- The marker is the one the `reactive` rewrite calls after a write, so this is
    -- the same path generated code takes; a bare table write is invisible here.
    a.hp = 77
    mark(a, 0)
    server.flush()
    for _, name in { "Alice", "Bob" } do
        check(clients[name].getById(a.__mintReplicated).hp == 77, name .. " saw the update")
    end
    -- No double delivery: the update arrived in exactly one batch per client.
    local updatesForAlice = 0
    for _, ops in delivered.Alice do
        if ops[1] == 2 then updatesForAlice += 1 end
    end
    equal(updatesForAlice, 1, "Alice applied the update exactly once")

    -- Destroying reaches both; the replica is gone for each independently.
    server.unregister(b)
    server.flush()
    for _, name in { "Alice", "Bob" } do
        check(clients[name].getById(b.__mintReplicated) == nil, name .. " saw the destroy")
    end
end

-- Round 3 design spike: separately compiled component-like functions cannot
-- know a host's field bit. Exercise the actual runtime in both modes, not a
-- substitute implementation. These are hand-written Luau models, not compiler
-- coverage of the still-unimplemented component syntax.
print("R3 spike: required host function instruments writes; direct writes do not")
for _, isDebug in { false, true } do
    local Replication, env = loadRuntime(true, isDebug)
    Replication.reset()
    Replication.setDebug(isDebug)
    Replication.describe(770, "SpikeEnemy", { "position", "hp" }, 20)
    Replication.start({ folder = "MintRemotes", chunk = 50 })
    local class = { __repId = 770, __repName = "SpikeEnemy" }
    local mark = Replication.mark(class)
    local object = setmetatable({ position = 0, hp = 100 }, class)
    Replication.register(object)
    local remote = env.replicatedStorage.children[1].children[1]
    local player = {} -- retained: runtime player keys are weak
    remote.onServerEvent(player)
    Replication.flush()
    local function hostDamage(amount)
        object.hp -= amount
        mark(object, 1) -- host knows hp is bit 1, not bit 0
    end
    local function componentDamage(requiredHostFunction, amount)
        requiredHostFunction(amount)
    end
    local before = #remote.sent
    componentDamage(hostDamage, 20)
    Replication.flush()
    equal(#remote.sent, before + 1, "host function sends an update in debug=" .. tostring(isDebug))
    local ops = remote.sent[#remote.sent].ops
    equal(ops[1], 2, "host function produces UPDATE")
    equal(ops[3], 2, "host function marks the host-specific hp bit")
    equal(ops[5], 80, "host function sends new hp")
    -- Negative control: a component assigning the field directly produces no
    -- Update. In release there is no debug auditor to warn about the desync.
    before = #remote.sent
    object.hp = 70
    Replication.flush()
    equal(#remote.sent, before, "uninstrumented component-like write sends no update")
end

-- Opt-in: `MINT_BENCH=1 tools/lune run tests/runtime/replication.test.luau`. Times the
-- server's `Replication.flush()` alone (os.clock, CPU time) with every object dirty,
-- which is the case S46 drives: 20 passes a second over 1000 objects. Not a gate:
-- timings depend on the machine. The numbers are reported in docs/PROGRESS.md.
if process.env.MINT_BENCH == "1" then
    for _, case in { { 100, 1 }, { 1000, 1 }, { 1000, 4 } } do
        local count, players = case[1], case[2]
        local Replication, env = loadRuntime(true, false)
        Replication.reset()
        Replication.describe(7, "Enemy", { "hp", "pos" }, 20)
        Replication.start({ folder = "MintRemotes", chunk = 50 })
        local class = { __repId = 7, __repName = "Enemy" }
        local mark = Replication.mark(class)
        local remote = env.replicatedStorage.children[1].children[1]
        -- Held for the whole run: the runtime's `players` table is weak-keyed.
        local heldPlayers = {}
        for _ = 1, players do
            local player = {}
            table.insert(heldPlayers, player)
            remote.onServerEvent(player)
        end
        local objects = {}
        for index = 1, count do
            local object = setmetatable({ hp = index, pos = index }, class)
            Replication.register(object)
            objects[index] = object
        end
        Replication.flush()
        local samples = {}
        local values = 0
        local messages = 0
        for iteration = 1, 200 do
            for _, object in ipairs(objects) do
                object.hp = iteration
                mark(object, 0)
                object.pos = iteration
                mark(object, 1)
            end
            remote.sent = {}
            local started = os.clock()
            Replication.flush()
            table.insert(samples, (os.clock() - started) * 1e6)
            for _, message in ipairs(remote.sent) do
                messages += 1
                values += #message.ops
            end
        end
        table.sort(samples)
        local total = 0
        for _, sample in ipairs(samples) do
            total += sample
        end
        print(string.format(
            "BENCH flush objects=%d players=%d dirty_fields=2 flushes=%d mean_us=%.1f p95_us=%.1f max_us=%.1f messages_per_flush=%.1f values_per_flush=%.0f",
            count, players, #samples, total / #samples, samples[math.floor(#samples * 0.95)], samples[#samples],
            messages / #samples, values / #samples))
    end
end

print("P7: a player who leaves mid-snapshot drops its state and gets nothing more")
do
    -- S47b's runtime half. A join snapshot is spread over many chunks, so a player can
    -- leave while it is still in progress. The server must forget that player at once
    -- (no tracked state, no more sends to it), keep serving the player who stayed, and
    -- count the drop, so the probe can tell "dropped mid-snapshot" from "never joined".
    local server, serverState = loadRuntime(true, true)
    server.reset()
    server.describe(7, "Enemy", { "hp", "pos" }, 20)
    server.start({ folder = "MintRemotes", chunk = 50 })
    local remote = serverState.replicatedStorage.children[1].children[1]
    local class = { __repId = 7, __repName = "Enemy" }
    local mark = server.mark(class)
    local objects = {}
    for index = 1, 120 do
        local object = setmetatable({ hp = index, pos = index }, class)
        server.register(object)
        objects[index] = object
    end
    server.flush()

    local alice, bob = { Name = "Alice", UserId = 1 }, { Name = "Bob", UserId = 2 }
    local sentTo = { Alice = 0, Bob = 0 }
    remote.FireClient = function(_, player)
        sentTo[player.Name] = sentTo[player.Name] + 1
    end
    remote.onServerEvent(alice)
    remote.onServerEvent(bob)

    local before = server.stats()
    check(before.trackedPlayers == 2, "two players are tracked after both are ready, got " .. before.trackedPlayers)
    check(before.syncingPlayers == 2, "both are mid-snapshot (120 objects, chunk 50), got " .. before.syncingPlayers)

    -- Alice leaves while her snapshot is still in progress.
    for _, fn in serverState.removing do fn(alice) end
    local after = server.stats()
    check(after.trackedPlayers == 1, "the leaver's state is dropped; one player remains tracked, got " .. after.trackedPlayers)
    check(after.droppedWhileSyncing == 1, "the drop is counted as mid-snapshot, got " .. after.droppedWhileSyncing)
    check(after.syncingPlayers == 1, "only Bob is still syncing, got " .. after.syncingPlayers)

    -- Updates after the leave reach Bob and never Alice.
    local aliceBefore, bobBefore = sentTo.Alice, sentTo.Bob
    for _, object in objects do
        object.hp = object.hp + 1000
        mark(object, 0)
    end
    server.flush()
    check(sentTo.Alice == aliceBefore, "nothing is sent to the player who left, got " .. (sentTo.Alice - aliceBefore) .. " more")
    check(sentTo.Bob > bobBefore, "the player who stayed still receives updates after the leave")
end

print("R3 singleton registration reserves stable, disjoint identities")
for _, isDebug in { false, true } do
    local runtime = loadRuntime(true, isDebug)
    runtime.reset()
    runtime.setDebug(isDebug)
    runtime.describe(7, "World", { "score" }, 20)
    runtime.describe(8, "Enemy", { "hp" }, 20)
    local world = { score = 1 }
    equal(runtime.registerSingleton(7, world), 4294967303, "fixed singleton id")
    equal(runtime.registerSingleton(7, world), 4294967303, "idempotent singleton registration")
    local enemy = setmetatable({ hp = 5 }, { __repId = 8 })
    runtime.register(enemy)
    equal(enemy.__mintReplicated, 1, "singleton does not consume instance id")
    check(not pcall(runtime.registerSingleton, 7, {}), "duplicate singleton is rejected")
    check(not pcall(runtime.registerSingleton, 4294967296, {}), "class key range is enforced")
    check(not pcall(runtime.unregister, world), "singleton cannot be unregistered")
    runtime.reset()
    runtime.describe(7, "World", { "score" }, 20)
    equal(runtime.registerSingleton(7, {}), 4294967303, "reset preserves deterministic id")
end

print("R3 singleton snapshots lead and survive pre-flush joins")
for _, isDebug in { false, true } do
    local server, env = loadRuntime(true, isDebug)
    server.reset()
    server.describe(8, "Enemy", { "hp" }, 20)
    server.describe(7, "World", { "score" }, 20)
    server.describe(9, "Clock", { "tick" }, 20)
    server.start({ chunk = 1 })
    local enemy = setmetatable({ hp = 3 }, { __repId = 8 })
    server.register(enemy)
    server.flush() -- ordinary snapshot material
    local world, clock = { score = 1 }, { tick = 2 }
    local wid = server.registerSingleton(7, world)
    local cid = server.registerSingleton(9, clock)
    local mark = server.mark({ __repId = 7 })
    local remote = env.remote()
    local a, b = {}, {}
    remote.onServerEvent(a)
    remote.onServerEvent(b)
    remote.onServerEvent(a) -- Ready retries must not restart a singleton snapshot
    equal(#remote.sent, 2, "duplicate Ready does not restart snapshot")
    equal(remote.sent[1].ops[3], wid, "first snapshot starts with singleton")
    equal(remote.sent[2].ops[3], wid, "second client also sees singleton first")
    world.score = 10
    mark(world, 0)
    server.flush() -- snapshot must not suppress this intervening change
    env.flush() -- second singleton chunk
    env.flush() -- ordinary object chunk and done
    for _, player in { a, b } do
        local creates, updates, seen = {}, 0, {}
        for _, msg in remote.sent do
            if msg.player == player then
                local ops = msg.ops
                local i = 1
                while i <= #ops do
                    local op = ops[i]
                    if op == 1 then
                        local id, mask, nilmask = ops[i+2], ops[i+3], ops[i+4]
                        creates[id] = (creates[id] or 0) + 1
                        table.insert(seen, id)
                        i += 5 + (if bit32.band(mask, bit32.bnot(nilmask)) ~= 0 then 1 else 0)
                    elseif op == 2 then
                        if ops[i+1] == wid and ops[i+4] == 10 then updates += 1 end
                        i += 5
                    elseif op == 4 then i += 1
                    else error("unexpected test op " .. tostring(op)) end
                end
            end
        end
        equal(creates[wid], 1, "world Create exactly once")
        equal(creates[cid], 1, "clock Create exactly once")
        equal(seen[1], wid, "world precedes ordinary objects")
        equal(seen[2], cid, "clock precedes ordinary objects")
        equal(seen[3], enemy.__mintReplicated, "ordinary snapshot follows singleton snapshots")
        equal(updates, 1, "intervening singleton write is delivered as update")
    end
end

print("R3 singleton wire reaches independent clients and a late joiner")
for _, isDebug in { false, true } do
    local server, env = loadRuntime(true, isDebug)
    server.reset()
    server.describe(7, "World", { "score" }, 20)
    server.describe(9, "Clock", { "tick" }, 20)
    server.start({ chunk = 1 })
    local world, clock = { score = 1 }, { tick = 2 }
    local wid = server.registerSingleton(7, world)
    local cid = server.registerSingleton(9, clock)
    local markWorld, markClock = server.mark({ __repId = 7 }), server.mark({ __repId = 9 })
    local remote = env.remote()
    local clients, arrivals = {}, {}
    remote.FireClient = function(_, player, ops)
        table.insert(arrivals[player], table.clone(ops))
        clients[player].apply(ops)
    end
    local alice, bob, late = {}, {}, {}
    for _, player in { alice, bob, late } do
        local client = loadRuntime(false, isDebug)
        client.reset()
        client.describe(7, "World", { "score" }, 20)
        client.describe(9, "Clock", { "tick" }, 20)
        clients[player], arrivals[player] = client, {}
    end
    remote.onServerEvent(alice)
    remote.onServerEvent(bob)
    world.score = 10
    clock.tick = 20
    markWorld(world, 0)
    markClock(clock, 0)
    server.flush()
    env.flush() -- pending Clock snapshots capture its latest value
    for _, player in { alice, bob } do
        equal(clients[player].getById(wid).score, 10, "pre-flush write reaches client")
        equal(clients[player].getById(cid).tick, 20, "pending singleton snapshot is current")
        equal(arrivals[player][1][3], wid, "first singleton arrives first")
    end
    world.score = 30
    markWorld(world, 0)
    server.flush()
    remote.onServerEvent(late)
    env.flush()
    equal(clients[late].getById(wid).score, 30, "late join gets current singleton")
    equal(clients[late].getById(cid).tick, 20, "late join gets both singletons")
    equal(arrivals[late][1][3], wid, "late join starts with singleton")
    for _, player in { alice, bob } do
        equal(clients[player].getById(wid).score, 30, "existing client gets update")
    end
end

print("R3 manual debug activation establishes singleton audit baseline")
do
    local server = loadRuntime(true, false)
    server.reset()
    server.setDebug(false)
    server.describe(11, "LateDebug", { "score" }, 20)
    local object = { score = 1 }
    server.registerSingleton(11, object)
    server.setDebug(true)
    object.score = 2
    equal(server.audit(), 1, "late debug activation audits registered singleton")
end

print("R3 singleton facade exists before start and signals after snapshot")
for _, isDebug in { false, true } do
    local client, env = loadRuntime(false, isDebug)
    client.reset()
    client.setDebug(isDebug)
    client.describe(7, "World", { "score", "name" }, 20)
    local facade = client.singleton(7, { score = 5 }, isDebug)
    check(facade == client.singleton(7, {}, isDebug), "singleton facade is stable")
    local events = {}
    check(type(facade.isReady) == "function" and type(facade.onReady) == "function", "readiness API exists before start")
    check(facade.ScoreChanged ~= nil and facade.NameChanged ~= nil, "all signals exist before start")
    check(not facade.isReady(), "facade is not initially ready")
    equal(facade.score, 5, "constant default is visible before readiness")
    equal(facade.score, 5, "repeated early read preserves default")
    equal(facade.name, nil, "nonconstant default is nil before readiness")
    equal(#env.warnings, if isDebug then 2 else 0, "early read warns once per field only in debug")
    facade.onReady(function() table.insert(events, "ready:" .. tostring(facade.score)) end)
    facade.ScoreChanged:Connect(function(new, old) table.insert(events, "score:" .. tostring(new) .. ":" .. tostring(old)) end)
    local ok = pcall(function() facade.score = 99 end)
    equal(ok, not isDebug, "debug guards direct write and release is local-only")
    client.start({ chunk = 1 }) -- Startup subscriptions were connected above
    local id = 4294967303
    client.apply({ 1, 7, id, 3, 2, 10 })
    check(not facade.isReady(), "Create alone is not whole-snapshot readiness")
    equal(facade.score, 10, "Create replaces local default or release-only write")
    client.apply({ 4 })
    check(facade.isReady(), "snapshot completion sets readiness")
    equal(table.concat(events, ","), "ready:10", "onReady fires after initial fields are applied")
    client.apply({ 2, id, 1, 0, 12 })
    equal(facade.score, 12, "facade reflects update")
    equal(table.concat(events, ","), "ready:10,score:12:10", "Changed follows onReady with new and old")
    local called = false
    facade.onReady(function() called = true end)
    check(called, "late onReady subscriber runs immediately")
end

if process.env.MINT_SINGLETON_PROJECT then
    print("R3 generated server singleton writes use actual runtime")
    local dir = process.env.MINT_SINGLETON_PROJECT
    local isDebug = process.env.MINT_SINGLETON_MODE == "debug"
    local server, env = loadRuntime(true, false)
    server.reset()
    server.setDebug(false) -- generated debug System must enable auditing before registration
    local worldText = fs.readFile(dir .. "/out/server/World.luau")
    local workerText = fs.readFile(dir .. "/out/server/Worker.luau")
    local mutation = process.env.MINT_SINGLETON_MUTATION
    if mutation == "server-debug" then
        local count
        worldText, count = string.gsub(worldText, "__mint_Rep%.setDebug%(true%); ", "", 1)
        assert(count == 1, "server debug mutation applies")
    end
    if mutation == "own" or mutation == "cross" or mutation == "explicit" then
        local text = if mutation ~= "cross" then worldText else workerText
        local count
        local bit = if mutation == "explicit" then "1" else "0"
        if mutation == "explicit" then
            text, count = string.gsub(text, "do %(%s*World%s*::%s*any%s*%)%.__mint_repmark%(World,%s*1%) end\nend", "do tostring(World) end\nend", 1)
        else
            text, count = string.gsub(text, "%(%s*World%s*::%s*any%s*%)%.__mint_repmark%(World,%s*" .. bit .. "%)", "tostring(World)")
        end
        assert(count == 1, "mark mutation must replace exactly one generated write")
        if mutation ~= "cross" then worldText = text else workerText = text end
    end
    local worldChunk = assert(loadstring(worldText, "@World.generated"))
    setfenv(worldChunk, setmetatable({ require = function(path)
        if string.find(path, "Replication", 1, true) then return server end
        if string.find(path, "Signal", 1, true) then return env.signal end
        error("unexpected World require: " .. path)
    end }, { __index = getfenv() }))
    local World = worldChunk()
    equal(server.isDebug(), isDebug, "generated server configures debug before registration")
    equal(World.score, 2, "generated singleton init ran before replication start")
    equal(World.__mintReplicated, 4294967296 + 3714116915, "generated singleton has reserved id")
    server.start({ chunk = 50, audit = 0 })
    server.flush()
    local player = {}
    local remote = env.remote()
    remote.onServerEvent(player)
    local client = loadRuntime(false, isDebug)
    client.reset()
    client.describe(3714116915, "World", { "score", "items" }, 20)
    for _, msg in remote.sent do client.apply(msg.ops) end
    local replica = client.getById(World.__mintReplicated)
    equal(replica.score, 2, "generated singleton snapshot contains _init write")
    local signalCount = 0
    World.ScoreChanged:Connect(function() signalCount += 1 end)
    local before = #remote.sent
    World.Add()
    server.flush()
    equal(#remote.sent, before + 1, "own System write sends update")
    local own = remote.sent[#remote.sent].ops
    equal(own[3], 3, "own scalar and table fields both marked")
    client.apply(own)
    equal(replica.score, 3, "own scalar write arrives on client")
    local workerChunk = assert(loadstring(workerText, "@Worker.generated"))
    setfenv(workerChunk, setmetatable({ require = function(path)
        if string.find(path, "World", 1, true) then return World end
        if string.find(path, "Object", 1, true) then return { Destroy = function() end, HasTag = function() end } end
        error("unexpected Worker require: " .. path)
    end }, { __index = getfenv() }))
    local Worker = workerChunk()
    before = #remote.sent
    Worker.Run()
    server.flush()
    equal(#remote.sent, before + 1, "cross-class write sends update")
    local cross = remote.sent[#remote.sent].ops
    equal(cross[3], 3, "cross scalar and table fields both marked")
    client.apply(cross)
    equal(replica.score, 5, "cross scalar write arrives on client")
    equal(signalCount, 2, "reactive and replication instrumentation both run")
    before = #remote.sent
    Worker.Shadow()
    server.flush()
    equal(#remote.sent, before, "lexically shadowed World does not mark singleton")
    World.AliasWrite()
    server.flush()
    equal(#remote.sent, before + 1, "explicit replicate marks aliased table write")
    local helperText = fs.readFile(dir .. "/out/server/Helper.luau")
    if mutation == "system" then
        local count
        helperText, count = string.gsub(helperText, "%(%s*World%s*::%s*any%s*%)%.__mint_repmark%(World,%s*0%)", "tostring(World)")
        assert(count == 1, "System marker mutation must apply")
    end
    local helperChunk = assert(loadstring(helperText, "@Helper.generated"))
    setfenv(helperChunk, setmetatable({ require = function(path)
        if string.find(path, "World", 1, true) then return World end
        error("unexpected Helper require: " .. path)
    end }, { __index = getfenv() }))
    local Helper = helperChunk()
    before = #remote.sent
    Helper.Run()
    server.flush()
    equal(#remote.sent, before + 1, "cross-System write sends update")
    World.score = 42 -- alias/dynamic write: no generated marker
    equal(server.audit(), if isDebug then 1 else 0, "debug auditor catches uninstrumented singleton alias write")
end

if process.env.MINT_SINGLETON_PROJECT then
    print("R3 generated client Startup uses singleton facade before Replication.start")
    local dir = process.env.MINT_SINGLETON_PROJECT
    local isDebug = process.env.MINT_SINGLETON_MODE == "debug"
    local mutation = process.env.MINT_SINGLETON_MUTATION
    local facadeText = fs.readFile(dir .. "/out/shared/WorldReplica.luau")
    if mutation == "facade-spec" then
        local count
        facadeText, count = string.gsub(facadeText, "Replication%.describe%([^\n]*%)", "-- omitted descriptor")
        assert(count == 1, "descriptor mutation applies")
    elseif mutation == "facade-default" then
        local count
        facadeText, count = string.gsub(facadeText, '%["score"%] = 1', '["score"] = 123')
        assert(count == 1, "default mutation applies")
    elseif mutation == "facade-protection" then
        local count
        if isDebug then facadeText, count = string.gsub(facadeText, "}, true%)", "}, false)")
        else facadeText, count = string.gsub(facadeText, "}, false%)", "}, true)") end
        assert(count == 1, "facade protection mutation applies")
    end
    for _, label in { "first", "late" } do
        local client, env = loadRuntime(false, isDebug)
        client.reset()
        client.setDebug(isDebug)
        local token = {}
        local game = { GetService = function(_, name)
            assert(name == "ReplicatedStorage")
            return { Shared = { Mint = { Replication = token } } }
        end }
        local facadeChunk = assert(loadstring(facadeText, "@WorldReplica.generated"))
        setfenv(facadeChunk, setmetatable({ game = game, require = function(path)
            assert(path == token, "facade requires actual runtime")
            return client
        end }, { __index = getfenv() }))
        local World = facadeChunk() -- spec and API are established here
        local hudChunk = assert(loadstring(fs.readFile(dir .. "/out/client/Hud.luau"), "@Hud.generated"))
        setfenv(hudChunk, setmetatable({ require = function(path)
            assert(string.find(path, "WorldReplica", 1, true), "Hud requires replica facade")
            return World
        end }, { __index = getfenv() }))
        local Hud = hudChunk()
        Hud.__mint_phase_Startup() -- explicitly before client.start
        equal(Hud.initial, 1, label .. " Startup sees literal default")
        check(not Hud.ready and not World.isReady(), label .. " Startup connects readiness before start")
        check(World.ScoreChanged ~= nil and World.ItemsChanged ~= nil, label .. " eager field signals")
        equal(World.items, nil, label .. " nonconstant table default is nil")
        local assignment = assert(loadstring("return function(f)\n f.score = 99\nend", "@FacadeCaller"))()
        local ok, issue = pcall(assignment, World)
        equal(ok, not isDebug, label .. " generated facade debug/write policy")
        if isDebug then check(string.find(tostring(issue), "FacadeCaller:2", 1, true) ~= nil, "debug guard points at caller line") end
        client.start({ chunk = 1 })
        client.apply({ 1, 3714116915, 4294967296 + 3714116915, 3, 0, 7, { 8 } })
        check(not World.isReady() and not Hud.ready, label .. " no readiness before snapshot done")
        client.apply({ 4 })
        check(World.isReady() and Hud.ready, label .. " generated Startup onReady ran after snapshot")
        equal(World.score, 7, label .. " generated facade receives snapshot")
        client.apply({ 2, 4294967296 + 3714116915, 1, 0, 9 })
        equal(World.score, 9, label .. " generated facade receives update")
        equal(Hud.latest, 9, label .. " generated Startup Changed callback receives new")
        equal(Hud.previous, 7, label .. " generated Startup Changed callback receives old")
        local called = false
        World.onReady(function() called = true end)
        check(called, label .. " late subscriber is invoked")
    end
end

if process.env.MINT_SINGLETON_E2E == "1" then
    print("R3 generated server and two generated clients over one transport")
    local dir = assert(process.env.MINT_SINGLETON_PROJECT)
    local isDebug = process.env.MINT_SINGLETON_MODE == "debug"
    local server, serverEnv = loadRuntime(true, false)
    server.reset()
    local worldText = fs.readFile(dir .. "/out/server/World.luau")
    local workerText = fs.readFile(dir .. "/out/server/Worker.luau")
    local helperText = fs.readFile(dir .. "/out/server/Helper.luau")
    if process.env.MINT_SINGLETON_E2E_MUTATION == "cross" then
        local count
        workerText, count = string.gsub(workerText, "%(%s*World%s*::%s*any%s*%)%.__mint_repmark%(World,%s*0%)", "tostring(World)")
        assert(count == 1, "e2e cross marker mutation applies")
    end
    local function generatedServer(text, name, dependencies)
        local chunk = assert(loadstring(text, "@" .. name .. ".generated"))
        setfenv(chunk, setmetatable({ require = function(path)
            if string.find(path, "Replication", 1, true) then return server end
            if string.find(path, "Signal", 1, true) then return serverEnv.signal end
            if string.find(path, "Object", 1, true) then return { Destroy = function() end, HasTag = function() end } end
            if string.find(path, "World", 1, true) then return dependencies end
            error("unexpected server dependency " .. path)
        end }, { __index = getfenv() }))
        return chunk()
    end
    local World = generatedServer(worldText, "World")
    local Worker = generatedServer(workerText, "Worker", World)
    local Helper = generatedServer(helperText, "Helper", World)
    server.start({ chunk = 1, audit = 0 })
    local remote = serverEnv.remote()
    local players, clients, messages = { {}, {} }, {}, {}
    local function clone(value)
        if type(value) ~= "table" then return value end
        local copy = {}
        for k, v in pairs(value) do copy[clone(k)] = clone(v) end
        return copy
    end
    remote.FireClient = function(_, player, ops)
        local copy = clone(ops) -- RemoteEvent serializes; never share mutable tables.
        table.insert(messages[player], copy)
        clients[player].runtime.apply(copy)
    end
    local function setup(player)
        local runtime, env = loadRuntime(false, isDebug)
        runtime.reset()
        runtime.setDebug(isDebug)
        local token = {}
        local game = { GetService = function() return { Shared = { Mint = { Replication = token } } } end }
        local facadeChunk = assert(loadstring(fs.readFile(dir .. "/out/shared/WorldReplica.luau"), "@WorldReplica.generated"))
        setfenv(facadeChunk, setmetatable({ game = game, require = function(path) assert(path == token); return runtime end }, { __index = getfenv() }))
        local facade = facadeChunk()
        local hudChunk = assert(loadstring(fs.readFile(dir .. "/out/client/Hud.luau"), "@Hud.generated"))
        setfenv(hudChunk, setmetatable({ require = function() return facade end }, { __index = getfenv() }))
        local hud = hudChunk()
        local events = {}
        facade.onReady(function() table.insert(events, "ready:" .. tostring(facade.score)) end)
        facade.ScoreChanged:Connect(function(new, old) table.insert(events, "changed:" .. tostring(new) .. ":" .. tostring(old)) end)
        hud.__mint_phase_Startup() -- actual generated Startup before start/Ready
        equal(hud.initial, 1, "e2e Startup reads constant default")
        clients[player], messages[player] = { runtime = runtime, facade = facade, hud = hud, events = events }, {}
        runtime.start({ chunk = 1 })
    end
    local a, b = players[1], players[2]
    setup(a)
    remote.onServerEvent(a) -- first joins before the singleton's initial broadcast
    equal(clients[a].facade.score, 2, "e2e first client sees _init snapshot")
    server.flush() -- must not generate a spurious Changed(2, 2)
    equal(table.concat(clients[a].events, ","), "ready:2", "e2e snapshot then unchanged flush emits only readiness")
    Worker.Run()
    server.flush()
    equal(clients[a].facade.score, 4, "e2e generated cross-class write reaches first client")
    setup(b)
    remote.onServerEvent(b) -- late join after state changed
    equal(clients[b].facade.score, 4, "e2e late client sees current state")
    equal(table.concat(clients[b].events, ","), "ready:4", "e2e late client readiness sees current state")
    Helper.Run()
    server.flush()
    for _, player in players do
        equal(clients[player].facade.score, 7, "e2e both independent facades receive update")
        equal(clients[player].hud.latest, 7, "e2e both generated Huds receive Changed")
        equal(clients[player].hud.previous, 4, "e2e both Huds receive old value")
        local creates = 0
        for _, batch in messages[player] do if batch[1] == 1 then creates += 1 end end
        equal(creates, 1, "e2e each client receives exactly one singleton Create")
    end
    equal(table.concat(clients[a].events, ","), "ready:2,changed:4:2,changed:7:4", "e2e first client's signal order")
    equal(table.concat(clients[b].events, ","), "ready:4,changed:7:4", "e2e late client's signal order")
end

if process.env.MINT_SINGLETON_BOOTSTRAP == "1" then
    print("R3 generated client bootstrap starts replication after Startup")
    local dir = assert(process.env.MINT_SINGLETON_PROJECT)
    local isDebug = process.env.MINT_SINGLETON_MODE == "debug"
    local client, env = loadRuntime(false, isDebug)
    client.reset()
    local started = false
    local originalStart = client.start
    client.start = function(options)
        started = true
        return originalStart(options)
    end
    local token = {}
    local shared = { Mint = { Replication = token } }
    local replicatedStorage = { Shared = shared, FindFirstChild = function() return shared end }
    local game = { GetService = function(_, service) assert(service == "ReplicatedStorage"); return replicatedStorage end }
    local facadeChunk = assert(loadstring(fs.readFile(dir .. "/out/shared/WorldReplica.luau"), "@WorldReplica.generated"))
    setfenv(facadeChunk, setmetatable({ game = game, require = function(path) assert(path == token); return client end }, { __index = getfenv() }))
    local World = facadeChunk()
    local hudChunk = assert(loadstring(fs.readFile(dir .. "/out/client/Hud.luau"), "@Hud.generated"))
    setfenv(hudChunk, setmetatable({ require = function() return World end }, { __index = getfenv() }))
    local Hud = hudChunk()
    local mint = {
        configure = function() end,
        setStartupTrace = function() end,
        registerPhase = function() end,
        runPhases = function(_, layers)
            assert(not started, "generated bootstrap ran replication before Startup")
            for _, layer in layers do for _, entry in layer do entry.run() end end
        end,
    }
    local text = fs.readFile(dir .. "/out/client/MintBootstrap.client.luau")
    if process.env.MINT_SINGLETON_MUTATION == "bootstrap-order" then
        local call = assert(string.match(text, "Replication%.start%([^\n]+%)[\n]"))
        local count
        text, count = string.gsub(text, "Replication%.start%([^\n]+%)[\n]", "", 1)
        assert(count == 1)
        text, count = string.gsub(text, "Mint%.runPhases", call .. "Mint.runPhases", 1)
        assert(count == 1)
    end
    local chunk = assert(loadstring(text, "@ClientBootstrap.generated"))
    setfenv(chunk, setmetatable({ game = game, require = function(path)
        if string.find(path, "WorldReplica", 1, true) then return World end
        if string.find(path, "Replication", 1, true) then return client end
        if string.find(path, "MintSchedule", 1, true) then return {} end
        if string.find(path, "/Mint/Mint", 1, true) then return mint end
        if string.find(path, "Classes", 1, true) then return { Hud = Hud } end
        if string.find(path, "Hud", 1, true) then return Hud end
        error("unexpected bootstrap require " .. path)
    end }, { __index = getfenv() }))
    chunk()
    check(started, "generated bootstrap eventually starts replication")
    equal(Hud.initial, 1, "actual bootstrap Startup observed default before runtime")
    check(not Hud.ready, "actual bootstrap Startup registered readiness before snapshot")
    client.apply({ 1, 3714116915, 4294967296 + 3714116915, 3, 0, 7, {8}, 4 })
    check(Hud.ready and World.isReady(), "actual bootstrap Startup receives snapshot readiness")
    client.apply({ 2, 4294967296 + 3714116915, 1, 0, 8 })
    equal(Hud.latest, 8, "actual bootstrap Startup receives Changed")
end

print("R3 per-class heartbeat rates coalesce into one due batch")
do
    local server, env = loadRuntime(true, false)
    server.describe(7, "Fast", {"hp"}, 10)
    server.describe(8, "Slow", {"hp"}, 2)
    server.start({audit = 0})
    local fastClass, slowClass = {__repId = 7}, {__repId = 8}
    local fast, slow = setmetatable({hp = 1}, fastClass), setmetatable({hp = 2}, slowClass)
    server.register(fast); server.register(slow)
    local remote = env.remote(); remote.onServerEvent({})
    table.clear(remote.sent)
    env.flush(0.09); equal(#remote.sent, 0, "nothing sent before either period")
    env.flush(0.01); equal(#remote.sent, 1, "fast due at 100ms")
    equal(remote.sent[1].ops[2], 7, "only fast class is due")
    equal(server.stats().ops, 1, "deferred slow record is not counted as flushed")
    equal(server.takeFlushWindow().dirtyPerFlush, 1, "flush window counts processed records only")
    local mark = server.mark(fastClass); fast.hp = 3; mark(fast, 0)
    env.flush(0.4); equal(#remote.sent, 2, "both due classes share one batch")
    local ops = remote.sent[2].ops
    check(table.find(ops, 8) ~= nil, "slow create present in shared batch")
    equal(ops[1], 1, "older slow create remains first")
    equal(ops[7], 2, "fast update follows slow create")
    equal(ops[11], 3, "fast update carries latest value")
    table.clear(remote.sent)
    local slowMark = server.mark(slowClass)
    slow.hp = 4; slowMark(slow, 0); slow.hp = 5; slowMark(slow, 0)
    env.flush(0.1); equal(#remote.sent, 0, "slow repeated updates wait for its period")
    env.flush(0.4); equal(#remote.sent, 1, "slow repeated updates coalesce")
    equal(remote.sent[1].ops[5], 5, "coalescing sends latest slow value")
    local newSlow = setmetatable({hp = 9}, slowClass)
    server.register(newSlow); server.unregister(newSlow)
    table.clear(remote.sent); env.flush(0.5)
    equal(#remote.sent, 0, "destroy before due create suppresses both operations")
end

print("R3 replication measurement counts player sends and client apply")
do
    local server, env = loadRuntime(true, false)
    server.describe(7, "Enemy", {"hp"}, 20)
    server.start({audit = 0})
    local remote = env.remote(); remote.onServerEvent({}); remote.onServerEvent({})
    local object = setmetatable({hp = 10}, {__repId = 7})
    server.register(object); server.flush()
    env.now = 2
    local report = server.report().Enemy
    equal(report.objects, 1, "report counts live server objects")
    equal(report.opsPerSecond, 1, "one create sent to two players over two seconds")
    equal(report.valuesPerSecond, 1, "one value per create per player")
    equal(report.estimatedBytesPerSecond, 48, "estimated create bytes include numeric header and value")
    check(report.flushMicros >= 0 and report.applyMicros == 0, "server reports flush cost")
    server.unregister(object)
    equal(server.report().Enemy.objects, 0, "destroy updates object gauge")
    local client, clientEnv = loadRuntime(false, true)
    client.describe(7, "Enemy", {"hp"}, 20)
    client.apply({1, 7, 11, 1, 0, 10}); client.apply({2, 11, 1, 0, 20})
    clientEnv.now = 2
    local cr = client.stats().classes.Enemy
    equal(cr.objects, 1, "client report counts replicas")
    equal(cr.opsPerSecond, 1, "client counts create and update")
    equal(cr.estimatedBytesPerSecond, 44, "client estimates create plus update bytes")
    check(cr.applyMicros >= 0, "client apply cost is recorded")
    client.resetReport(); clientEnv.now = 3
    equal(client.report().Enemy.objects, 1, "reset report keeps replicas")
    equal(client.report().Enemy.opsPerSecond, 0, "reset report starts a new traffic window")
end

print("R3 report counts late snapshot and destroy transmissions")
do
    local server, env = loadRuntime(true, false)
    server.describe(7, "Enemy", {"name"}, 20); server.start({audit = 0})
    local item = setmetatable({name = "abc"}, {__repId = 7})
    server.register(item); server.flush()
    env.now = 1
    equal(server.report().Enemy.opsPerSecond, 0, "without players nothing is sent")
    local remote = env.remote(); remote.onServerEvent({})
    equal(server.report().Enemy.opsPerSecond, 1, "late snapshot create is counted")
    equal(server.report().Enemy.estimatedBytesPerSecond, 47, "string estimate includes four-byte length")
    server.unregister(item)
    equal(server.report().Enemy.opsPerSecond, 2, "destroy sent to late player is counted")
    equal(server.report().Enemy.estimatedBytesPerSecond, 63, "destroy header bytes counted")
end

print("R3 debug report timer is opt-in")
for _, enabled in { false, true } do
    local server, env = loadRuntime(true, enabled)
    server.describe(7, "Enemy", {"hp"}, 20)
    server.start({audit = 0, report = 1})
    env.now = 0.5; env.flush(0.5)
    equal(#env.reports, 0, "report waits for interval")
    env.now = 1; env.flush(0.5)
    equal(#env.reports, if enabled then 1 else 0, "only debug emits periodic report")
    if enabled then check(string.find(env.reports[1], "Enemy objects=0", 1, true) ~= nil, "report prints class and counters") end
end

print("R9 M4: the runtime lints of Replication at each level")
do
    -- `Explain.lint` with a `warn` that records.
    local function engine()
        local printed = {}
        local chunk = assert(loadstring(fs.readFile("runtime/Explain.luau"), "@Explain"))
        setfenv(chunk, setmetatable({ warn = function(message) table.insert(printed, message) end }, { __index = getfenv() }))
        return chunk(), printed
    end
    for _, level in { "allow", "warn", "deny", "forbid" } do
        local raises = level == "deny" or level == "forbid"

        -- MINT2106: a client write to a replica (default `deny`).
        do
            local Explain, printed = engine()
            Explain.setLevel("MINT2106", level)
            local Replication = loadRuntime(false, true, Explain.lint)
            Replication.reset()
            Replication.describe(7, "Enemy", { "hp" }, 20)
            Replication.setDebug(true)
            Replication.apply({ 1, 7, 1, 1, 0, 100 })
            local replica = Replication.getById(1)
            local ok, message = pcall(function() replica.hp = 999 end)
            local text = "[MINT2106] replica fields are read-only (server authoritative): cannot assign hp on Enemy #1"
            if raises then
                check(not ok, level .. ": a write to a replica raises")
                check(type(message) == "string" and string.sub(message, -#text) == text, level .. ": with the code and the message, got: " .. tostring(message))
                check(string.find(tostring(message), debug.info(1, "s") .. ":", 1, true) == 1, level .. ": and the place of the write, got: " .. tostring(message))
                equal(replica.hp, 100, level .. ": the value is unchanged")
                equal(#printed, 0, level .. ": nothing is printed")
            else
                check(ok, level .. ": a write to a replica returns: " .. tostring(message))
                equal(replica.hp, 999, level .. ": the local copy changes, as in a release build")
                equal(#printed, if level == "warn" then 1 else 0, level .. ": printed lines")
                if level == "warn" then equal(printed[1], text, "warn: the printed line") end
            end
        end

        -- MINT2104: the auditor finds a write that was not instrumented
        -- (default `warn`).
        do
            local Explain, printed = engine()
            Explain.setLevel("MINT2104", level)
            local Replication = loadRuntime(true, true, Explain.lint)
            Replication.reset()
            Replication.describe(7, "Enemy", { "hp" }, 20)
            Replication.start({ folder = "MintRemotes", chunk = 50 })
            Replication.setDebug(true)
            local class = { __repId = 7, __repName = "Enemy" }
            Replication.mark(class)
            local object = setmetatable({ hp = 1 }, class)
            Replication.register(object)
            Replication.flush()
            object.hp = 99
            local ok, found = pcall(Replication.audit)
            local text = "[MINT2104] desync: Enemy.hp changed without instrumentation (write via alias or another class?)"
            if raises then
                check(not ok, level .. ": the audit raises")
                equal(found, text, level .. ": the raised text")
                equal(#printed, 0, level .. ": nothing is printed")
            else
                check(ok and found >= 1, level .. ": the audit finds the desync and returns: " .. tostring(found))
                equal(#printed, if level == "warn" then 1 else 0, level .. ": printed lines")
                if level == "warn" then equal(printed[1], text, "warn: the printed line") end
            end
            equal(Replication.stats().desyncs, 1, level .. ": the counter counts it at every level")
        end

        -- MINT2108 and MINT2107: a client receives an operation, and a class
        -- key, that it does not know (default `warn`).
        for _, case in {
            { "MINT2108", { 42 }, "[MINT2108] Mint: unknown replication op 42" },
            { "MINT2107", { 1, 9, 1, 1, 0, 100 }, "[MINT2107] Mint: unknown replication class key 9; skipping it. Known classes: Enemy (7)" },
        } do
            local code, batch, text = case[1], case[2], case[3]
            local Explain, printed = engine()
            Explain.setLevel(code, level)
            local Replication = loadRuntime(false, true, Explain.lint)
            Replication.reset()
            Replication.describe(7, "Enemy", { "hp" }, 20)
            Replication.setDebug(true)
            local ok, message = pcall(Replication.apply, batch)
            if raises then
                check(not ok, `{level}: applying the batch raises {code}`)
                equal(message, text, `{level}: the raised text of {code}`)
                equal(#printed, 0, `{level}: nothing is printed for {code}`)
            else
                check(ok, `{level}: applying the batch returns for {code}: {tostring(message)}`)
                equal(#printed, if level == "warn" then 1 else 0, `{level}: printed lines for {code}`)
                if level == "warn" then equal(printed[1], text, `warn: the printed line of {code}`) end
            end
        end
    end
end

print(string.format("%d checks, %d failed", checks, failures))
if failures > 0 then
    error(string.format("%d replication checks failed", failures))
end
