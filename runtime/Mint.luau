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
local extraLeakReporters: {() -> {{ object: any, class: string, trace: string }}} = {}

function Mint.setLeakReporter(reporter: () -> {{ object: any, class: string, trace: string }})
    leakReporter = reporter
end

function Mint.addLeakReporter(reporter: () -> {{ object: any, class: string, trace: string }})
    if not table.find(extraLeakReporters, reporter) then table.insert(extraLeakReporters, reporter) end
end

function Mint.leakReport(): {{ object: any, class: string, trace: string }}
    local result = if leakReporter then leakReporter() else {}
    for _, reporter in extraLeakReporters do
        for _, entry in reporter() do table.insert(result, entry) end
    end
    return result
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

-- Own a fresh marker table so subclass additions never mutate their parent.
function Mint.implement(host: any, interfaces: {[string]: boolean})
    local parent: any = rawget(host, "__parent")
    local inherited: any = if parent then rawget(parent, "__implements") else nil
    local markers: {[string]: boolean} = table.clone((rawget(host, "__implements") :: any) or inherited or {})
    for name, enabled in interfaces do if enabled then markers[name] = true end end
    host.__implements = markers
end

-- Compiler-generated component descriptors are installed once at host definition
-- time. Calls are flattened into the host table; no per-method dispatch layer is
-- added. Field initializers remain closures in the declaring module.
function Mint.use(host: any, component: any)
    assert(type(host) == "table" and type(component) == "table", "Mint.use expects a host and component descriptor")
    for _, child in component.__components or {} do Mint.use(host, child) end
    if component.__implements then Mint.implement(host, component.__implements) end
    if component.__tags and next(component.__tags) then
        local tags = table.clone((rawget(host, "__tags") :: any) or {})
        for tag in component.__tags do tags[tag] = true end
        host.__tags = tags
    end

    local components: any = rawget(host, "__components")
    if not components then components = {}; rawset(host, "__components", components) end
    local methods: any = rawget(host, "__methods")
    if not methods then methods = {}; rawset(host, "__methods", methods) end
    for name, method in component.__methods or {} do
        assert(rawget(host, name) == nil, "component method collision: " .. tostring(name))
        host[name] = method
        methods[name] = method
    end
    table.insert(components, component)
end

function Mint.componentFields(host: any, self: any)
    local parent = rawget(host, "__parent")
    if parent then Mint.componentFields(parent, self) end
    for _, component in rawget(host, "__components") or {} do
        if component.__fields then component.__fields(self) end
    end
end

-- Component signals share Object's normal destruction path with host signals.
function Mint.componentSignals(host: any, self: any, signals: {any})
    local parent = rawget(host, "__parent")
    if parent then Mint.componentSignals(parent, self, signals) end
    for _, component in rawget(host, "__components") or {} do
        for _, name in component.__signalNames or {} do
            table.insert(signals, self[name])
        end
    end
end

function Mint.componentInit(host: any, self: any, ...: any)
    local parent = rawget(host, "__parent")
    if parent then Mint.componentInit(parent, self, ...) end
    for _, component in rawget(host, "__components") or {} do
        if component.__init then component.__init(self, ...) end
    end
end

function Mint.componentReady(host: any, self: any)
    local parent = rawget(host, "__parent")
    if parent then Mint.componentReady(parent, self) end
    for _, component in rawget(host, "__components") or {} do
        if component.__connect then component.__connect(self) end
        if component.__ready then component.__ready(self) end
    end
end

function Mint.componentDestroy(host: any, self: any)
    local components: {any} = rawget(host, "__components") or {}
    for index = #components, 1, -1 do
        local component: any = components[index]
        local destroy: ((any) -> ())? = component.__destroy
        if destroy then destroy(self) end
    end
end

-- One combined scheduler batch per host/event: component handlers run in use
-- order, followed by the host handler. Sharing a batch also avoids duplicate
-- per-object scheduler slots for the same host and event.
function Mint.componentSchedule(host: any, scheduler: any, debugMode: boolean, name: string, ownHandlers: {[string]: any}): {any}
    local callbacks: {[string]: {(any, ...any) -> ()}} = {}
    for _, component in rawget(host, "__components") or {} do
        for event, callback in component.__scheduled or {} do
            local list = callbacks[event]
            if not list then list = {}; callbacks[event] = list end
            table.insert(list, callback)
        end
    end
    for event, callback in ownHandlers do
        local list = callbacks[event]
        if not list then list = {}; callbacks[event] = list end
        table.insert(list, callback)
    end
    local batches: {any} = {}
    for event, list in callbacks do
        local slot = "__mint_component_event_" .. event
        assert(rawget(host, slot) == nil, "component scheduler slot collision")
        host[slot] = function(self: any, ...: any)
            for _, callback in list do callback(self, ...) end
        end
        local batch: any = scheduler.register(event, 0, host, slot, debugMode, name)
        table.insert(batches, batch)
    end
    return batches
