local fs = require("@lune/fs")
local task = require("@lune/task")
local debugMode = require("@lune/process").env.MINT_TEST_DEBUG == "1"
local Object = require("./out/shared/Mint/Object")
local game = { GetService = function(_, name) assert(name == "RunService"); return {} end }
local troveChunk = assert(loadstring(fs.readFile("out/shared/Mint/vendor/Trove.luau")))
setfenv(troveChunk, setmetatable({ game = game, task = task }, { __index = getfenv() }))
local Trove = troveChunk()
local maidChunk = assert(loadstring(fs.readFile("out/shared/Mint/Maid.luau")))
setfenv(maidChunk, setmetatable({ require = function(path) assert(path == "./vendor/Trove"); return Trove end }, { __index = getfenv() }))
local Maid = maidChunk()
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local chunk = assert(loadstring(fs.readFile("out/shared/" .. name .. ".luau"), "@" .. name))
    local env = { task = task, require = function(path)
        if path == "./Mint/Object" then return Object end
        if path == "./Mint/Maid" then return Maid end
        if path == "./Base" then return load("Base") end
        error("unexpected dependency " .. path)
    end }
    setfenv(chunk, setmetatable(env, { __index = getfenv() }))
    local result = chunk()
    loaded[name] = result
    return result
end
local Child = load("Child")
local child = Child.new()
task.wait()
assert(table.concat(child.order, ",") == "init,ready", table.concat(child.order, ","))
assert(child.baseReady == 2 and child.nextReady == 3 and child.childReady == 6)
assert(Object.is(child) and child:Verify())
local order = child.order
child:Destroy()
assert(table.concat(order, ",") == "init,ready,child,parent,clean", table.concat(order, ","))
child:Destroy()
assert(#order == 5)
if debugMode then
    local ok, message = pcall(function() return child.order end)
    assert(not ok and string.find(message, "use after Destroy") and string.find(message, "Mint instance created"))
end
local Plain = load("Plain")
local plain = Plain.new()
assert(Object.is(plain) and Object.cast(plain) == plain and plain.value == 7)
plain:Destroy()
plain:Destroy()
local Slow = load("Slow")
local slow = Slow.new()
assert(not slow.done, "yielding _ready must not block construction")
task.wait(0.1)
assert(slow.done)
print("lifecycle hook runtime passed")
