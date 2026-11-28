--!strict
-- Replication: server-authoritative `@replicated` fields (see docs/REPLICATION_R2.md).
--
-- One RemoteEvent carries every batch, as a flat array:
--
--   CREATE = 1, classKey, objId, mask, nilMask, v1..vn
--   UPDATE = 2, objId, mask, nilMask, v1..vn
--   DESTROY = 3, objId
--   SNAPSHOT_DONE = 4
--
-- A flat array is used rather than a table of op tables because the same shape
-- maps directly onto a buffer with varints later, and because it allocates one
-- table per batch instead of one per op.
--
-- Everything Roblox-specific goes through `Services`, so the Lune tests drive
-- this module with fakes. Debug-only work (shadows, the auditor, incoming
-- validation, the replica write guard) is behind `setDebug` and is absent in
-- release behaviour as well as cost.
-- Runtime lints: see the note above the same line in `Object.luau`.
local lint: (code: string, default: string, message: string) -> string? = function(_code, default, message) if default == "deny" then return message end; warn(message); return nil end -- [mint:lint-hook]
local Services = require(script.Parent.Services)
local Signal = require(script.Parent.Signal)

local RunService = Services.get("RunService")
local Players = Services.get("Players")
local ReplicatedStorage = Services.get("ReplicatedStorage")

local CREATE = 1
local UPDATE = 2
local DESTROY = 3
local SNAPSHOT_DONE = 4

-- Objects per snapshot message, and values per batch, before splitting.
local DEFAULT_RATE = 20
local DEFAULT_CHUNK = 50
local DEFAULT_MAX_VALUES = 2000
-- Overridable through `start`, which the generated bootstrap fills from
-- mint.config, so these are project settings rather than constants.
--
-- Class cadence advances from Heartbeat delta time, not os.clock CPU time.
local chunkSizeConfig = DEFAULT_CHUNK
local maxBatchValues = DEFAULT_MAX_VALUES
local auditSeconds = 5
local READY_INTERVAL = 3
local READY_ATTEMPTS = 10

-- Must match the compiler's replication IR revision.
local Replication = { IR_VERSION = 3 }

