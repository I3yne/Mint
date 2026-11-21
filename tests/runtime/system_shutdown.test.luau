local fs = require("@lune/fs")
local process = require("@lune/process")
local source = fs.readFile("runtime/Mint.luau")
if process.env.R3_SHUTDOWN_CONTROL == "order" then
    local old = "for index = #layers, 1, -1 do"
    local at = assert(string.find(source, old, 1, true))
    source = string.sub(source, 1, at - 1) .. "for index = 1, #layers do" .. string.sub(source, at + #old)
elseif process.env.R3_SHUTDOWN_CONTROL == "timeout" then
    local count
    source, count = string.gsub(source, "if time%(%) >= deadline then", "if false then")
    assert(count == 2, "both shutdown deadline guards must be mutated")
end
local jobs = {}
local inJob = false
local now = 0
local fake = {}
function fake.spawn(fn) table.insert(jobs, coroutine.create(fn)) end
function fake.wait()
    if inJob then coroutine.yield(); return end
    now += 1
    if process.env.R3_SHUTDOWN_CONTROL == "timeout" and now > 10 then
        error("timeout negative control: guard missing")
    end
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
local chunk = assert(loadstring(source))
setfenv(chunk, setmetatable({
    script = { Parent = { Signal = "Signal" } },
    require = function() return { new = function() return {} end } end,
    task = fake,
    time = function() return now end,
    warn = function(message) table.insert(warnings, message) end,
}, { __index = getfenv() }))
local Mint = chunk()
local calls = {}
local function add(value) table.insert(calls, value) end
local ok = Mint.runSystemShutdown({
    { { name = "Base", run = function() add("base") end } },
    {
        { name = "Dependent", run = function() add("dep-start"); fake.wait(); add("dep-end") end },
        { name = "Broken", run = function() add("broken"); error("shutdown failure") end },
    },
}, 10)
assert(ok and table.concat(calls, ",") == "dep-start,broken,dep-end,base", table.concat(calls, ","))
assert(#warnings == 1 and string.find(warnings[1], "shutdown failure", 1, true))
table.clear(warnings)
local ranBase = false
ok = Mint.runSystemShutdown({
    { { name = "Base", run = function() ranBase = true end } },
    { { name = "Stuck", run = function() while true do fake.wait() end end } },
}, 2)
assert(not ok and not ranBase, "timeout must not run an unfinished dependent's prerequisite")
assert(#warnings == 1 and string.find(warnings[1], "Stuck", 1, true), "timeout identifies pending handler")
return true
