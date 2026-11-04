--!strict
-- Timers share one lazy Heartbeat connection and never allocate a waiting thread per timer.
local Services = require(script.Parent.Services)
export type Handle = { Cancel: (self: Handle) -> (), Destroy: (self: Handle) -> () }
type Entry = { remaining: number, interval: number?, callback: () -> (), index: number, active: boolean, createdTick: number, Cancel: (self: Entry) -> (), Destroy: (self: Entry) -> () }
local entries: {Entry} = {}
local connection: any = nil
local currentTick = 0
local Timer = {}

local function remove(entry: Entry)
    if not entry.active then return end
    entry.active = false
    local index = entry.index
    local last = table.remove(entries)
    if last and index <= #entries then entries[index] = last; last.index = index end
    entry.index = 0
    if #entries == 0 and connection then connection:Disconnect(); connection = nil end
end

local function tick(dt: number)
    currentTick += 1
    local index = 1
    while index <= #entries do
        local entry = entries[index]
        if entry.createdTick == currentTick then
            index += 1
            continue
        end
        entry.remaining -= dt
        if entry.remaining <= 0 then
            if entry.interval then
                -- At most one callback per frame; preserve the remainder without a catch-up storm.
                entry.remaining = entry.interval - ((-entry.remaining) % entry.interval)
            else
                remove(entry)
            end
            task.spawn(entry.callback)
        end
        if entries[index] == entry then index += 1 end
    end
end

local function schedule(seconds: number, callback: () -> (), repeating: boolean): Handle
    assert(seconds >= 0 and seconds < math.huge, "Timer duration must be finite and non-negative")
    assert(not repeating or seconds > 0, "Timer.every interval must be positive")
    local entry: Entry = { remaining = seconds, interval = if repeating then seconds else nil, callback = callback, index = #entries + 1, active = true, createdTick = currentTick, Cancel = remove, Destroy = remove }
    table.insert(entries, entry)
    if not connection then connection = Services.get("RunService").Heartbeat:Connect(tick) end
    return (entry :: any) :: Handle
end
function Timer.after(seconds: number, callback: () -> ()): Handle
    return schedule(seconds, callback, false)
end
function Timer.every(seconds: number, callback: () -> ()): Handle
    return schedule(seconds, callback, true)
end
return Timer
