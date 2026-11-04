local fs = require("@lune/fs")
local task = require("@lune/task")
local loaded = {}
local warnings = {}
local game = {
    IsLoaded = function() return false end,
    Loaded = { Wait = function() table.insert(warnings, "waited for game") end },
    GetService = function(_, name) assert(name == "RunService"); return { IsClient = function() return false end } end,
}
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
    local globals = { task = task, game = game, script = { GetAttribute = function() return false end }, warn = function(msg) table.insert(warnings, msg) end, require = function(path)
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
if require("@lune/process").env.MINT_MANUAL_STARTUP == "1" then
    assert(not fs.isFile("out/server/MintBootstrap.server.luau"))
    load("Alpha"); load("Beta")
    Mint.runPhases(0.001)
else
    load("MintBootstrap")
end
task.wait()
assert(Mint.started and Recorder.IsStarted() and listener.ready and callbacks == 1)
assert(table.concat(Recorder.entries, ",") == "pre,beta-start,alpha,beta-end,post", table.concat(Recorder.entries, ","))
if require("@lune/process").env.MINT_MANUAL_STARTUP ~= "1" then assert(warnings[1] == "waited for game") end
local found = false
for _, warning in warnings do if string.find(warning, "phase Startup is still running") then found = true end end
assert(found)
Mint.onStarted(function() callbacks += 1 end)
Mint.runPhases(0)
task.wait()
assert(callbacks == 2 and #Recorder.entries == 5)
listener:Destroy()
print("startup phases, bootstrap and Started passed")
