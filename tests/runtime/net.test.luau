-- S27: the `@remote` transport. Every case drives `runtime/Net.luau` against a
-- fake Roblox surface supplied through `Services`, so the rate limiter, the
-- validator gate, error isolation, the violation signal and the invoke timeout
-- are all deterministic. Debug and release are both exercised because debug
-- adds client-side validation and turns violations into warnings.
local fs = require("@lune/fs")
local task = require("@lune/task")

-- A fake Instance tree. `Instance.new` returns one of these, and every remote
-- records the connections and calls made against it so the test can assert on
-- them directly instead of inferring from side effects.
local function makeInstance(className, name)
    local instance = {
        ClassName = className,
        Name = name or "",
        _parent = nil,
        children = {},
        connections = {},
        fired = {},
        invoked = {},
        onServerEvent = nil,
        onServerInvoke = nil,
        onClientEvent = nil,
        destroyed = false,
    }
    -- `Parent` behaves like the engine's: assigning it moves the instance
    -- between children lists. The runtime relies on that (a remote is parented
    -- only after its handler is connected), so a plain field would hide bugs.
    parent = nil
    setmetatable(instance, {
        __index = function(self, key)
            if key == "Parent" then
                return rawget(self, "_parent")
            end
            return nil
        end,
        __newindex = function(self, key, value)
            if key == "Parent" then
                local previous = rawget(self, "_parent")
                if previous then
                    for index, child in previous.children do
                        if child == self then
                            table.remove(previous.children, index)
                            break
                        end
                    end
                end
                rawset(self, "_parent", value)
                if value then
                    table.insert(value.children, self)
                end
            else
                rawset(self, key, value)
            end
        end,
    })
    function instance:FindFirstChild(childName)
        for _, child in self.children do
            if child.Name == childName then
                return child
            end
        end
        return nil
    end
    function instance:WaitForChild(childName, _timeout)
        return self:FindFirstChild(childName)
    end
    function instance:GetChildren()
        local copy = {}
        for index, child in self.children do
            copy[index] = child
        end
        return copy
    end
    -- `addChild` is deliberately not a method: tests call it as
    -- `parent.addChild(child)`, and a `self` parameter would silently bind the
    -- child as the receiver.
    instance.addChild = function(child)
        child.Parent = instance
    end
    -- RemoteEvent surface.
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
    instance.FireServer = function(_, ...)
        table.insert(instance.fired, { ... })
    end
    instance.FireClient = function(_, player, ...)
        table.insert(instance.fired, { player = player, ... })
    end
    instance.FireAllClients = function(_, ...)
        table.insert(instance.fired, { all = true, ... })
    end
    -- `InvokeServer` is a client-side call that suspends until the server
    -- replies. A test sets `instance.replyAfter` (seconds) and
    -- `instance.replyValue`; a nil `replyAfter` means the reply never comes,
    -- which is what the timeout path needs. Testing the request path with a
    -- mock that answers instantly would never reach the ordering bug.
    instance.InvokeServer = function(_, ...)
        table.insert(instance.invoked, { ... })
        local after = instance.replyAfter
        assert(after ~= nil, "this mock needs replyAfter set")
        if after > 0 then
            -- Slice the wait so a reply that outlives the caller's timeout does
            -- not keep the shared scheduler busy after the suite returns. A
            -- single long `task.wait` here was enough to hang `run.luau` for
            -- minutes while the file on its own exited cleanly.
            local remaining = after
            while remaining > 0 do
                local slice = math.min(remaining, 0.02)
                task.wait(slice)
                remaining -= slice
            end
        end
        if instance.replyThrows then
            error(instance.replyThrows, 0)
        end
        return instance.replyValue
    end
    return instance
end

-- The real task library refuses to `task.spawn` a thread that is parked in
-- `task.wait`/`task.delay`: "Cannot call task.spawn on a thread that is already
-- 'waiting' in the task library". Lune's does not, so a test that used Lune's
-- task directly would happily pass the code that shipped BUG G to Studio. This
-- wrapper tracks which threads are waiting and raises exactly as Roblox does,
-- which is what makes the mock able to catch the bug at all.
local function strictTask()
    local waiting = {}
    local Task = {}
    -- A violation is raised inside whichever background thread broke the rule,
    -- so raising alone is invisible: the thread dies, the caller carries on, and
    -- the test passes. Recording it as well is what makes the mock able to fail
    -- a test, which is the whole point (it is how BUG G shipped).
    Task.violations = {}

    function Task.wait(seconds)
        local thread = coroutine.running()
        waiting[thread] = true
        local ok, err = pcall(task.wait, seconds)
        waiting[thread] = nil
        if not ok then
            error(err, 0)
        end
    end

    function Task.spawn(target, ...)
        if type(target) == "thread" and waiting[target] then
            local message =
                "Cannot call task.spawn on a thread that is already 'waiting' in the task library"
            table.insert(Task.violations, message)
            error(message, 2)
        end
        return task.spawn(target, ...)
    end

    function Task.delay(seconds, callback, ...)
        -- The delayed callback runs on its own thread and is not itself waiting,
        -- so it needs no bookkeeping: only `wait` marks a thread as parked.
        return task.delay(seconds, callback, ...)
    end

    function Task.cancel(thread)
        waiting[thread] = nil
        return task.cancel(thread)
    end

    function Task.defer(callback, ...)
        return task.defer(callback, ...)
    end

    -- Exposed so a test can assert the rule is actually being enforced; a mock
    -- that never fails is not a mock.
    Task.__isWaiting = function(thread)
        return waiting[thread] == true
    end
    return Task
end

