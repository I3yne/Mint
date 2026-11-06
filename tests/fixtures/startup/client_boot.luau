-- Client bootstrap behaviour (S07/D046): with the shared root present it must
-- proceed silently; with the root missing it must warn after its bounded wait
-- and not suspend forever. Written against the generated file so it also fails
-- if the emitter reintroduces an unbounded wait.
local fs = require("@lune/fs")
local task = require("@lune/task")

local function runBootstrap(root_present)
    local warnings, printed = {}, {}
    local loaded = {}
    local replicated = {
        Name = "ReplicatedStorage",
        FindFirstChild = function(_, child)
            if child == "SharedContent" then return root_present and { Name = child } or nil end
            return nil
        end,
        WaitForChild = function(_, child, timeout)
            assert(child == "SharedContent", child)
            assert(type(timeout) == "number" and timeout > 0, "the wait must be bounded, got " .. tostring(timeout))
            table.insert(printed, "waited " .. tostring(timeout))
            return root_present and { Name = child } or nil
        end,
    }
    local runService = { IsClient = function() return true end }
    local game = { GetService = function(_, name)
        if name == "ReplicatedStorage" then return replicated end
        if name == "RunService" then return runService end
        error("unexpected service " .. name)
    end }
    local function load(name)
        if loaded[name] then return loaded[name] end
        local path = "out/shared/Mint/" .. name .. ".luau"
        if name == "SignalPlus" or name == "Trove" then
            path = "out/shared/Mint/vendor/" .. name .. ".luau"
        elseif name == "Classes" then
            path = "out/client/Classes.luau"
        elseif name == "MintBootstrap" then
            path = "out/client/MintBootstrap.client.luau"
        elseif name == "Alpha" or name == "Beta" or name == "Listener" or name == "Recorder" then
            path = "out/shared/" .. name .. ".luau"
        end
        local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
        setfenv(chunk, setmetatable({
            task = task,
            game = game,
            script = { Parent = {}, GetAttribute = function() return false end },
            print = function(...) table.insert(printed, table.concat({ ... }, " ")) end,
            warn = function(message) table.insert(warnings, message) end,
            require = function(path) return load(string.match(path, "([^/]+)$")) end,
        }, { __index = getfenv() }))
        loaded[name] = chunk() or true
        return loaded[name]
    end
    task.spawn(load, "MintBootstrap")
    task.wait(0.5)
    return warnings, printed
end

local function bootstrapWarnings(warnings)
    -- The fixture deliberately sets startupWarnSeconds = 0.001, so the yielding
    -- Beta handler always warns; only bootstrap warnings matter here.
    local result = {}
    for _, message in warnings do
        if string.find(message, "Mint bootstrap:", 1, true) then table.insert(result, message) end
    end
    return result
end

local warnings, printed = runBootstrap(true)
assert(#bootstrapWarnings(warnings) == 0, "a present root must not warn: " .. table.concat(warnings, " | "))
for _, line in printed do
    assert(not string.find(line, "waited", 1, true), "a present root must not wait: " .. line)
end

warnings = {}
warnings, printed = runBootstrap(false)
local missing = false
for _, message in bootstrapWarnings(warnings) do
    if string.find(message, "missing after 5s", 1, true) then missing = true end
end
assert(missing, "a missing root must warn after the bound: " .. table.concat(warnings, " | "))
local waited = false
for _, line in printed do if string.find(line, "waited 5", 1, true) then waited = true end end
assert(waited, "the client must wait with its 5s bound")

return true
