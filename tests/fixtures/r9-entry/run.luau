-- Round 9 M3, end to end in Lune: the classes in `src/` are built by `mint`
-- in debug or release mode, the runtime modules are the ones the build wrote
-- to `out/shared/Mint`, and the errors are raised by the built code when the
-- runtime runs its handlers. Only the engine services are stand-ins
-- (`RunService.Heartbeat`, `task`, `warn`, which records what is printed).
local fs = require("@lune/fs")
local process = require("@lune/process")
local task = require("@lune/task")
local mode = process.env.MINT_TEST_MODE or "debug"

local checks = 0
local function check(condition: any, what: string)
    checks += 1
    if not condition then error("FAILED (" .. mode .. "): " .. what, 2) end
end
local function equal(actual: any, expected: any, what: string)
    checks += 1
    if actual ~= expected then
        error(`FAILED ({mode}): {what}:\nexpected {tostring(expected)}\ngot      {tostring(actual)}`, 2)
    end
end

-- Load the built modules with the requires they were written with. A chunk is
-- named by its path without the extension, as Lune names a required file.
local warnings: { string } = {}
local loaded: { [string]: any } = {}
local function join(dir: string, path: string): string
    local parts = string.split(dir, "/")
    for _, part in string.split(path, "/") do
        if part == ".." then table.remove(parts) elseif part ~= "." and part ~= "" then table.insert(parts, part) end
    end
    return table.concat(parts, "/")
end
local function load(path: string): any
    if loaded[path] ~= nil then return loaded[path] end
    local body = assert(loadstring(fs.readFile(path .. ".luau"), "@" .. path))
    local dir = string.match(path, "^(.*)/[^/]*$") or "."
    setfenv(body, setmetatable({
        require = function(name: string) return load(join(dir, name)) end,
        task = task,
        warn = function(text: any) table.insert(warnings, tostring(text)) end,
        print = function() end,
        script = { GetAttribute = function() return nil end },
    }, { __index = getfenv() }) :: any)
    local result = body()
    loaded[path] = result
    return result
end

local heartbeat: any
local Services = load("out/shared/Mint/Services")
Services.set("RunService", {
    IsClient = function() return false end,
    Heartbeat = { Connect = function(_: any, fn: any)
        heartbeat = fn
        return { Disconnect = function() end }
    end },
})
local Ticker = load("out/shared/Ticker")
local Starter = load("out/shared/Starter")
local Mint = load("out/shared/Mint/Mint")
local hooked = string.find(fs.readFile("out/shared/Mint/Scheduler.luau"), 'local caught = require("./Explain").caught -- [mint:explain-hook]', 1, true) ~= nil
equal(hooked, mode == "debug", "the Scheduler is wired to Mint/Explain exactly in a debug build")
equal(fs.isFile("out/shared/Mint/Explain.luau"), mode == "debug", "Mint/Explain exists exactly in a debug build")

-- The VM's messages, from calling the built functions directly.
local broken = Ticker.new()
local healthy = Ticker.new()
healthy.target = healthy
task.wait()
local tickOk, tickMessage = pcall(Ticker.__on_Heartbeat_0, broken, 0.5)
check(not tickOk and string.find(tickMessage, "attempt to index nil with 'ticks'", 1, true) ~= nil, "the frame handler fails on an object without a target: " .. tostring(tickMessage))
local countOk, countMessage = pcall(Starter.Count, nil)
check(not countOk and string.find(countMessage, "attempt to get length of a nil value", 1, true) ~= nil, "Count fails on nil: " .. tostring(countMessage))
broken.ticks, healthy.ticks = 0, 0
local function occurrences(text: string, part: string): number
    return #string.split(text, part) - 1
end

