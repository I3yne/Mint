-- Test real output from the incremental Rust emitter, not hand-written Luau.
local fs = require("@lune/fs")
local process = require("@lune/process")
local dir = assert(process.env.MINT_SYSTEM_EMIT_FIXTURES)
local mockSignal = { new = function()
    local callbacks = {}
    return {
        Connect = function(_, callback) table.insert(callbacks, callback) end,
        Fire = function(_, ...) for _, callback in callbacks do callback(...) end end,
        Ignored = function() end,
    }
end }
local function run(name)
    local source = fs.readFile(dir .. "/" .. name .. ".luau")
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "1" then
        source = string.gsub(source, 'if coroutine.status%(__mint_init%) ~= "dead" then', 'if false then')
    end
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "reactive" then
        source = string.gsub(source, ":Fire%(", ":Ignored(")
    end
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "defaults" and name == "defaults" then
        local count
        source, count = string.gsub(source, "__mint_arg_0 = seed", "__mint_arg_0 = 0")
        assert(count == 1, "default mutation must apply exactly once")
    end
    local chunk = assert(loadstring(source, "System-" .. name))
    setfenv(chunk, setmetatable({ __mockSignal = mockSignal }, { __index = getfenv() }))
    return pcall(chunk)
end
local ok, system = run("good")
assert(ok and system.count == 2, "_init must run at module load: " .. tostring(system))
ok, system = run("error")
assert(not ok and string.find(tostring(system), "expected init failure", 1, true), "_init errors must propagate")
ok, system = run("yield")
assert(not ok and string.find(tostring(system), "must not yield", 1, true), "yielding _init must fail")
print("System emitter: init executes, errors propagate, yielding is rejected")

ok, system = run("reactive")
assert(ok, tostring(system))
local changes, pings = {}, {}
system.CountChanged:Connect(function(new, old) table.insert(changes, tostring(new) .. ":" .. tostring(old)) end)
system.Ping:Connect(function(value) table.insert(pings, value) end)
system.Add(3); system.Add(0); system.PingNow(7)
assert(table.concat(changes, ",") == "4:1", "reactive events must fire only on change")
assert(pings[1] == 7, "module-level signal must fire")
print("System emitter: module signal and reactive write pass")

ok, system = run("defaults")
assert(ok and system.count == 3, "local initializer must run")
system.Add(); system.Add(2)
assert(system.count == 8, "default argument uses lexical local and explicit argument overrides it")
print("System emitter: lexical locals and default arguments pass")