end

function Mint.componentJoin(scheduler: any, batches: {any}, self: any)
    for _, batch in batches do scheduler.add(batch, self) end
end

-- Phase callbacks are module-level, as in ordinary Mint classes; they run
-- once per host definition, not once per instance.
function Mint.componentPhases(host: any, name: string, ownHandlers: {[string]: any})
    local callbacks: {[string]: {() -> ()}} = {}
    for _, component in rawget(host, "__components") or {} do
        for phase, callback in component.__phases or {} do
            local list = callbacks[phase]
            if not list then list = {}; callbacks[phase] = list end
            table.insert(list, callback)
        end
    end
    for phase, callback in ownHandlers do
        local list = callbacks[phase]
        if not list then list = {}; callbacks[phase] = list end
        table.insert(list, callback)
    end
    for phase, list in callbacks do
        Mint.registerPhase(phase, name, function() for _, callback in list do callback() end end)
    end
end

-- Destruction runs most-derived components first after all host hooks.
function Mint.componentDestroyAll(host: any, self: any)
    Mint.componentDestroy(host, self)
    local parent = rawget(host, "__parent")
    if parent then Mint.componentDestroyAll(parent, self) end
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

-- Bootstrap builds shutdown graph entries after all class modules register.
function Mint.shutdownHandler(name: string): (() -> ())?
    local entries: {PhaseHandler} = handlers.Shutdown or {}
    for _, entry in entries do
        if entry.name == name then return entry.run end
    end
    return nil
end

function Mint.onStarted(callback: () -> ())
    if Mint.started then task.spawn(callback) else Mint.Started:Once(callback) end
end

-- Startup tracing is debug-only: generated debug builds call Mint.setStartupTrace(true).
-- The flag is a plain module field so release builds pay one boolean check per event.
local startupTrace = false

function Mint.setStartupTrace(enabled: boolean)
    startupTrace = enabled
end

-- Runtime lints: see the note above the same line in `Object.luau`.
local lint: (code: string, default: string, message: string) -> string? = function(_code, default, message) if default == "deny" then return message end; warn(message); return nil end -- [mint:lint-hook]
local function trace(message: string)
    if startupTrace then print("[mint startup] " .. message) end
end

-- Optional helper for user scripts that need a bounded wait (the generated
-- client bootstrap inlines its own wait, because this module lives under the
-- very root it would be waiting for). Always use a timeout: an unbounded
-- WaitForChild is how startup stalls silently.
function Mint.waitForRoot(service: Instance, name: string, timeout: number): boolean
    local target: any = service
    local found: any = target:FindFirstChild(name)
    if found then return true end
    trace("waiting up to " .. tostring(timeout) .. "s for " .. tostring(target.Name) .. "." .. name)
    found = target:WaitForChild(name, timeout)
    if found then
        trace("found " .. name)
        return true
    end
    local raised = lint("MINT2112", "warn", "Mint bootstrap: " .. name .. " did not appear within " .. tostring(timeout) .. "s; requires through it will fail")
    if raised then error(raised, 0) end
    return false
end

-- Reports an error this module caught: true when a report was printed. This
-- line is the release form and reports nothing; a debug build replaces it by
-- a require of `Mint/Explain` (Round 9 M3, D163).
local caught: (print: (string) -> (), code: string, what: string, message: any, traceback: string?) -> boolean = function() return false end -- [mint:explain-hook]

-- Startup and shutdown callbacks run under `xpcall` so a report can carry the
-- traceback of the raise. `raisedAt` is read right after the `xpcall` that set
-- it returns, with no yield between.
local raisedAt = ""
local function capture(message: any): any
    raisedAt = debug.traceback(nil, 2)
    return message
end

-- System startup layers come from the compiler's dependency graph. Every
-- member of a layer may yield; all are started before waiting, and the next
-- layer must not start until every callback in this layer has completed.
-- This is a building block: generated bootstrap integration is separate.
export type SystemStartupHandler = { name: string, run: () -> () }
function Mint.runSystemLayers(layers: {{SystemStartupHandler}}, warnSeconds: number)
    for _, layer in layers do
        local pending = 0
        local running: {[string]: boolean} = {}
        for _, entry in layer do
            pending += 1
            running[entry.name] = true
            task.spawn(function()
                local ok, message = (xpcall :: any)(entry.run, capture)
                running[entry.name] = nil
                pending -= 1
                if not ok and not caught(warn, "MINT2003", "Mint System startup: " .. entry.name .. " raised an error", message, raisedAt) then
                    warn("Mint System startup " .. entry.name .. ": " .. tostring(message))
                end
            end)
        end
        local startedAt = time()
        local warned = false
        while pending > 0 do
            if not warned and time() - startedAt >= warnSeconds then
                local names: {string} = {}
                for name in running do table.insert(names, name) end
                table.sort(names)
                local raised = lint("MINT2110", "warn", "Mint System startup still running: " .. table.concat(names, ", "))
                if raised then error(raised, 0) end
                warned = true
            end
            task.wait()
        end
    end
