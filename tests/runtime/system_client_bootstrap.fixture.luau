local fs = require("@lune/fs")
local process = require("@lune/process")
local task = require("@lune/task")
local root = assert(process.env.MINT_SYSTEM_LIFECYCLE_FIXTURES)
local mode = assert(process.env.MINT_SYSTEM_BUILD_MODE)
local function signal()
    local entries = {}
    return { Connect = function(_, cb) local entry = { active = true, cb = cb }; table.insert(entries, entry); return { Disconnect = function() entry.active = false end } end,
        Fire = function(_, ...) for _, e in entries do if e.active then e.cb(...) end end end }
end
local destroyed = signal()
local game = { GetService = function(_, name)
    if name == "ReplicatedStorage" then return { FindFirstChild = function() return {} end } end
    if name == "RunService" then return { IsClient = function() return true end, IsServer = function() return false end } end
    error("unexpected service " .. name)
end }
local loaded = { Signal = { new = signal }, Maid = { new = function()
    local connections = {}
    return { Connect = function(_, sig, cb) local c = sig:Connect(cb); table.insert(connections, c); return c end,
        Destroy = function() for _, c in connections do c:Disconnect() end end }
end } }
local function load(name)
    if loaded[name] then return loaded[name] end
    local path
    if name == "Bootstrap" then path = root .. (if process.env.MINT_SYSTEM_MANUAL == "1" then "/manual-client-" else "/client-bootstrap-") .. mode .. ".luau"
    elseif name == "ClientSystem" then path = root .. "/client-system-" .. mode .. ".luau"
    elseif name == "SharedSystem" then path = root .. "/shared-system-" .. mode .. ".luau"
    elseif name == "Classes" then path = root .. "/out/client/Classes.luau"
    else path = root .. "/out/shared/Mint/" .. name .. ".luau" end
    local source = fs.readFile(path)
    if name == "Bootstrap" and process.env.MINT_SYSTEM_BUILD_CONTROL == "cleanup" then
        local count; source, count = string.gsub(source, "script%.Destroying:Connect", "script.Destroying:Ignore"); assert(count == 1)
    end
    local chunk = assert(loadstring(source, "@" .. name))
    local scriptNode = { Destroying = destroyed, Parent = setmetatable({}, { __index = function(_, key) return { mintModule = key } end }) }
    destroyed.Ignore = function() end
    setfenv(chunk, setmetatable({ game = game, task = task, time = os.clock, script = scriptNode,
        require = function(path) if type(path) == "table" then return load(path.mintModule) end return load(assert(string.match(path, "([^/]+)$"))) end,
    }, { __index = getfenv() }))
    local value = chunk(); loaded[name] = if value == nil then true else value; return loaded[name]
end
local bootstrap = load("Bootstrap")
if process.env.MINT_SYSTEM_MANUAL == "1" then
    bootstrap.load(); bootstrap.load()
    assert(not load("Mint").started, "manual load must not run phases")
    load("Mint").runPhases(10)
end
local system = load("ClientSystem")
assert(system.count == 10, "client ready must run")
local shared = load("SharedSystem")
assert(shared.count == 10, "shared System must be ready on client")
shared.Ping:Fire(); assert(shared.count == 11, "shared signal fires on client")
system.Ping:Fire(); assert(system.count == 11, "client signal must work")
destroyed:Fire(); system.Ping:Fire()
assert(system.count == 11, "client bootstrap destruction must disconnect maid")
shared.Ping:Fire(); assert(shared.count == 11, "shared maid must disconnect on client")
print("generated client System lifecycle passes " .. mode)
