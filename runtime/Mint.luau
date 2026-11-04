--!strict
local Signal = require(script.Parent.Signal)

type PhaseHandler = { name: string, run: () -> (), rank: number }
local handlers: {[string]: {PhaseHandler}} = {}
local ranks: {[string]: {[string]: number}} = {}
local Mint = { started = false, Started = Signal.new() :: Signal.Signal<> }
local starting = false
local leakReporter: (() -> {{ object: any, class: string, trace: string }})? = nil

function Mint.setLeakReporter(reporter: () -> {{ object: any, class: string, trace: string }})
    leakReporter = reporter
end

function Mint.leakReport(): {{ object: any, class: string, trace: string }}
    return if leakReporter then leakReporter() else {}
end

function Mint.class(name: string, parent: any?): any
    local class = { __name = name, __mint = true }
    class.__index = class
    if parent then
        class.__parent = parent
        for key, value in parent.__methods or {} do class[key] = value end
    end
    return class
end

local function sort(entries: {PhaseHandler})
    table.sort(entries, function(a: PhaseHandler, b: PhaseHandler): boolean
        return if a.rank == b.rank then a.name < b.name else a.rank < b.rank
    end)
end

function Mint.configure(schedule: {[string]: {[string]: number}})
    ranks = schedule
    for phase, entries in handlers do
        for _, entry in entries do entry.rank = (ranks[phase] or {})[entry.name] or entry.rank end
        sort(entries)
    end
end

function Mint.registerPhase(phase: string, name: string, callback: () -> ())
    local entries = handlers[phase]
    if not entries then entries = {}; handlers[phase] = entries end
    local phaseRanks: {[string]: number} = ranks[phase] or {}
    local entry: PhaseHandler = { name = name, run = callback, rank = phaseRanks[name] or 0 }
    table.insert(entries, entry)
    sort(entries)
end

function Mint.onStarted(callback: () -> ())
    if Mint.started then task.spawn(callback) else Mint.Started:Once(callback) end
end

function Mint.runPhases(warnSeconds: number)
    if Mint.started then return end
    if starting then error("Mint startup is already running", 2) end
    starting = true
    for _, phase in { "PreStartup", "Startup", "PostStartup" } do
        local pending = 0
        local entries: {PhaseHandler} = handlers[phase] or {}
        for _, entry in entries do
            pending += 1
            task.spawn(function()
                local ok, message = (pcall :: any)(entry.run)
                if not ok then warn("Mint " .. phase .. " handler " .. entry.name .. ": " .. tostring(message)) end
                pending -= 1
            end)
        end
        local start = os.clock()
        local warned = false
        while pending > 0 do
            if not warned and os.clock() - start >= warnSeconds then
                warn("Mint startup phase " .. phase .. " is still running")
                warned = true
            end
            task.wait()
        end
    end
    Mint.started = true
    starting = false
    Mint.Started:Fire()
end

return Mint
