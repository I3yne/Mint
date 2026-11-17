-- Test real output from the incremental Rust emitter, not hand-written Luau.
local fs = require("@lune/fs")
local process = require("@lune/process")
local dir = assert(process.env.MINT_SYSTEM_EMIT_FIXTURES)
local function run(name)
    local source = fs.readFile(dir .. "/" .. name .. ".luau")
    if process.env.MINT_SYSTEM_EMIT_CONTROL == "1" then
        source = string.gsub(source, 'if coroutine.status%(__mint_init%) ~= "dead" then', 'if false then')
    end
    return pcall(assert(loadstring(source, "System-" .. name)))
end
local ok, system = run("good")
assert(ok and system.count == 2, "_init must run at module load: " .. tostring(system))
ok, system = run("error")
assert(not ok and string.find(tostring(system), "expected init failure", 1, true), "_init errors must propagate")
ok, system = run("yield")
assert(not ok and string.find(tostring(system), "must not yield", 1, true), "yielding _init must fail")
print("System emitter: init executes, errors propagate, yielding is rejected")
