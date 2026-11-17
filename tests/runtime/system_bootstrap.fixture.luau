local fs = require("@lune/fs")
local process = require("@lune/process")
local task = require("@lune/task")
local root = assert(process.env.MINT_SYSTEM_LIFECYCLE_FIXTURES)
local mode = assert(process.env.MINT_SYSTEM_BUILD_MODE)
local function signal()
    local listeners = {}
    return { Connect = function(_, callback)
        local entry = { active = true, callback = callback }; table.insert(listeners, entry)
        return { Disconnect = function() entry.active = false end }
    end, Once = function() error("not used") end, Fire = function(_, ...) for _, entry in listeners do if entry.active then entry.callback(...) end end end }
end
local mockSignal = { new = signal }
local mockMaid = { new = function()
    local connections = {}
    return { Connect = function(_, sig, cb) local c = sig:Connect(cb); table.insert(connections, c); return c end,
        Destroy = function() for _, c in connections do c:Disconnect() end end }
end }
local heartbeat = signal()
local close
local game = {
    BindToClose = function(_, callback) assert(not close); close = callback end,
    GetService = function(_, name)
        assert(name == "RunService", name)
        return { Heartbeat = heartbeat, IsClient = function() return false end, IsServer = function() return true end }
    end,
}
local realVendor = process.env.MINT_SYSTEM_REAL_VENDOR == "1"
local loaded = if realVendor then {} else { Signal = mockSignal, Maid = mockMaid }
local warnings = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local path
    if name == "Bootstrap" then path = root .. (if process.env.MINT_SYSTEM_MANUAL == "1" then "/manual-server-" else "/bootstrap-") .. mode .. ".luau"
    elseif name == "First" then path = root .. "/first-" .. mode .. ".luau"
    elseif name == "Last" then path = root .. "/last-" .. mode .. ".luau"
    elseif name == "Final" then path = root .. "/final-" .. mode .. ".luau"
    elseif name == "Ticker" then path = root .. "/ticker-" .. mode .. ".luau"
    elseif name == "SharedSystem" then path = root .. "/shared-system-" .. mode .. ".luau"
    elseif name == "Classes" then path = root .. "/out/server/Classes.luau"
    elseif name == "SignalPlus" or name == "Trove" then path = root .. "/out/shared/Mint/vendor/" .. name .. ".luau"
    else path = root .. "/out/shared/Mint/" .. name .. ".luau" end
    local source = fs.readFile(path)
    if name == "Last" and process.env.MINT_SYSTEM_BUILD_CONTROL == "timeout" then
        local count; source, count = string.gsub(source, 'First%.trace %.%.= "last%-shutdown,"', 'First.trace ..= "last-shutdown,"; task.wait(0.2)'); assert(count == 1)
    end
    if name == "Bootstrap" and process.env.MINT_SYSTEM_BUILD_CONTROL == "timeout" then
        local count; source, count = string.gsub(source, 'Mint%.runSystemShutdown%(__mint_shutdown_layers, 12%)', 'Mint.runSystemShutdown(__mint_shutdown_layers, 0.001)'); assert(count == 1)
    end
    if name == "First" and process.env.MINT_SYSTEM_BUILD_CONTROL == "shutdown-error" then
        local count; source, count = string.gsub(source, 'First%.trace %.%.= "shutdown,"', 'First.trace ..= "shutdown,"; error("expected shutdown failure")'); assert(count == 1)
    end
    if name == "MintSchedule" and process.env.MINT_SYSTEM_BUILD_CONTROL == "rank" then
        local count; source, count = string.gsub(source, "Ticker = 1, First = 2", "Ticker = 2, First = 1"); assert(count == 1)
    end
    if name == "Bootstrap" and process.env.MINT_SYSTEM_BUILD_CONTROL == "scheduler" then
        local count; source, count = string.gsub(source, "__mint_scheduler%.registerStatic%(", "__mint_scheduler.registerStatic_DISABLED(")
        assert(count == 1)
        source = string.gsub(source, "__mint_scheduler%.registerStatic_DISABLED%([^\n]+ end", "print('scheduler omitted') end")
    end
    if name == "Bootstrap" and process.env.MINT_SYSTEM_BUILD_CONTROL == "manual-failure" then
        local count; source, count = string.gsub(source, 'Mint%.configure%(__mint_schedule :: any%)', 'error("expected setup failure")'); assert(count == 1)
    end
    if name == "Bootstrap" and process.env.MINT_SYSTEM_BUILD_CONTROL == "manual-layers" then
        local count; source, count = string.gsub(source, 'Mint%.setSystemLayers%(__mint_startup_layers%)', 'print("manual layers omitted")'); assert(count == 1)
    end
    if name == "Bootstrap" and process.env.MINT_SYSTEM_BUILD_CONTROL == "layers" then
        local count; source, count = string.gsub(source, "Mint%.runPhases%(10, __mint_startup_layers%)", "Mint.runPhases(10)")
        assert(count == 1)
    end
    local chunk = assert(loadstring(source, "@" .. name))
    local scriptNode = { GetAttribute = function() return false end, Parent = setmetatable({ vendor = { SignalPlus = { mintModule = "SignalPlus" }, Trove = { mintModule = "Trove" } } }, { __index = function(_, key) return { mintModule = key } end }) }
    local globals = { game = game, task = task, time = os.clock, script = scriptNode,
        warn = function(msg) table.insert(warnings, tostring(msg)) end,
        require = function(path) if type(path) == "table" then return load(path.mintModule) end return load(assert(string.match(path, "([^/]+)$"))) end }
    setfenv(chunk, setmetatable(globals, { __index = getfenv() }))
    local value = chunk(); loaded[name] = if value == nil then true else value; return loaded[name]