local function harness(options)
    options = options or {}
    local state = {
        isServer = options.server ~= false,
        folder = nil,
        players = {},
        violations = {},
        warnings = {},
        removedConnections = 0,
    }
    local Services = (function()
        local chunk = assert(loadstring(fs.readFile("runtime/Services.luau"), "@Services"))
        setfenv(chunk, setmetatable({}, { __index = getfenv() }))
        return chunk()
    end)()

    local ReplicatedStorage = makeInstance("ReplicatedStorage", "ReplicatedStorage")
    -- Pre-create the remote folder the way a server build does, so `getFolder`
    -- resolves it instead of creating (and the test can inspect it).
    local remoteFolder = makeInstance("Folder", "MintRemotes")
    remoteFolder.Parent = ReplicatedStorage
    state.remoteFolder = remoteFolder
    Services.set("ReplicatedStorage", ReplicatedStorage)
    Services.set("RunService", { IsServer = function()
        return state.isServer
    end })
    local playerRemovingCallbacks = {}
    local Players = {
        LocalPlayer = { Name = "Local", UserId = 1 },
        GetPlayers = function()
            return state.players
        end,
        PlayerRemoving = {
            Connect = function(_, callback)
                table.insert(playerRemovingCallbacks, callback)
                return { Disconnect = function()
                    state.removedConnections += 1
                end }
            end,
        },
    }
    Services.set("Players", Players)

    local function makePlayer(name)
        return { Name = name, UserId = #state.players + 1, __isPlayer = true }
    end
    state.makePlayer = makePlayer

    local Task = strictTask()
    local Net = (function()
        local netSource = fs.readFile("runtime/Net.luau")
        if options.explain then
            -- What a debug build does to the module (R9 M3): its one hook line
            -- becomes a binding to `Explain.caught`. The build writes a require
            -- there (`runtime_assets.rs` tests that); here the same line takes
            -- `caught` from the environment.
            local replaced
            netSource, replaced = string.gsub(netSource, "\nlocal caught[^\n]*%-%- %[mint:explain%-hook%]\n", "\nlocal caught = __caught -- [mint:explain-hook]\n")
            assert(replaced == 1, "Net.luau has one hook line")
        end
        if options.lint then
            -- And to the line for runtime lints (R9 M4), which becomes a
            -- binding to `Explain.lint`.
            local replaced
            netSource, replaced = string.gsub(netSource, "\nlocal lint[^\n]*%-%- %[mint:lint%-hook%]\n", "\nlocal lint = __lint -- [mint:lint-hook]\n")
            assert(replaced == 1, "Net.luau has one lint line")
        end
        local chunk = assert(loadstring(netSource, "@Net"))
        setfenv(chunk, setmetatable({
            __lint = options.lint,
            __caught = options.explain,
            script = { Parent = { Services = "Services" } },
            require = function(path)
                assert(path == "Services", "unexpected require " .. tostring(path))
                return Services
            end,
            task = Task,
            warn = function(message)
                table.insert(state.warnings, message)
            end,
            Instance = {
                new = function(className)
                    local created = makeInstance(className)
                    if className == "Folder" then
                        state.folder = created
                    end
                    return created
                end,
            },
            os = os,
            math = math,
            table = table,
            string = string,
            tostring = tostring,
            pcall = pcall,
            coroutine = coroutine,
            setmetatable = setmetatable,
            type = type,
            assert = assert,
            error = error,
        }, { __index = getfenv() }))
        return chunk()
    end)()

    Net.Violation:Connect(function(player, remote, reason)
        table.insert(state.violations, { player = player, remote = remote, reason = reason })
    end)

    return {
        Net = Net,
        task = Task,
        state = state,
        ReplicatedStorage = ReplicatedStorage,
        playerRemoving = playerRemovingCallbacks,
        makePlayer = makePlayer,
    }
end

local function spec(name, kind, overrides)
    local base = {
        name = name,
        kind = kind or "event",
        rate = 30,
        window = 1,
        timeout = 1,
        reliable = true,
        validate = function()
            return true
        end,
    }
    for key, value in overrides or {} do
        base[key] = value
    end
    return base
end

local tests = {}
local function test(name, fn)
    table.insert(tests, { name = name, fn = fn })
end

local function expect(condition, message)
    if not condition then
        error("expectation failed: " .. (message or ""), 2)
    end
end

test("a server handler is created in the configured folder, parented last", function()
    local h = harness()
    local called = 0
    h.Net.handle(spec("Shop.Buy", "event"), function(player)
        called += 1
        expect(player.Name == "Alice", "handler receives the sending player")
    end, 0)
    -- The folder exists and holds the remote, named by qualified name.
    expect(h.state.remoteFolder ~= nil, "folder created")
    expect(h.state.remoteFolder.Name == "MintRemotes", "default folder name")
    local remote = h.state.remoteFolder:FindFirstChild("Shop.Buy")
    expect(remote ~= nil, "remote created with its qualified name")
    expect(remote.Parent == h.state.remoteFolder, "remote parented")
    expect(remote.ClassName == "RemoteEvent", "event kind")
    -- A call reaches the handler.
    remote.onServerEvent(h.makePlayer("Alice"))
    expect(called == 1, "handler ran once")
end)

test("a request handler returns its value and nil on error", function()
    local h = harness()
    h.Net.handle(spec("Shop.GetPrice", "request", { timeout = 2 }), function(_player, itemId)
        if itemId == "boom" then
            error("handler failed")
        end
        return 42
    end, 1)
    local remote = h.state.remoteFolder:FindFirstChild("Shop.GetPrice")
    expect(remote.ClassName == "RemoteFunction", "request kind is a RemoteFunction")
    local bob = h.makePlayer("Bob")
    expect(remote.OnServerInvoke(bob, "ok") == 42, "value passes through")
    -- Error isolation: the caller gets nil, never the error.
    expect(remote.OnServerInvoke(bob, "boom") == nil, "error becomes nil")
    local stats = h.Net.stats()["Shop.GetPrice"]
    expect(stats.errors == 1, "the error is counted")
end)

test("handling the same remote twice asserts", function()
    local h = harness()
    h.Net.handle(spec("Dup.Call", "event"), function() end, 0)
    local ok, message = pcall(function()
        h.Net.handle(spec("Dup.Call", "event"), function() end, 0)
    end)
    expect(not ok, "second registration fails")
    expect(string.find(tostring(message), "already registered") ~= nil, "clear message")
end)

test("the rate limit rejects past the bucket and reports a violation", function()
    local h = harness()
    local called = 0
    -- Two tokens, refilled at two per second, so the third immediate call fails.
    h.Net.handle(spec("Spam.Hit", "event", { rate = 2, window = 1 }), function()
        called += 1
    end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Spam.Hit")
    local player = h.makePlayer("Carol")
    for _ = 1, 5 do
        remote.onServerEvent(player)
    end
    expect(called == 2, "only the tokens available got through, got " .. tostring(called))
    local rejected = 0
    for _, violation in h.state.violations do
        if violation.remote == "Spam.Hit" and violation.reason == "rate limit" then
            rejected += 1
        end
    end
    -- The signal is throttled to once a second per player+remote, so a burst
    -- produces exactly one report rather than one per dropped call.
    expect(rejected == 1, "violations are throttled, got " .. tostring(rejected))
    expect(h.Net.stats()["Spam.Hit"].rejected == 3, "each drop is counted")
end)

test("the bucket is per player, so one player cannot exhaust another", function()
    local h = harness()
    local seen = {}
    h.Net.handle(spec("Per.Player", "event", { rate = 1, window = 1 }), function(player)
        seen[player.Name] = (seen[player.Name] or 0) + 1
    end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Per.Player")
    local alice, bob = h.makePlayer("Alice"), h.makePlayer("Bob")
    remote.onServerEvent(alice)
    remote.onServerEvent(alice)
    remote.onServerEvent(bob)
    expect(seen["Alice"] == 1, "Alice limited")
    expect(seen["Bob"] == 1, "Bob unaffected")
end)

test("PlayerRemoving drops that player's bucket", function()
    local h = harness()
    h.Net.handle(spec("Clean.Up", "event", { rate = 1, window = 1 }), function() end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Clean.Up")
    local player = h.makePlayer("Dave")
    remote.onServerEvent(player)
    for _, callback in h.playerRemoving do
        callback(player)
    end
    -- The first call spent the only token; the cleanup then freed the bucket, so
    -- the next call is allowed rather than rejected.
    local before = h.Net.stats()["Clean.Up"].rejected
    remote.onServerEvent(player)
    expect(h.Net.stats()["Clean.Up"].rejected == before, "the bucket was freed")
end)

test("a failed validation never reaches the handler", function()
    local h = harness()
    local called = 0
    h.Net.handle(
        spec("Guard.It", "event", {
            validate = function(args)
                return type(args[1]) == "number"
            end,
        }),
        function()
            called += 1
        end,
        1
    )
    local remote = h.state.remoteFolder:FindFirstChild("Guard.It")
    local player = h.makePlayer("Eve")
    remote.onServerEvent(player, "not a number")
    expect(called == 0, "handler not called")
    expect(h.Net.stats()["Guard.It"].rejected == 1, "counted as rejected")
    remote.onServerEvent(player, 7)
    expect(called == 1, "a valid call gets through")
end)

test("extra arguments are rejected", function()
    local h = harness()
    local called = 0
    h.Net.handle(spec("Arity.Check", "event"), function()
        called += 1
    end, 1)
    local remote = h.state.remoteFolder:FindFirstChild("Arity.Check")
    local player = h.makePlayer("Frank")
    -- The remote carries one value but the handler was registered for one; a
    -- second argument means the caller and the declaration disagree.
    remote.onServerEvent(player, 1, 2)
    expect(called == 0, "extra argument rejected")
end)

test("server to client stubs address one, all, or all but one", function()
    local h = harness({ server = true })
    local specOne = spec("Hud.Show", "event")
    -- The handler lives on the client, so the class that owns the remote never
    -- registers it on the server. `Net.declare` is what keeps the instance from
    -- being missing: without it `fireClient` would drop every message.
    h.Net.declare(specOne)
    local folder = h.state.remoteFolder
    local remote = folder:FindFirstChild("Hud.Show")
    expect(remote ~= nil, "declare created the remote on the server")
    h.Net.fireClient(specOne, h.makePlayer("Gina"), "hello")
    expect(#remote.fired == 1, "one call to one player")
    expect(remote.fired[1].player.Name == "Gina", "the target is the first argument")
    h.Net.fireAllClients(specOne, "everyone")
    expect(remote.fired[2].all == true, "all clients")
    local except = h.makePlayer("Hana")
    h.state.players = { h.makePlayer("Ivy"), except }
    h.Net.fireAllExcept(specOne, except, "most")
    -- Two players, one excluded, so exactly one more delivery.
    expect(#remote.fired == 3, "one delivery, got " .. tostring(#remote.fired))
    expect(remote.fired[3].player.Name == "Ivy", "the excluded player is skipped")
end)

test("release mode drops a violation silently instead of warning", function()
    local h = harness()
    h.Net.setDebug(false)
    h.Net.handle(spec("Quiet.Drop", "event", { rate = 0, window = 1 }), function() end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Quiet.Drop")
    remote.onServerEvent(h.makePlayer("Jo"))
    expect(#h.state.warnings == 0, "no warning in release")
    expect(#h.state.violations == 1, "the signal still fires")
end)

test("debug mode warns with the remote name, player and reason", function()
    local h = harness()
    h.Net.setDebug(true)
    h.Net.handle(spec("Loud.Drop", "event", { rate = 0, window = 1 }), function() end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Loud.Drop")
    remote.onServerEvent(h.makePlayer("Kim"))
    expect(#h.state.warnings == 1, "one warning")
    local message = h.state.warnings[1]
    expect(string.find(message, "Loud.Drop") ~= nil, "names the remote")
    expect(string.find(message, "Kim") ~= nil, "names the player")
    expect(string.find(message, "rate limit") ~= nil, "names the reason")
end)

test("an unreliable remote uses UnreliableRemoteEvent", function()
    local h = harness()
    h.Net.handle(spec("Fast.Tick", "event", { reliable = false }), function() end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Fast.Tick")
    expect(remote.ClassName == "UnreliableRemoteEvent", "unreliable class")
end)

test("a declared unreliable remote also uses UnreliableRemoteEvent", function()
    -- `declare` is the *other* path that creates an instance, and it is the one
    -- a server-to-client remote takes: its handler lives on the client, so the
    -- client facade declares the instance and the server merely gets it. S37
    -- asks the owner to confirm the class of `Hud.Announce`, which reaches Studio
    -- down this path -- testing only `handle` would leave the reported class
    -- unverified.
    local h = harness()
    h.Net.declare(spec("Hud.Fast", "event", { reliable = false }))
    local remote = h.state.remoteFolder:FindFirstChild("Hud.Fast")
    expect(remote ~= nil, "declare created it")
    expect(remote.ClassName == "UnreliableRemoteEvent", "declared class is " .. tostring(remote.ClassName))
    -- A reliable one alongside it, so the branch is shown to be conditional
    -- rather than every declared remote being unreliable.
    h.Net.declare(spec("Hud.Slow", "event"))
    expect(h.state.remoteFolder:FindFirstChild("Hud.Slow").ClassName == "RemoteEvent", "reliable stays RemoteEvent")
end)

test("stats are per remote and copy out", function()
    local h = harness()
    h.Net.handle(spec("Stat.Call", "event"), function() end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Stat.Call")
    remote.onServerEvent(h.makePlayer("Lee"))
    remote.onServerEvent(h.makePlayer("Lee"))
    local stats = h.Net.stats()["Stat.Call"]
    expect(stats.calls == 2, "calls counted")
    -- The copy must not alias the live entry, or a caller could rewrite stats.
    stats.calls = 99
    expect(h.Net.stats()["Stat.Call"].calls == 2, "stats are a copy")
end)

test("reset clears every registry so a suite can rerun", function()
    local h = harness()
    h.Net.handle(spec("Reset.Me", "event"), function() end, 0)
    h.Net.reset()
    expect(next(h.Net.stats()) == nil, "stats cleared")
    -- Registering the same name again now works, which is the point of reset.
    local ok = pcall(function()
        h.Net.handle(spec("Reset.Me", "event"), function() end, 0)
    end)
    expect(ok, "the name is free after reset")
end)

test("a client validates at the call site in debug mode", function()
    local h = harness({ server = false })
    h.Net.setDebug(true)
    h.ReplicatedStorage.addChild(makeInstance("Folder", "MintRemotes"))
    local folder = h.ReplicatedStorage:FindFirstChild("MintRemotes")
    local remote = makeInstance("RemoteEvent", "Shop.Buy")
    folder.addChild(remote)
    local invalid = spec("Shop.Buy", "event", {
        validate = function(args)
            return type(args[1]) == "string"
        end,
    })
    -- The error must surface at the caller, so `pcall` around the stub catches it
    -- and nothing is sent.
    local ok = pcall(function()
        h.Net.fireServer(invalid, 42)
    end)
    expect(not ok, "invalid call raised")
    expect(#remote.fired == 0, "nothing was sent")
    h.Net.fireServer(invalid, "ok")
    expect(#remote.fired == 1, "a valid call is sent")
end)

test("a client trusts the server in release mode", function()
    local h = harness({ server = false })
    h.Net.setDebug(false)
    h.ReplicatedStorage.addChild(makeInstance("Folder", "MintRemotes"))
    local folder = h.ReplicatedStorage:FindFirstChild("MintRemotes")
    local remote = makeInstance("RemoteEvent", "Shop.Send")
    folder.addChild(remote)
    local strict = spec("Shop.Send", "event", {
        validate = function()
            return false
        end,
    })
    -- In release the stub does not validate; the server does. So no error here.
    local ok = pcall(function()
        h.Net.fireServer(strict, "anything")
    end)
    expect(ok, "release sends without validating")
    expect(#remote.fired == 1, "the message went out")
end)

test("debug validation of a client handler drops the bad message and counts it", function()
    local h = harness({ server = false })
    h.Net.setDebug(true)
    h.ReplicatedStorage.addChild(makeInstance("Folder", "MintRemotes"))
    local folder = h.ReplicatedStorage:FindFirstChild("MintRemotes")
    local remote = makeInstance("RemoteEvent", "Hud.Show")
    folder.addChild(remote)
    local received = 0
    h.Net.handle(
        spec("Hud.Show", "event", {
            validate = function(args)
                return type(args[1]) == "string"
            end,
        }),
        function()
            received += 1
        end,
        1
    )
    -- The handler connects from a spawned thread, so let it run.
    task.wait(0.05)
    expect(remote.onClientEvent ~= nil, "client handler connected")
    remote.onClientEvent(42)
    expect(received == 0, "the invalid message never reached the handler")
    remote.onClientEvent("good")
    expect(received == 1, "a valid message does")
end)

test("a missing remote raises from the client with the qualified name", function()
    local h = harness({ server = false })
    h.ReplicatedStorage.addChild(makeInstance("Folder", "MintRemotes"))
    local ok, message = pcall(function()
        h.Net.fireServer(spec("Absent.Call", "event", { timeout = 0.05 }))
    end)
    expect(not ok, "a call to an absent remote fails")
    expect(string.find(tostring(message), "Absent.Call") ~= nil, "names the remote")
end)

test("dump reports every registered remote and survives having none", function()
    local h = harness()
    expect(h.Net.dump():find("no remotes registered") ~= nil, "empty report")

    h.Net.declare(spec("Hud.Show", "event", { rate = 5, window = 2, timeout = 3 }))
    h.Net.handle(spec("Shop.Buy", "request"), function() return 1 end, 0)
    local report = h.Net.dump()
    expect(report:find("Hud.Show") ~= nil, "listed the declared remote")
    expect(report:find("Shop.Buy") ~= nil, "listed the handled remote")
    expect(report:find("rate 5/2s") ~= nil, "showed the rate: " .. report)
    expect(report:find("request") ~= nil, "showed the kind")
    -- S38 quotes a whole line to the owner, so pin the whole line rather than
    -- the fields one at a time: a formatting change that dropped `errors` would
    -- silently make the documented output wrong.
    -- The values come from the fixture, not from the CLI defaults: this spec has
    -- `timeout = 1`, so the line ends `timeout 1s` (codegen emits `timeout = 10`
    -- for a remote that sets none, which is what the S38 sample shows).
    local line = report:match(" *Shop%.Buy[^\n]*") :: string
    expect(line == "  Shop.Buy  request  rate 30/1s  timeout 1s  calls 0 rejected 0 errors 0", "line is: [" .. tostring(line) .. "]")
    -- Sorted, so two dumps of the same state are comparable in a bug report.
    local hud = report:find("Hud.Show") :: number
    local shop = report:find("Shop.Buy") :: number
    expect(hud < shop, "sorted by name")
end)

-- ---------------------------------------------------------------------------
-- invokeServer: ordering, the double-resume guard and the timeout (BUG G).
--
-- The client is the side under test, so these harnesses are built as clients.
-- The reply arrives at a controlled moment relative to the timeout, which is the
-- axis the shipped bug lived on: it resumed the caller while the caller was
-- parked in `task.wait`.
-- ---------------------------------------------------------------------------
-- A violation is raised inside a background thread, so a test can only see it
-- through the mock's record. Every request test asserts this, which is what
-- makes the mock able to fail on the shipped bug (BUG G).
local function expectNoTaskViolation(h, where)
    expect(
        #h.task.violations == 0,
        (where or "request") .. " violated the task rule: " .. table.concat(h.task.violations, "; ")
    )
end

-- Releases a mock that was told never to answer. The timeout test leaves such a
-- call outstanding by design; without this its poll loop outlives the suite.
local function stopParked(remote)
    remote.released = true
end

local function clientHarness(replyAfter, replyValue, timeout)
    local h = harness({ server = false })
    -- A client needs the instance to exist already; `clientRemote` would
    -- otherwise wait for a remote the mock server never creates.
    local remote = makeInstance("RemoteFunction", "Shop.Price")
    remote.replyAfter = replyAfter
    remote.replyValue = replyValue
    h.state.remoteFolder.addChild(remote)
    return h, remote, spec("Shop.Price", "request", { timeout = timeout or 1 })
end

test("a reply before the timeout returns the value with no error output", function()
    local h, remote, request = clientHarness(0.05, 42, 1)
    local result = h.Net.invokeServer(request, "shield")
    expect(result == 42, "returned the reply, got " .. tostring(result))
    expect(#remote.invoked == 1, "the call reached the server once")
    expectNoTaskViolation(h)
    expect(#h.state.warnings == 0, "no warnings: " .. table.concat(h.state.warnings, "; "))
end)

test("a reply arriving exactly at the timeout settles once", function()
    -- The race the bug lived in: reply and timer fire in the same frame. Either
    -- outcome is correct, but exactly one of them may win, and neither may
    -- resume a parked thread.
    local h, remote, request = clientHarness(0.1, "late", 0.1)
    local result = h.Net.invokeServer(request, "sword")
    expect(result == "late" or result == nil, "settled to one outcome")
    expect(#remote.invoked == 1, "the call reached the server once")
    expectNoTaskViolation(h)
    expect(#h.state.warnings == 0, "no warnings: " .. table.concat(h.state.warnings, "; "))
end)

test("a reply after the timeout is dropped and the call returns nil", function()
    local h, remote, request = clientHarness(0.3, "too late", 0.05)
    local started = os.clock()
    local result = h.Net.invokeServer(request, "sword")
    expect(result == nil, "a late reply cannot be returned, got " .. tostring(result))
    expect(#remote.invoked == 1, "the call still reached the server")
    -- The caller must not have waited for the reply it already gave up on.
    expect(os.clock() - started < 0.25, "returned at the timeout, not after the reply")
    expectNoTaskViolation(h, "late reply")
    expect(#h.state.warnings == 0, "a timeout is not a warning")
end)

test("a throwing InvokeServer becomes nil and counts as a handler error", function()
    local h, remote, request = clientHarness(0, nil, 1)
    remote.replyThrows = "the server went away"
    local ok, result = pcall(h.Net.invokeServer, request, "shield")
    expect(ok, "the call did not propagate the error: " .. tostring(result))
    expect(result == nil, "an error becomes nil")
    local entry = h.Net.stats()["Shop.Price"]
    expect(entry ~= nil and entry.errors == 1, "counted as an error")
    expectNoTaskViolation(h)
end)

test("concurrent requests do not interfere", function()
    -- Each call owns its own settled flag and timer; a shared one would let the
    -- first reply settle every outstanding call.
    local h, remote, request = clientHarness(0.01, "first", 1)
    local results = {}
    local pending = 2
    local done = false
    task.spawn(function()
        results[1] = h.Net.invokeServer(request, "a")
        pending -= 1
        if pending == 0 then done = true end
    end)
    task.spawn(function()
        results[2] = h.Net.invokeServer(request, "b")
        pending -= 1
        if pending == 0 then done = true end
    end)
    local deadline = os.clock() + 5
    while not done and os.clock() < deadline do
        task.wait(0.01)
    end
    expect(results[1] == "first" and results[2] == "first", "both got their own reply")
    expect(#remote.invoked == 2, "two calls reached the server")
    expectNoTaskViolation(h, "concurrent")
end)

test("a debug event handler that throws warns with a traceback", function()
    -- BUG J: a handler calling error("boom") produced no server output in Studio.
    -- The error was contained by pcall, and the warn that should have reported it
    -- was gated on a debug flag nothing in generated code ever set. This asserts
    -- the log itself: message, remote name, and a traceback that names a frame.
    local h = harness()
    h.Net.setDebug(true)
    h.Net.handle(spec("Boom.Event", "event"), function()
        error("boom")
    end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Boom.Event")
    remote.onServerEvent(h.makePlayer("Lee"))
    expect(#h.state.warnings == 1, "one warning, got " .. tostring(#h.state.warnings))
    local message = h.state.warnings[1]
    expect(string.find(message, "Boom.Event") ~= nil, "names the remote: " .. message)
    expect(string.find(message, "boom") ~= nil, "carries the handler's message: " .. message)
    -- A traceback, not just the message: `pcall` alone loses the stack, so the
    -- runtime captures it with xpcall. Assert on a *second* line, because the
    -- header wording differs between Lune ("file:line") and Roblox ("Stack
    -- Begin"/"Stack End") and the contract is "the frames are there", not "the
    -- header is spelled a particular way".
    local _, newlines = string.gsub(message, "\n", "")
    expect(newlines >= 1, "has a frame beyond the error line: " .. message)
    -- The message must appear exactly once. `debug.traceback(msg)` puts the
    -- message in front of the first frame, so a warning built that way said
    -- "Shop:15: boom" twice in Studio before showing any frame; the frames are
    -- built with `debug.traceback(nil, 2)` so the message stays in the summary
    -- line only. Two occurrences is the regression.
    local _, occurrences = string.gsub(message, "boom", "")
    expect(occurrences == 1, string.format("the error text appears %d times, want 1: %s", occurrences, message))
    -- The session must survive: the error was contained, not propagated.
    local ok = pcall(function()
        remote.onServerEvent(h.makePlayer("Max"))
    end)
    expect(ok, "the connection still works after a throwing handler")
end)

test("a debug request handler that throws warns and returns nil", function()
    local h = harness()
    h.Net.setDebug(true)
    h.Net.handle(spec("Boom.Request", "request"), function()
        error("bad request")
    end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Boom.Request")
    local result = remote.OnServerInvoke(h.makePlayer("Nia"))
    expect(result == nil, "a throwing request returns nil, got " .. tostring(result))
    expect(#h.state.warnings == 1, "one warning")
    expect(string.find(h.state.warnings[1], "bad request") ~= nil, h.state.warnings[1])
end)

test("release mode says nothing about a throwing handler", function()
    -- The plan's split: debug diagnoses, release stays quiet. A release server
    -- that warned on every contained error would be noise in production, and the
    -- error count in `Net.dump` is the release-safe signal.
    local h = harness()
    h.Net.setDebug(false)
    h.Net.handle(spec("Quiet.Boom", "event"), function()
        error("boom")
    end, 0)
    local remote = h.state.remoteFolder:FindFirstChild("Quiet.Boom")
    remote.onServerEvent(h.makePlayer("Ola"))
    expect(#h.state.warnings == 0, "no warning in release")
end)

test("the debug flag defaults to off, so a build must set it explicitly", function()
    -- BUG I and J in one assertion. `Net` ships with `debugMode = false` and only
    -- `setDebug` changes it, so anything gated on debug is dead until something
    -- turns it on. In a real build that something is the generated bootstrap
    -- (`bootstrap_startup_contract` asserts the text); this pins the default,
    -- because the *reason* the bug was invisible is that the harness set the flag
    -- by hand and the bootstrap did not. If this ever flips to true the tests
    -- below stop proving anything.
    local h = harness()
    expect(h.Net.isDebug() == false, "a fresh Net is not in debug mode")
    local remote = h.state.remoteFolder:FindFirstChild("Shop.Buy")
    if remote == nil then
        h.Net.handle(spec("Shop.Buy", "event"), function() end, 1)
        remote = h.state.remoteFolder:FindFirstChild("Shop.Buy")
    end
    -- A handler that throws, in the default mode: contained, and silent.
    h.Net.handle(spec("Default.Boom", "event"), function()
        error("boom")
    end, 0)
    local boom = h.state.remoteFolder:FindFirstChild("Default.Boom")
    local ok = pcall(function()
        boom.onServerEvent(h.makePlayer("Pat"))
    end)
    expect(ok, "a throwing handler never propagates")
    expect(#h.state.warnings == 0, "and says nothing until debug is turned on")
    h.Net.setDebug(true)
    boom.onServerEvent(h.makePlayer("Pat"))
    expect(#h.state.warnings == 1, "turning the flag on is what makes it speak")
end)

test("a debug client validates before sending, a release client sends", function()
    -- The client half of BUG I. S30 saw a debug client send a bad payload anyway,
    -- because `Net.setDebug` was never called by the bootstrap. This drives the
    -- same stub a `.mint` call reaches: `fireServer` with a spec whose validator
    -- rejects.
    local function clientSide(debug)
        local h = harness({ server = false })
        h.Net.setDebug(debug)
        local instance = makeInstance("RemoteEvent", "Shop.Buy")
        h.state.remoteFolder.addChild(instance)
        local bad = spec("Shop.Buy", "event", {
            validate = function(): boolean
                return false
            end,
        })
        local raised = not pcall(function()
            h.Net.fireServer(bad, { slot = "NotASlot" })
        end)
        return raised, #instance.fired
    end

    local debugRaised, debugSent = clientSide(true)
    expect(debugRaised, "debug raises at the call site")
    expect(debugSent == 0, "and nothing is sent, got " .. tostring(debugSent))

    local releaseRaised, releaseSent = clientSide(false)
    expect(not releaseRaised, "release does not raise: the server validates")
    expect(releaseSent == 1, "release sends it, got " .. tostring(releaseSent))
end)

-- Each test already ran when it was registered above; this loop is what makes a
-- failure surface. Returning true is the contract `tests/runtime/run.luau` needs.
-- Round 9 M3: a remote handler that raises is reported through `Mint/Explain`
-- in a debug build. The three places that run a handler (a request on the
-- server, an event on the server, an event on the client) share one report.
local Explain = require("../../runtime/Explain")
local netChunk = debug.info(1, "s")
local Shop = {}
function Shop.Buy(_player: any, item: any): number
    local price = item.price
    return price
end
local buyLine = debug.info(Shop.Buy, "l")
local function shopFacts(methods: any)
    Explain.reset()
    Explain.register(netChunk, {
        class = "Shop", file = "src/Shop.mint", side = "server", lines = 4000, parent = nil, fields = {},
        methods = methods or { { "Buy", tostring(buyLine), tostring(buyLine + 3), "p", "item", "Item?" } },
    } :: any)
end
local function expectRemoteReport(text: string, remote: string, message: string)
    local lines = string.split(text, "\n")
    expect(lines[1] == "[MINT2005] [mint net] the handler of " .. remote .. " raised an error", "header: " .. lines[1])
    expect(lines[2] == "  where: src/Shop.mint:" .. tostring(buyLine + 1) .. ", in Shop.Buy", "place: " .. lines[2])
    expect(lines[3] == "  error: " .. message, "message whole: " .. lines[3])
    local _, times = string.gsub(text, "attempt to index nil with 'price'", "")
    expect(times == 1, "the message is printed once, got " .. tostring(times))
    expect(lines[4] == "  possible causes (Mint cannot tell which applies; check each):", "causes labelled possible: " .. lines[4])
    expect(string.find(lines[5], "parameter `item`", 1, true) ~= nil and string.find(lines[5], "Item?", 1, true) ~= nil, "the cause: " .. lines[5])
    expect(lines[6] == "  traceback:", "traceback header: " .. tostring(lines[6]))
    expect(string.find(lines[7], netChunk .. ":" .. tostring(buyLine + 1), 1, true) ~= nil, "the first frame is the raise: " .. tostring(lines[7]))
end
local buyOk, buyMessage = pcall(Shop.Buy, nil, nil)
assert(not buyOk)

test("a debug request handler that raises is reported with the Mint code, place, causes and traceback", function()
    shopFacts()
    local h = harness({ explain = Explain.caught })
    h.Net.setDebug(true)
    h.Net.handle(spec("Shop.Buy", "request"), Shop.Buy, 1)
    local remote = h.state.remoteFolder:FindFirstChild("Shop.Buy")
    local result = remote.OnServerInvoke(h.makePlayer("Ari"), nil)
    expect(result == nil, "a request whose handler raised returns nil")
    expect(#h.state.warnings == 1, "one report, got " .. tostring(#h.state.warnings))
    expectRemoteReport(h.state.warnings[1], "Shop.Buy", buyMessage)
    expect(h.Net.stats()["Shop.Buy"].errors == 1, "the error is counted")
end)

test("a debug event handler that raises is reported the same way, on the server and on the client", function()
    shopFacts()
    local h = harness({ explain = Explain.caught })
    h.Net.setDebug(true)
    h.Net.handle(spec("Shop.Buy", "event"), Shop.Buy, 1)
    local remote = h.state.remoteFolder:FindFirstChild("Shop.Buy")
    remote.onServerEvent(h.makePlayer("Bo"), nil)
    expect(#h.state.warnings == 1, "one report on the server, got " .. tostring(#h.state.warnings))
    expectRemoteReport(h.state.warnings[1], "Shop.Buy", buyMessage)
    remote.onServerEvent(h.makePlayer("Cy"), { price = 3 })
    expect(#h.state.warnings == 1, "the handler still runs after it raised")

    local client = harness({ server = false, explain = Explain.caught })
    client.Net.setDebug(true)
    client.ReplicatedStorage.addChild(makeInstance("Folder", "MintRemotes"))
    local folder = client.ReplicatedStorage:FindFirstChild("MintRemotes")
    local event = makeInstance("RemoteEvent", "Shop.Buy")
    folder.addChild(event)
    client.Net.handle(spec("Shop.Buy", "event"), function(item: any) return Shop.Buy(nil, item) end, 1)
    task.wait(0.05)
    expect(event.onClientEvent ~= nil, "client handler connected")
    event.onClientEvent(nil)
    expect(#client.state.warnings == 1, "one report on the client, got " .. tostring(#client.state.warnings))
    local lines = string.split(client.state.warnings[1], "\n")
    expect(lines[1] == "[MINT2005] [mint net] the handler of Shop.Buy raised an error", "client header: " .. lines[1])
    expect(lines[3] == "  error: " .. buyMessage, "client message whole: " .. lines[3])
end)

test("a report that fails leaves the warning Net printed before reports existed", function()
    -- Facts the renderer cannot read make `Explain.render` raise.
    shopFacts(5)
    expect(not pcall(Explain.render, "MINT2005", "what", buyMessage, nil), "the renderer does fail on these facts")
    local h = harness({ explain = Explain.caught })
    h.Net.setDebug(true)
    h.Net.handle(spec("Shop.Buy", "event"), Shop.Buy, 1)
    local remote = h.state.remoteFolder:FindFirstChild("Shop.Buy")
    remote.onServerEvent(h.makePlayer("Di"), nil)
    expect(#h.state.warnings == 1, "the error is still printed, once; got " .. tostring(#h.state.warnings))
    local text = h.state.warnings[1]
    expect(string.find(text, "[mint net] Shop.Buy handler error: " .. buyMessage .. "\n", 1, true) == 1, "the old warning: " .. text)
    shopFacts()
end)

test("a release build with the hook wired the release way says nothing, as before", function()
    shopFacts()
    local h = harness()
    h.Net.setDebug(false)
    h.Net.handle(spec("Shop.Buy", "event"), Shop.Buy, 1)
    local remote = h.state.remoteFolder:FindFirstChild("Shop.Buy")
    remote.onServerEvent(h.makePlayer("Eli"), nil)
    expect(#h.state.warnings == 0, "release prints nothing for a handler that raised")
    expect(h.Net.stats()["Shop.Buy"].errors == 1, "and still counts it")
    Explain.reset()
end)

-- Round 9 M4: the two runtime lints of `Net` at the levels of a build. `Explain.lint`
-- prints through the global `warn`; here it is the engine loaded with the
-- harness's `warn`, so what it prints is recorded with everything else.
local function lintEngine(h)
    local chunk = assert(loadstring(fs.readFile("runtime/Explain.luau"), "@Explain"))
    setfenv(chunk, setmetatable({ warn = function(message) table.insert(h.warnings, message) end }, { __index = getfenv() }))
    return chunk()
end
local function lintHarness(options)
    local sink = { warnings = {} }
    local engine = lintEngine(sink)
    options = options or {}
    options.lint = engine.lint
    local h = harness(options)
    return h, engine, sink.warnings
end

test("a rejected remote call is MINT2113: allow is silent, warn prints the code, deny raises; the signal fires at every level", function()
    for _, case in { { "allow", 0 }, { "warn", 1 }, { nil, 1 }, { "deny", 0 }, { "forbid", 0 } } do
        local level, printed = case[1], case[2]
        local h, engine, warnings = lintHarness()
        engine.setLevel("MINT2113", level)
        h.Net.setDebug(true)
        h.Net.handle(spec("Loud.Drop", "event", { rate = 0, window = 1 }), function() end, 0)
        local remote = h.state.remoteFolder:FindFirstChild("Loud.Drop")
        local ok, message = pcall(remote.onServerEvent, h.makePlayer("Kim"))
        local label = tostring(level)
        expect(#h.state.violations == 1, label .. ": Net.Violation fires")
        expect(#h.state.warnings == 0, label .. ": the module itself prints nothing")
        expect(#warnings == printed, label .. ": printed " .. tostring(#warnings))
        if level == "deny" or level == "forbid" then
            expect(not ok, label .. ": the call raises")
            expect(message == "[MINT2113] [mint net] Loud.Drop from Kim: rate limit", label .. ": the raised text: " .. tostring(message))
        else
            expect(ok, label .. ": the call returns: " .. tostring(message))
            if printed == 1 then
                expect(warnings[1] == "[MINT2113] [mint net] Loud.Drop from Kim: rate limit", label .. ": the printed text: " .. tostring(warnings[1]))
            end
        end
    end
end)

test("a client handler whose remote never arrives is MINT2114 at the level of the build", function()
    for _, case in { { "allow", 0 }, { "warn", 1 }, { nil, 1 } } do
        local level, printed = case[1], case[2]
        local h, engine, warnings = lintHarness({ server = false })
        engine.setLevel("MINT2114", level)
        h.Net.setDebug(true)
        local called = 0
        h.Net.handle(spec("Hud.Show", "event"), function() called += 1 end, 0)
        expect(#warnings == printed, tostring(level) .. ": printed " .. tostring(#warnings) .. "; module: " .. table.concat(h.state.warnings, "; "))
        expect(#h.state.warnings == 0, tostring(level) .. ": the module itself prints nothing")
        if printed == 1 then
            expect(warnings[1] == "[MINT2114] [mint net] Hud.Show never arrived; handler not connected", "the printed text: " .. tostring(warnings[1]))
        end
        expect(called == 0, "the handler was not connected")
    end
end)

test("as written (a release build), a rejected call in debug mode prints the line from before Round 9", function()
    local h = harness()
    h.Net.setDebug(true)
    h.Net.handle(spec("Loud.Drop", "event", { rate = 0, window = 1 }), function() end, 0)
    h.state.remoteFolder:FindFirstChild("Loud.Drop").onServerEvent(h.makePlayer("Kim"))
    expect(#h.state.warnings == 1 and h.state.warnings[1] == "[mint net] Loud.Drop from Kim: rate limit", "the old line: " .. tostring(h.state.warnings[1]))
end)

local failures = 0
for _, entry in tests do
    local ok, problem = pcall(entry.fn)
    if ok then
        print(string.format("ok   %s", entry.name))
    else
        failures += 1
        print(string.format("FAIL %s\n     %s", entry.name, tostring(problem)))
    end
end
print(string.format("\n%d passed, %d failed", #tests - failures, failures))
assert(failures == 0, string.format("%d runtime test(s) failed", failures))
return true
