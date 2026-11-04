--!strict
local Signal = require(script.Parent.Signal)

type PhaseHandler = { name: string, run: () -> (), rank: number }
local handlers: {[string]: {PhaseHandler}} = {}
local ranks: {[string]: {[string]: number}} = {}
local Mint = {
    started = false,
    Started = Signal.new() :: Signal.Signal<>,
    TagAdded = (nil :: any) :: Signal.Signal<string, any>,
    TagRemoved = (nil :: any) :: Signal.Signal<string, any>,
}
-- Only allocate tag signals if a project observes or actually emits them.
setmetatable(Mint, { __index = function(self: any, key: string): any
    if key == "TagAdded" or key == "TagRemoved" then
        local signal = Signal.new() :: Signal.Signal<string, any>
        rawset(self, key, signal)
        return signal
    end
    return nil
end })
local tagged: {[string]: {[any]: boolean}} = {}

function Mint.getTagged(tag: string): {any}
    local result: {any} = {}
    local entries: {[any]: boolean} = tagged[tag] or {}
    for object in entries do table.insert(result, object) end
    return result
end

local function updateTracked(object: any, tag: string, present: boolean)
    if present and (rawget(object, "__destroyed") or rawget(object, "__destroying")) then return end
    local class: any = getmetatable(object)
    local tracked: any = if type(class) == "table" then rawget(class, "__trackedTags") else nil
    if not tracked or not tracked[tag] then return end
    local entries = tagged[tag]
    if present then
        if not entries then entries = {}; tagged[tag] = entries end
        if not entries[object] then entries[object] = true; Mint.TagAdded:Fire(tag, object) end
    elseif entries and entries[object] then
        entries[object] = nil
        Mint.TagRemoved:Fire(tag, object)
    end
end

local function untrack(object: any)
    local class: any = getmetatable(object)
    local tracked: any = if type(class) == "table" then rawget(class, "__trackedTags") else nil
    if tracked then for tag in tracked do updateTracked(object, tag, false) end end
    rawset(object, "__tagUpdate", nil)
    rawset(object, "__tagUnregister", nil)
end

function Mint.trackObject(object: any)
    rawset(object, "__tagUpdate", updateTracked)
    rawset(object, "__tagUnregister", untrack)
    local class: any = getmetatable(object)
    local tracked: any = if type(class) == "table" then rawget(class, "__trackedTags") else nil
    if tracked then
        for tag in tracked do
            if rawget(object, "__destroyed") or rawget(object, "__destroying") then break end
            updateTracked(object, tag, object:HasTag(tag))
        end
    end
end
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
