-- Portable microbenchmarks: `tools/lune run bench/features.luau` or paste into a Studio Script.
-- Timings are illustrative, not a substitute for representative game profiling.
local iterations = 1000000
local samples = 5
local sink = 0
local function measure(name, operation)
    operation(10000)
    local results = {}
    for _ = 1, samples do
        local start = os.clock()
        sink += operation(iterations)
        table.insert(results, (os.clock() - start) * 1e9 / iterations)
    end
    table.sort(results)
    print(string.format("%s,%.1f ns/op", name, results[3]))
end
local Class = {}; Class.__index = Class
function Class:Value() return self.x end
local Parent = { Value = Class.Value }
local Chain = setmetatable({}, { __index = Parent }); Chain.__index = Chain
local Flat = { Value = Parent.Value }; Flat.__index = Flat
local chained = setmetatable({x = 1}, Chain)
local flattened = setmetatable({x = 1}, Flat)
local function privateValue(self) return self.x end
measure("constructor literal", function(n) local x = 0; for _ = 1, n do local o = setmetatable({x = 1, y = 2}, Class); x += o.x end; return x end)
measure("constructor assign", function(n) local x = 0; for _ = 1, n do local o = setmetatable({}, Class); o.x = 1; o.y = 2; x += o.x end; return x end)
measure("inheritance chained", function(n) local x = 0; for _ = 1, n do x += chained:Value() end; return x end)
measure("inheritance flattened", function(n) local x = 0; for _ = 1, n do x += flattened:Value() end; return x end)
measure("private local", function(n) local x = 0; for _ = 1, n do x += privateValue(flattened) end; return x end)
measure("reactive plain write", function(n) local o = {x = 0}; for i = 1, n do o.x = i end; return o.x end)
measure("reactive guarded write", function(n) local o = {x = 0}; local fired = 0; for i = 1, n do local old = o.x; o.x = i; if old ~= o.x then fired += 1 end end; return fired end)
-- The emitted System hot path is a module-level table, like an ordinary static.
local Static = { value = 1 }
function Static.Read() return Static.value end
local System = { value = 1 }
function System.Read() return System.value end
measure("static field read", function(n) local x = 0; for _ = 1, n do x += Static.value end; return x end)
measure("System field read", function(n) local x = 0; for _ = 1, n do x += System.value end; return x end)
measure("static field write", function(n) for i = 1, n do Static.value = i end; return Static.value end)
measure("System field write", function(n) for i = 1, n do System.value = i end; return System.value end)
measure("static method call", function(n) local x = 0; for _ = 1, n do x += Static.Read() end; return x end)
measure("System method call", function(n) local x = 0; for _ = 1, n do x += System.Read() end; return x end)
measure("HasTag table lookup", function(n) local tags = {Enemy = true}; local x = 0; for _ = 1, n do if tags.Enemy then x += 1 end end; return x end)
assert(sink > 0)
