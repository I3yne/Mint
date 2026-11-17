local fs = require("@lune/fs")
local process = require("@lune/process")
local task = require("@lune/task")
local root = assert(process.env.MINT_COMPONENT_BUILD_FIXTURES) .. "/shutdown/"
for _, mode in { "Debug", "Release" } do
    local trace, close = {}, nil
    local loaded = { Signal = { new = function() return { Fire = function() end } end }, Services = { get = function() return { IsClient = function() return false end } end } }
    local function load(name)
        if loaded[name] then return loaded[name] end
        local path = if name == "Mint" or name == "Object" then "runtime/" .. name .. ".luau" else root .. mode .. "/" .. name .. ".luau"
        local source = fs.readFile(path)
        if name == "MintLifecycle" and process.env.R3_SHUTDOWN_CONTROL == "1" then
            local n; source, n = string.gsub(source, 'Mint%.shutdownHandler%("Host"%)', 'Mint.shutdownHandler("missing")'); assert(n == 1)
        end
        local chunk = assert(loadstring(source, "@" .. name))
        local env = { task = task, time = os.clock, print = function(value) table.insert(trace, value) end,
            warn = function(message) error(message) end,
            game = { BindToClose = function(_, callback) assert(not close); close = callback end },
            script = { Parent = { Signal = "Signal", Services = "Services" } },
            require = function(path) return load(assert(string.match(path, "([^/]+)$"))) end }
        setfenv(chunk, setmetatable(env, { __index = getfenv() }))
        local value = chunk(); loaded[name] = value; return value
    end
    local lifecycle = load("MintLifecycle")
    lifecycle.load(); lifecycle.load()
    assert(close, "manual setup must register shutdown")
    close()
    assert(table.concat(trace, ",") == "component shutdown,host shutdown", "generated shutdown ordering: " .. table.concat(trace, ","))
end
print("generated component shutdown passed in both modes")
