-- Dependency layers run concurrently within a layer and wait between layers.
local fs = require("@lune/fs")
local process = require("@lune/process")
local source = fs.readFile("runtime/Mint.luau")
if process.env.R3_LAYERS_CONTROL == "1" then
    local old = "while pending > 0 do"
    local at = assert(string.find(source, old, 1, true))
    source = string.sub(source, 1, at - 1) .. "while false do" .. string.sub(source, at + #old)
elseif process.env.R3_LAYERS_CONTROL == "clock" then
    local startAt = assert(string.find(source, "function Mint.runSystemLayers", 1, true))
    local endAt = assert(string.find(source, "-- The bootstrap can pass", startAt, true))
    local chunk = string.sub(source, startAt, endAt - 1)
    local count
    chunk, count = string.gsub(chunk, "time%(%)", "os.clock()")
    assert(count == 2, "both wall-clock reads must be mutated")
    source = string.sub(source, 1, startAt - 1) .. chunk .. string.sub(source, endAt)
end
local jobs = {}
local inJob = false
local time = 0
local taskFake = {}
function taskFake.spawn(fn)
    local thread = coroutine.create(fn)
    table.insert(jobs, thread)
end
function taskFake.wait()
    -- A callback's wait yields to the fake scheduler. The calling test thread
    -- instead advances one turn, resuming each scheduled job once.
    if inJob then
        coroutine.yield()
        return
    end
    time += 1
    local current = jobs
    jobs = {}
    for _, job in current do
        inJob = true
        local ok, message = coroutine.resume(job)
        inJob = false
        assert(ok, message)
        if coroutine.status(job) ~= "dead" then table.insert(jobs, job) end
    end
end
local warnings = {}
local signal = { new = function() return {} end }
local chunk = assert(loadstring(source))
setfenv(chunk, setmetatable({
    script = { Parent = { Signal = "Signal" } },
    require = function(path) assert(path == "Signal"); return signal end,
    task = taskFake,
    time = function() return time end,
    os = { clock = function() return 0 end },
    warn = function(message) table.insert(warnings, message) end,
}, { __index = getfenv() }))
local Mint = chunk()
local calls = {}
local function add(value) table.insert(calls, value) end
Mint.runSystemLayers({
    {
        { name = "Slow", run = function() add("slow-start"); taskFake.wait(); add("slow-end") end },
        { name = "Peer", run = function() add("peer"); error("expected failure") end },
    },
    { { name = "Dependent", run = function() add("dependent") end } },
}, 1)
assert(table.concat(calls, ",") == "slow-start,peer,slow-end,dependent", "startup order: " .. table.concat(calls, ","))
assert(#warnings == 2, "one failure plus one bounded startup warning: " .. #warnings)
assert(string.find(table.concat(warnings, ";"), "expected failure", 1, true))
assert(string.find(table.concat(warnings, ";"), "Slow", 1, true))
return true
