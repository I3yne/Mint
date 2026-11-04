local fs = require("@lune/fs")
local task = require("@lune/task")
local TableUtil = require("../../runtime/TableUtil")
local Object = require("../../runtime/Object")
local Services = require("../../runtime/Services")

local function load(path, globals)
    local chunk = assert(loadstring(fs.readFile(path), "@" .. path))
    setfenv(chunk, setmetatable(globals, { __index = getfenv() }))
    return chunk()
end

local mockService = {}
Services.set("Mock", mockService)
assert(Services.get("Mock") == mockService)
Services.reset()
local t = { value = 1 }
t.self = t
local c = TableUtil.deepClone(t)
assert(c ~= t and c.self == c and c.value == 1)
local frozen = { nested = {} }
frozen.nested.back = frozen
TableUtil.deepFreeze(frozen)
assert(table.isfrozen(frozen) and table.isfrozen(frozen.nested))
assert(TableUtil.merge({x = 1}, {x = 2, y = 3}).x == 2)

local game = { GetService = function(_, name) assert(name == "RunService"); return {} end }
local Trove = load("vendor/trove/init.luau", { game = game, task = task })
local createSignal = load("vendor/signalplus/source/init.luau", { script = { GetAttribute = function() return false end }, task = task })
local moduleScript = { Parent = { vendor = { Trove = "Trove", SignalPlus = "SignalPlus" } } }
local function injectedRequire(module)
    if module == "Trove" then return Trove end
    if module == "SignalPlus" then return createSignal end
    error("unknown mocked module: " .. tostring(module))
end
local Maid = load("runtime/Maid.luau", { script = moduleScript, require = injectedRequire })
local Signal = load("runtime/Signal.luau", { script = moduleScript, require = injectedRequire })
local Mint = load("runtime/Mint.luau", { script = { Parent = { Signal = "Signal" } }, require = function(path) assert(path == "Signal"); return Signal end, task = task })
local calls = {}
local parent = Mint.class("Parent")
parent._destroy = function() table.insert(calls, "parent") end
parent.__methods = { _destroy = parent._destroy, Destroy = Object.Destroy }
local child = Mint.class("Child", parent)
child._destroy = function() table.insert(calls, "child") end
local object = setmetatable({ maid = { Clean = function() table.insert(calls, "maid") end } }, child)
assert(Object.is(object) and Object.cast(object) == object)
object:Destroy()
assert(table.concat(calls, ",") == "child,parent,maid")
object:Destroy()
assert(#calls == 3)

assert(Maid == Trove)
local signal = Signal.new()
local maid = Maid.new()
local count = 0
maid:Connect(signal, function(value) count += value end)
signal:Once(function(value) count += value * 10 end)
signal:Fire(2)
signal:Fire(1)
task.wait()
assert(count == 23, tostring(count))
maid:Clean()
signal:Fire(10)
task.wait()
assert(count == 23)
signal:Destroy()
local debugClass = Mint.class("Debug")
debugClass.Destroy = Object.Destroy
debugClass.__debug = true
local doomed = setmetatable({ __creationTrace = "created here", value = 5 }, debugClass)
doomed:Destroy()
local ok, message = pcall(function() return doomed.value end)
assert(not ok and string.find(message, "use after Destroy") and string.find(message, "created here"))
print("runtime core and real vendor checks passed")
return true
