--!nonstrict
-- Runs the Studio probe of `examples/explain` (S65 to S72) in Lune: the
-- modules `mint build` wrote, the generated server bootstrap and the real
-- probe script, in a stand-in DataModel built from the Rojo project file.
-- This is not a substitute for Studio. What it assumes about Studio is stated
-- where it is built in, and the controls below turn two of the assumptions
-- off to show that the probe reports it:
--
--   EXPLAIN_HARNESS_PRIVATE_G=1   every module gets its own `_G`
--   EXPLAIN_HARNESS_NO_LOG=1      LogService.MessageOut never fires
--   EXPLAIN_HARNESS_SWALLOW=1     the Output loses every line of a Mint report
--
-- Run it from the project directory after `mint build`. It prints what the
-- probe prints and exits non-zero when a script raised an error the probe did
-- not expect or the probe did not finish.
local fs = require("@lune/fs")
local process = require("@lune/process")
local serde = require("@lune/serde")
local luneTask = require("@lune/task")

local privateG = process.env.EXPLAIN_HARNESS_PRIVATE_G == "1"
local noLog = process.env.EXPLAIN_HARNESS_NO_LOG == "1"
local swallow = process.env.EXPLAIN_HARNESS_SWALLOW == "1"
local projectFile = process.env.EXPLAIN_HARNESS_PROJECT or "studio.project.json"

-- ---------------------------------------------------------------------------
-- Signals. A handler runs in its own thread, as an engine event handler does.
-- ---------------------------------------------------------------------------
local function newSignal()
    local connections = {}
    local signal = {}
    function signal.Connect(_, fn)
        local connection = { fn = fn, Connected = true }
        table.insert(connections, connection)
        function connection.Disconnect(self)
            self.Connected = false
        end
        return connection
    end
    function signal.Fire(_, ...)
        for _, connection in table.clone(connections) do
            if connection.Connected then
                luneTask.spawn(connection.fn, ...)
            end
        end
    end
    return signal
end

-- ---------------------------------------------------------------------------
-- Instances: a name, a parent, children by name. Assumed of Studio: the chunk
-- name of a script is its full name without the leading "game.", which is
-- what `debug.info(1, "s")` and the position in an error message give.
-- ---------------------------------------------------------------------------
local methods = {}
local function newInstance(name, className, parent)
    local instance = setmetatable({ Name = name, ClassName = className, Parent = parent, __children = {} }, {
        __index = function(self, key)
            if methods[key] then
                return methods[key]
            end
            local child = rawget(self, "__children")[key]
            if child == nil then
                error(string.format("%s is not a valid member of %s \"%s\"", tostring(key), className, name), 2)
            end
            return child
        end,
    })
    if parent then
        rawget(parent, "__children")[name] = instance
    end
    return instance
end
function methods.FindFirstChild(self, name)
    return rawget(self, "__children")[name]
end
function methods.WaitForChild(self, name)
    local child = rawget(self, "__children")[name]
    if child == nil then
        error("WaitForChild: " .. name .. " never appears in this harness", 2)
    end
    return child
end
function methods.GetFullName(self)
    local parts = {}
    local at = self
    while at and rawget(at, "ClassName") ~= "DataModel" do
        table.insert(parts, 1, rawget(at, "Name"))
        at = rawget(at, "Parent")
    end
    return table.concat(parts, ".")
end
function methods.GetAttribute()
    return nil
end

local game = newInstance("game", "DataModel", nil)
local scripts = {}

local function mount(path, name, parent)
    if fs.isDir(path) then
        local folder = newInstance(name, "Folder", parent)
        for _, entry in fs.readDir(path) do
            local stem, kind = entry, nil
            if string.sub(entry, -12) == ".server.luau" then
                stem, kind = string.sub(entry, 1, -13), "Script"
            elseif string.sub(entry, -12) == ".client.luau" then
                stem, kind = string.sub(entry, 1, -13), "LocalScript"
            elseif string.sub(entry, -5) == ".luau" then
                stem, kind = string.sub(entry, 1, -6), "ModuleScript"
            elseif not fs.isDir(path .. "/" .. entry) then
                continue
            end
            if kind then
                local instance = newInstance(stem, kind, folder)
                rawset(instance, "__source", path .. "/" .. entry)
                if kind == "Script" then
                    table.insert(scripts, instance)
                end
            else
                mount(path .. "/" .. entry, entry, folder)
            end
        end
        return
    end
    local kind = if string.sub(path, -12) == ".server.luau" then "Script" elseif string.sub(path, -12) == ".client.luau" then "LocalScript" else "ModuleScript"
    local instance = newInstance(name, kind, parent)
    rawset(instance, "__source", path)
    if kind == "Script" then
        table.insert(scripts, instance)
    end
end

local function build(node, name, parent)
    if node["$path"] then
        mount(node["$path"], name, parent)
        return
    end
    local instance = newInstance(name, node["$className"] or name, parent)
    for key, child in node do
        if string.sub(key, 1, 1) ~= "$" then
            build(child, key, instance)
        end
    end
end
local project = serde.decode("json", fs.readFile(projectFile))
for key, child in project.tree do
    if string.sub(key, 1, 1) ~= "$" then
        build(child, key, game)
    end
end

