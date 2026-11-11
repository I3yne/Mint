--!strict
-- The client half of replication. On a client `Enemy` is not the class: it is
-- the generated facade, whose surface is the replica type — `onEach`, `getAll`,
-- `getById`, `count`, the `Added`/`Removed` signals, and on each replica the
-- replicated fields plus `<Field>Changed` and `Destroyed`.
--
-- There is no `Enemy.new()` here and no `Enemy.Damage`; both are server-only and
-- the analyzer will not offer them. Fields are read-only: a write raises in
-- debug with a traceback to the caller, and is silently ignored in release.
--
-- `on Startup()` is a *static* handler, so it cannot touch instance fields
-- (MINT0313). Everything it needs lives in locals it owns; the instance methods
-- below are for a caller that already has an `EnemyView`.
@client
className EnemyView

on Startup()
    -- `onEach` is the recommended API: it calls back for every replica that
    -- already exists *and* for every one that arrives later, so it does not
    -- matter whether this handler ran before or after the snapshot. `Added`
    -- alone would miss everything already present, and by design the whole
    -- snapshot is applied before any of those signals fire.
    Enemy.onEach(function(enemy)
        print(string.format("enemy %d has %d hp", enemy.Id, enemy.hp))
        -- Per-field change signals carry (new, old).
        enemy.HpChanged:Connect(function(new, old)
            print(string.format("enemy %d: %d -> %d", enemy.Id, old, new))
        end)
        -- `Destroyed` fires once, after the Destroy op has been applied.
        enemy.Destroyed:Connect(function()
            print(string.format("enemy %d is gone", enemy.Id))
        end)
    end)
    -- `Added` is the arrival-only signal. `onEach` already covered the objects
    -- that existed at join, so this is deliberately a second, narrower view: it
    -- prints arrivals and nothing else.
    Enemy.Added:Connect(function(enemy)
        print(string.format("enemy %d arrived", enemy.Id))
    end)
    -- `Removed` mirrors `Destroyed` at class granularity. Both exist because one
    -- is per replica (you have to hold the object) and one is per class.
    Enemy.Removed:Connect(function(enemy)
        print(string.format("enemy %d left", enemy.Id))
    end)
    print(string.format("watching %d enemies", Enemy.count()))
end

-- `count()` and `getAll()` describe the client's own view; they are how a HUD
-- answers "how many are alive" without keeping its own registry.
static func Count(): number
    return Enemy.count()
end

-- `getAll()` is a snapshot array, so iterating it cannot observe a half-applied
-- batch: the runtime fires `Added` only after a whole message has been applied.
static func Ids(): { number }
    local ids: { number } = {}
    for _, enemy in ipairs(Enemy.getAll()) do
        ids[#ids + 1] = enemy.Id
    end
    return ids
end

-- A replica has no methods, so anything a client needs must be a field or a
-- facade call. `Find` is the latter: replicas are looked up by id.
static func Find(id: number): Enemy?
    return Enemy.getById(id)
end
