-- Test real output from the incremental Rust emitter, not hand-written Luau.
local fs = require("@lune/fs")
local process = require("@lune/process")
local dir = assert(process.env.MINT_SYSTEM_EMIT_FIXTURES)
local mockSignal = { new = function()
    local callbacks = {}
    return {
        Connect = function(_, callback)
            local entry = { callback = callback, active = true }
            table.insert(callbacks, entry)
            return { Disconnect = function() entry.active = false end }
        end,
        Fire = function(_, ...) for _, entry in callbacks do if entry.active then entry.callback(...) end end end,
        Ignored = function() end,
    }
end }
local mockMaid = { new = function()
    local connections = {}
    return {
        Connect = function(_, signal, callback) local conn = signal:Connect(callback); table.insert(connections, conn); return conn end,
        Destroy = function() for _, conn in connections do conn:Disconnect() end end,
    }
end }
local other = { hp = 3, HpChanged = mockSignal.new() }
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
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "reentrant" and name == "handlers" then
        local count
        source, count = string.gsub(source, 'Score%.__reactive_count = true', 'Score.__reactive_count = false')
        assert(count == 1, "reentrancy mutation must apply exactly once")
    end
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "reset" and name == "handlers" then
        local count
        source, count = string.gsub(source, 'Score%.__reactive_count = nil', 'Score.__reactive_count = true')
        assert(count == 1, "reset mutation must apply exactly once")
    end
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "cross" and name == "cross" then
        local count
        source, count = string.gsub(source, "Other%.HpChanged:Fire%(", "Other.HpChanged:Ignored(")
        assert(count == 1, "cross-system mutation must apply exactly once")
    end
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "cleanup" and name == "handlers" then
        local count
        source, count = string.gsub(source, 'Score%.maid:Destroy%(%)', 'print("cleanup omitted")')
        assert(count == 1, "cleanup mutation must apply exactly once")
    end
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "ready" and name == "lifecycle" then
        local count
        source, count = string.gsub(source, "_ready%(%)%; Score%.__mint_handler_", "Score.__mint_handler_")
        assert(count == 1, "ready mutation must apply exactly once")
    end
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "shutdown-cleanup" and name == "shutdown_cleanup" then
        local count
        source, count = string.gsub(source, "; Score%.__mint_cleanup%(%)", "; print(\"cleanup omitted\")")
        assert(count == 1, "shutdown cleanup mutation must apply exactly once")
    end
    local chunk = assert(loadstring(source, "System-" .. name))
    setfenv(chunk, setmetatable({ __mockSignal = mockSignal, __mockMaid = mockMaid, __other = other }, { __index = getfenv() }))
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

ok, system = run("handlers")
assert(ok, tostring(system))
system.Add(3)
assert(system.count == 5 and system.handled == 1, "reactive handler must suppress reentrant notification")
local handlerOk, handlerError = pcall(function() system.Add(4) end)
assert(not handlerOk and string.find(tostring(handlerError), "expected handler failure", 1, true), "handler error must propagate")
system.Add(1)
assert(system.count == 10 and system.handled == 3, "reactive guard must reset after handler errors")
system.__mint_cleanup()
system.Add(1)
assert(system.count == 11 and system.handled == 3, "cleanup must disconnect System handlers")
print("System emitter: signal handler and reentrancy guard pass")

ok, system = run("cross")
assert(ok, tostring(system))
local observed = {}
other.HpChanged:Connect(function(new, old) table.insert(observed, tostring(new) .. ":" .. tostring(old)) end)
system.Touch(2); system.Touch(0)
local shadow = { hp = 20 }; system.Shadow(shadow)
assert(other.hp == 5 and table.concat(observed, ",") == "5:3" and shadow.hp == 21, "cross-System reactive write must notify and respect shadowing")
print("System emitter: cross-System reactive write passes")

-- These internal hooks are deliberately not exposed in the public type; project
-- builds keep them guarded until bootstrap and scheduler registration are wired.
ok, system = run("lifecycle")
assert(ok, tostring(system))
assert(system.state == 0 and system.__mint_phase_Startup, "startup must be deferred")
system.__mint_phase_Startup()
assert(system.state == 10, "private _ready must precede own Startup handler")
assert(#system.__mint_static_handlers == 1 and system.__mint_static_handlers[1].event == "Heartbeat", "scheduled handler metadata")
system.__mint_static_handlers[1].run(3)
assert(system.state == 13, "static handler receives event arguments")
system.__mint_phase_Shutdown()
assert(system.state == 15, "shutdown handler must run")
print("System emitter: lifecycle hooks and static handler metadata pass")

ok, system = run("shutdown_cleanup")
assert(ok, tostring(system))
system.Ping:Fire()
assert(system.handled == 1, "handler connected before shutdown")
local shutdownOk, shutdownError = pcall(system.__mint_phase_Shutdown)
assert(not shutdownOk and string.find(tostring(shutdownError), "shutdown failed", 1, true), "shutdown error must propagate")
system.Ping:Fire()
assert(system.handled == 1, "shutdown error must still clean up")
print("System emitter: shutdown cleans up after errors")
