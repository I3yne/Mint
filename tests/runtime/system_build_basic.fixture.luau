-- Execute the compiler's actual project outputs, with a deterministic Signal mock.
local fs = require("@lune/fs")
local process = require("@lune/process")
local dir = assert(process.env.MINT_SYSTEM_BUILD_FIXTURES)
local mode = assert(process.env.MINT_SYSTEM_BUILD_MODE)
local Signal = { new = function()
    local listeners = {}
    return {
        Connect = function(_, callback) table.insert(listeners, callback) end,
        Fire = function(_, ...) for _, callback in listeners do callback(...) end end,
        Ignored = function() end,
    }
end }
local systemText = fs.readFile(dir .. "/system-" .. mode .. ".luau")
local systemChunk = assert(loadstring(systemText, "SystemOutput"))
setfenv(systemChunk, setmetatable({ require = function(path) assert(path == "./Mint/Signal"); return Signal end }, { __index = getfenv() }))
local Score = systemChunk()
assert(Score.count == 3 and Score.new == nil, "System init and no-constructor output")
local values = {}
Score.CountChanged:Connect(function(new, old) table.insert(values, tostring(new) .. ":" .. tostring(old)) end)
local heroText = fs.readFile(dir .. "/hero-" .. mode .. ".luau")
if process.env.MINT_SYSTEM_BUILD_CONTROL == "1" then
    local count
    heroText, count = string.gsub(heroText, "Score%.CountChanged:Fire%(", "Score.CountChanged:Ignored(")
    assert(count == 1, "mutation must apply exactly once")
end
local heroChunk = assert(loadstring(heroText, "HeroOutput"))
setfenv(heroChunk, setmetatable({ require = function(path)
    if path == "./Internal" then return Score end
    if path == "./Mint/Object" then return { Destroy = function() end, HasTag = function() end } end
    error("unexpected require " .. path)
end }, { __index = getfenv() }))
local Hero = heroChunk()
Hero.Touch({})
Score.Add(2)
assert(Score.count == 6 and table.concat(values, ",") == "4:3,6:4", "real project System writes must notify")
print("Basic System project " .. mode .. " passed")
