--!strict
-- Spawns enemies on a timer and keeps a small roster. `Enemy` is pooled, so a
-- defeated enemy is recycled rather than collected; because replication treats a
-- recycled instance as a brand-new object (new id, new Create), nothing a client
-- held for the old one is ever updated again.
--
-- The roster and the accumulator are `static var`: `on Startup` and
-- `on Heartbeat` are *static* handlers, so they cannot touch instance fields
-- (MINT0313). A static roster is also the honest model here — there is one
-- spawner for the whole server, not one per instance.
@server
className EnemySpawner

static var roster: { Enemy } = {}
static var elapsed: number = 0

-- The Studio probe sets this attribute before it needs a deterministic count.
-- Read once at Startup: `on Heartbeat` cannot touch an instance to re-read it, and
-- a spawner that changed its mind halfway through a check would make every count
-- assertion in the probe racy.
static var enabled: boolean = true

on Startup()
    -- `script` is the generated class module, not the probe's Script, so the
    -- attribute is read from the DataModel. Guarded because the headless Lune
    -- harness mocks `game` with only the services the combat scenario needs, and
    -- a missing service must mean "spawn normally", not a crash.
    local probe = nil
    local ok, services = pcall(function()
        return game:GetService("ServerScriptService")
    end)
    if ok and services then
        probe = services:FindFirstChild("StudioProbe")
    end
    if probe ~= nil and probe:GetAttribute("DisableSpawner") == true then
        EnemySpawner.enabled = false
        return
    end
    -- One enemy is enough to demonstrate the API; the tick adds none, so a
    -- client that connects late receives whatever is live in one snapshot.
    EnemySpawner.Spawn()
end

static func Spawn(): Enemy
    local enemy = Enemy.new()
    roster[#roster + 1] = enemy
    return enemy
end

static func Worst(): Enemy?
    -- A replica has no methods, so anything a client needs must be a field.
    -- This returns a real server instance, for server-side callers only.
    local worst: Enemy? = nil
    for _, enemy in ipairs(roster) do
        if enemy.hp > 0 and (worst == nil or enemy.hp < worst.hp) then
            worst = enemy
        end
    end
    return worst
end

static func Count(): number
    return #roster
end

on Heartbeat(dt)
    if not EnemySpawner.enabled then
        return
    end
    elapsed += dt
    if elapsed < 2 then
        return
    end
    elapsed = 0
    -- Damage the roster; a defeated enemy is destroyed, which sends one Destroy
    -- op and removes the replica from every client.
    local index = 1
    while index <= #roster do
        local enemy = roster[index]
        enemy:Damage(35)
        enemy:AddLoot("shot")
        if enemy.hp <= 0 then
            table.remove(roster, index)
            enemy:Destroy()
        else
            index += 1
        end
    end
end
