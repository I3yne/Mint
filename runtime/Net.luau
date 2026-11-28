--!strict
-- Net: the `.remoteevent` transport for `@remote` (see docs/REPLICATION.md).
--
-- Everything Roblox-specific goes through `Services` so Lune tests can supply
-- fakes. Handlers are always wrapped in the same order -- rate limit, then
-- validate, then pcall -- so a rejected call never reaches user code and a user
-- error never reaches the caller. Nothing here kicks or bans: violations are
-- reported through `Net.Violation` and are themselves throttled.
local Services = require(script.Parent.Services)

local RunService = Services.get("RunService")
local Players = Services.get("Players")
local ReplicatedStorage = Services.get("ReplicatedStorage")

local Net = {}

export type Spec = {
    name: string,
    kind: "event" | "request",
    rate: number,
    window: number,
    timeout: number,
    reliable: boolean?,
    validate: (args: { any }) -> boolean,
}

export type Stats = { calls: number, rejected: number, errors: number }

type Bucket = { tokens: number, at: number }
type Handler = (player: Player, remote: string, reason: string) -> ()

local specs: { [string]: Spec } = {}
local connections: { any } = {}
local stats: { [string]: Stats } = {}
-- Weakly keyed by Player and cleaned on PlayerRemoving, so a session that sees
-- many players does not accumulate buckets.
local buckets: { [Player]: { [string]: Bucket } } = setmetatable({}, { __mode = "k" }) :: any
-- Lazy client-side cache of remote instances, keyed by qualified name.
local clientRemotes: { [string]: Instance } = {}
local folder: Instance? = nil
local folderName = "MintRemotes"
local isServer = RunService:IsServer()
local debugMode = false

local handlers: { Handler } = {}
-- Runtime lints: see the note above the same line in `Object.luau`.
local lint: (code: string, default: string, message: string) -> string? = function(_code, default, message) if default == "deny" then return message end; warn(message); return nil end -- [mint:lint-hook]
local lastViolation: { [string]: number } = {}
local VIOLATION_INTERVAL = 1

