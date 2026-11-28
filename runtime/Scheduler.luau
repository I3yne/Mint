--!strict
-- One RunService connection per event; per-class arrays are sorted outside dispatch.
local Services = require(script.Parent.Services)

type Batch = {
    name: string,
    event: string,
    rank: number,
    handler: (any, ...any) -> (),
    instances: {any}?,
    staticHandler: ((...any) -> ())?,
    slot: string,
    debug: boolean,
    -- Release-only fault isolation: set after a batch pcall fails, cleared once
    -- a full isolated pass succeeds. `broken` remembers offending instances so
    -- each one is reported once instead of every frame.
    failing: boolean?,
    broken: {[any]: boolean},
}
type State = { batches: {Batch}, connection: any }
local events: {[string]: State} = {}
local ranks: {[string]: {[string]: number}} = {}
local Scheduler = {}

local function sortBatches(state: State)
    table.sort(state.batches, function(a: Batch, b: Batch): boolean
        return if a.rank == b.rank then a.name < b.name else a.rank < b.rank
    end)
end

local function runBatch(batch: Batch, ...: any)
    local instances = assert(batch.instances, "instance batch required")
    local i = 1
    while i <= #instances do
        local object = instances[i]
        batch.handler(object, ...)
        -- A callback may destroy its own instance, swapping another into this slot.
        if instances[i] == object then i += 1 end
    end
end

-- Reports an error this module caught: true when a report was printed. This
-- line is the release form and reports nothing; a debug build replaces it by
-- a require of `Mint/Explain` (Round 9 M3, D163).
local caught: (print: (string) -> (), code: string, what: string, message: any, traceback: string?) -> boolean = function() return false end -- [mint:explain-hook]

local function report(message: any)
    warn("Mint scheduler: " .. tostring(message))
end

-- Debug batches run under `xpcall` so the traceback is the one of the raise;
-- `pcall` returns after the stack is gone. `raisedAt` is read right after the
-- `xpcall` that set it returns.
local raisedAt = ""
local function capture(message: any): any
    raisedAt = debug.traceback(nil, 2)
    return message
end

-- A handler of a debug batch raised `message`.
local function fault(batch: Batch, message: any)
    local what = "Mint scheduler: a " .. batch.event .. " handler of " .. batch.name .. " raised an error"
    if caught(warn, "MINT2001", what, message, raisedAt) then return end
    report(tostring(message) .. "\n" .. raisedAt)
end

local function dispatch(state: State, ...: any)
    for _, batch in state.batches do
        local staticHandler = batch.staticHandler
        local instances = batch.instances
        if staticHandler then
            if batch.debug then
                local ok, message = (xpcall :: any)(staticHandler, capture, ...)
                if not ok then fault(batch, message) end
            else
                local ok, message = (pcall :: any)(staticHandler, ...)
                if not ok then report(tostring(message)) end
            end
        elseif instances and batch.debug then
            local i = 1
            while i <= #instances do
                local object = instances[i]
                local ok, message = (xpcall :: any)(batch.handler, capture, object, ...)
                if not ok then fault(batch, message) end
                if instances[i] == object then i += 1 end
            end
        elseif instances then
            -- Release runs one pcall per class batch (D023). A single failing
            -- instance must not silence its whole class on every frame, so a
            -- failed batch switches to per-instance isolation from the next
            -- frame until a complete pass succeeds. Healthy frames still pay
            -- exactly one pcall, no handler ever runs twice in a frame, and the
            -- offending instance is reported once rather than once per frame.
            if batch.failing then
                local recovered = true
                local broken = batch.broken
                local i = 1
                while i <= #instances do
                    local object = instances[i]
                    local instanceOk, instanceMessage = (pcall :: any)(batch.handler, object, ...)
                    if instanceOk then
                        broken[object] = nil
                    else
                        recovered = false
                        if not broken[object] then
                            broken[object] = true
                            report("instance skipped in " .. batch.name .. ": " .. tostring(instanceMessage))
                        end
                    end
                    if instances[i] == object then i += 1 end
                end
                if recovered then
                    batch.failing = false
                    table.clear(broken)
                end
            else
                -- One pcall per class on the healthy path. The failure point is
                -- unknown, so nothing is retried this frame: instances that
                -- already ran must not run twice, and the rest resume on the
                -- next frame in isolation mode.
                local ok, message = (pcall :: any)(runBatch, batch, ...)
                if not ok then
                    batch.failing = true
                    report(tostring(message))
                end
            end
        end
    end