end

-- The bootstrap can pass the same dependency layers in startup order. Shutdown
-- walks them in reverse and isolates handlers while respecting a single wall-clock
-- budget across all layers; `time()` is wall time, unlike CPU-time os.clock().
function Mint.runSystemShutdown(layers: {{SystemStartupHandler}}, timeout: number?): boolean
    local deadline = time() + (timeout or 25)
    for index = #layers, 1, -1 do
        if time() >= deadline then
            local raised = lint("MINT2111", "warn", "Mint System shutdown timed out before all layers started")
            if raised then error(raised, 0) end
            return false
        end
        local pending = 0
        local running: {[string]: boolean} = {}
        for _, entry in layers[index] do
            pending += 1
            running[entry.name] = true
            task.spawn(function()
                local ok, message = (xpcall :: any)(entry.run, capture)
                running[entry.name] = nil
                pending -= 1
                if not ok and not caught(warn, "MINT2004", "Mint System shutdown: " .. entry.name .. " raised an error", message, raisedAt) then
                    warn("Mint System shutdown " .. entry.name .. ": " .. tostring(message))
                end
            end)
        end
        while pending > 0 do
            if time() >= deadline then
                local names: {string} = {}
                for name in running do table.insert(names, name) end
                table.sort(names)
                local raised = lint("MINT2111", "warn", "Mint System shutdown timed out waiting for: " .. table.concat(names, ", "))
                if raised then error(raised, 0) end
                return false
            end
            task.wait()
        end
    end
    return true
end

local configuredSystemLayers: {{SystemStartupHandler}}? = nil
function Mint.setSystemLayers(layers: {{SystemStartupHandler}})
    if starting or Mint.started then error("Mint startup has already begun", 2) end
    configuredSystemLayers = layers
end

function Mint.runPhases(warnSeconds: number, systemLayers: {{SystemStartupHandler}}?)
    systemLayers = systemLayers or configuredSystemLayers
    if Mint.started then
        trace("runPhases ignored: startup already completed")
        return
    end
    if starting then error("Mint startup is already running", 2) end
    starting = true
    trace("startup begin")
    for _, phase in { "PreStartup", "Startup", "PostStartup" } do
        local entries: {PhaseHandler} = handlers[phase] or {}
        if phase == "Startup" and systemLayers and #systemLayers > 0 then
            -- Run the dependency graph as one concurrent Startup participant;
            -- ordinary Startup handlers must not wait for a yielding System.
            local layers: {{SystemStartupHandler}} = systemLayers
            entries = table.clone(entries)
            table.insert(entries, { name = "__mint_system_startup", rank = 0, run = function()
                Mint.runSystemLayers(layers, warnSeconds)
            end })
        end
        trace(string.format("%s begin (%d handler%s)", phase, #entries, if #entries == 1 then "" else "s"))
        -- Each handler gets its own thread; a handler that yields must not
        -- prevent the remaining ones from starting, so all are spawned before
        -- any waiting happens.
        local pending = 0
        local failed = false
        -- Track which handlers are still running so a timeout can name them
        -- instead of only naming the phase.
        local running: {[string]: boolean} = {}
        for _, entry in entries do
            pending += 1
            running[entry.name] = true
            trace(phase .. " handler start " .. entry.name)
            task.spawn(function()
                local ok, message = (xpcall :: any)(entry.run, capture)
                pending -= 1
                running[entry.name] = nil
                if ok then
                    trace(phase .. " handler end " .. entry.name)
                else
                    failed = true
                    trace(phase .. " handler ERROR " .. entry.name .. ": " .. tostring(message))
                    if not caught(warn, "MINT2002", "Mint " .. phase .. " handler " .. entry.name .. " raised an error", message, raisedAt) then
                        warn("Mint " .. phase .. " handler " .. entry.name .. ": " .. tostring(message))
                    end
                end
            end)
        end
        local start = os.clock()
        local warned = false
        while pending > 0 do
            if not warned and os.clock() - start >= warnSeconds then
                local names: {string} = {}
                for _, entry in entries do
                    if running[entry.name] then table.insert(names, entry.name) end
                end
                table.sort(names)
                local raised = lint("MINT2109", "warn", string.format(
                    "Mint startup phase %s is still running after %.2fs (waiting on: %s)",
                    phase,
                    os.clock() - start,
                    table.concat(names, ", ")
                ))
                if raised then error(raised, 0) end
                warned = true
            end
            task.wait()
        end
        trace(string.format("%s end (%.3fs%s)", phase, os.clock() - start, if failed then ", errors" else ""))
    end
    Mint.started = true
    starting = false
    trace("startup complete")
    Mint.Started:Fire()
end

return Mint