--- Per-class signals, created the first time anyone asks for them -- from the
--- generated facade, at *require* time -- so a Startup handler that connects
--- `Enemy.Added` before the runtime has started still has something to connect
--- to (D088). `changed` is keyed by field name and fires `(replica, new, old)`.
type ClassSignals = {
    added: any,
    removed: any,
    changed: { [string]: any },
}
local classSignals: { [number]: ClassSignals } = {}
-- Class keys already reported as unknown, so a permanently unregistered class
-- warns once instead of once per batch (the session-A symptom: the same warning
-- repeating buried every other line in Output).
local warnedUnknownClass: { [number]: boolean } = {}
-- The last few problems this client saw, so a probe can print them when a client
-- is stuck instead of only saying "blocked on snapshot". A client that cannot
-- resolve a class is stuck forever and its Output has already scrolled; three
-- lines is enough to name the cause and short enough to paste in a report.
local ISSUE_HISTORY = 3
local issueHistory: { string } = {}
local function recordIssue(message: string): ()
    issueHistory[#issueHistory + 1] = message
    while #issueHistory > ISSUE_HISTORY do
        table.remove(issueHistory, 1)
    end
end

export type ClassSpec = {
    id: number,
    name: string,
    fields: { string },
    -- Replicated field names in mask order, so a bit can be named in a warning.
    validators: { [string]: (any) -> boolean }?,
}

export type Stats = {
    objects: number,
    batches: number,
    ops: number,
    values: number,
    droppedForSyncing: number,
    audits: number,
    desyncs: number,
    -- Server only. Players with sync state now (joined and not yet gone). Computed on
    -- each `stats()` call, so it is the live count, not a counter that can drift.
    classes: {[string]: any},
    trackedPlayers: number,
    syncingPlayers: number,
    -- Players that left while their join snapshot was still in progress. Each one had
    -- state dropped mid-snapshot, which is the case S47b exists to exercise.
    droppedWhileSyncing: number,
}

local debug = false
local server = RunService:IsServer()
local folderName = "MintRemotes"
local started = false

-- Shared by both halves; a side only reads the half it runs.
type ClassMeasure = { ops: number, values: number, bytes: number, flushMicros: number, applyMicros: number }
local measurements: {[number]: ClassMeasure} = {}
local objectClasses: {[number]: number} = {}
local wallClock: () -> number = if type(time) == "function" then time else os.clock
local measurementStart = wallClock()

-- Estimate serialized value sizes, not Roblox's actual compressed wire bytes.
local function estimate(value: any, depth: number): number
    local kind = typeof(value)
    if kind == "number" then return 8 end
    if kind == "boolean" then return 1 end
    if kind == "string" then return #value + 4 end
    if kind == "Vector2" then return 8 end
    if kind == "Vector3" then return 12 end
    if kind == "CFrame" then return 48 end
    if kind == "Color3" then return 12 end
    if kind == "table" and depth < 8 then
        local size = 4
        for key, inner in value do size += estimate(key, depth + 1) + estimate(inner, depth + 1) end
        return size
    end
    return 0
end

local specs: { [number]: ClassSpec } = {}
local specById: { [number]: ClassSpec } = {}
local remote: any = nil
local connections: { any } = {}
-- CPU cost of `Replication.flush`, accumulated between `takeFlushWindow` calls. It
-- is the server's own work, measured with os.clock, so it can be told apart from
-- wall-clock frame time, which includes everything else the server does.
local flushWindow = { flushes = 0, micros = 0, maxMicros = 0, dirty = 0, values = 0 }
local stats: Stats = {
    objects = 0,
    batches = 0,
    ops = 0,
    values = 0,
    droppedForSyncing = 0,
    audits = 0,
    desyncs = 0,
    trackedPlayers = 0,
    classes = {},
    syncingPlayers = 0,
    droppedWhileSyncing = 0,
}

--- Deep copy for the debug shadow, and structural equality for the auditor.
--- Only scalars and plain tables need this: the replicated type set has no
--- mutable userdata (Vector3 and CFrame are immutable and compare by identity).
local function snapshot(value: any): any
    if type(value) ~= "table" then return value end
    local copy = {}
    for key, inner in pairs(value) do
        copy[key] = snapshot(inner)
    end
    return copy
end

local function sameValue(a: any, b: any): boolean
    if a == b then return true end
    if type(a) ~= "table" or type(b) ~= "table" then return false end
    for key, value in pairs(a) do
        if not sameValue(value, b[key]) then return false end
    end
    for key in pairs(b) do
        if a[key] == nil then return false end
    end
    return true
end

--- Count set bits, which is how many values an op carries for its mask.
local function popcount(value: number): number
    local count = 0
    while value ~= 0 do
        value = bit32.band(value, value - 1)
        count += 1
    end
    return count
end

---------------------------------------------------------------------------
-- Server state
---------------------------------------------------------------------------
type ServerObject = {
    id: number,
    class: ClassSpec,
    singleton: boolean,
    -- The object itself; a weak key so a leaked registry entry cannot keep it.
    value: any,
    dirty: number,
    isNew: boolean,
    createSent: boolean,
    destroyed: boolean,
    -- Debug only: last value sent per field index.
    shadow: { [number]: any }?,
}

local SINGLETON_ID_BASE = 4294967296
local nextId = 0
local singletonByClass: { [number]: ServerObject } = {}
-- Weakly keyed so an object that is garbage collected without Destroy cannot
-- keep a Create alive forever.
local byObject: { [any]: ServerObject } = setmetatable({}, { __mode = "k" }) :: any
local registered: { ServerObject } = {}
-- classKey -> { rate, objects needing a flush this tick }
local classRate: { [number]: number } = {}
local classElapsed: { [number]: number } = {}
local dirtyQueue: { ServerObject } = {}
local flushConnection: any = nil
-- Debug: shadow copies, and which (class, field) pairs already warned.
local warned: { [string]: boolean } = {}

type PlayerState = {
    syncing: boolean,
    synced: { [number]: boolean },
    pending: { number }?, -- object ids still to send, nil once snapshotted
    chunkCursor: number,
}
local players: { [any]: PlayerState } = setmetatable({}, { __mode = "k" }) :: any

local sendSnapshotChunk: (any, PlayerState) -> ()
local function ensureFlush()
    if flushConnection or not started then return end
    flushConnection = RunService.Heartbeat:Connect(function(dt: number)
        Replication.step(dt)
        for player, state in pairs(players) do
            if state.syncing then sendSnapshotChunk(player, state) end
        end
    end)
end

--- Send one batch of ops to a player, splitting above `replicationMaxBatchValues`.
---
--- Splitting happens on op boundaries, never mid-op, so the receiver's parse
--- stays a straight walk. Order is preserved across the pieces.
--- Split one ops list into the pieces that go on the wire, without sending them. A
--- list within the limit is its own single piece. The split is a pure function of the
--- ops, so a flush does it once and every player receives the same pieces: the per-
--- player rebuild this replaced cost about a third of a flush at four players (bench).
local function split(ops: { any }): { { any } }
    if #ops == 0 then return {} end
    if #ops <= maxBatchValues then
        return { ops }
    end
    local pieces: { { any } } = {}
    -- Walk the ops, accumulating whole ops into a piece.
    local piece: { any } = {}
    local index = 1
    while index <= #ops do
        local op = ops[index]
        local length
        if op == CREATE then
            local mask, nilMask = ops[index + 3], ops[index + 4]
            length = 5 + popcount(bit32.band(mask, bit32.bnot(nilMask)))
        elseif op == UPDATE then
            -- Layout: UPDATE, id, mask, nilMask, values. The mask is the third value,
            -- not the second (that is the id): reading the id here sized every split
            -- UPDATE wrong and the receiver walked off the end of its batch.
            local mask, nilMask = ops[index + 2], ops[index + 3]
            length = 4 + popcount(bit32.band(mask, bit32.bnot(nilMask)))
        elseif op == DESTROY then
            length = 2
        else
            length = 1
        end
        -- An op is never split: a piece that would exceed the limit is sent
        -- first. When a *single* op is larger than the limit (a Create with many
        -- fields), it still goes whole, because half a Create is not a Create.
        if #piece > 0 and #piece + length > maxBatchValues then
            table.insert(pieces, piece)
            piece = {}
        end
        for offset = 0, length - 1 do
            piece[#piece + 1] = ops[index + offset]
        end
        index += length
    end
    if #piece > 0 then
        table.insert(pieces, piece)
    end
    return pieces
end

--- Fire already-split pieces at one player, in order.
local function sendPieces(player: any, pieces: { { any } })
    for _, piece in ipairs(pieces) do
        stats.batches += 1
        local cursor = 1
        while cursor <= #piece do
            local op = piece[cursor]
            local id = if op == CREATE then piece[cursor + 2] else piece[cursor + 1]
            local classId = if op == CREATE then piece[cursor + 1] else objectClasses[id]
            local count = if op == CREATE then popcount(bit32.band(piece[cursor + 3], bit32.bnot(piece[cursor + 4]))) elseif op == UPDATE then popcount(bit32.band(piece[cursor + 2], bit32.bnot(piece[cursor + 3]))) else 0
            local length = if op == CREATE then 5 + count elseif op == UPDATE then 4 + count elseif op == DESTROY then 2 else 1
            local metric = measurements[classId]
            if metric and (op == CREATE or op == UPDATE or op == DESTROY) then
                metric.ops += 1
                metric.values += count
                for index = cursor, cursor + length - 1 do metric.bytes += estimate(piece[index], 0) end
            end
            cursor += length
        end
        remote:FireClient(player, piece)
    end
end

local function send(player: any, ops: { any })
    if #ops == 0 then return end
    sendPieces(player, split(ops))
end

local function broadcastDestroy(record: ServerObject)
    stats.ops += 1
    for player, state in pairs(players) do
        if not state.syncing or state.synced[record.id] then
            send(player, { DESTROY, record.id })
        else
            stats.droppedForSyncing += 1
        end
    end
end

---------------------------------------------------------------------------
-- Class registration (called from generated class code)
---------------------------------------------------------------------------
--- Bind a class to the runtime and return the mark function for it.
---
--- `mark` is the whole hot path of a replicated write: one rawget, one `or`,
--- one store. It is per class so the id lookup happens once at load time.
function Replication.mark(class: any)
    local spec = specById[class.__repId]
    if not spec then
        local fields: { string } = class.__repFields or {}
        local built: ClassSpec = {
            id = class.__repId,
            name = class.__repFields and class.__repName or "?",
            fields = fields,
        }
        spec = built
        specById[class.__repId] = spec
        specs[class.__repId] = spec
    end
    classRate[class.__repId] = classRate[class.__repId] or class.__repRate or DEFAULT_RATE
    return function(object: any, bit: number)
        local record = byObject[object]
        if record and not record.destroyed then
            record.dirty = bit32.bor(record.dirty, bit32.lshift(1, bit))
            if not record.isNew then
                dirtyQueue[#dirtyQueue + 1] = record
            end
        end
    end
end

--- Describe a class's replicated fields, once, from generated code.
---
--- This is the *only* thing that fills `specs`, so the generated replica facade
--- has to call it at require time. It used to be called by hand from tests and
--- from the server's class registration, which is why a real client -- where the
--- facade is the only thing that knows the key -- resolved no class at all
--- (D088).
function Replication.describe(id: number, name: string, fields: { string }, rate: number?)
    if not measurements[id] then measurements[id] = { ops = 0, values = 0, bytes = 0, flushMicros = 0, applyMicros = 0 } end
    specs[id] = { id = id, name = name, fields = fields }
    specById[id] = specs[id]
    classRate[id] = rate or DEFAULT_RATE
end

--- The per-class signals for `id`, created on first use.
---
--- Generated code calls this from the facade's top level, so `Enemy.Added` is a
--- real signal the moment the module is required -- before `start`, before the
--- phases, before any batch. Creating them lazily here (rather than in `start`)
--- is what makes a Startup handler able to connect (D088).
function Replication.signals(id: number): ClassSignals
    local existing = classSignals[id]
    if existing then
        return existing
    end
    local created: ClassSignals = {
        added = Signal.new(),
        removed = Signal.new(),
        changed = {},
    }
    classSignals[id] = created
    return created
end

--- The `<Field>Changed` signal for one replicated field of one class.
function Replication.changed(id: number, field: string): any
    local signals = Replication.signals(id)
    local signal = signals.changed[field]
    if not signal then
        signal = Signal.new()
        signals.changed[field] = signal
    end
    return signal
end

local function registerRecord(object: any, spec: ClassSpec, objectId: number, singleton: boolean)
    local record: ServerObject = {
        id = objectId,
        class = spec,
        singleton = singleton,
        value = object,
        dirty = 0,
        isNew = true,
        createSent = false,
        destroyed = false,
    }
    rawset(object, "__mintReplicated", objectId)
    if debug then
        local shadow: { [number]: any } = {}
        record.shadow = shadow
        for index, field in record.class.fields do shadow[index] = snapshot(object[field]) end
    end
    byObject[object] = record
    objectClasses[objectId] = spec.id
    registered[#registered + 1] = record
    dirtyQueue[#dirtyQueue + 1] = record
    stats.objects += 1
    ensureFlush()
    return record
end

function Replication.register(object: any)
    local class = getmetatable(object)
    -- `__index` is the class table itself in generated code.
    while class and class.__repId == nil do
        class = class.__index
        if class == nil then break end
    end
    local id = class and class.__repId
    if not id or not specs[id] then return end
    if byObject[object] then return end
    if nextId >= SINGLETON_ID_BASE - 1 then error("Mint replication instance id space exhausted", 2) end
    nextId += 1
    registerRecord(object, specs[id], nextId, false)
end

-- Singleton identities are class-derived and never consume the instance counter.
function Replication.registerSingleton(classKey: number, object: any): number
    if classKey < 0 or classKey >= SINGLETON_ID_BASE or classKey % 1 ~= 0 then error("invalid singleton class key", 2) end
    local spec = specs[classKey]
    if not spec then error("singleton class must be described before registration", 2) end
    local existing = singletonByClass[classKey]
    if existing then
        if existing.value ~= object then error("duplicate singleton class registration", 2) end
        return existing.id
    end
    if byObject[object] then error("object already registered for replication", 2) end
    local id = SINGLETON_ID_BASE + classKey
    singletonByClass[classKey] = registerRecord(object, spec, id, true)
    return id
end

function Replication.unregister(object: any)
    local record = byObject[object]
    if not record or record.destroyed then return end
    if record.singleton then error("replicated singleton cannot be unregistered", 2) end
    record.destroyed = true
    rawset(object, "__mintReplicated", nil)
    byObject[object] = nil
    for index = #registered, 1, -1 do
        if registered[index] == record then
            table.remove(registered, index)
            break
        end
    end
    stats.objects -= 1
    -- Destroy before any flush cancels the Create: nothing was ever sent, so the
    -- client never had a replica to remove (3.4).
    if record.createSent then
        broadcastDestroy(record)
    end
    objectClasses[record.id] = nil
end

---------------------------------------------------------------------------
-- Flushing
---------------------------------------------------------------------------
local function fieldValue(record: ServerObject, index: number): (boolean, any)
    local field = record.class.fields[index]
    local value = record.value[field]
    return value ~= nil, value
end

--- The op list for one object, or nil when it has nothing to say.
local function objectOps(record: ServerObject): { any }?
    if record.destroyed and not record.createSent then return nil end
    local ops = {}
    if record.isNew then
        -- A Create carries every field, so any Update queued for it is redundant.
        record.isNew = false
        record.createSent = true
        local mask, nilMask = 0, 0
        local values = {}
        for index = 1, #record.class.fields do
            local present, value = fieldValue(record, index)
            local bit = bit32.lshift(1, index - 1)
            mask = bit32.bor(mask, bit)
            if present then
                values[#values + 1] = value
            else
                nilMask = bit32.bor(nilMask, bit)
            end
            if debug and record.shadow then
                record.shadow[index] = snapshot(value)
            end
        end
        ops[1] = CREATE
        ops[2] = record.class.id
        ops[3] = record.id

        ops[4] = mask
        ops[5] = nilMask
        for _, value in values do
            ops[#ops + 1] = value
        end
        record.dirty = 0
        return ops
    end
    if record.dirty ~= 0 then
        local mask, nilMask = 0, 0
        local values = {}
        for index = 1, #record.class.fields do
            local bit = bit32.lshift(1, index - 1)
            if bit32.band(record.dirty, bit) ~= 0 then
                local present, value = fieldValue(record, index)
                mask = bit32.bor(mask, bit)
                if present then
                    values[#values + 1] = value
                else
                    nilMask = bit32.bor(nilMask, bit)
                end
                if debug and record.shadow then
                    record.shadow[index] = snapshot(value)
                end
            end
        end
        record.dirty = 0
        if mask == 0 then return nil end
        ops[1] = UPDATE
        ops[2] = record.id
        ops[3] = mask
        ops[4] = nilMask
        for _, value in values do
            ops[#ops + 1] = value
        end
        return ops
    end
    return nil
end

--- Filter a shared batch for a player that is still syncing (3.7.3).
local function filterFor(state: PlayerState, ops: { any }): { any }
    local out = {}
    local index = 1
    while index <= #ops do
        local op = ops[index]
        if op == CREATE then
            -- The op is at +0, so classKey is +1, id +2, mask +3, nilMask +4,
            -- and the values start at +5. Reading the id from +3 (as this once
            -- did) copied the mask into the id slot and started the copy at the
            -- mask, so a syncing player got a Create with no id and one value
            -- short. `apply` reads the same layout at +1..+4; the two must agree.
            local id = ops[index + 2]
            local mask, nilMask = ops[index + 3], ops[index + 4]
            local count = popcount(bit32.band(mask, bit32.bnot(nilMask)))
            local singleton = id >= SINGLETON_ID_BASE
            -- A pending singleton snapshot takes precedence over its broadcast.
            -- It will carry the latest values when that chunk is sent.
            local awaitingSnapshot = false
            if singleton and state.pending then
                for cursor = state.chunkCursor, #state.pending do
                    if state.pending[cursor] == id then awaitingSnapshot = true; break end
                end
            end
            if singleton and state.synced[id] then
                -- The snapshot may have preceded intervening writes. Convert the
                -- pending Create to an Update, never a second Create.
                out[#out + 1] = UPDATE
                out[#out + 1] = id
                for offset = 3, 4 + count do out[#out + 1] = ops[index + offset] end
            elseif not awaitingSnapshot then
                for offset = 0, 4 + count do out[#out + 1] = ops[index + offset] end
                state.synced[id] = true
            end
            index += 5 + count
        elseif op == UPDATE then
            local id = ops[index + 1]
            local mask, nilMask = ops[index + 2], ops[index + 3]
            local count = popcount(bit32.band(mask, bit32.bnot(nilMask)))
            if not state.syncing or state.synced[id] then
                for offset = 0, 3 + count do
                    out[#out + 1] = ops[index + offset]
                end
            else
                stats.droppedForSyncing += 1
            end
            index += 4 + count
        elseif op == DESTROY then
            local id = ops[index + 1]
            if not state.syncing or state.synced[id] then
                out[#out + 1] = op
                out[#out + 1] = id
            else
                stats.droppedForSyncing += 1
            end
            index += 2
        else
            -- Unknown op: drop the rest of the batch rather than guess a length.
            if debug then
                local message = "unknown replication op " .. tostring(op)
                recordIssue(message)
                local raised = lint("MINT2108", "warn", "Mint: " .. message)
                if raised then error(raised, 0) end
            end
            return out
        end
    end
    return out
end

--- Flush every class that is due this tick, as one batch per player.
--- Build and send everything queued since the last flush. Returns the number of
--- queued records and the number of wire values sent (0 when nothing was sent).
local function flushQueued(due: {[number]: boolean}?): (number, number)
    local queue = dirtyQueue
    dirtyQueue = {}
    local ops = {}
    local singletonCreate = false
    local processed = 0
    for _, record in ipairs(queue) do
        if not record.destroyed and due and not due[record.class.id] then
            dirtyQueue[#dirtyQueue + 1] = record
        elseif not record.destroyed then
            processed += 1
            if record.singleton and record.isNew then singletonCreate = true end
            local before = os.clock()
            local piece = objectOps(record)
            local metric = measurements[record.class.id]
            if metric then metric.flushMicros += (os.clock() - before) * 1e6 end
            if piece then
                for index = 1, #piece do
                    ops[#ops + 1] = piece[index]
                end
            end
        end
    end
    if #ops == 0 then return processed, 0 end
    stats.ops += processed
    local shared: { { any } }? = nil
    for player, state in pairs(players) do
        if not state.syncing and not singletonCreate then
            if not shared then shared = split(ops) end
            sendPieces(player, shared :: { { any } })
        else
            local filtered = filterFor(state, ops)
            if #filtered > 0 then send(player, filtered) end
        end
    end
    return processed, #ops
end

local function flushDue(due: {[number]: boolean}?)
    if not started or #dirtyQueue == 0 then return end
    local began = os.clock()
    local dirty, values = flushQueued(due)
    local micros = (os.clock() - began) * 1e6
    flushWindow.flushes += 1
    flushWindow.micros += micros
    if micros > flushWindow.maxMicros then flushWindow.maxMicros = micros end
    flushWindow.dirty += dirty
    flushWindow.values += values
end

-- Explicit flush remains an immediate administrative/test operation. Normal
-- heartbeat scheduling batches only classes whose configured period is due.
function Replication.flush()
    flushDue(nil)
end

function Replication.step(dt: number)
    if not started then return end
    local due: {[number]: boolean}? = nil
    for id, rate in classRate do
        local period = 1 / rate
        local elapsed = (classElapsed[id] or 0) + math.max(dt or 0, 0)
        if elapsed + 1e-9 >= period then
            elapsed = if elapsed < period then 0 else elapsed % period
            if #dirtyQueue > 0 then
                if not due then due = {} end
                (due :: {[number]: boolean})[id] = true
            end
        end
        classElapsed[id] = elapsed
    end
    if due then
        for _, record in dirtyQueue do
            if record.destroyed or due[record.class.id] then
                flushDue(due)
                break
            end
        end
    end
end

--- The flush cost since the last call, then reset. `meanMicros` and `maxMicros` are
--- per flush; `dirtyPerFlush` is the records queued and `valuesPerFlush` the wire
--- values sent, both per flush. A window with no flushes reports zeros.
function Replication.takeFlushWindow(): { [string]: number }
    local w = flushWindow
    flushWindow = { flushes = 0, micros = 0, maxMicros = 0, dirty = 0, values = 0 }
    local n = math.max(w.flushes, 1)
    return {
        flushes = w.flushes,
        meanMicros = w.micros / n,
        maxMicros = w.maxMicros,
        dirtyPerFlush = w.dirty / n,
        valuesPerFlush = w.values / n,
    }
end

---------------------------------------------------------------------------
-- Snapshot (join)
---------------------------------------------------------------------------
sendSnapshotChunk = function(player: any, state: PlayerState)
    if not state.pending then return end
    local ops = {}
    local sent = 0
    while state.chunkCursor <= #state.pending and sent < chunkSizeConfig do
        local id = state.pending[state.chunkCursor]
        state.chunkCursor += 1
        local record = nil
        for _, candidate in registered do
            if candidate.id == id then
                record = candidate
                break
            end
        end
        -- An object destroyed while its chunk was still pending is skipped: its
        -- Destroy will arrive through the normal path.
        if record and not record.destroyed then
            local mask, nilMask = 0, 0
            local values = {}
            for index = 1, #record.class.fields do
                local present, value = fieldValue(record, index)
                local bit = bit32.lshift(1, index - 1)
                mask = bit32.bor(mask, bit)
                if present then
                    values[#values + 1] = value
                else
                    nilMask = bit32.bor(nilMask, bit)
                end
                if debug and record.shadow then
                    record.shadow[index] = snapshot(value)
                end
            end
            ops[#ops + 1] = CREATE
            ops[#ops + 1] = record.class.id
            ops[#ops + 1] = record.id
            ops[#ops + 1] = mask
            ops[#ops + 1] = nilMask
            for _, value in values do
                ops[#ops + 1] = value
            end
            -- Deliberately not clearing `record.dirty`: this Create satisfies one
            -- joining player, while the same pending write still has to reach
            -- everybody else at the next flush (3.7.3).
            state.synced[id] = true
            sent += 1
        end
    end
    if state.chunkCursor > #state.pending then
        ops[#ops + 1] = SNAPSHOT_DONE
        state.syncing = false
        state.pending = nil
        send(player, ops)
        return
    end
    if #ops > 0 then
        send(player, ops)
    end
end

local function onReady(player: any)
    -- Every tracked player already started its one snapshot, even when it has
    -- no instance with id 1 (for example a singleton-only project).
    if players[player] then return end
    local pending = {}
    -- Singletons always lead, including those whose first broadcast is pending.
    for _, record in ipairs(registered) do
        if record.singleton and not record.destroyed then pending[#pending + 1] = record.id end
    end
    for _, record in ipairs(registered) do
        -- Ordinary pending Creates arrive through the normal broadcast (D081).
        if not record.singleton and record.createSent and not record.destroyed then
            pending[#pending + 1] = record.id
        end
    end
    players[player] = { syncing = true, synced = {}, pending = pending, chunkCursor = 1 }
    if #pending == 0 then
        local newState = players[player] :: PlayerState
        newState.syncing = false
        newState.pending = nil
        send(player, { SNAPSHOT_DONE })
        return
    end
    sendSnapshotChunk(player, players[player])
end

---------------------------------------------------------------------------
-- Startup
---------------------------------------------------------------------------
local function remoteName(): string
    return folderName .. "_Replication"
end

local function ensureRemote()
    if remote then return remote end
    local folder = ReplicatedStorage:FindFirstChild(folderName)
    if not folder then
        folder = Instance.new("Folder")
        folder.Name = folderName
        folder.Parent = ReplicatedStorage
    end
    remote = folder:FindFirstChild(remoteName())
    if not remote then
        remote = Instance.new("RemoteEvent")
        remote.Name = remoteName()
        remote.Parent = folder
    end
    return remote
end

--- Run `audit` on a wall clock, in debug only.
---
--- The cost of a pass is proportional to the number of live objects, so the
--- ticker measures elapsed time instead of counting frames: a 20 Hz game and a
--- 60 Hz game get the same audit frequency.
local function auditTicker()
    local elapsed = 0
    return function(dt: number)
        elapsed += dt or 0
        if elapsed < auditSeconds then return end
        elapsed = 0
        Replication.audit()
    end
end

--- Called once, after `Mint.started`, by the generated bootstrap.
function Replication.start(options: any?)
    if started then return end
    started = true
    if options then
        if options.folder then folderName = options.folder end
        if options.chunk then chunkSizeConfig = options.chunk end
        if options.maxBatchValues then maxBatchValues = options.maxBatchValues end
        if options.audit ~= nil then auditSeconds = options.audit end
        if options.debug ~= nil then debug = options.debug end
    end
    local instance = ensureRemote()
    if server then
        connections[#connections + 1] = instance.OnServerEvent:Connect(function(player)
            onReady(player)
        end)
        if Players and Players.PlayerRemoving then
            connections[#connections + 1] = Players.PlayerRemoving:Connect(function(player)
                local state = players[player]
                if state and state.syncing then
                    stats.droppedWhileSyncing += 1
                end
                players[player] = nil
            end)
        end
        ensureFlush()
        if debug and auditSeconds > 0 then
            connections[#connections + 1] = RunService.Heartbeat:Connect(auditTicker())
        end
    else
        connections[#connections + 1] = instance.OnClientEvent:Connect(function(ops: { number })
            Replication.apply(ops)
        end)
        Replication.sendReady()
    end
    local reportInterval = if options then options.report or 0 else 0
    if debug and reportInterval > 0 then
        local elapsed = 0
        connections[#connections + 1] = RunService.Heartbeat:Connect(function(dt: number)
            elapsed += dt or 0
            if elapsed < reportInterval then return end
            elapsed %= reportInterval
            local report: {[string]: any} = (Replication :: any).report()
            for name, row in report do
                print((string.format :: any)("[mint replication] %s objects=%d ops/s=%.2f values/s=%.2f estimatedBytes/s=%.2f flush_us=%.2f apply_us=%.2f", name, row.objects, row.opsPerSecond, row.valuesPerSecond, row.estimatedBytesPerSecond, row.flushMicros, row.applyMicros))
            end
        end)
    end
end

---------------------------------------------------------------------------
-- Client
---------------------------------------------------------------------------
type Replica = {
    Id: number,
    Destroyed: any,
    [string]: any,
}
local replicas: { [number]: { [number]: Replica } } = {}
local replicaById: { [number]: any } = {}
type SingletonState = {
    values: { [string]: any },
    fieldSignals: { [string]: any },
    readySignal: any,
    arrived: boolean,
    ready: boolean,
    facade: any,
}
local singletonFacades: { [number]: SingletonState } = {}
local clientSnapshotDone = false
-- Fired with `(replica, spec)`: a facade forwards the replica and ignores the
-- descriptor, while an internal subscriber (the per-class lists below) uses it.
local clientSignals: {
    Added: { (replica: any, spec: ClassSpec) -> () },
    Removed: { (replica: any, spec: ClassSpec) -> () },
} = { Added = {}, Removed = {} }
-- Signals are fired after the whole batch has been applied, so a handler sees a
-- consistent world (3.3).
local pendingSignals: { () -> () } = {}

local function replicaClass(classKey: number): ClassSpec?
    return specById[classKey]
end

--- `Enemy (1004962635), StudioProbe (3723433255)`: what the client does know, for
--- the unknown-key warning. Without it the message names a number and nothing
--- else, which is what made session A take a manual FNV lookup to diagnose.
local function knownClassList(): string
    local names = {}
    for _, spec in pairs(specById) do
        names[#names + 1] = string.format("%s (%d)", spec.name, spec.id)
    end
    if #names == 0 then
        return "none -- no replica facade has been required yet"
    end
    table.sort(names)
    return table.concat(names, ", ")
end

local function fireLater(call: () -> ())
    pendingSignals[#pendingSignals + 1] = call
end

local function flushSignals()
    local queue = pendingSignals
    pendingSignals = {}
    for _, call in ipairs(queue) do
        call()
    end
end

-- The per-replica `Destroyed` listeners, keyed by the object `makeReplica` returns to
-- the caller. In a debug build that is a write-guard proxy, and a raw field read on a
-- proxy finds nothing: the DESTROY handler looked listeners up with `rawget` and never
-- called them in debug (session A: `destroyed=none` while class `Removed` fired).
-- Weak keys, so a dropped replica takes its listeners with it.
local destroyHandlers: { [any]: { (any) -> () } } = setmetatable({}, { __mode = "k" }) :: any

local function makeReplica(spec: ClassSpec, id: number): Replica
    local replica: any = { Id = id }
    -- `Destroyed:Connect(fn)` has to keep `fn`. It used to return a handle and drop
    -- the callback, so a handler registered for a destroy was never called: the API
    -- looked connected and did nothing.
    local destroyedHandlers: { (any) -> () } = {}
    replica.Destroyed = {
        Connect = function(_, fn: (any) -> ())
            local holder: { fn: ((any) -> ())? } = { fn = fn }
            table.insert(destroyedHandlers, function(value: any)
                if holder.fn then holder.fn(value) end
            end)
            return {
                Disconnect = function()
                    holder.fn = nil
                end,
            }
        end,
        Once = function(_, fn: (any) -> ())
            local holder: { fn: ((any) -> ())? } = { fn = fn }
            table.insert(destroyedHandlers, function(value: any)
                local callback = holder.fn
                holder.fn = nil
                if callback then callback(value) end
            end)
            return { Disconnect = function() holder.fn = nil end }
        end,
        -- `apply` fires these on Destroy; private to the replica.
        _handlers = destroyedHandlers,
    }
    -- `<Field>Changed:Connect(fn)` for every replicated field. `applyValues` looks
    -- these up by name; without the table it found nil and fired nothing, so the
    -- per-field signals were documented but non-functional.
    for _, field in ipairs(spec.fields) do
        replica[field] = nil
        local name = field:sub(1, 1):upper() .. field:sub(2) .. "Changed"
        local handlers: { (any, any) -> () } = {}
        replica[name] = {
            Connect = function(_, fn: (any, any) -> ())
                local holder: { fn: (((any, any) -> ()))? } = { fn = fn }
                table.insert(handlers, function(new: any, old: any)
                    if holder.fn then holder.fn(new, old) end
                end)
                return {
                    Disconnect = function()
                        holder.fn = nil
                    end,
                }
            end,
            Once = function(_, fn: (any, any) -> ())
                local holder: { fn: (((any, any) -> ()))? } = { fn = fn }
                table.insert(handlers, function(new: any, old: any)
                    local callback = holder.fn
                    holder.fn = nil
                    if callback then callback(new, old) end
                end)
                return { Disconnect = function() holder.fn = nil end }
            end,
            _handlers = handlers,
        }
    end
    if debug then
        -- A debug-only write guard. `__newindex` on the replica table itself
        -- would only catch *absent* keys, because `applyValues` rawsets the
        -- current values in: assigning an existing field would slip through.
        -- Storing state in a separate table and proxying every write is what
        -- makes the guard cover `enemy.hp = 1` as well as a new key (3.3, S43).
        local fields: { [string]: any } = {}
        for _, field in ipairs(spec.fields) do
            fields[field] = nil
        end
        -- `proxy` is a catch-all table on purpose: it answers for `Id`, the
        -- signals, and every replicated field, so it cannot have a precise type.
        local proxy: any = setmetatable({}, {
            __index = function(_: any, key: any): any
                if key == "Id" then return id end
                if key == "__fields" then return fields end
                -- Everything that is not a replicated *value* lives on the
                -- replica table itself: `Destroyed` and every `<Field>Changed`
                -- signal. Falling through to `fields[key]` returned nil for
                -- them, so in a debug build `replica.HpChanged:Connect(...)`
                -- indexed nil even though the signal existed -- silently, and
                -- only in debug (D088).
                local own = rawget(replica, key)
                if own ~= nil then return own end
                return fields[key]
            end,
            __newindex = function(_: any, key: any, value: any)
                local raised = lint(
                    "MINT2106",
                    "deny",
                    string.format(
                        "replica fields are read-only (server authoritative): cannot assign %s on %s #%d",
                        tostring(key),
                        spec.name,
                        id
                    )
                )
                if raised then error(raised, 2) end
                -- Reached when the lint is `allow` or `warn`: the local copy
                -- changes, as it does in a release build.
                fields[key] = value
            end,
        })
        rawset(proxy, "__fields", fields)
        destroyHandlers[proxy] = destroyedHandlers
        return proxy :: Replica
    end
    destroyHandlers[replica] = destroyedHandlers
    return replica
end

--- Read a replica field without going through the proxy's guard.
function readField(replica: any, field: string): any
    local fields = rawget(replica, "__fields")
    if fields then return fields[field] end
    return rawget(replica, field)
end

--- Write a replica field without going through the proxy's guard.
function writeField(replica: any, field: string, value: any)
    local fields = rawget(replica, "__fields")
    if fields then
        fields[field] = value
        return
    end
    rawset(replica, field, value)
end

--- Apply one batch. Ops are length-tagged, so the parse is a straight walk.
function Replication.apply(ops: { any })
    if server then return end
    local index = 1
    while index <= #ops do
        local op = ops[index]
        local opStart, before = index, os.clock()
        local oldEntry = replicaById[ops[index + 1]]
        local metricId = if op == CREATE then ops[index + 1] else if oldEntry then oldEntry.spec.id else nil
        if op == CREATE then
            local classKey, id = ops[index + 1], ops[index + 2]
            local mask, nilMask = ops[index + 3], ops[index + 4]
            local spec = replicaClass(classKey)
            if not spec then
                -- An unknown class is skipped, not fatal: CREATE is length-tagged
                -- by `mask`/`nilMask`, so the op can be stepped over and every
                -- later op in the batch still applies. Dropping the rest of the
                -- batch is what turned one unregistered class into "snapshot
                -- never completes" in Studio session A (D088).
                index = index + 5 + popcount(bit32.band(mask, bit32.bnot(nilMask)))
                if debug and not warnedUnknownClass[classKey] then
                    warnedUnknownClass[classKey] = true
                    local message = "unknown replication class key "
                        .. tostring(classKey)
                        .. "; skipping it. Known classes: " .. knownClassList()
                    recordIssue(message)
                    local raised = lint("MINT2107", "warn", "Mint: " .. message)
                    if raised then error(raised, 0) end
                end
                continue
            end
            local values = {}
            local offset = index + 5
            local cursor = 1
            for fieldIndex = 1, #spec.fields do
                local bit = bit32.lshift(1, fieldIndex - 1)
                if bit32.band(mask, bit) ~= 0 then
                    if bit32.band(nilMask, bit) ~= 0 then
                        values[fieldIndex] = nil
                    else
                        values[fieldIndex] = ops[offset]
                        offset += 1
                    end
                end
            end
            index = offset
            local existing = replicaById[id]
            if existing then
                -- A duplicate Create carries values that may be newer than what
                -- the client has; apply them without firing Added twice.
                applyValues(existing.replica, existing.spec, values, mask)
            else
                local replica = makeReplica(spec, id)
                applyValues(replica, spec, values, mask)
                local singleton = singletonFacades[classKey]
                if singleton and id == SINGLETON_ID_BASE + classKey then singleton.arrived = true end
                replicaById[id] = { replica = replica, spec = spec }
                local bucket = replicas[classKey]
                if not bucket then
                    bucket = {}
                    replicas[classKey] = bucket
                end
                bucket[id] = replica
                fireLater(function()
                    for _, listener in ipairs(clientSignals.Added) do
                        listener(replica, spec)
                    end
                    local signals = classSignals[classKey]
                    if signals then
                        (signals.added :: any):Fire(replica)
                    end
                end)
            end
            local _cursor = cursor
        elseif op == UPDATE then
            local id, mask, nilMask = ops[index + 1], ops[index + 2], ops[index + 3]
            local entry = replicaById[id]
            local count = popcount(bit32.band(mask, bit32.bnot(nilMask)))
            if entry then
                local values = {}
                local offset = index + 4
                for fieldIndex in entry.spec.fields do
                    local bit = bit32.lshift(1, fieldIndex - 1)
                    if bit32.band(mask, bit) ~= 0 then
                        if bit32.band(nilMask, bit) ~= 0 then
                            values[fieldIndex] = nil
                        else
                            values[fieldIndex] = ops[offset]
                            offset += 1
                        end
                    end
                end
                applyValues(entry.replica, entry.spec, values, mask, true)
            end
            index += 4 + count
        elseif op == DESTROY then
            local id = ops[index + 1]
            local entry = replicaById[id]
            if entry then
                replicaById[id] = nil
                local bucket = replicas[entry.spec.id]
                if bucket then bucket[id] = nil end
                local replica = entry.replica
                fireLater(function()
                    -- The replica's own `Destroyed` fires first, then the class's
                    -- `Removed`: a handler on one object wants that object, a handler
                    -- on the class wants the whole list.
                    -- `rawget` on a `Replica`-typed value: the type does not know
                    -- about the private `_handlers` list, so it is read through an
                    -- `any` rather than widening the public type with a field no
                    -- caller should touch.
                    local ownHandlers = destroyHandlers[replica]
                    if ownHandlers then
                        for _, listener in ipairs(ownHandlers) do
                            (listener :: any)(replica)
                        end
                    end
                    for _, listener in ipairs(clientSignals.Removed) do
                        listener(replica, entry.spec)
                    end
                    local signals = classSignals[entry.spec.id]
                    if signals then
                        (signals.removed :: any):Fire(replica)
                    end
                end)
            end
            index += 2
        elseif op == SNAPSHOT_DONE then
            clientSnapshotDone = true
            index += 1
        else
            if debug then
                local raised = lint("MINT2108", "warn", "Mint: unknown replication op " .. tostring(op))
                if raised then error(raised, 0) end
            end
            break
        end
        local metric = measurements[metricId]
        if metric and (op == CREATE or op == UPDATE or op == DESTROY) then
            metric.ops += 1
            local count = if op == CREATE then popcount(bit32.band(ops[opStart + 3], bit32.bnot(ops[opStart + 4]))) elseif op == UPDATE then popcount(bit32.band(ops[opStart + 2], bit32.bnot(ops[opStart + 3]))) else 0
            metric.values += count
            for slot = opStart, index - 1 do metric.bytes += estimate(ops[slot], 0) end
            metric.applyMicros += (os.clock() - before) * 1e6
        end
    end
    flushSignals()
    if clientSnapshotDone then
        for _, state in pairs(singletonFacades) do
            if state.arrived and not state.ready then
                state.ready = true;
                (state.readySignal :: any):Fire()
            end
        end
    end
end

--- Write values into a replica and fire the `<Field>Changed` signals after.
function applyValues(replica: any, spec: ClassSpec, values: { [number]: any }, mask: number, signal: boolean?)
    for fieldIndex = 1, #spec.fields do
        local field = spec.fields[fieldIndex]
        local bit = bit32.lshift(1, fieldIndex - 1)
        if bit32.band(mask, bit) ~= 0 then
            local old = readField(replica, field)
            local new = values[fieldIndex]
            writeField(replica, field, new)
            local singleton = singletonFacades[spec.id]
            if singleton and replica.Id == SINGLETON_ID_BASE + spec.id then
                local previous = singleton.values[field]
                singleton.values[field] = new
                -- Snapshot-before-first-flush may turn a pending Create into a
                -- redundant Update. Scalar Changed only fires for real changes.
                if signal and (type(new) == "table" or previous ~= new) then
                    local changed = singleton.fieldSignals[field]
                    if changed then fireLater(function() (changed :: any):Fire(new, previous) end) end
                end
            end
            if signal then
                local name = field:sub(1, 1):upper() .. field:sub(2) .. "Changed"
                -- Signals are visible through the debug proxy as well as the
                -- release table. rawget(proxy, name) bypasses __index and loses
                -- every per-replica Changed listener in debug mode.
                local fieldSignal = replica[name]
                local handlers: { (any, any) -> () }? = fieldSignal and fieldSignal._handlers
                -- The class-level `<Field>Changed` (from `Replication.changed`)
                -- fires alongside the per-replica one, so a class handler sees
                -- every replica's changes without holding each replica.
                local classChanged = classSignals[spec.id]
                local classSignal = classChanged and classChanged.changed[field]
                if handlers or classSignal then
                    fireLater(function()
                        if handlers then
                            for _, listener in ipairs(handlers) do
                                listener(new, old)
                            end
                        end
                        if classSignal then
                            (classSignal :: any):Fire(replica, new, old)
                        end
                    end)
                end
            end
        end
    end
end

function Replication.sendReady()
    if server then return end
    local attempts = 0
    task.spawn(function()
        while attempts < READY_ATTEMPTS do
            attempts += 1
            local instance = ensureRemote()
            if instance then
                instance:FireServer()
            end
            task.wait(READY_INTERVAL)
        end
    end)
end

---------------------------------------------------------------------------
-- Client API surface (the generated facade wraps these per class)
---------------------------------------------------------------------------
--- The replica with `id`, or nil. Used by `getById` and by a field signal
--- handler that needs the current object.
function Replication.getById(id: number): any
    local entry = replicaById[id]
    return entry and entry.replica or nil
end

--- The replica id of a registered server object, or nil. Read it before `Destroy`:
--- the record is gone afterwards. The probe uses it to say which ids a check
--- destroyed, so the client's `Destroyed`/`Removed` can be compared against them.
function Replication.idOf(object: any): number?
    local record = byObject[object]
    return record and record.id or nil
end

--- Create the direct singleton facade before replication starts. Its proxy stores
--- values separately even in release, so local writes never reach the server.
function Replication.singleton(classKey: number, defaults: { [string]: any }, protect: boolean): any
    local existing = singletonFacades[classKey]
    if existing then return existing.facade end
    local spec = specs[classKey]
    if not spec then error("singleton class must be described before facade creation", 2) end
    local values = table.clone(defaults)
    local fields: { [string]: boolean } = {}
    local warnedEarly: { [string]: boolean } = {}
    local api: { [string]: any } = {}
    local state: SingletonState = {
        values = values, fieldSignals = {}, readySignal = Signal.new(),
        arrived = false, ready = false, facade = nil,
    }
    for _, field in ipairs(spec.fields) do
        fields[field] = true
        local name = field:sub(1, 1):upper() .. field:sub(2) .. "Changed"
        local signal = Signal.new()
        state.fieldSignals[field] = signal
        api[name] = signal
    end
    api.isReady = function(): boolean return state.ready end
    api.onReady = function(callback: () -> ()): any
        if state.ready then
            callback()
            return { Disconnect = function() end }
        end
        return (state.readySignal :: any):Connect(callback)
    end
    local facade = setmetatable({}, {
        __index = function(_self: any, key: string): any
            if fields[key] then
                if protect and not state.ready and not warnedEarly[key] then
                    warnedEarly[key] = true
                    local raised = lint("MINT2105", "warn", "Mint: reading replicated singleton " .. spec.name .. "." .. key .. " before onReady")
                    if raised then error(raised, 2) end
                end
                return values[key]
            end
            return api[key]
        end,
        __newindex = function(_self: any, key: string, value: any)
            if protect then
                local raised = lint("MINT2106", "deny", "replicated singleton fields are read-only: cannot assign " .. spec.name .. "." .. tostring(key))
                if raised then error(raised, 2) end
            end
            if fields[key] then values[key] = value else api[key] = value end
        end,
    })
    state.facade = facade
    singletonFacades[classKey] = state
    local entry = replicaById[SINGLETON_ID_BASE + classKey]
    if entry then
        for _, field in ipairs(spec.fields) do values[field] = readField(entry.replica, field) end
        state.arrived = true
        state.ready = clientSnapshotDone
    end
    return facade
end

--- Every live replica of a class, as an array snapshot.
function Replication.getAll(classKey: number): { any }
    local bucket = replicas[classKey]
    if not bucket then return {} end
    local list = {}
    for _, replica in pairs(bucket) do
        list[#list + 1] = replica
    end
    return list
end

function Replication.count(classKey: number): number
    local bucket = replicas[classKey]
    if not bucket then return 0 end
    return #Replication.getAll(classKey)
end

--- Call `fn` for every existing replica, then for each future one.
---
--- `onEach` is the recommended client API: `Added` only sees future objects, so
--- a handler connected after the snapshot would otherwise miss the world.
function Replication.onEach(classKey: number, fn: (replica: any, spec: ClassSpec) -> ()): any
    for _, replica in ipairs(Replication.getAll(classKey)) do
        fn(replica, specs[classKey])
    end
    -- The class `Added` signal fires `(replica)`; `onEach`'s callback takes
    -- `(replica, spec)` and has already been given the spec for existing replicas,
    -- so the future half adapts the arity here rather than widening the signal.
    return Replication.added(classKey, function(replica: any)
        fn(replica, specs[classKey])
    end)
end

--- Subscribe to a class's `Added`.
function Replication.added(classKey: number, fn: (replica: any) -> ()): any
    return (Replication.signals(classKey).added :: any):Connect(fn)
end

--- Subscribe to a class's `Removed`.
function Replication.removed(classKey: number, fn: (replica: any) -> ()): any
    return (Replication.signals(classKey).removed :: any):Connect(fn)
end

---------------------------------------------------------------------------
-- Introspection and tests
---------------------------------------------------------------------------
function Replication.stats(): Stats
    local copy = table.clone(stats)
    local tracked, syncing = 0, 0
    for _, state in pairs(players) do
        tracked += 1
        if state.syncing then syncing += 1 end
    end
    copy.trackedPlayers = tracked
    copy.syncingPlayers = syncing
    local elapsed = math.max(wallClock() - measurementStart, 0.000001)
    local classes: {[string]: any} = {}
    for id, metric in measurements do
        local spec = specs[id]
        if spec then
            local objects = 0
            if server then
                for _, record in registered do if record.class.id == id and not record.destroyed then objects += 1 end end
            else
                local bucket: {[number]: Replica} = replicas[id] or {}
                for _ in bucket do objects += 1 end
            end
            classes[spec.name] = { objects = objects, opsPerSecond = metric.ops / elapsed, valuesPerSecond = metric.values / elapsed, estimatedBytesPerSecond = metric.bytes / elapsed, flushMicros = metric.flushMicros, applyMicros = metric.applyMicros, flushMicrosPerSecond = metric.flushMicros / elapsed, applyMicrosPerSecond = metric.applyMicros / elapsed, elapsedSeconds = elapsed }
        end
    end
    copy.classes = classes
    return copy
end

function Replication.report(): {[string]: any}
    return Replication.stats().classes
end

-- Start a fresh measurement window without changing live objects or traffic.
function Replication.resetReport()
    measurementStart = wallClock()
    for _, metric in measurements do
        metric.ops = 0; metric.values = 0; metric.bytes = 0
        metric.flushMicros = 0; metric.applyMicros = 0
    end
end

function Replication.reset()
    nextId = 0
    singletonByClass = {}
    byObject = setmetatable({}, { __mode = "k" }) :: any
    registered = {}
    dirtyQueue = {}
    players = setmetatable({}, { __mode = "k" }) :: any
    replicas = {}
    replicaById = {}
    singletonFacades = {}
    clientSnapshotDone = false
    clientSignals = { Added = {}, Removed = {} }
    classSignals = {}
    pendingSignals = {}
    warned = {}
    warnedUnknownClass = {}
    issueHistory = {}
    specs = {}
    specById = {}
    classRate = {}
    classElapsed = {}
    measurements = {}
    objectClasses = {}
    measurementStart = wallClock()
    if flushConnection then
        flushConnection:Disconnect()
        flushConnection = nil
    end
    for _, connection in ipairs(connections) do
        connection:Disconnect()
    end
    connections = {}
    stats = {
        objects = 0, batches = 0, ops = 0, values = 0,
        droppedForSyncing = 0, audits = 0, desyncs = 0,
        trackedPlayers = 0, syncingPlayers = 0, droppedWhileSyncing = 0, classes = {},
    }
    started = false
    remote = nil
end

function Replication.setDebug(value: boolean)
    if value and not debug then
        -- Manual setup can enable debugging after modules already registered.
        for _, record in ipairs(registered) do
            local shadow: { [number]: any } = {}
            for index, field in ipairs(record.class.fields) do shadow[index] = snapshot(record.value[field]) end
            record.shadow = shadow
        end
    elseif not value and debug then
        for _, record in ipairs(registered) do record.shadow = nil end
    end
    debug = value
end

function Replication.isDebug(): boolean
    return debug
end

--- The last few problems this side logged, newest last.
---
--- Exists so a stuck client can say *why*. The probe prints these when a client is
--- blocked, because "blocked_on=snapshot" plus three real error lines is a report
--- someone can act on, and Output has usually scrolled past them by then.
function Replication.issues(): { string }
    return table.clone(issueHistory)
end

function Replication.setFolderName(name: string)
    folderName = name
end

--- Debug only: compare live values against the shadow of what was last sent and
--- warn once per (class, field) about a write nothing instrumented (3.6).
function Replication.audit(): number
    if not debug or not server then return 0 end
    stats.audits += 1
    local found = 0
    for _, record in ipairs(registered) do
        if record.shadow and not record.destroyed then
            for index, field in record.class.fields do
                local live = record.value[field]
                if not sameValue(live, record.shadow[index]) then
                    local bit = bit32.lshift(1, index - 1)
                    if bit32.band(record.dirty, bit) == 0 then
                        local key = record.class.name .. "." .. field
                        if not warned[key] then
                            warned[key] = true
                            stats.desyncs += 1
                            found += 1
                            local raised = lint(
                                "MINT2104",
                                "warn",
                                "desync: "
                                    .. key
                                    .. " changed without instrumentation (write via alias or another class?)"
                            )
                            if raised then error(raised, 0) end
                        end
                        -- Adopt the divergent value as the new baseline, so a
                        -- second pass does not re-report the same write and the
                        -- auditor converges instead of shouting forever.
                        record.shadow[index] = snapshot(live)
                    end
                end
            end
        end
    end
    return found
end

return Replication
