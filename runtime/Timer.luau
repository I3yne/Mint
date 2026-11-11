--!strict
-- Timers share one lazy Heartbeat connection and never allocate a waiting thread per timer.
--
-- Every timer stores an absolute DUE time on one monotonic clock and is compared
-- against that same clock. It never accumulates frame deltas, so a frame whose
-- dt is short, long or missing cannot make a timer fire early or late; drift in
-- the delta source cannot accumulate at all. A timer fires on the first frame
-- whose clock reading is at or after its due time. (S19: the previous version
-- subtracted dt from a running total and could fire early, or fire ~2 s late
-- when the delta source and wall clock disagreed.)
local Services = require(script.Parent.Services)
export type Handle = { Cancel: (self: Handle) -> (), Destroy: (self: Handle) -> () }
type Entry = {
    due: number,
    interval: number?,
    callback: () -> (),
    index: number,
    active: boolean,
    createdFrame: number,
    created: number,
    requested: number,
    trace: boolean,
    Cancel: (self: Entry) -> (),
    Destroy: (self: Entry) -> (),
}

-- One monotonic clock for scheduling and comparison. `os.clock` is monotonic on
-- the server and client processes; `workspace:GetServerTimeNow()` is avoided
-- because it is not monotonic across resync and would let a timer fire early.
local function now(): number
    return os.clock()
end

local entries: {Entry} = {}
local connection: any = nil
-- Increments once per Heartbeat dispatch. A timer created by a callback during a
-- frame gets the current value and is skipped until the next frame, so a chain of
-- zero-delay timers advances one per frame instead of recursing inside one frame.
local currentFrame = 0
local traceEnabled = false
local Timer = {}

-- Debug builds call Timer.setTrace(true) from the class epilogue that imports
-- Timer; release builds never do, so tracing costs one boolean check.
function Timer.setTrace(enabled: boolean)
    traceEnabled = enabled
end

local function trace(message: string)
    if traceEnabled then print("[mint timer] " .. message) end
end

local function remove(entry: Entry)
    if not entry.active then return end
    entry.active = false
    if entry.trace then
        trace(string.format("cancel  requested=%.3fs  current=%.3fs", entry.requested, now()))
    end
    local index = entry.index
    local last = table.remove(entries)
    if last and index <= #entries then
        entries[index] = last
        last.index = index
    end
    entry.index = 0
    if #entries == 0 and connection then
        connection:Disconnect()
        connection = nil
    end
end

-- Fire everything that is due. Callbacks are spawned, never called inline, so a
-- callback that schedules or cancels timers cannot disturb this scan.
local function tick(_dt: number)
    currentFrame += 1
    local time = now()
    local index = 1
    while index <= #entries do
        local entry = entries[index]
        if entry.createdFrame == currentFrame then
            -- Created during this fire: its own clock reading is authoritative.
            index += 1
            continue
        end
        if time >= entry.due then
            local elapsed = time - entry.created
            if entry.interval then
                -- At most one callback per frame, and never a catch-up storm:
                -- the next due time is the first multiple of the interval that is
                -- still in the future relative to the current clock reading.
                local behind = time - entry.due
                local periods = math.floor(behind / entry.interval) + 1
                entry.due += periods * entry.interval
                if entry.trace then
                    trace(string.format(
                        "fire    requested=%.3fs  elapsed=%.3fs  late=%.3fs  next=+%.3fs",
                        entry.requested,
                        elapsed,
                        elapsed - entry.requested,
                        entry.due - time
                    ))
                end
                task.spawn(entry.callback)
            else
                if entry.trace then
                    trace(string.format(
                        "fire    requested=%.3fs  elapsed=%.3fs  late=%.3fs",
                        entry.requested,
                        elapsed,
                        elapsed - entry.requested
                    ))
                end
                remove(entry)
                task.spawn(entry.callback)
            end
        end
        if entries[index] == entry then index += 1 end
    end
end

local function schedule(seconds: number, callback: () -> (), repeating: boolean): Handle
    assert(seconds >= 0 and seconds < math.huge, "Timer duration must be finite and non-negative")
    assert(not repeating or seconds > 0, "Timer.every interval must be positive")
    local created = now()
    local entry: Entry = {
        due = created + seconds,
        interval = if repeating then seconds else nil,
        callback = callback,
        index = #entries + 1,
        active = true,
        createdFrame = currentFrame,
        created = created,
        requested = seconds,
        trace = traceEnabled,
        Cancel = remove,
        Destroy = remove,
    }
    table.insert(entries, entry)
    if entry.trace then
        trace(string.format("create  requested=%.3fs  due=%.3f  current=%.3f", seconds, entry.due, created))
    end
    if not connection then
        connection = Services.get("RunService").Heartbeat:Connect(tick)
    end
    return (entry :: any) :: Handle
end
function Timer.after(seconds: number, callback: () -> ()): Handle
    return schedule(seconds, callback, false)
end
function Timer.every(seconds: number, callback: () -> ()): Handle
    return schedule(seconds, callback, true)
end
return Timer