end

-- Build a snapshot only on request; the scheduler already holds these objects.
function Scheduler.leakReport(): {{ object: any, class: string, trace: string }}
    local result: {{ object: any, class: string, trace: string }} = {}
    local seen: {[any]: boolean} = {}
    for _, state in events do
        for _, batch in state.batches do
            local instances = batch.instances
            if batch.debug and instances then
                for _, object in instances do
                    if not seen[object] then
                        seen[object] = true
                        table.insert(result, { object = object, class = batch.name, trace = (rawget(object, "__creationTrace") :: any) or "creation traceback unavailable" })
                    end
                end
            end
        end
    end
    return result
end

function Scheduler.configure(schedule: {[string]: {[string]: number}})
    ranks = schedule
    for event, state in events do
        for _, batch in state.batches do batch.rank = (ranks[event] or {})[batch.name] or batch.rank end
        sortBatches(state)
    end
end

function Scheduler.register(event: string, rank: number, class: any, method: string, debugMode: boolean, name: string): Batch
    local existing = events[event]
    local state: State
    if existing then
        state = existing
    else
        local created: State = { batches = {}, connection = nil }
        created.connection = Services.get("RunService")[event]:Connect(function(...) dispatch(created, ...) end)
        events[event] = created
        state = created
    end
    local batch: Batch = {
        name = name, event = event, rank = (ranks[event] or {})[name] or rank,
        handler = class[method], instances = {}, staticHandler = nil, slot = "__sidx_" .. event .. "_" .. name, debug = debugMode,
        broken = (setmetatable({}, { __mode = "k" }) :: any) :: {[any]: boolean},
    }
    table.insert(state.batches, batch)
    sortBatches(state)
    return batch
end

-- A static batch participates in the same rank ordering and RunService connection,
-- but has no instance array or object slots. The name is needed for configure().
function Scheduler.registerStatic(event: string, rank: number, handler: (...any) -> (), debugMode: boolean, name: string): Batch
    local existing = events[event]
    local state: State
    if existing then
        state = existing
    else
        local created: State = { batches = {}, connection = nil }
        created.connection = Services.get("RunService")[event]:Connect(function(...) dispatch(created, ...) end)
        events[event] = created
        state = created
    end
    local batch: Batch = {
        name = name, event = event, rank = (ranks[event] or {})[name] or rank,
        handler = handler, instances = nil, staticHandler = handler, slot = "", debug = debugMode,
        broken = {},
    }
    table.insert(state.batches, batch)
    sortBatches(state)
    return batch
end

function Scheduler.remove(batch: Batch, object: any)
    local instances = assert(batch.instances, "cannot remove an instance from a static batch")
    local index: number? = rawget(object, batch.slot)
    if not index then return end
    local last: any = table.remove(instances)
    if index <= #instances then
        instances[index] = last
        rawset(last :: any, batch.slot, index)
    end
    rawset(object, batch.slot, nil)
end

function Scheduler.removeAll(object: any)
    local batches: {Batch}? = rawget(object, "__schedulerBatches")
    if not batches then return end
    for _, batch in batches do Scheduler.remove(batch, object) end
    rawset(object, "__schedulerBatches", nil)
end

function Scheduler.add(batch: Batch, object: any)
    local instances = assert(batch.instances, "cannot add an instance to a static batch")
    if rawget(object, batch.slot) then return end
    table.insert(instances, object)
    rawset(object, batch.slot, #instances)
    local existing: any = rawget(object, "__schedulerBatches")
    local batches: {Batch}
    if existing then
        batches = existing
    else
        batches = {}
        rawset(object, "__schedulerBatches", batches)
        rawset(object, "__unregister", Scheduler.removeAll)
    end
    table.insert(batches, batch)
end

return Scheduler
