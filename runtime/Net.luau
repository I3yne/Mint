--!strict
-- Net: the `.remoteevent` transport for `@remote` (see docs/REPLICATION.md).
--
-- Everything Roblox-specific goes through `Services` so Lune tests can supply
-- fakes. Handlers are always wrapped in the same order -- rate limit, then
-- validate, then pcall -- so a rejected call never reaches user code and a user
-- error never reaches the client.
local Services = require(script.Parent.Services)

local RunService = Services.get("RunService")
local Players = Services.get("Players")
local ReplicatedStorage = Services.get("ReplicatedStorage")

local Net = {}
Net.__index = Net

export type Spec = {
    name: string,
    kind: "event" | "request",
    rate: number,
    window: number,
    timeout: number,
    validate: (args: { any }) -> boolean,
}

type Bucket = { tokens: number, at: number }
type Stats = { calls: number, rejected: number, errors: number }

local specs: { [string]: Spec } = {}
local connections: { any } = {}
local stats: { [string]: Stats } = {}
local buckets: { [any]: { [string]: Bucket } } = setmetatable({}, { __mode = "k" }) :: any
local folder: Instance? = nil
local isServer = RunService:IsServer()
local debugMode = false

-- Violation is a tiny Signal so the runtime keeps no dependency on the Mint
-- class runtime (Net is required by facades before any class exists).
local handlers: { (player: Player, remote: string, reason: string) -> () } = {}
local violations = {}

local lastViolation: { [string]: number } = {}
local VIOLATION_INTERVAL = 1