end
local bootstrap = load("Bootstrap")
if process.env.MINT_SYSTEM_BUILD_CONTROL == "manual-failure" then
    local ok, err = pcall(bootstrap.load)
    assert(not ok and string.find(tostring(err), "expected setup failure", 1, true), "first setup error must propagate")
    ok, err = pcall(bootstrap.load)
    assert(not ok and string.find(tostring(err), "already running or failed", 1, true), "failed setup cannot silently succeed on retry")
    print("manual setup failure remains visible")
    return
end
if process.env.MINT_SYSTEM_MANUAL == "1" then
    bootstrap.load(); bootstrap.load()
    assert(not load("Mint").started, "manual load must not start phases")
    load("Mint").runPhases(10)
end
local first = load("First")
assert(first.trace == "init,pre,ready,ready-end,startup,dependent,post,", "startup ordering: " .. first.trace)
assert(close, "BindToClose must be registered")
local traceOk, traceback = xpcall(function() first.Explode() end, debug.traceback)
assert(not traceOk and string.find(traceback, "traceback probe", 1, true), "System traceback must show source error")
assert(string.find(traceback, "First:", 1, true) and string.find(traceback, "function Explode", 1, true), "System traceback must identify module and method: " .. traceback)
local shared = load("SharedSystem")
assert(shared.count == 10, "shared System must be ready on server")
shared.Ping:Fire(); assert(shared.count == 11, "shared signal fires on server")
local ticker = load("Ticker").new()
heartbeat:Fire(7)
assert(string.find(first.trace, "expr,ticker,7,", 1, true), "expression and static scheduler handlers must dispatch in configured order")
first.Ping:Fire()
assert(string.find(first.trace, "ping,", 1, true), "signal handler connected")
close()
if process.env.MINT_SYSTEM_BUILD_CONTROL == "timeout" then
    assert(string.find(first.trace, "ordinary-shutdown,last-shutdown,", 1, true), "shutdown must start dependent layers")
    assert(not string.find(first.trace, "last-shutdown,shutdown,", 1, true), "timeout must not start prerequisites")
    assert(#warnings == 1 and string.find(warnings[1], "timed out", 1, true), "timeout must warn")
    print("generated shutdown timeout passes " .. mode)
    return
end
assert(string.find(first.trace, "ordinary-shutdown,last-shutdown,shutdown,", 1, true), "reverse shutdown: " .. first.trace)
shared.Ping:Fire(); assert(shared.count == 11, "shared System maid cleans up on server shutdown")
local before = first.trace
first.Ping:Fire()
assert(first.trace == before, "shutdown must disconnect maid")
heartbeat:Fire(9)
assert(first.trace == before .. "ticker,9,", "shutdown must disconnect expression handler")
ticker:Destroy()
if process.env.MINT_SYSTEM_BUILD_CONTROL == "shutdown-error" then
    assert(#warnings == 1 and string.find(warnings[1], "expected shutdown failure", 1, true), "shutdown failure must be isolated and reported")
else
    assert(#warnings == 0, table.concat(warnings, ","))
end
print("generated System lifecycle passes " .. mode)
