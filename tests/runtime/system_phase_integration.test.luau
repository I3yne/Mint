-- Real Mint runtime, deterministic concurrent scheduler, and a phase-level control.
local fs = require("@lune/fs")
local process = require("@lune/process")
local source = fs.readFile("runtime/Mint.luau")
if process.env.R3_PHASE_CONTROL == "1" then
    local count
    source, count = string.gsub(source, 'if phase == "Startup" and systemLayers and #systemLayers > 0 then', 'if false then')
    assert(count == 1, "control must mutate one System integration point")
end
local jobs, inJob, ticks = {}, false, 0
local fake = {}
function fake.spawn(fn) table.insert(jobs, coroutine.create(fn)) end
function fake.wait()
    if inJob then coroutine.yield(); return end
    ticks += 1
    assert(ticks < 100, "phase test timed out")
    local current = jobs; jobs = {}
    for _, job in current do
        inJob = true
        local ok, message = coroutine.resume(job)
        inJob = false
        assert(ok, message)
        if coroutine.status(job) ~= "dead" then table.insert(jobs, job) end
    end
end
local warnings = {}
local signal = { new = function() return { Fire = function() end } end }
local chunk = assert(loadstring(source))
setfenv(chunk, setmetatable({
    script = { Parent = { Signal = "Signal" } },
    require = function(path) assert(path == "Signal"); return signal end,
    task = fake, time = function() return ticks end,
    os = { clock = function() return ticks end },
    warn = function(message) table.insert(warnings, message) end,
}, { __index = getfenv() }))
local Mint = chunk()
local calls = {}
local function add(name) table.insert(calls, name) end
Mint.registerPhase("PreStartup", "Pre", function() add("pre") end)
Mint.registerPhase("Startup", "Ordinary", function() add("ordinary") end)
Mint.registerPhase("PostStartup", "Post", function() add("post") end)
Mint.runPhases(50, {
    {
        { name = "A", run = function() add("A-start"); fake.wait(); add("A-ready"); add("A-startup") end },
        { name = "Peer", run = function() add("peer"); error("peer failure") end },
    },
    { { name = "B", run = function() add("B-start") end } },
})
local function where(name) for i, v in calls do if v == name then return i end end return 0 end
assert(where("pre") > 0 and where("pre") < where("ordinary"), "PreStartup must run first")
assert(where("ordinary") > 0 and where("ordinary") < where("A-ready"), "ordinary Startup must run concurrently")
assert(where("A-start") > 0 and where("A-start") < where("A-ready"), "System _ready must run")
assert(where("A-ready") < where("A-startup") and where("A-startup") < where("B-start"), "dependency and own Startup order")
assert(where("B-start") > 0 and where("B-start") < where("post"), "PostStartup must wait for Systems")
assert(#warnings == 1 and string.find(warnings[1], "peer failure", 1, true), "System failure must be isolated and reported")
assert(Mint.started, "phase runner must finish")
print("System phase integration: dependency order, concurrency and isolation pass")

return true
