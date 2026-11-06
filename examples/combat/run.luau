-- Headless Lune smoke test. Roblox services and globals are deliberately mocked.
local fs = require("@lune/fs")
local task = require("@lune/task")
local Enum = { UserInputState = { Begin = "Begin", End = "End", Cancel = "Cancel" }, ContextActionResult = { Pass = "Pass" }, KeyCode = { F = "F", ButtonX = "ButtonX" }, UserInputType = { MouseButton1 = "Mouse1" } }
local heartbeat
local runService = { IsClient = function() return false end, Heartbeat = { Connect = function(_, fn) heartbeat = fn; return { Disconnect = function() end } end } }
local callbacks = {}
local context = { BindAction = function(_, name, fn) callbacks[name] = fn end, UnbindAction = function(_, name) callbacks[name] = nil end }
local game = { GetService = function(_, name)
    if name == "RunService" then return runService elseif name == "ContextActionService" then return context else error("unexpected service " .. name) end
end }
local locations = {
    Combatant = "out/shared/shared/Combatant.luau", CombatState = "out/shared/shared/CombatState.luau", DamageRecord = "out/shared/shared/DamageRecord.luau",
    CombatService = "out/server/server/CombatService.luau", CombatInput = "out/client/client/CombatInput.luau", Input = "out/client/Mint/Input.luau"
}
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local file = locations[name] or "out/shared/Mint/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(file), "@" .. name))
    setfenv(chunk, setmetatable({ task = task, Enum = Enum, game = game, script = { GetAttribute = function() return false end }, require = function(dependency)
        local target = string.match(dependency, "Mint/(.+)$") or string.match(dependency, "^%./(.+)$") or string.match(dependency, "/([^/]+)$")
        assert(target, dependency); return load(target)
    end }, { __index = getfenv() }))
    local value = chunk(); loaded[name] = value; return value
end
local Services = load("Services")
Services.set("RunService", runService); Services.set("ContextActionService", context)
local Mint, Combatant, State, DamageRecord = load("Mint"), load("Combatant"), load("CombatState"), load("DamageRecord")
load("CombatService")
Mint.runPhases(2)
local fighter = Combatant.new()
local events = 0
fighter.Hit:Connect(function(amount) events += amount end)
fighter:ApplyDamage(DamageRecord.new())
fighter:Enrage()
task.wait()
assert(fighter.Health == 90 and fighter.State == State.Fighting and fighter:Describe() == "fighting" and events == 10)
assert(#Mint.getTagged("Combatant") == 1 and #Mint.getTagged("Enraged") == 1)
assert(heartbeat); heartbeat(0.5); assert(fighter.Elapsed == 0.5)
-- Studio's release build is where a scheduled update silently stopped ticking
-- (S24). Drive real Heartbeat frames through the actual Scheduler in this build's
-- mode, exactly like the engine would, and require Elapsed to advance.
do
    local before = fighter.Elapsed
    for _ = 1, 10 do heartbeat(1 / 60) end
    assert(fighter.Elapsed > before, "Elapsed did not advance over simulated Heartbeat frames")
    -- A second, independently created instance must also tick (release batches
    -- run every member of the class, not just the first).
    local second = Combatant.new()
    local frames = 0
    heartbeat(0.25)
    assert(second.Elapsed > 0 and fighter.Elapsed > 0.5, "both live instances tick")
    second:Destroy()
    heartbeat(0.25)
    assert(not second.Elapsed, "a destroyed pooled instance leaves the batch")
    frames += 1
    assert(frames == 1)
end
local input = load("Input")
local controller = load("CombatInput").new(); task.wait(); controller:Configure()
callbacks.__mint_input_Attack("__mint_input_Attack", "Begin", {}); task.wait(); assert(controller.Attacks == 1)
controller:Destroy(); input.clear()
fighter:Destroy()
assert(#Mint.getTagged("Combatant") == 0 and #Mint.getTagged("Enraged") == 0)
local reused = Combatant.new()
assert(rawequal(fighter, reused) and reused.Health == 100 and reused.State == State.Idle and reused.Elapsed == 0)
-- The reused pooled instance must rejoin the scheduler batch in both modes.
heartbeat(0.25)
assert(reused.Elapsed > 0, "reused pooled instance ticks: " .. tostring(reused.Elapsed))
reused:Destroy()
print("combat example passed")
