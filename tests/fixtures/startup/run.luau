-- Server-side boot of tests/fixtures/startup: bootstrap, phase ordering and the
-- debug startup trace. Run with tools/lune from a built project directory.
local fs = require("@lune/fs")
local task = require("@lune/task")
local loaded = {}
local warnings = {}
local printed = {}
local game = {
    IsLoaded = function() return false end,
    Loaded = { Wait = function() table.insert(warnings, "waited for game") end },
    GetService = function(_, name)
        if name == "RunService" then
            return { IsClient = function() return false end, IsServer = function() return true end }
        end
        -- The debug bootstrap turns `Net`'s debug flag on (D067), which loads the
        -- runtime, which asks for the services it binds at module scope. These are
        -- the minimum a headless `Net` needs before anything is called.
        if name == "Players" then
            return {
                LocalPlayer = nil,
                GetPlayers = function() return {} end,
                PlayerRemoving = { Connect = function() return { Disconnect = function() end } end },
            }
        end
        assert(name == "ReplicatedStorage", "unexpected service " .. name)
        -- The client bootstrap finds its shared root here; the server must never
        -- touch game.Loaded (S07 regression).
        --
        -- The debug bootstrap now also requires `SharedContent.Mint.Net` to turn
        -- its debug flag on (D067), so the root has to resolve one level deeper.
        -- The node is a marker the `require` shim below recognises by identity;
        -- a bare `{}` made this a "No such file or directory" when the shim
        -- string-matched a nil path.
        local net = { Name = "Net", mintModule = "Net" }
        local shared = {
            Name = "SharedContent",
            Mint = { Name = "Mint", Net = net },
        }
        return {
            Name = "ReplicatedStorage",
            FindFirstChild = function(_, child) return child == "SharedContent" and shared or nil end,
            WaitForChild = function(_, child) return child == "SharedContent" and shared or nil end,
        }
    end,
}
local function capturePrint(...)
    local parts = {}
    for i = 1, select("#", ...) do parts[i] = tostring((select(i, ...))) end
    table.insert(printed, table.concat(parts, " "))
end
local function load(name)
    if loaded[name] then return loaded[name] end
    local path
    if name == "Classes" then path = "out/server/Classes.luau"
    elseif name == "MintBootstrap" then path = "out/server/MintBootstrap.server.luau"
    elseif name == "Recorder" or name == "Alpha" or name == "Beta" or name == "Listener" then path = "out/shared/" .. name .. ".luau"
    elseif name == "SignalPlus" then path = "out/shared/Mint/vendor/SignalPlus.luau"
    elseif name == "Trove" then path = "out/shared/Mint/vendor/Trove.luau"
    else path = "out/shared/Mint/" .. name .. ".luau" end
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    -- `script.Parent.Services` is how a runtime module reaches its sibling, so
    -- the fake `script` needs a `Parent` that can hand one back. Only the
    -- modules that ask for a sibling resolve; anything else is a test bug.
    local siblings = { Services = "Services" }
    local scriptNode = {
        GetAttribute = function() return false end,
        Parent = setmetatable({}, {
            __index = function(_, key)
                return siblings[key] and { mintModule = siblings[key] } or nil
            end,
        }),
    }
    local globals = { task = task, game = game, print = capturePrint, script = scriptNode, warn = function(msg) table.insert(warnings, msg) end, require = function(path)
        -- A generated require is either a module node from the fake tree (the
        -- bootstrap asks for `SharedContent.Mint.Net` this way) or a name the
        -- fixture already maps.
        if type(path) == "table" then
            local name = path.mintModule
            assert(name, "an unmapped module node was required")
            return load(name)
        end
        local dependency = string.match(path, "([^/]+)$")
        assert(dependency, path)
        return load(dependency)
    end }
    setfenv(chunk, setmetatable(globals, { __index = getfenv() }))
    local result = chunk(); loaded[name] = if result == nil then true else result; return result
end
local Mint = load("Mint")
local Recorder = load("Recorder")
local listener = load("Listener").new()
task.wait()
assert(not listener.ready and not Recorder.IsStarted())
local callbacks = 0
Mint.onStarted(function() callbacks += 1 end)
local manual = require("@lune/process").env.MINT_MANUAL_STARTUP == "1"
if manual then
    Mint.setStartupTrace(true)
    assert(not fs.isFile("out/server/MintBootstrap.server.luau"))
    load("Alpha"); load("Beta")
    Mint.runPhases(0.001)
else
    load("MintBootstrap")
end
task.wait()
assert(Mint.started and Recorder.IsStarted() and listener.ready and callbacks == 1)
assert(table.concat(Recorder.entries, ",") == "alpha-pre,beta-start,alpha-startup,beta-end,alpha-post", table.concat(Recorder.entries, ","))
-- Regression for S07: the server bootstrap must never block on game load.
for _, warning in warnings do
    assert(warning ~= "waited for game", "server bootstrap waited for game.Loaded")
end
local found = false
for _, warning in warnings do
    if string.find(warning, "phase Startup is still running") then
        found = true
        -- The warning must name the handler that is actually blocking startup.
        assert(string.find(warning, "waiting on: Beta", 1, true), "warning should name Beta: " .. warning)
        assert(not string.find(warning, "waiting on: Alpha", 1, true), "Alpha finished; it must not be blamed: " .. warning)
    end
end
assert(found, "the yielding Startup handler should trip startupWarnSeconds")
-- Debug builds print a trace the owner can read in the Studio Output window.
-- Release must print none of it (the trace call is not generated at all).
local expectTrace = require("@lune/process").env.MINT_STARTUP_TRACE ~= "release"
local function traced(pattern)
    for _, line in printed do if string.find(line, pattern, 1, true) then return true end end
    return false
end
if expectTrace then
assert(traced("[mint startup] startup begin"), "missing startup begin trace")
assert(traced("[mint startup] PreStartup begin (1 handler)"), "missing PreStartup begin trace")
assert(traced("[mint startup] PreStartup handler start Alpha"), "missing handler start trace")
assert(traced("[mint startup] PreStartup handler end Alpha"), "missing handler end trace")
assert(traced("[mint startup] Startup handler start Beta"), "missing Beta start trace")
assert(traced("[mint startup] Startup handler end Beta"), "missing Beta end trace")
assert(traced("[mint startup] Startup handler end Alpha"), "missing Alpha end trace")
assert(traced("[mint startup] Startup end"), "missing phase end trace")
assert(traced("[mint startup] PostStartup end"), "missing PostStartup end trace")
assert(traced("[mint startup] startup complete"), "missing startup complete trace")
else
for _, line in printed do assert(not string.find(line, "[mint startup]", 1, true), "release build printed a startup trace: " .. line) end
end
-- Phase begin lines must appear in order.
local order = { "startup begin", "PreStartup begin", "Startup begin", "PostStartup begin", "startup complete" }
local last = 0
if expectTrace then
for _, wanted in order do
    for index, line in printed do
        if index > last and string.find(line, "[mint startup] " .. wanted, 1, true) then last = index; break end
    end
end
assert(last > 0 and string.find(printed[last], "startup complete", 1, true), "startup trace is out of order")
end
Mint.onStarted(function() callbacks += 1 end)
Mint.runPhases(0)
task.wait()
assert(callbacks == 2 and #Recorder.entries == 5)
listener:Destroy()
print("startup phases, bootstrap and Started passed")
