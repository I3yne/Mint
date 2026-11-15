--!strict
-- The client half of replication. On a client `Enemy` is not the class: it is
-- the generated facade, whose surface is the replica type — `onEach`, `getAll`,
-- `getById`, `count`, the `Added`/`Removed` signals, and on each replica the
-- replicated fields plus `<Field>Changed` and `Destroyed`.
--
-- There is no `Enemy.new()` here and no `Enemy.Damage`; both are server-only and
-- the analyzer will not offer them. Fields are read-only in debug: a write raises
-- with a traceback to the caller. In release a client replica is a plain table, so
-- a write there changes only this client's copy and is never sent back; the server
-- never reads client state (docs/REPLICATION_R2.md).
--
-- `on Startup()` is a *static* handler, so it cannot touch instance fields
-- (MINT0313). Everything it needs lives in locals it owns; the instance methods
-- below are for a caller that already has an `EnemyView`.
@client
className EnemyView

on Startup()
    -- This handler prints nothing. Per-replica output was 61,001 lines in a
    -- 1000-object run and buried the RESULT lines; the probe counts what it needs
    -- instead (StudioProbe.client.luau, budgeted by studio/shared/ProbeLog.luau).
    -- It still touches the replica facade at load, which is the access that
    -- scripts/check-replica-facade.sh control B mutates. Keep it: a Startup that
    -- reads `Enemy` before Replication.start is the Session A failure, and removing
    -- the access would silently retire the control.
    Enemy.onEach(function(enemy)
        -- Connected for every replica from its first moment. Nothing is printed.
        enemy.Destroyed:Connect(function()
        end)
    end)
    Enemy.Added:Connect(function(_enemy)
    end)
    Enemy.Removed:Connect(function(_enemy)
    end)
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
