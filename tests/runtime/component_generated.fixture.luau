-- Execute real compiler-produced descriptors using real Mint.use primitives.
local fs = require("@lune/fs")
local process = require("@lune/process")
local root = assert(process.env.MINT_COMPONENT_BUILD_FIXTURES)
local function fakeSignal()
    return { new = function()
        return { calls = {}, destroyed = false, Fire = function(self, ...) table.insert(self.calls, {...}) end, Destroy = function(self) self.destroyed = true end }
    end }
end
local Signal = fakeSignal()
local phaseTrace = {}
local function loadModule(source, imports, name)
    local chunk = assert(loadstring(source, name))
    setfenv(chunk, setmetatable({
        print = function(value) table.insert(phaseTrace, value) end,
        script = { Parent = { Signal = "Signal", Services = "Services" } },
        task = { spawn = function(fn) local thread = coroutine.create(fn); assert(coroutine.resume(thread)); return thread end, cancel = function() end },
        require = function(name)
            if name == "Signal" or string.find(name, "Signal", 1, true) then return Signal end
            return assert(imports[name], "missing import " .. tostring(name))
        end,
    }, { __index = getfenv() }))
    return chunk()
end
local Mint = loadModule(fs.readFile("runtime/Mint.luau"), {})
local Object = loadModule(fs.readFile("runtime/Object.luau"), {})
local Pool = loadModule(fs.readFile("runtime/Pool.luau"), {})
for _, mode in { "Debug", "Release" } do
    local innerSource = fs.readFile(root .. "/" .. mode .. "/Inner.luau")
    if process.env.R3_COMPONENT_CONTROL == "1" then
        local count
        innerSource, count = string.gsub(innerSource, "%.HpChanged:Fire", ".HpChanged:Ignore")
        assert(count == 1, "reactive mutation must apply once")
    end
    if process.env.R3_TAG_CONTROL == "1" then
        local n; innerSource, n = string.gsub(innerSource, '%["Vital"%] = true, ', ''); assert(n == 1)
    end
    local inner = loadModule(innerSource, {}, "@Inner.luau")
    local outer = loadModule(fs.readFile(root .. "/" .. mode .. "/Outer.luau"), { ["./Inner"] = inner })
    local host = Mint.class("Host", nil)
    Mint.use(host, outer)
    local first = setmetatable({}, host)
    local second = setmetatable({}, host)
    Mint.componentFields(host, first)
    Mint.componentFields(host, second)
    local signals = {}
    Mint.componentSignals(host, first, signals)
    assert(#signals == 1 and signals[1] == first.HpChanged)
    assert(first:Read() == 100 and second:Read() == 100)
    local ok, traceback = xpcall(function() first:Explode() end, debug.traceback)
    assert(not ok and string.find(traceback, "Inner.luau:", 1, true) and string.find(traceback, "component traceback probe", 1, true), traceback)

    first:Hit()
    assert(first:Read() == 99 and second:Read() == 100)
    assert(#first.HpChanged.calls == 1 and first.HpChanged.calls[1][1] == 99 and first.HpChanged.calls[1][2] == 100)
    assert(#second.HpChanged.calls == 0)
    local heartbeat
    local services = { get = function(name)
        assert(name == "RunService")
        return { Heartbeat = { Connect = function(_, callback) heartbeat = callback; return { Disconnect = function() end } end } }
    end }
    local scheduler = loadModule(fs.readFile("runtime/Scheduler.luau"), { ["Services"] = services })
    local schedule = { Heartbeat = { Hero = 1, Knight = 2, Pooled = 3 } }
    local heroSource = fs.readFile(root .. "/" .. mode .. "/Hero.luau")
    if process.env.R3_HOST_CONTROL == "1" then
        local count
        heroSource, count = string.gsub(heroSource, "__mint_Mint%.componentInit%(", "__mint_Mint.componentReady(")
        assert(count == 1, "host lifecycle mutation must apply once")
    end
    if process.env.R3_PHASE_CONTROL == "1" then
        local count
        heroSource, count = string.gsub(heroSource, "__mint_Mint%.componentPhases%(", "__mint_Mint.componentSignals(")
        assert(count == 1, "phase registration mutation must apply once")
    end
    if process.env.R3_SCHEDULER_CONTROL == "1" then
        local count
        heroSource, count = string.gsub(heroSource, "__mint_Mint%.componentJoin%(", "__mint_Mint.componentSignals(")
        assert(count >= 1, "scheduler-join mutation must apply")
    end
    local phaseCallback
    local originalRegisterPhase = Mint.registerPhase
    Mint.registerPhase = function(phase, name, callback)
        if phase == "PreStartup" and name == "Hero" then phaseCallback = callback end
        originalRegisterPhase(phase, name, callback)
    end
    local hero = loadModule(heroSource, {
        ["./Outer"] = outer,
        ["./Mint/Object"] = Object,
        ["./Mint/Mint"] = Mint,
        ["./Mint/Scheduler"] = scheduler, ["./Mint/MintSchedule"] = schedule,
    })
    assert(phaseCallback, "generated component phase registered")
    phaseCallback()
    Mint.registerPhase = originalRegisterPhase
    assert(table.concat(phaseTrace, ",") == "inner phase,outer phase,host phase")
    table.clear(phaseTrace)
    local unit = hero.new()
    assert(unit:HasTag("Vital"), "nested component tag is merged into host")
    assert(table.concat(unit.trace, ",") == "inner init,outer init,host init,inner ready,outer ready,host ready")
    assert(unit:Read() == 100)
    unit:Damage()
    assert(unit:Read() == 98 and #unit.HpChanged.calls == 1 and unit.HpChanged.calls[1][1] == 98)
    assert(heartbeat, "component scheduler connection")
    heartbeat(0.25)
    assert(table.concat(unit.trace, ",") == "inner init,outer init,host init,inner ready,outer ready,host ready,inner tick,outer tick,host tick")

    local trace, signal = unit.trace, unit.HpChanged
    unit:Destroy()
    assert(table.concat(trace, ",") == "inner init,outer init,host init,inner ready,outer ready,host ready,inner tick,outer tick,host tick,host destroy,outer destroy,inner destroy")
    assert(signal.destroyed, "component signals must be cleaned by Object.Destroy")
    local afterDestroy = table.concat(trace, ",")
    heartbeat(0.5)
    assert(table.concat(trace, ",") == afterDestroy, "destroy removes scheduler batch membership")
    local armor = loadModule(fs.readFile(root .. "/" .. mode .. "/Armor.luau"), {})
    local knightSource = fs.readFile(root .. "/" .. mode .. "/Knight.luau")
    if process.env.R3_INHERIT_CONTROL == "1" then
        local count
        knightSource, count = string.gsub(knightSource, "__mint_Mint%.componentDestroyAll%(", "__mint_Mint.componentDestroy(")
        assert(count == 1, "inherited destroy mutation must apply once")
    end
    local knight = loadModule(knightSource, {
        ["./Armor"] = armor,
        ["./Hero"] = hero, ["./Mint/Object"] = Object, ["./Mint/Mint"] = Mint,
    })
    local inherited = knight.new()
    assert(inherited:Special() == 103)
    assert(table.concat(inherited.trace, ",") == "inner init,outer init,armor init,host init,inner ready,outer ready,armor ready,host ready")
    heartbeat(0.5)
    assert(table.concat(inherited.trace, ",") == "inner init,outer init,armor init,host init,inner ready,outer ready,armor ready,host ready,inner tick,outer tick,host tick")
    local inheritedTrace, inheritedSignal = inherited.trace, inherited.HpChanged
    inherited:Destroy()
    assert(table.concat(inheritedTrace, ",") == "inner init,outer init,armor init,host init,inner ready,outer ready,armor ready,host ready,inner tick,outer tick,host tick,knight destroy,host destroy,armor destroy,outer destroy,inner destroy")
    assert(inheritedSignal.destroyed)
    local pooledClass = loadModule(fs.readFile(root .. "/" .. mode .. "/Pooled.luau"), {
        ["./Outer"] = outer, ["./Mint/Object"] = Object, ["./Mint/Mint"] = Mint, ["./Mint/Pool"] = Pool,
        ["./Mint/Scheduler"] = scheduler, ["./Mint/MintSchedule"] = schedule,
    })
    local pooled = pooledClass.new()
    assert(pooled:Read() == 100)
    local pooledSignal = pooled.HpChanged
    pooled:Hit(); pooled:Destroy()
    assert(pooledSignal.destroyed)
    local reused = pooledClass.new()
    assert(reused == pooled and reused:Read() == 100 and reused.HpChanged ~= pooledSignal)
    heartbeat(0.5)
    assert(table.concat(reused.trace, ",") == "inner init,outer init,inner ready,outer ready,inner tick,outer tick")
    reused:Destroy()

end
print("generated component descriptors passed in both modes")
