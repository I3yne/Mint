-- Round 9 M4, end to end in Lune: the four classes in `src/` are built by
-- `mint` with one `mint.config` per lint level, the runtime modules are the
-- ones the build wrote to `out/shared/Mint`, and each runtime lint is set off
-- for real by the built code. Only `task` and `warn` are stand-ins (`warn`
-- records what is printed).
--
-- MINT_TEST_LEVEL names the configuration the build used:
--   default  no `lint.` line
--   allow    the four lints set to `allow`, each by name or by code
--   warn     the four lints set to `warn`
--   deny     the categories `memory` and `lifecycle` set to `deny`
--   forbid   the same categories set to `forbid`
--   release  the `deny` configuration, built in release mode
local fs = require("@lune/fs")
local process = require("@lune/process")
local task = require("@lune/task")
local level = process.env.MINT_TEST_LEVEL or "default"

local checks = 0
local function check(condition: any, what: string)
    checks += 1
    if not condition then error("FAILED (" .. level .. "): " .. what, 2) end
end
local function equal(actual: any, expected: any, what: string)
    checks += 1
    if actual ~= expected then
        error(`FAILED ({level}): {what}:\nexpected {tostring(expected)}\ngot      {tostring(actual)}`, 2)
    end
end
local function has(text: any, part: string): boolean
    return type(text) == "string" and string.find(text, part, 1, true) ~= nil
end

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
        -- The vendored Trove asks for RunService when it loads.
        game = { GetService = function() return {} end },
    }, { __index = getfenv() }) :: any)
    local result = body()
    loaded[path] = result
    return result
end

-- What the configuration asks of each lint.
local debugBuild = level ~= "release"
local want: { [string]: string } = ({
    default = { MINT2101 = "warn", MINT2102 = "deny", MINT2103 = "warn", MINT2109 = "warn" },
    allow = { MINT2101 = "allow", MINT2102 = "allow", MINT2103 = "allow", MINT2109 = "allow" },
    warn = { MINT2101 = "warn", MINT2102 = "warn", MINT2103 = "warn", MINT2109 = "warn" },
    deny = { MINT2101 = "deny", MINT2102 = "deny", MINT2103 = "deny", MINT2109 = "deny" },
    forbid = { MINT2101 = "forbid", MINT2102 = "forbid", MINT2103 = "forbid", MINT2109 = "forbid" },
    release = {},
} :: any)[level]
check(want ~= nil, "a known MINT_TEST_LEVEL")
local function raises(code: string): boolean
    return want[code] == "deny" or want[code] == "forbid"
end

-- The build wrote the levels into the engine, and wired the modules to it.
equal(fs.isFile("out/shared/Mint/Explain.luau"), debugBuild, "Mint/Explain exists exactly in a debug build")
local objectText = fs.readFile("out/shared/Mint/Object.luau")
local mintText = fs.readFile("out/shared/Mint/Mint.luau")
if debugBuild then
    local engine = fs.readFile("out/shared/Mint/Explain.luau")
    local line = string.match(engine, "\nlocal LEVELS: { %[string%]: string } = ({[^\n]*}) %-%- %[mint:lint%-levels%]\n")
    check(line ~= nil, "the engine has the table of levels")
    for code, expected in want do
        check(has(line, `{code} = "{expected}"`), `the build wrote {code} = {expected}: {line}`)
    end
    for _, text in { objectText, mintText } do
        check(has(text, 'local lint = require("./Explain").lint -- [mint:lint-hook]\n'), "the module is wired to Explain.lint")
    end
else
    check(has(objectText, "function(_code, _default, message) return message end -- [mint:lint-hook]\n"), "release keeps the line of Object as written")
    check(has(mintText, "warn(message); return nil end -- [mint:lint-hook]\n"), "release keeps the line of Mint as written")
    for _, text in { objectText, mintText } do
        check(not has(text, 'require("./Explain")'), "release does not require the engine")
    end
end

load("out/shared/Mint/Services").set("RunService", {
    IsClient = function() return false end,
    Heartbeat = { Connect = function() return { Disconnect = function() end } end },
})
local Bullet = load("out/shared/Bullet")
local Enemy = load("out/shared/Enemy")
local Gauge = load("out/shared/Gauge")
local Slow = load("out/shared/Slow")
local Mint = load("out/shared/Mint/Mint")
local here = debug.info(1, "s")

