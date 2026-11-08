-- End-to-end: the shop example driven headlessly under Lune.
--
-- The server runs first against a fake `ReplicatedStorage`, exactly as it does
-- in a real server: it loads the generated loaders, registers every `@remote`
-- handler and creates the remote instances. The client side then runs against
-- the *same* `ReplicatedStorage`, so it sees the remotes the server left behind.
-- Each side owns its own instance of `runtime/Net.luau`, because `isServer` is
-- captured at load.
--
-- That is what makes the assertions meaningful: they go through generated
-- facades, the generated `MintRemotes` loader, and the runtime together.
--
-- Run from this directory: `lune run run.luau`
local fs = require("@lune/fs")
local task = require("@lune/task")

local function read(relative)
    return assert(fs.readFile(relative), "missing " .. relative)
end

local function expect(condition, message)
    if not condition then
        error("expectation failed: " .. (message or ""), 3)
    end
end

-- Enough of an Instance for the runtime and the generated requires. Assigning
-- `Parent` moves the node between children lists, because `Net` relies on a
-- remote becoming reachable only after its handler is connected.
local function makeInstance(className, name)
    local instance = {
        ClassName = className,
        Name = name or "",
        children = {},
        _parent = nil,
        onServerEvent = nil,
        onServerInvoke = nil,
        onClientEvent = nil,
        fired = {},
    }
    setmetatable(instance, {
        __index = function(self, key)
            if key == "Parent" then
                return rawget(self, "_parent")
            end
            if key == "FindFirstChild" then
                return function(inner, childName)
                    for _, child in inner.children do
                        if child.Name == childName then
                            return child
                        end
                    end
                    return nil
                end
            end
            if key == "WaitForChild" then
                return function(inner, childName, _timeout)
                    for _, child in inner.children do
                        if child.Name == childName then
                            return child
                        end
                    end
                    return nil
                end
            end
            if key == "GetChildren" then
                return function(inner)
                    return table.clone(inner.children)
                end
            end
            -- Generated requires descend the tree by field name.
            if type(key) == "string" then
                for _, child in self.children do
                    if child.Name == key then
                        return child
                    end
                end
            end
            return nil
        end,
        __newindex = function(self, key, value)
            if key ~= "Parent" then
                rawset(self, key, value)
                return
            end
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
        end,
    })

    -- Remote surface. What a client sends is handed straight to the server
    -- callback, and what the server fires is handed to the client callback; the
    -- wire itself is not under test, the generated code around it is.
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
        instance.fired = instance.fired or {}
        table.insert(instance.fired, { ... })
    end
    instance.FireClient = function(_, player, ...)
        table.insert(instance.fired, { player = player, ... })
    end
    instance.FireAllClients = function(_, ...)
        table.insert(instance.fired, { all = true, ... })
    end
    return instance
end