-- 1. A frame: the handler of `broken` raises, the handler of `healthy` runs.
heartbeat(0.25)
if mode == "debug" then
    equal(#warnings, 1, "one report for the one failing instance")
    local lines = string.split(warnings[1], "\n")
    equal(lines[1], "[MINT2001] Mint scheduler: a Heartbeat handler of Ticker raised an error", "header")
    equal(lines[2], "  where: src/Ticker.mint:7, in Ticker.Heartbeat", "the .mint place")
    equal(lines[3], "  error: " .. tickMessage, "the VM's message, whole")
    equal(occurrences(warnings[1], "attempt to index nil with 'ticks'"), 1, "the message is printed once")
    equal(lines[4], "  possible causes (Mint cannot tell which applies; check each):", "causes are labelled possible")
    equal(lines[5], "    - field `target` is declared `Ticker?` and is read on line 7; `ticks` is a member of that class", "the cause is the optional field")
    equal(lines[6], "  traceback:", "traceback header")
    check(string.find(lines[7], "out/shared/Ticker:7", 1, true) ~= nil, "the first frame is the line that raised: " .. tostring(lines[7]))
    if process.env.MINT_TEST_PRINT == "1" then print(warnings[1]) end
    equal(healthy.ticks, 1, "the other instance ran in the same frame")
    equal(broken.ticks, 1, "the failing handler ran up to the failing line")
    -- The handler fails again on the next frame, and is reported again.
    heartbeat(0.25)
    equal(#warnings, 2, "the next frame reports again")
    -- The same report up to the frames of this file, which calls from another line.
    local again = string.split(warnings[2], "\n")
    for index = 1, 9 do equal(again[index], lines[index], "with the same report, line " .. index) end
else
    -- Release as before Round 9: one line for the class, then one for the
    -- instance on the next frame (D023), then silence while it keeps failing.
    equal(#warnings, 1, "one line for the failing class")
    equal(warnings[1], "Mint scheduler: " .. tickMessage, "the release line is the one printed before Round 9")
    heartbeat(0.25)
    equal(#warnings, 2, "the instance is named on the next frame")
    equal(warnings[2], "Mint scheduler: instance skipped in Ticker: " .. tickMessage, "the release line is the one printed before Round 9")
    heartbeat(0.25)
    equal(#warnings, 2, "then nothing more for the same instance")
    check(healthy.ticks >= 2, "the other instance keeps running")
end

-- 2. Startup: the handler of `Starter` raises inside `Count`.
table.clear(warnings)
Mint.runPhases(10)
check(Mint.started, "startup completes although a handler raised")
equal(#warnings, 1, "one report for the one failing handler")
if mode == "debug" then
    local lines = string.split(warnings[1], "\n")
    equal(lines[1], "[MINT2002] Mint Startup handler Starter raised an error", "header")
    equal(lines[2], "  where: src/Starter.mint:5, in Starter.Count", "the .mint place")
    equal(lines[3], "  error: " .. countMessage, "the VM's message, whole")
    equal(lines[4], "  possible causes (Mint cannot tell which applies; check each):", "causes are labelled possible")
    equal(lines[5], "    - parameter `items` of `Count` is declared `{number}?`", "the cause is the optional parameter")
    equal(lines[6], "  traceback:", "traceback header")
    check(string.find(lines[7], "out/shared/Starter:5", 1, true) ~= nil, "the first frame is the line that raised: " .. tostring(lines[7]))
    if process.env.MINT_TEST_PRINT == "1" then print(warnings[1]) end
    check(string.find(lines[8], "out/shared/Starter:9", 1, true) ~= nil, "the second frame is the Startup handler that called it: " .. tostring(lines[8]))
else
    equal(warnings[1], "Mint Startup handler Starter: " .. countMessage, "the release line is the one printed before Round 9")
end

-- 3. Outside a handler Mint runs, nothing is caught and nothing is reported:
-- the error reaches the caller as the VM raised it.
table.clear(warnings)
local directOk, directMessage = pcall(Starter.Count, nil)
check(not directOk, "a direct call raises to its caller")
equal(directMessage, countMessage, "with the VM's message")
equal(#warnings, 0, "and Mint prints nothing")

-- 4. Where there is no `_G` table (a sandbox without one), a debug class
-- still loads and runs; it has recorded nothing, so a report has no causes.
if mode == "debug" then
    local function loadWithoutG(path: string, requires: { [string]: any }): any
        local body = assert(loadstring(fs.readFile(path .. ".luau"), "@nog/" .. path))
        local outer = getfenv()
        setfenv(body, setmetatable({
            require = function(name: string) return requires[name] or load(join("out/shared", name)) end,
            task = task,
        }, { __index = function(_, key: string): any
            if key == "_G" then return nil end
            return outer[key]
        end }) :: any)
        return body()
    end
    local Bare = loadWithoutG("out/shared/Starter", {})
    local bareOk, bareMessage = pcall(Bare.Count, nil)
    check(not bareOk and string.find(bareMessage, "attempt to get length of a nil value", 1, true) ~= nil, "the class loads and runs without _G: " .. tostring(bareMessage))
    local BareExplain = loadWithoutG("out/shared/Mint/Explain", {})
    local report = BareExplain.render("MINT2002", "what", bareMessage, nil)
    equal(report, "[MINT2002] what\n  error: " .. bareMessage .. "\n  hints: none; Mint has no hints for this error", "the report without recorded facts")
end

print(`r9-entry ({mode}): {checks} checks passed`)