-- 1. MINT2101, reported by generated code: a second Destroy on a pooled object.
do
    table.clear(warnings)
    local bullet = Bullet.new()
    bullet:Destroy()
    local ok, message = pcall(function() bullet:Destroy() end)
    if raises("MINT2101") then
        check(not ok, "the second Destroy raises")
        check(has(message, "[MINT2101] double Destroy on pooled Bullet"), "with the code and the message: " .. tostring(message))
        check(has(message, here .. ":"), "at the line of the caller: " .. tostring(message))
        equal(#warnings, 0, "and nothing is printed")
    else
        check(ok, "the second Destroy returns: " .. tostring(message))
        if want.MINT2101 == "warn" then
            equal(#warnings, 1, "one line is printed")
            equal(warnings[1], "[MINT2101] double Destroy on pooled Bullet", "the code and the message")
        else
            equal(#warnings, 0, "nothing is printed")
        end
    end
end

-- 2. MINT2102, reported by `Mint/Object`: a field used after Destroy.
do
    table.clear(warnings)
    local enemy = Enemy.new()
    enemy:Hurt(1)
    enemy:Destroy()
    local readOk, read = pcall(function() return enemy.hp end)
    if raises("MINT2102") then
        check(not readOk, "a read after Destroy raises")
        check(has(read, "[MINT2102] use after Destroy"), "with the code and the message: " .. tostring(read))
        check(has(read, "Mint instance created"), "and where the object was created: " .. tostring(read))
        check(string.sub(read, 1, #here + 1) == here .. ":", "at the line that read: " .. tostring(read))
        local writeOk, written = pcall(function() enemy.hp = 5 end)
        check(not writeOk and has(written, "[MINT2102] use after Destroy"), "a write raises too: " .. tostring(written))
        local againOk = pcall(function() return enemy.hp end)
        check(not againOk, "and every later use raises")
        equal(#warnings, 0, "nothing is printed")
        enemy:Destroy()
    else
        check(readOk, "a read after Destroy returns: " .. tostring(read))
        equal(read, 99, "the value the object had, as in a release build")
        enemy.hp = 5
        equal(enemy.hp, 5, "a write is kept on the dead object, as in a release build")
        enemy:Hurt(2)
        equal(enemy.hp, 3, "and its methods still run")
        enemy:Destroy()
        if want.MINT2102 == "warn" then
            equal(#warnings, 1, "one report for the object, not one per use")
            check(string.sub(warnings[1], 1, 51) == "[MINT2102] use after Destroy\nMint instance created\n", "the code, the message and the creation traceback: " .. warnings[1])
            local other = Enemy.new()
            other:Destroy()
            local _ = other.hp
            equal(#warnings, 2, "another object is reported on its own")
        else
            equal(#warnings, 0, "nothing is printed")
        end
    end
end

-- 3. MINT2103, reported by generated code: the Changed handler of a reactive
-- field writes the field again.
do
    table.clear(warnings)
    local gauge = Gauge.new()
    local ok, message = pcall(function() gauge:Set(50) end)
    if raises("MINT2103") then
        -- The handler runs in the signal's own thread, so that is where the
        -- error is raised: the handler stops at its write, the engine prints
        -- the error (the script that runs this file reads it from stderr),
        -- and the first writer goes on.
        check(ok, "the first write returns: " .. tostring(message))
        equal(gauge.level, 10, "the handler's value is stored")
        equal(gauge.notified, 1, "the handler ran once")
        equal(#warnings, 0, "nothing is printed through warn")
    else
        check(ok, "the write returns: " .. tostring(message))
        equal(gauge.level, 10, "the handler's value is stored")
        equal(gauge.notified, 1, "the handler ran once: the nested signal was suppressed")
        if want.MINT2103 == "warn" then
            equal(#warnings, 1, "one line is printed")
            equal(warnings[1], "[MINT2103] Mint: suppressed reentrant LevelChanged", "the code and the message")
        else
            equal(#warnings, 0, "nothing is printed")
        end
    end
end

-- 4. MINT2109, reported by `Mint/Mint`: a Startup handler outlasts
-- `startupWarnSeconds`. In a release build the level does not apply and the
-- line is the one printed before Round 9.
do
    table.clear(warnings)
    local ok, message = pcall(Mint.runPhases, 0.001)
    if raises("MINT2109") then
        check(not ok, "runPhases raises")
        check(has(message, "[MINT2109] Mint startup phase Startup is still running after "), "with the code and the message: " .. tostring(message))
        check(has(message, "(waiting on: Slow)"), "naming the handler: " .. tostring(message))
        equal(#warnings, 0, "nothing is printed")
    else
        check(ok, "runPhases returns: " .. tostring(message))
        check(Mint.started and Slow.done, "startup completed")
        if want.MINT2109 == "allow" then
            equal(#warnings, 0, "nothing is printed")
        else
            equal(#warnings, 1, "one line is printed")
            local prefix = if debugBuild then "[MINT2109] Mint startup phase Startup is still running after " else "Mint startup phase Startup is still running after "
            equal(string.sub(warnings[1], 1, #prefix), prefix, "the line, with the code exactly in a debug build")
            check(has(warnings[1], "(waiting on: Slow)"), "naming the handler: " .. warnings[1])
        end
    end
end

if process.env.MINT_TEST_PRINT == "1" then
    for _, text in warnings do print(text) end
end
print(`r9-lints ({level}): {checks} checks passed`)