-- ---------------------------------------------------------------------------
-- Shared world state: one ReplicatedStorage, one player list.
-- ---------------------------------------------------------------------------
local players = {}
local function makePlayer(name)
    local player = { Name = name, UserId = #players + 1 }
    table.insert(players, player)
    return player
end

local ReplicatedStorage = makeInstance("ReplicatedStorage", "ReplicatedStorage")
local Players = {
    LocalPlayer = makePlayer("Local"),
    GetPlayers = function()
        return players
    end,
    PlayerRemoving = {
        Connect = function(_, _callback)
            return { Disconnect = function() end }
        end,
    },
}
local RunService = { IsServer = function() return true end }

-- `Services` is loaded once; each side flips `RunService` before loading `Net`,
-- which reads it at module scope.
local function loadServices()
    local chunk = assert(loadstring(read("out/shared/Mint/Services.luau"), "@Services"))
    setfenv(chunk, setmetatable({}, { __index = getfenv() }))
    return chunk()
end
local Services = loadServices()
Services.set("ReplicatedStorage", ReplicatedStorage)
Services.set("Players", Players)
Services.set("RunService", RunService)

-- ---------------------------------------------------------------------------
-- The fake tree over the build output, so `script.Parent.X` resolves.
-- ---------------------------------------------------------------------------
local sharedRoot = makeInstance("Folder", "SharedContent")
sharedRoot.Parent = ReplicatedStorage
local serverRoot = makeInstance("Folder", "ServerCode")
serverRoot.Parent = makeInstance("Folder", "ServerScriptService")
local clientRoot = makeInstance("Folder", "ClientCode")
clientRoot.Parent = makeInstance("Folder", "StarterPlayerScripts")

local modulePaths = {}
local function populate(parent, relative)
    for _, entry in fs.readDir(relative) do
        local full = relative .. "/" .. entry
        if fs.isDir(full) then
            local folder = parent:FindFirstChild(entry)
            if not folder then
                folder = makeInstance("Folder", entry)
                folder.Parent = parent
            end
            populate(folder, full)
        elseif entry:match("%.luau$") then
            local name = entry:gsub("%.luau$", "")
            local node = parent:FindFirstChild(name)
            if not node then
                node = makeInstance("ModuleScript", name)
                node.Parent = parent
            end
            modulePaths[node] = full
        end
    end
end
populate(sharedRoot, "out/shared")
populate(serverRoot, "out/server")
populate(clientRoot, "out/client")

local function scriptFor(relative)
    local root, rest
    if relative:match("^out/server/") then
        root, rest = serverRoot, relative:gsub("^out/server/", "")
    elseif relative:match("^out/client/") then
        root, rest = clientRoot, relative:gsub("^out/client/", "")
    else
        root, rest = sharedRoot, relative:gsub("^out/shared/", "")
    end
    local node = root
    for segment in rest:gsub("%.luau$", ""):gmatch("[^/]+") do
        node = node:FindFirstChild(segment)
        assert(node, "no node for " .. segment .. " in " .. relative)
    end
    return node
end

-- ---------------------------------------------------------------------------
-- A side: its own module cache and its own `Net`. Shared modules (`out/shared`)
-- are reloaded per side too, which is what lets each side hold a different
-- `Net` while still being the same generated source.
-- ---------------------------------------------------------------------------
local function newSide(side)
    local isServer = side == "server"
    local cache = {}

    RunService.IsServer = function() return isServer end
    Services.set("RunService", RunService)

    local function load(relative)
        if cache[relative] then
            return cache[relative]
        end
        local chunk = assert(loadstring(read(relative), "@" .. relative))
        setfenv(chunk, setmetatable({
            script = scriptFor(relative),
            game = { GetService = function(_, service)
                return assert(Services.get(service), "no fake service " .. service)
            end },
            require = function(target)
                local path = type(target) == "string" and target or modulePaths[target]
                if type(path) ~= "string" then
                    error("a generated require resolved to nil in " .. relative)
                end
                -- `Services` must be the configured instance, not a fresh load,
                -- or every side would talk to its own empty service table.
                if path:match("Services%.luau$") then
                    return Services
                end
                return load(path)
            end,
            task = task,
            warn = function(message) print("[warn] " .. tostring(message)) end,
            Instance = { new = function(className) return makeInstance(className) end },
            os = os, math = math, table = table, string = string,
            tostring = tostring, pcall = pcall, coroutine = coroutine,
            setmetatable = setmetatable, type = type, assert = assert,
            error = error, print = print,
        }, { __index = getfenv() }))
        local value = chunk()
        cache[relative] = value
        return value
    end

    -- The loader resolves a sibling as `script.Parent.<Class>`, so a side module
    -- is always required by the path its own tree node lives at.
    local function requireNode(node)
        return load(assert(modulePaths[node], "unmapped module node"))
    end

    return { side = side, load = load, requireNode = requireNode, cache = cache }
end

-- ---------------------------------------------------------------------------
-- Server
-- ---------------------------------------------------------------------------
local server = newSide("server")
local Shop = server.load("out/server/server/Shop.luau")
local serverLoader = server.load("out/server/MintRemotes.luau")
serverLoader.load()

-- The folder is `remoteFolder` in mint.config; the loader tells the runtime,
-- so the harness asks the runtime rather than assuming the default.
local remoteFolderName = read("mint.config"):match("remoteFolder%s*=%s*([%w_]+)") or "MintRemotes"
local folder = ReplicatedStorage:FindFirstChild(remoteFolderName)
expect(folder ~= nil, "the server created the remote folder")
expect(folder:FindFirstChild("Shop.Buy") ~= nil, "Buy remote exists after load()")
expect(folder:FindFirstChild("Shop.GetPrice") ~= nil, "GetPrice remote exists")
-- `Hud`'s handlers live on the client, so `Net.declare` in the client facade is
-- what creates these on the server. Without it `fireClient` drops every call.
expect(folder:FindFirstChild("Hud.ShowMessage") ~= nil, "ShowMessage declared by the facade")
expect(folder:FindFirstChild("Hud.Announce") ~= nil, "Announce declared by the facade")

local alice = players[1]
local buy = folder:FindFirstChild("Shop.Buy")
expect(buy.onServerEvent ~= nil, "Buy has a server handler")
buy.onServerEvent(alice, { slot = "Weapon", id = "sword", count = 2 })
-- `Shop.PriceOf` prices a weapon at 25 flat, so the count does not multiply.
expect(Shop.Revenue() == 25, "the handler ran through Net, revenue " .. tostring(Shop.Revenue()))
expect(Shop.LastBuyer() == alice, "the handler saw the player the engine supplied")

-- A request answers with the handler's value.
local getPrice = folder:FindFirstChild("Shop.GetPrice")
local receipt = getPrice.OnServerInvoke(alice, "shield")
expect(type(receipt) == "table" and receipt.paid == 40, "GetPrice returned a receipt")

-- Validation runs before the handler, and the rejected payloads never reach it.
local serverNet = server.cache["out/shared/Mint/Net.luau"]
local violations = {}
serverNet.Violation:Connect(function(player, remote, reason)
    table.insert(violations, { player = player, remote = remote, reason = reason })
end)

local revenueBefore = Shop.Revenue()
-- A wrong enum value.
buy.onServerEvent(alice, { slot = "NotASlot", id = "sword", count = 1 })
-- An extra field: the validator compares the key count, so a client cannot
-- smuggle a key the handler might later read.
buy.onServerEvent(alice, { slot = "Weapon", id = "sword", count = 1, bonus = 999 })
-- A string over `maxLen`.
buy.onServerEvent(alice, { slot = "Weapon", id = string.rep("x", 300), count = 1 })
-- A metatable is NOT in this list, and deliberately so: Roblox drops metatables
-- when it serializes a remote argument, so by the time the server sees the table
-- it is plain and passes. The harness handing the metatable straight to
-- `onServerEvent` models something the engine never delivers, and asserting on it
-- here would have certified a security property that does not exist. The check
-- still runs where it can -- on the sending side, before serialization -- and
-- `Net.fireServer` in debug is what exercises it (see the client section below).

expect(Shop.Revenue() == revenueBefore, "no invalid payload reached the handler")
-- One report, not three: the signal is throttled per player+remote to one per
-- second so a flood cannot spam the game's logger. The handler staying untouched
-- above is the security property; the count is only the notification.
expect(#violations == 1, "the rejections were reported once, got " .. #violations)

-- The generated bootstrap is what Studio actually runs, and it is where the
-- debug flag has to be turned on: `Net.setDebug` defaults to false and nothing
-- else calls it, so a bootstrap that forgets it makes debug behave exactly like
-- release (BUG I and J). That contract is asserted in
-- `crates/mint-cli/tests/bootstrap_debug_flag.rs`, because executing the
-- bootstrap here would mean mocking every instance API the start-up phases use;
-- the flag's *effect* is covered by the debug/release cases in this file.

-- ---------------------------------------------------------------------------
-- Client: the same tree, the other `Net`.
-- ---------------------------------------------------------------------------
local client = newSide("client")
local clientLoader = client.load("out/client/MintRemotes.luau")
clientLoader.load()
local clientNet = client.cache["out/shared/Mint/Net.luau"]

local showMessage = folder:FindFirstChild("Hud.ShowMessage")
expect(showMessage.onClientEvent ~= nil, "the client connected ShowMessage")

-- Server to client, to one player: the stub takes the target first.
local Hud = client.load("out/shared/client/HudRemotes.luau")
Hud.ShowMessage(alice, "welcome")
expect(#showMessage.fired == 1, "one delivery")
expect(showMessage.fired[1].player == alice, "addressed to the target")
expect(showMessage.fired[1][1] == "welcome", "carried the text")

-- To everyone: the stub takes no target.
local announce = folder:FindFirstChild("Hud.Announce")
Hud.Announce("restock")
expect(announce.fired[1].all == true, "announce addresses all clients")

-- The client-side handler really runs when the server fires at it.
showMessage.onClientEvent("hello from the server")

-- To everyone but one player: the stub takes the excluded player first and the
-- excluded player is not part of the payload the client receives.
local announceExcept = folder:FindFirstChild("Hud.AnnounceExcept")
expect(announceExcept ~= nil, "the except remote was declared")
expect(announceExcept.onClientEvent ~= nil, "the client connected AnnounceExcept")
-- `fireAllExcept` walks the player list, so the world needs two players for the
-- exclusion to be observable; with one, nothing is delivered.
local eve = makePlayer("Eve")
local frank = makePlayer("Frank") -- `makePlayer` appends to the list `GetPlayers` returns
Players.LocalPlayer = eve
local beforeExcept = #announceExcept.fired
Hud.AnnounceExcept(frank, "stepped away")
local delivered = #announceExcept.fired - beforeExcept
-- Everyone in the list except Frank: the local player, Alice and Eve.
expect(delivered == #players - 1, "everyone but the excluded player, got " .. delivered)
expect(announceExcept.fired[#announceExcept.fired].player == eve, "the last delivery was Eve")
expect(
    announceExcept.fired[#announceExcept.fired][1] == "stepped away",
    "only the real payload follows the target"
)

-- ---------------------------------------------------------------------------
-- Client to server through the client's own facade: the stub builds the payload
-- and `Net.fireServer` sends it, so the two halves are joined by the shared tree.
-- ---------------------------------------------------------------------------
local clientFacade = client.load("out/shared/server/ShopRemotes.luau")
local sent = clientFacade
local before = Shop.Revenue()
clientNet.debug = true
-- The stub writes into the remote's `fired` list; feed that back into the
-- server callback the way the engine would.
local payload = { slot = "Armour", id = "plate", count = 1 }
sent.Buy(payload)
expect(#buy.fired == 1, "the client stub fired the server remote")
buy.onServerEvent(alice, buy.fired[1][1])
expect(Shop.Revenue() == before + 5, "the round trip moved revenue")

-- The exact S27 sequence: a client buys a sword x2 and the server's static state
-- moves. `PriceOf` prices a Weapon at a flat 25, so the count does not multiply
-- and the expected revenue after this call is exactly 25 more.
local revenueBefore = Shop.Revenue()
local PurchaseModule = server.load("out/shared/shared/Purchase.luau")
local ItemSlotModule = server.load("out/shared/shared/ItemSlot.luau")
local sword = PurchaseModule.new(ItemSlotModule.Weapon, "sword", 2)
sent.Buy(sword)
buy.onServerEvent(alice, buy.fired[#buy.fired][1])
expect(
    Shop.Revenue() == revenueBefore + 25,
    "sword x2 priced at 25 flat, revenue " .. tostring(Shop.Revenue())
)
expect(Shop.LastBuyer() == alice, "the handler recorded the buyer")

-- Revenue lives in the class module's static state, so a second `require` of the
-- same path must observe it. Studio's Command Bar is reported to disagree
-- (STUDIO_TODO S27), which is why the harness proves the module-level fact here:
-- if a fresh load returned a different table, this would fail.
local again = server.load("out/server/server/Shop.luau")
expect(again.Revenue() == Shop.Revenue(), "a re-require sees the same static state")
expect(again.Revenue() > 0, "revenue survived the re-require")

-- ---------------------------------------------------------------------------
-- Debug vs release. Debug validates on the client before sending and raises at
-- the call site; release trusts the caller and leaves validation to the server,
-- which is where it always runs. Both are exercised so the example documents the
-- difference instead of assuming it.
-- ---------------------------------------------------------------------------
local function freshClient()
    local side = newSide("client")
    side.load("out/client/MintRemotes.luau").load()
    return side
end

local debugClient = freshClient()
-- Set by hand here because this harness wires its own side. In a real build the
-- generated bootstrap does it; `bootstrap_startup_contract` in the CLI tests
-- asserts that, because executing a real bootstrap would mean mocking every
-- instance API the start-up phases touch.
debugClient.cache["out/shared/Mint/Net.luau"].setDebug(true)
local debugFacade = debugClient.load("out/shared/server/ShopRemotes.luau")
local raised = not pcall(function()
    debugFacade.Buy({ slot = "NotASlot", id = "sword", count = 1 })
end)
expect(raised, "debug raises at the call site for an invalid payload")
-- The metatable check belongs here and only here: it must fire before the
-- arguments are serialized, so the sending side is the single place it can work.
local metatableRejected = not pcall(function()
    debugFacade.Buy(setmetatable({ slot = "Weapon", id = "sword", count = 1 }, {}))
end)
expect(metatableRejected, "debug rejects a metatable before it leaves the client")

local releaseClient = freshClient()
releaseClient.cache["out/shared/Mint/Net.luau"].setDebug(false)
local releaseFacade = releaseClient.load("out/shared/server/ShopRemotes.luau")
-- No error: release sends it and lets the server reject it, which is the whole
-- point of running validation on the receiving side.
local firedBefore = #buy.fired
releaseFacade.Buy({ slot = "NotASlot", id = "sword", count = 1 })
expect(#buy.fired == firedBefore + 1, "release sends without client-side validation")

-- `Net.dump()` is the thing a developer reaches for when a remote is silent, so
-- its shape is worth pinning: one header, one sorted line per remote, and the
-- counters that actually moved.
local report = serverNet.dump()
local lines = {}
for line in string.gmatch(report, "[^\n]+") do
    table.insert(lines, line)
end
expect(lines[1] == "[mint net] server", "dump names the side: " .. tostring(lines[1]))
local listed = {}
for index = 2, #lines do
    local name = string.match(lines[index], "^  (%S+)  ")
    if name then table.insert(listed, name) end
end
local sorted = table.clone(listed)
table.sort(sorted)
local same = #listed == #sorted
if same then
    for index = 1, #listed do
        if listed[index] ~= sorted[index] then same = false end
    end
end
expect(same, "dump lines are sorted by name")
expect(#listed >= 3, "dump lists the registered remotes, got " .. #listed)
local buyLine = string.match(report, "\n  Shop%.Buy  ([^\n]+)")
expect(buyLine ~= nil, "dump has a line for Shop.Buy")
expect(string.find(buyLine, "rate 30/1s", 1, true) ~= nil, "rate is reported: " .. tostring(buyLine))
expect(string.find(buyLine, "timeout 10s", 1, true) ~= nil, "timeout is reported: " .. tostring(buyLine))
expect(string.find(buyLine, "calls ", 1, true) ~= nil, "call count is reported")
-- A request keeps its own timeout; a per-remote value that silently fell back
-- to the default would be a spec-plumbing bug the counts would not show.
local priceLine = string.match(report, "\n  Shop%.GetPrice  ([^\n]+)")
expect(
    priceLine ~= nil and string.find(priceLine, "timeout 5s", 1, true) ~= nil,
    "GetPrice reports its own timeout: " .. tostring(priceLine)
)

print("e2e ok: " .. tostring(#violations) .. " violation(s), revenue " .. tostring(Shop.Revenue()))
return true
