-- Round 9: what the runtime explain engine costs. Run through
-- `scripts/bench-explain.sh`, which builds `tests/fixtures/r9-errors` twice
-- (debug, and debug with the registration lines removed) and copies this file
-- next to the two builds. Lune microbenchmark; not a Studio prediction.
local luau = require("@lune/luau")
local fs = require("@lune/fs")
local Explain = require("./loaded/out/shared/Mint/Explain")
local Loaded = require("./loaded/out/shared/Causes")
local Idle = require("./idle/out/shared/Causes")

local samples = 7
local function median(operation: (number) -> (), iterations: number): number
    operation(math.max(1, iterations // 10))
    local results = {}
    for _ = 1, samples do
        local start = os.clock()
        operation(iterations)
        table.insert(results, (os.clock() - start) * 1e9 / iterations)
    end
    table.sort(results)
    return results[(samples + 1) // 2]
end

-- 1. Happy path: the same method of the same class, in a module that
-- recorded its facts ("loaded") and in one that did not ("idle"). The method
-- bodies are byte-identical; the registration ran once, at require time.
local loaded, idle = Loaded.new(), Idle.new()
local sink = 0
local function calls(object: any): (number) -> ()
    return function(n: number)
        for _ = 1, n do
            sink += object:ReadOwned()
        end
    end
end
local idleNs = median(calls(idle), 2000000)
local loadedNs = median(calls(loaded), 2000000)
local idleAgain = median(calls(idle), 2000000)
print(string.format("happy path, method call: idle %.1f ns, loaded %.1f ns, idle again %.1f ns", idleNs, loadedNs, idleAgain))

-- 2. Load time: what one class pays once, when its module is required. The
-- statement is the one the compiler wrote for `Causes` (12 methods, 5 fields).
local text = fs.readFile("loaded/out/shared/Causes.luau")
local statement = string.match(text, "%-%- %[mint:explain%]\n([^\n]+)")
assert(statement, "the registration statement of Causes")
local register = luau.load(statement, { debugName = "Causes" })
local registerNs = median(function(n: number)
    for _ = 1, n do
        register()
    end
end, 20000)
print(string.format("load time, registering one class (Causes, %d bytes of facts): %.2f us, once per class", #statement, registerNs / 1000))

-- 3. Error path: what a caught error costs to report, against what a catch
-- site did before (a traceback and a string). Nothing here runs unless an
-- error was caught.
local ok, message = pcall(loaded.Several, loaded, 5, 2)
assert(not ok)
local okUnknown, unknown = pcall(loaded.Unknown, loaded)
assert(not okUnknown)
local trace = debug.traceback("x", 1)
local before = median(function(n: number)
    for _ = 1, n do
        local line = "Mint scheduler: " .. debug.traceback(message, 1)
        sink += #line
    end
end, 20000)
local threeCauses = median(function(n: number)
    for _ = 1, n do
        sink += #Explain.render("MINT0000", "bench", message, trace)
    end
end, 20000)
local noCauses = median(function(n: number)
    for _ = 1, n do
        sink += #Explain.render("MINT0000", "bench", unknown, trace)
    end
end, 20000)
print(string.format("error path, per caught error: traceback and concatenation (before) %.2f us; report with 3 possible causes %.2f us; report with no hints %.2f us", before / 1000, threeCauses / 1000, noCauses / 1000))
print(#Explain.causes(message), sink > 0)
