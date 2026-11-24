local fs = require("@lune/fs")
local process = require("@lune/process")
local Vector3 = require("@lune/roblox").Vector3
local path = assert(process.env.MINT_ARENA_MATH_MODULE)
local stubObject = { Destroy = function() end, HasTag = function() return false end }
local env = {
    Vector3 = Vector3,
    script = { Parent = { Mint = { Object = stubObject } } },
    require = function(_) return stubObject end,
}
local chunk = assert(loadstring(fs.readFile(path)))
setfenv(chunk, setmetatable(env, { __index = getfenv() }))
local ArenaMath = chunk()
local origin = Vector3.new(0, 0, 0)
local direction = Vector3.new(0, 0, -1)
assert(ArenaMath.RaySphere(origin, direction, Vector3.new(0, 0, -5), 1, 10), "centerline within range hits")
assert(not ArenaMath.RaySphere(origin, direction, Vector3.new(3, 0, -5), 1, 10), "perpendicular miss rejected")
assert(not ArenaMath.RaySphere(origin, direction, Vector3.new(0, 0, -12), 1, 10), "out of range rejected")
assert(not ArenaMath.RaySphere(origin, direction, Vector3.new(0, 0, 5), 1, 10), "sphere behind origin rejected")
assert(ArenaMath.RaySphere(origin, direction, Vector3.new(0, 0, -0.5), 1, 10), "origin inside sphere exits within range")
print("arena ray-sphere math: 5 cases passed")