-- `Net.Violation` is a tiny signal, not the Mint Signal class: Net is required by
-- facades before any class exists, so it must not depend on the class runtime.
local Violation = {}
function Violation:Connect(fn: Handler): () -> ()
    handlers[#handlers + 1] = fn
    return function()
        local index = table.find(handlers, fn)
        if index then
            table.remove(handlers, index)
        end
    end
end
Net.Violation = Violation :: any

local function reportViolation(player: Player, remote: string, reason: string)
    -- Throttled per player+remote so a flood cannot spam the game's logger.
    local key = tostring(player) .. "\0" .. remote
    local now = os.clock()
    local previous = lastViolation[key]
    if previous and now - previous < VIOLATION_INTERVAL then
        return
    end
    lastViolation[key] = now
    for _, fn in handlers do
        -- A broken listener must not break validation.
        pcall(fn, player, remote, reason)
    end
    if debugMode then
        local raised = lint("MINT2113", "warn", string.format("[mint net] %s from %s: %s", remote, player.Name, reason))
        if raised then error(raised, 0) end
    end
end

function Net.setDebug(value: boolean)
    debugMode = value
end

function Net.isDebug(): boolean
    return debugMode
end

-- The folder is created once by `Net` on the server and replicated to clients.
function Net.setFolderName(name: string)
    folderName = name
    folder = nil
end

local function getFolder(): Instance
    local cached = folder
    if cached then
        return cached
    end
    local existing = ReplicatedStorage:FindFirstChild(folderName)
    if existing then
        folder = existing
        return existing
    end
    -- Clients cannot create it: the server owns the folder. Creating one here
    -- would produce an empty client-only folder that replicates nowhere.
    if not isServer then
        local waited = ReplicatedStorage:WaitForChild(folderName, 10)
        if waited then
            folder = waited
            return waited
        end
        error(string.format("remote folder %s is not available", folderName), 0)
    end
    local created = Instance.new("Folder")
    created.Name = folderName
    created.Parent = ReplicatedStorage
    folder = created
    return created
end

local function statsFor(name: string): Stats
    local entry = stats[name]
    if not entry then
        entry = { calls = 0, rejected = 0, errors = 0 }
        stats[name] = entry
    end
    return entry
end

-- Token bucket per remote per Player, refilled at `rate / window` tokens/second.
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

-- Reject extra arguments as well as ill-typed ones: a caller that passes more
-- arguments than declared has a bug, and silently ignoring them hides it.
local function validateCall(spec: Spec, args: { any }, expected: number): boolean
    if #args > expected then
        return false
    end
    return spec.validate(args)
end

-- Reports an error this module caught: true when a report was printed. This
-- line is the release form and reports nothing; a debug build replaces it by
-- a require of `Mint/Explain` (Round 9 M3, D163).
local caught: (print: (string) -> (), code: string, what: string, message: any, traceback: string?) -> boolean = function() return false end -- [mint:explain-hook]

-- A handler that throws is contained (the `pcall` in the wrapper) and, in debug,
-- reported with a traceback. `pcall` alone loses the stack, so the traceback is
-- captured inside it with `xpcall` at the call site and handed here -- a
-- `debug.traceback()` called now would describe this function, not the throw.
--
-- `debug.traceback(nil, 2)` deliberately builds the *frames only*. Passing the
-- message makes the first frame repeat it, and on Roblox that produced a warning
-- that said "Shop:15: boom" twice before showing any frame. The message is
-- already in front of this string; `2` drops the capture function itself, so the
-- first frame is the throw site the developer wants.
local function handlerError(spec: Spec, entry: Stats, trace: any, stack: string?)
    entry.errors += 1
    if debugMode then
        local detail = tostring(trace)
        if stack and #stack > 0 then
            detail = detail .. "\n" .. stack
        end
        if caught(warn, "MINT2005", "[mint net] the handler of " .. spec.name .. " raised an error", trace, stack) then return end
        warn(string.format("[mint net] %s handler error: %s", spec.name, detail))
    end
end

-- Server: create the instance and connect the handler.
local function handleServer(spec: Spec, fn: (...any) -> any, expected: number)
    local className = if spec.kind == "request" then "RemoteFunction" else "RemoteEvent"
    if className == "RemoteEvent" and spec.reliable == false then
        className = "UnreliableRemoteEvent"
    end
    local instance = Instance.new(className) :: any
    instance.Name = spec.name
    if spec.kind == "request" then
        instance.OnServerInvoke = function(player: Player, ...: any): any
            local entry = statsFor(spec.name)
            entry.calls += 1
            if not withinRate(spec, player) then
                entry.rejected += 1
                reportViolation(player, spec.name, "rate limit")
                return nil
            end
            local args = table.pack(...)
            if not validateCall(spec, args, expected) then
                entry.rejected += 1
                reportViolation(player, spec.name, "invalid arguments")
                return nil
            end
            local stack = ""
            local outcome = table.pack(xpcall(
                fn,
                function(err: any): any
                    stack = debug.traceback(nil, 2)
                    return err
                end,
                player,
                table.unpack(args, 1, args.n)
            ))
            if not outcome[1] then
                handlerError(spec, entry, outcome[2], stack)
                return nil
            end
            -- Request/response replies are not validated on the way out: the
            -- type is checked when the handler returns it, in Luau, not here.
            return outcome[2]
        end
    else
        local connection = instance.OnServerEvent:Connect(function(player: Player, ...: any)
            local entry = statsFor(spec.name)
            entry.calls += 1
            if not withinRate(spec, player) then
                entry.rejected += 1
                reportViolation(player, spec.name, "rate limit")
                return
            end
            local args = table.pack(...)
            if not validateCall(spec, args, expected) then
                entry.rejected += 1
                reportViolation(player, spec.name, "invalid arguments")
                return
            end
            local stack = ""
            local outcome = table.pack(xpcall(
                fn,
                function(err: any): any
                    stack = debug.traceback(nil, 2)
                    return err
                end,
                player,
                table.unpack(args, 1, args.n)
            ))
            if not outcome[1] then
                handlerError(spec, entry, outcome[2], stack)
            end
        end)
        connections[#connections + 1] = connection
    end
    -- Parent last: a client must never observe a remote with no handler.
    instance.Parent = getFolder()
end

-- Client: wait for the server to create the instance, then connect.
local function handleClient(spec: Spec, fn: (...any) -> any, expected: number)
    task.spawn(function()
        local instance = getFolder():WaitForChild(spec.name, spec.timeout)
        if not instance then
            if debugMode then
                local raised = lint("MINT2114", "warn", string.format("[mint net] %s never arrived; handler not connected", spec.name))
                if raised then error(raised, 0) end
            end
            return
        end
        clientRemotes[spec.name] = instance
        local connection = (instance :: any).OnClientEvent:Connect(function(...: any)
            local entry = statsFor(spec.name)
            entry.calls += 1
            local args = table.pack(...)
            -- The server already validated; this is a developer safety net, so it
            -- only runs in debug mode and cannot drop a legitimate message.
            if debugMode and not validateCall(spec, args, expected) then
                entry.rejected += 1
                reportViolation(Players.LocalPlayer :: Player, spec.name, "invalid arguments from server")
                return
            end
            local stack = ""
            local outcome = table.pack(xpcall(
                fn,
                function(err: any): any
                    stack = debug.traceback(nil, 2)
                    return err
                end,
                table.unpack(args, 1, args.n)
            ))
            if not outcome[1] then
                handlerError(spec, entry, outcome[2], stack)
            end
        end)
        connections[#connections + 1] = connection
    end)
end

-- A server-to-client remote's *handler* lives on the client, so the class that
-- owns it never runs `Net.handle` on the server. Something still has to create
-- the instance there: `fireClient` looks it up by name and drops the message
-- when it is missing, which would make every server-to-client remote silently
-- dead. The server-side facade calls `Net.declare` for exactly those remotes,
-- so the instances exist as soon as the server boots.
function Net.declare(spec: Spec)
    if not isServer then
        return
    end
    if specs[spec.name] then
        return
    end
    specs[spec.name] = spec
    local parent = getFolder()
    if parent:FindFirstChild(spec.name) then
        return
    end
    local className = if spec.kind == "request" then "RemoteFunction" else "RemoteEvent"
    if className == "RemoteEvent" and spec.reliable == false then
        className = "UnreliableRemoteEvent"
    end
    local instance = Instance.new(className) :: any
    instance.Name = spec.name
    -- No handler on this side, so there is nothing to connect before parenting.
    instance.Parent = parent
end

-- `expected` is the number of values the remote carries (params minus the
-- implicit player), generated alongside the spec so the runtime never needs to
-- introspect the handler.
function Net.handle(spec: Spec, fn: (...any) -> any, expected: number?)
    assert(specs[spec.name] == nil, string.format("remote %s is already registered", spec.name))
    specs[spec.name] = spec
    local count = expected or 0
    if isServer then
        handleServer(spec, fn, count)
    else
        handleClient(spec, fn, count)
    end
end

local function clientRemote(spec: Spec): any
    local cached = clientRemotes[spec.name]
    if cached then
        return cached
    end
    local parent = getFolder()
    local existing = parent:FindFirstChild(spec.name)
    if existing then
        clientRemotes[spec.name] = existing
        return existing
    end
    -- Lazy and yielding, never a busy wait: the server normally creates remotes
    -- during its own load, which precedes any client call.
    local instance = parent:WaitForChild(spec.name, spec.timeout)
    if not instance then
        error(string.format("remote %s is not available", spec.name), 0)
    end
    clientRemotes[spec.name] = instance
    return instance
end

function Net.fireServer(spec: Spec, ...: any): ()
    local args = table.pack(...)
    if debugMode and not spec.validate(args) then
        -- Raise at the call site so the Studio stack trace points at the .mint
        -- line that made the call, not inside Net.
        error(string.format("invalid arguments for %s", spec.name), 0)
    end
    local remote = clientRemote(spec)
    remote:FireServer(table.unpack(args, 1, args.n))
end

-- Returns nil on timeout, validation failure or handler error; the three are
-- deliberately not distinguished. A call that times out may still run on the
-- server, so handlers should be idempotent or guard on a request id.
--
-- Two rules make this work, and both were learned the hard way (D064):
--
-- * Nothing resumes the caller. It waits in `task.wait`, and `task.spawn` on a
--   thread that is already waiting is an error in Roblox -- "Cannot call
--   task.spawn on a thread that is already 'waiting' in the task library". The
--   watcher only publishes a result; the caller collects it on its own wake-up.
-- * The timeout counts slices of `task.wait`, not seconds of `os.clock`. Roblox
--   documents `os.clock` as CPU time, which need not advance while a thread
--   yields, so a clock-based deadline could spin forever when a handler never
--   replies. A single long `task.delay` is the other tempting form and is
--   correct on Roblox, but a cancelled delay still holds a Lune process for its
--   full duration, which made the offline suite hang once per long request.
function Net.invokeServer(spec: Spec, ...: any): any
    local args = table.pack(...)
    if debugMode and not spec.validate(args) then
        error(string.format("invalid arguments for %s", spec.name), 0)
    end
    local remote = clientRemote(spec)

    -- `settled` is the single gate. The FIRST of {reply, timeout} wins and every
    -- later write is dropped, so a reply that arrives after the timeout can
    -- neither resume the caller nor overwrite a result it already returned.
    local settled = false
    local timedOut = false
    local succeeded = false
    local value: any = nil

    task.spawn(function()
        local outcome = table.pack(pcall(function()
            return remote:InvokeServer(table.unpack(args, 1, args.n))
        end))
        if settled then
            -- Timed out already: the call still happened, the answer is dropped.
            return
        end
        settled = true
        succeeded = outcome[1]
        value = outcome[2]
    end)

    -- The wait is sliced rather than counted from a clock. `os.clock` is
    -- documented as CPU time on Roblox and need not advance while a thread
    -- yields, so a deadline built from it can stall; counting the slices that
    -- actually elapsed is what the scheduler observes. Slicing also avoids one
    -- long `task.delay`: a delay cancelled before it fires still keeps a Lune
    -- process alive for its whole duration, which made the offline suite hang
    -- per request. Every slice yields, so the thread that delivers the reply
    -- still runs.
    local slice = math.min(0.02, spec.timeout)
    local slices = math.max(1, math.ceil(spec.timeout / slice))
    for _ = 1, slices do
        if settled then
            break
        end
        task.wait(slice)
    end
    if not settled then
        settled = true
        timedOut = true
    end

    if timedOut then
        return nil
    end
    if not succeeded then
        handlerError(spec, statsFor(spec.name), value)
        return nil
    end
    return value
end

-- Server-to-client stubs. A missing remote means the client has not loaded the
-- handler yet; that is dropped rather than queued, because a stale message
-- delivered later is worse than none.
function Net.fireClient(spec: Spec, player: Player, ...: any)
    local remote = getFolder():FindFirstChild(spec.name)
    if not remote then
        return
    end
    local instance = remote :: any
    instance:FireClient(player, ...)
end

function Net.fireAllClients(spec: Spec, ...: any)
    local remote = getFolder():FindFirstChild(spec.name)
    if not remote then
        return
    end
    local instance = remote :: any
    instance:FireAllClients(...)
end

function Net.fireAllExcept(spec: Spec, except: Player, ...: any)
    local remote = getFolder():FindFirstChild(spec.name)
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

-- A one-shot report of every registered remote and how it has behaved, for a
-- bug report or a live ops command. `stats()` is the machine-readable form; this
-- is the thing a human pastes into a chat. Kept separate so a release build can
-- drop it if it ever needs to: nothing in the runtime calls it.
function Net.dump(): string
    local lines = { string.format("[mint net] %s", if isServer then "server" else "client") }
    local names = {}
    for name in specs do
        table.insert(names, name)
    end
    table.sort(names)
    for _, name in names do
        local spec = specs[name]
        local entry = stats[name] or { calls = 0, rejected = 0, errors = 0 }
        table.insert(
            lines,
            string.format(
                "  %s  %s  rate %d/%gs  timeout %gs  calls %d rejected %d errors %d",
                name,
                spec.kind,
                spec.rate,
                spec.window,
                spec.timeout,
                entry.calls,
                entry.rejected,
                entry.errors
            )
        )
    end
    if #names == 0 then
        table.insert(lines, "  (no remotes registered)")
    end
    return table.concat(lines, "\n")
end

function Net.stats(): { [string]: Stats }
    local copy = {}
    for name, entry in stats do
        copy[name] = { calls = entry.calls, rejected = entry.rejected, errors = entry.errors }
    end
    return copy
end

-- Tests only: clears registries, disconnects everything and drops the folder
-- reference so the next call re-resolves it.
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
    table.clear(clientRemotes)
    folder = nil
end

-- Server-only bookkeeping. Registered outside `Net.handle` so `reset` can be
-- followed by a fresh registration in tests without leaking this connection.
if isServer then
    local removing = Players.PlayerRemoving:Connect(function(player)
        -- The table is weak, but a bucket holds numbers, so drop eagerly too.
        buckets[player] = nil
    end)
    connections[#connections + 1] = removing
end

return Net