-- ---------------------------------------------------------------------------
-- Services
-- ---------------------------------------------------------------------------
local heartbeat = newSignal()
local messageOut = newSignal()
local MessageType = {
    MessageOutput = { Name = "MessageOutput" },
    MessageWarning = { Name = "MessageWarning" },
    MessageError = { Name = "MessageError" },
}
local services = {
    RunService = {
        Heartbeat = heartbeat,
        IsClient = function()
            return false
        end,
        IsServer = function()
            return true
        end,
        IsStudio = function()
            return true
        end,
    },
    LogService = { MessageOut = messageOut },
}
function methods.GetService(_, name)
    return services[name] or methods.WaitForChild(game, name)
end
function methods.BindToClose() end

-- ---------------------------------------------------------------------------
-- The Output. Assumed of Studio: one call of print or warn is one MessageOut
-- event with the whole text, delivered after the call returns.
-- ---------------------------------------------------------------------------
local output = {}
local redErrors = 0
local function emit(kind, text)
    if swallow and (string.find(text, "Mint scheduler", 1, true) or string.find(text, "MINT2001", 1, true)) then
        return
    end
    print(text)
    table.insert(output, text)
    if not noLog then
        luneTask.defer(function()
            messageOut:Fire(text, kind)
        end)
    end
end
local function text(...)
    local parts = table.pack(...)
    for index = 1, parts.n do
        parts[index] = tostring(parts[index])
    end
    return table.concat(parts, " ")
end

-- ---------------------------------------------------------------------------
-- Scripts and modules
-- ---------------------------------------------------------------------------
-- Roblox's `task.wait()` without a time resumes on the next frame.
local frameWaiters = {}
local task = setmetatable({
    wait = function(seconds)
        if seconds ~= nil then
            return luneTask.wait(seconds)
        end
        local started = os.clock()
        table.insert(frameWaiters, coroutine.running())
        coroutine.yield()
        return os.clock() - started
    end,
}, { __index = luneTask })

local sharedG = {}
local results = {}
local running = {}
local base = getfenv()
local function environment(instance)
    return setmetatable({
        game = game,
        script = instance,
        task = task,
        Enum = { MessageType = MessageType },
        _G = if privateG then {} else sharedG,
        print = function(...)
            emit(MessageType.MessageOutput, text(...))
        end,
        warn = function(...)
            emit(MessageType.MessageWarning, text(...))
        end,
        require = function(target)
            if type(target) ~= "table" or rawget(target, "ClassName") ~= "ModuleScript" then
                error("require of something that is not a ModuleScript: " .. tostring(target), 2)
            end
            if results[target] ~= nil then
                return results[target]
            end
            -- Reading a file yields in Lune, so another script can ask for a
            -- module that is still loading. As in the engine, it waits.
            local waited = os.clock()
            while running[target] do
                if os.clock() - waited > 5 then
                    error("require of " .. methods.GetFullName(target) .. " did not finish (a cycle?)", 2)
                end
                luneTask.wait()
            end
            if results[target] ~= nil then
                return results[target]
            end
            running[target] = true
            local chunk = assert(loadstring(fs.readFile(rawget(target, "__source")), "=" .. methods.GetFullName(target)))
            setfenv(chunk, _G.__environment(target))
            local ok, value = pcall(chunk)
            running[target] = nil
            if not ok then
                error(value, 0)
            end
            results[target] = value
            return value
        end,
    }, { __index = base })
end
_G.__environment = environment

local finished = false
local function run(instance)
    local chunk = assert(loadstring(fs.readFile(rawget(instance, "__source")), "=" .. methods.GetFullName(instance)))
    setfenv(chunk, environment(instance))
    luneTask.spawn(function()
        local ok, message = xpcall(chunk, function(raised)
            return tostring(raised) .. "\n" .. debug.traceback()
        end)
        if not ok then
            redErrors += 1
            emit(MessageType.MessageError, "RED ERROR [" .. methods.GetFullName(instance) .. "]: " .. tostring(message))
        end
        if rawget(instance, "Name") == "ExplainProbe" then
            finished = true
        end
    end)
end

-- The frame loop.
local alive = true
luneTask.spawn(function()
    local previous = os.clock()
    while alive do
        luneTask.wait(1 / 240)
        local now = os.clock()
        heartbeat:Fire(now - previous)
        previous = now
        local waiting = frameWaiters
        frameWaiters = {}
        for _, thread in waiting do
            luneTask.spawn(thread)
        end
    end
end)

-- Server scripts start in name order within their folder; the generated
-- bootstrap before the probe is what the probe waits for anyway.
table.sort(scripts, function(a, b)
    return methods.GetFullName(a) < methods.GetFullName(b)
end)
for _, instance in scripts do
    if string.find(methods.GetFullName(instance), "ServerScriptService", 1, true) == 1 then
        run(instance)
    end
end

local deadline = os.clock() + (tonumber(process.env.EXPLAIN_HARNESS_SECONDS or "") or 60)
while not finished and os.clock() < deadline do
    luneTask.wait(0.05)
end
luneTask.wait(0.1)
alive = false
print(string.format("HARNESS finished=%s red_errors=%d lines=%d", tostring(finished), redErrors, #output))
if not finished or redErrors > 0 then
    process.exit(1)
end
process.exit(0)
