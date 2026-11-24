local fs = require("@lune/fs")
local process = require("@lune/process")
local Vector3 = require("@lune/roblox").Vector3
local root = assert(process.env.MINT_ARENA_ROOT) .. "/out/server/"
local marks, registered, unregistered = {}, 0, 0
local rep = {
    describe = function() end,
    mark = function() return function(self, index) table.insert(marks, { self, index }) end end,
    register = function(self) registered += 1; self.__mintReplicated = true end,
    unregister = function() unregistered += 1 end,
}
local signal = { new = function() return { Fire = function() end } end }
local function load(path, imports)
    local source = fs.readFile(path)
    if process.env.R3_ARENA_CONTROL == "1" and string.find(path, "Enemy.luau", 1, true) then
        local n; source, n = string.gsub(source, '__rmark%(self, 0%)', 'print("mark omitted")'); assert(n == 1)
    end
    local chunk = assert(loadstring(source))
    setfenv(chunk, setmetatable({ Vector3 = Vector3, script = { Parent = { Signal = "Signal" } },
        task = { spawn = function(fn) local co = coroutine.create(fn); assert(coroutine.resume(co)); return co end },
        require = function(name) return assert(imports[name], name) end,
    }, { __index = getfenv() }))
    return chunk()
end
local Mint = load("runtime/Mint.luau", { Signal = signal })
local Object = load("runtime/Object.luau", {})
local Health = load(root .. "Health.luau", {})
local Movement = load(root .. "Movement.luau", {})
local Damageable = load(root .. "../shared/Damageable.luau", {})
local Pool = load("runtime/Pool.luau", {})
local Scheduler = { configure = function() end, leakReport = function() end,
    register = function(_, _, host, method) return { host = host, method = method } end,
    add = function(batch, self) batch.host[batch.method](self, 0.5) end }
local Enemy = load(root .. "Enemy.luau", { ["./Health"] = Health, ["./Movement"] = Movement,
    ["../shared/Damageable"] = Damageable, ["../shared/Mint/Pool"] = Pool,
    ["../shared/Mint/MintSchedule"] = {}, ["../shared/Mint/Scheduler"] = Scheduler,
    ["../shared/Mint/Mint"] = Mint, ["../shared/Mint/Object"] = Object, ["../shared/Mint/Replication"] = rep })
local enemy = Enemy.new()
assert(registered == 1 and enemy.hp == 100 and enemy.distance == 0.5)
assert(Damageable.is(enemy) and enemy:HasTag("Enemy"))
enemy:Damage(25)
assert(enemy.hp == 75 and #marks == 1 and marks[1][1] == enemy and marks[1][2] == 0, "component damage must trigger host replication mark")
enemy:Damage(0)
assert(#marks == 1, "unchanged value must not mark")
enemy:Destroy()
assert(unregistered == 1)
