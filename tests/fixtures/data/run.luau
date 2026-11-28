local fs = require("@lune/fs")
local task = require("@lune/task")
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local runtime = name == "Object" or name == "Mint" or name == "Signal" or name == "Explain" or string.find(name, "/")
    local path = if runtime then "out/shared/Mint/" .. name .. ".luau" else "out/shared/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    setfenv(chunk, setmetatable({ task = task, script = { GetAttribute = function() return false end }, require = function(path)
        local dependency = string.match(path, "Mint/(.+)$") or string.match(path, "^%./(.+)$")
        assert(dependency, path)
        return load(dependency)
    end }, { __index = getfenv() }))
    local result = chunk(); loaded[name] = result; return result
end
local State = load("State")
local Hit = load("Hit")
local Runner = load("Runner")
assert(table.isfrozen(State) and State.Idle == "Idle" and State.Run == "Run")
local hit = Hit.new("first")
assert(hit.name == "first" and hit.dmg == 5 and hit.note == nil)
local other = Hit.clone(hit)
other.dmg = 10
assert(hit.dmg == 5 and other.dmg == 10)
local r = Runner.new()
assert(r.state == State.Idle and r:Make().dmg == 5 and r:Describe() == "waiting")
r:Set(State.Jump)
assert(r.state == "Jump" and r:Describe() == "moving")
if require("@lune/process").env.MINT_TEST_DEBUG == "1" then
    r.state = "invalid"
    local ok, message = pcall(function() return r:Describe() end)
    assert(not ok and string.find(message, "unreachable match"))
end
local registry = load("Classes")
assert(registry.State == State and registry.Hit == Hit)
print("enum and struct runtime passed")
local Snapshot = load("Snapshot")
local snapshot = Snapshot.new()
assert(snapshot.state == State.Idle and snapshot.hit.dmg == 5)
print("data dependency imports passed")