function violations.connect(fn: (player: Player, remote: string, reason: string) -> ()): () -> ()
    handlers[#handlers + 1] = fn
    return function()
        local index = table.find(handlers, fn)
        if index then
            table.remove(handlers, index)
        end
    end
end

local function fireViolation(player: Player, remote: string, reason: string)
    -- Throttled per player+remote so a flood cannot spam the game's logger.
    local key = tostring(player) .. "\0" .. remote
    local now = os.clock()
    local previous = lastViolation[key]
    if previous and now - previous < VIOLATION_INTERVAL then
        return
    end
    lastViolation[key] = now
    for _, fn in handlers do
        local ok = pcall(fn, player, remote, reason)
        if not ok then
            -- A broken listener must not break validation.
        end
    end
    if debugMode then
        warn(string.format("[mint net] %s from %s: %s", remote, player.Name, reason))
    end
end

function Net.Violation(player: Player, remote: string, reason: string)
    fireViolation(player, remote, reason)
end

function Net.setDebug(value: boolean)
    debugMode = value
end

local function getFolder(): Instance
    if folder then
        return folder :: Instance
    end
    local existing = ReplicatedStorage:FindFirstChild("MintRemotes")
    if existing then
        folder = existing
        return existing
    end
    local created = Instance.new("Folder")
    created.Name = "MintRemotes"
    created.Parent = ReplicatedStorage
    folder = created
    return created
end

local function remoteName(name: string): string
    -- Qualified names contain a dot, which is legal in an instance name.
    return name
end

local function statsFor(name: string): Stats
    local entry = stats[name]
    if not entry then
        entry = { calls = 0, rejected = 0, errors = 0 }
        stats[name] = entry
    end
    return entry
end

local function withinRate(spec: Spec, player: Player): boolean
    if not isServer then
        return true
    end
    local perPlayer = buckets[player]
    if not perPlayer then
        perPlayer = {}
        buckets[player] = perPlayer
    end
    local now = os.clock()
    local bucket = perPlayer[spec.name]
    if not bucket then
        bucket = { tokens = spec.rate, at = now }
        perPlayer[spec.name] = bucket
    else
        local elapsed = now - bucket.at
        if elapsed > 0 then
            local refill = (spec.rate / spec.window) * elapsed
            bucket.tokens = math.min(spec.rate, bucket.tokens + refill)
            bucket.at = now
        end
    end
    if bucket.tokens < 1 then
        return false
    end
    bucket.tokens -= 1
    return true
end

-- Server: connect a client-to-server handler.
local function handleServer(spec: Spec, fn: (...any) -> any)
    local instance = Instance.new(if spec.kind == "request" then "RemoteFunction" else "RemoteEvent") :: any
    instance.Name = remoteName(spec.name)
    if spec.kind == "request" then
        instance.OnServerInvoke = function(player: Player, ...: any): any
            local entry = statsFor(spec.name)
            entry.calls += 1
            if not withinRate(spec, player) then
                entry.rejected += 1
                fireViolation(player, spec.name, "rate limit")
                return nil
            end
            local args = { ... }
            if not spec.validate(args) then
                entry.rejected += 1
                fireViolation(player, spec.name, "invalid arguments")
                return nil
            end
            local ok, result = pcall(fn, player, table.unpack(args, 1, table.maxn(args)))
            if not ok then
                entry.errors += 1
                if debugMode then
                    warn(string.format("[mint net] %s handler error: %s", spec.name, tostring(result)))
                end
                return nil
            end
            return result
        end
    else
        local connection = instance.OnServerEvent:Connect(function(player: Player, ...: any)
            local entry = statsFor(spec.name)
            entry.calls += 1
            if not withinRate(spec, player) then
                entry.rejected += 1
                fireViolation(player, spec.name, "rate limit")
                return
            end
            local args = { ... }
            if not spec.validate(args) then
                entry.rejected += 1
                fireViolation(player, spec.name, "invalid arguments")
                return
            end
            -- `table.pack` keeps this a single value: the older solver cannot
            -- infer pcall's second return through a dynamic callee.
            local outcome = table.pack(pcall(fn, player, table.unpack(args, 1, table.maxn(args))))
            if not outcome[1] then
                entry.errors += 1
                if debugMode then
                    warn(string.format("[mint net] %s handler error: %s", spec.name, tostring(outcome[2])))
                end
            end
        end)
        connections[#connections + 1] = connection
    end
    instance.Parent = getFolder()
end

-- Client: connect a server-to-client handler, waiting for the instance.
local function handleClient(spec: Spec, fn: (...any) -> ())
    task.spawn(function()
        local parent = getFolder()
        local instance = parent:WaitForChild(remoteName(spec.name), spec.timeout)
        if not instance then
            warn(string.format("[mint net] %s never arrived; handler not connected", spec.name))
            return
        end
        local connection = (instance :: any).OnClientEvent:Connect(function(...: any)
            local entry = statsFor(spec.name)
            entry.calls += 1
            local args = { ... }
            if debugMode and not spec.validate(args) then
                entry.rejected += 1
                fireViolation(Players.LocalPlayer :: Player, spec.name, "invalid arguments from server")
                return
            end
            local outcome = table.pack(pcall(fn, table.unpack(args, 1, table.maxn(args))))
            if not outcome[1] then
                entry.errors += 1
                if debugMode then
                    warn(string.format("[mint net] %s handler error: %s", spec.name, tostring(outcome[2])))
                end
            end
        end)
        connections[#connections + 1] = connection
    end)
end

function Net.handle(spec: Spec, fn: (...any) -> any)
    assert(specs[spec.name] == nil, string.format("remote %s is already registered", spec.name))
    specs[spec.name] = spec
    if isServer then
        if spec.kind == "event" or spec.kind == "request" then
            handleServer(spec, fn)
        end
    else
        handleClient(spec, fn)
    end
end

local function clientRemote(spec: Spec, make: string): any
    local parent = getFolder()
    local existing = parent:FindFirstChild(remoteName(spec.name))
    if existing then
        return existing
    end
    local instance = parent:WaitForChild(remoteName(spec.name), spec.timeout)
    if not instance then
        error(string.format("remote %s is not available", spec.name), 0)
    end
    local _ = make
    return instance
end

function Net.fireServer(spec: Spec, ...: any): ()
    local args = { ... }
    if debugMode and not spec.validate(args) then
        error(string.format("invalid arguments for %s", spec.name), 0)
    end
    local remote = clientRemote(spec, "event")
    remote:FireServer(...)
end

function Net.invokeServer(spec: Spec, ...: any): any
    -- Pack the varargs once: `...` cannot be captured by a nested closure.
    local args = table.pack(...)
    if debugMode and not spec.validate(args) then
        error(string.format("invalid arguments for %s", spec.name), 0)
    end
    local remote = clientRemote(spec, "request")
    local thread = coroutine.running()
    local done = false
    local result: any = nil
    task.spawn(function()
        local ok, value = pcall(function()
            return remote:InvokeServer(table.unpack(args, 1, args.n))
        end)
        if not done then
            done = true
            result = if ok then value else nil
            if coroutine.status(thread) == "suspended" then
                task.spawn(thread)
            end
        end
    end)
    local deadline = os.clock() + spec.timeout
    while not done and os.clock() < deadline do
        task.wait(0.05)
    end
    if not done then
        -- A timed-out call may still run on the server; documented.
        return nil
    end
    return result
end

function Net.fireClient(spec: Spec, player: Player, ...: any)
    local remote = getFolder():FindFirstChild(remoteName(spec.name))
    if not remote then
        return
    end
    local instance = remote :: any
    instance:FireClient(player, ...)
end

function Net.fireAllClients(spec: Spec, ...: any)
    local remote = getFolder():FindFirstChild(remoteName(spec.name))
    if not remote then
        return
    end
    local instance = remote :: any
    instance:FireAllClients(...)
end

function Net.fireAllExcept(spec: Spec, except: Player, ...: any)
    local remote = getFolder():FindFirstChild(remoteName(spec.name))
    if not remote then
        return
    end
    for _, player in Players:GetPlayers() do
        if player ~= except then
            local instance = remote :: any
    instance:FireClient(player, ...)
        end
    end
end

function Net.stats(): { [string]: Stats }
    local copy = {}
    for name, entry in stats do
        copy[name] = { calls = entry.calls, rejected = entry.rejected, errors = entry.errors }
    end
    return copy
end

function Net.reset()
    for _, connection in connections do
        pcall(function()
            connection:Disconnect()
        end)
    end
    table.clear(connections)
    table.clear(specs)
    table.clear(stats)
    table.clear(buckets)
    table.clear(lastViolation)
    table.clear(handlers)
    folder = nil
end

-- PlayerRemoving cleans the bucket table so a long session does not grow it.
-- The table is weakly keyed, but tokens are held per player, so drop eagerly.
if isServer then
    local playerAdded = Players.PlayerRemoving:Connect(function(player)
        buckets[player] = nil
    end)
    connections[#connections + 1] = playerAdded
end

return Net
