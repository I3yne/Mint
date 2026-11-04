local fs = require("@lune/fs")
local task = require("@lune/task")
local client = require("@lune/process").env.MINT_SIDE == "client"
local debugMode = require("@lune/process").env.MINT_TEST_DEBUG == "1"
local listener, count = nil, 0
local runService = { IsClient = function() return client end, Heartbeat = { Connect = function(_, fn)
    listener = fn
    count += 1
    return { Disconnect = function() end }
end } }
local Object = require("./out/shared/Mint/Object")
local loaded = { Object = Object }
local function load(name)
    if loaded[name] then return loaded[name] end
    local path = if name == "ClientOnly" then "out/client/ClientOnly.luau" else "out/shared/" .. (if name == "Alpha" or name == "Beta" or name == "Gamma" then name else "Mint/" .. name) .. ".luau"
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    local globals = { task = task, script = { GetAttribute = function() return false end }, game = { GetService = function(_, name) assert(name == "RunService"); return runService end }, require = function(path)
        if path == "./Alpha" then return load("Alpha") end
        local dependency = string.match(path, "Mint/(.+)$") or string.match(path, "^%./(.+)$")
        assert(dependency, path)
        return load(dependency)
    end }
    setfenv(chunk, setmetatable(globals, { __index = getfenv() }))
    local result = chunk(); loaded[name] = result; return result
end
local Alpha, Beta, Gamma = load("Alpha"), load("Beta"), load("Gamma")
local calls = {}
local a, b, c = Alpha.new(calls), Beta.new(calls), Gamma.new(calls)
local clientObject = if client then load("ClientOnly").new(calls) else nil
task.wait()
assert(count == 1)
if debugMode then
    local report = load("Mint").leakReport()
    assert(#report == (if client then 4 else 3), #report)
    local found = false
    for _, entry in report do
        if entry.object == c then found = string.find(entry.trace, "Mint instance created") ~= nil end
    end
    assert(found)
end
listener(5)
local expected = if client then "ClientOnly:5,Beta:5,Alpha:5,Alpha:5,Gamma:5" else "Beta:5,Alpha:5,Alpha:5,Gamma:5"
assert(table.concat(calls, ",") == expected, table.concat(calls, ","))
a:Destroy(); c:Destroy()
if clientObject then clientObject:Destroy() end
table.clear(calls); listener(2)
assert(table.concat(calls, ",") == "Beta:2", table.concat(calls, ","))
b:Destroy()
if debugMode then assert(#load("Mint").leakReport() == 0) end
print("generated schedule and inherited cleanup passed")
