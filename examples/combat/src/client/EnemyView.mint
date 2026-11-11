--!strict
-- The client half of replication. On a client `Enemy` is not the class: it is
-- the generated facade, whose surface is the replica type — `onEach`, `getAll`,
-- `getById`, `count`, the `Added`/`Removed` signals, and on each replica the
-- replicated fields plus `<Field>Changed` and `Destroyed`.
--
-- There is no `Enemy.new()` here and no `Enemy.Damage`; both are server-only and
-- reading the schema for this file will not offer them. Fields are read-only: a
-- write raises in debug with a traceback to the caller, and is silently ignored
-- in release.
@client
className EnemyView

private var seen: { number } = {}
private var connections: { any } = {}

on Startup()
    -- `onEach` is the recommended API: it calls back for every replica that
    -- already exists *and* for every one that arrives later, so it does not
    -- matter whether this handler ran before or after the snapshot. `Added`
    -- alone would miss everything already present, and by design the whole
    -- snapshot is applied before any of those signals fire.
    local connection = Enemy.onEach(function(enemy)
        seen[#seen + 1] = enemy.Id
        print(string.format("enemy %d has %d hp", enemy.Id, enemy.hp))
        -- Per-field change signals carry (new, old).
        connections[#connections + 1] = enemy.HpChanged:Connect(function(new, old)
            print(string.format("enemy %d: %d -> %d", enemy.Id, old, new))
        end)
        -- `Destroyed` fires once, after the Destroy op has been applied.
        connections[#connections + 1] = enemy.Destroyed:Connect(function()
            print(string.format("enemy %d is gone", enemy.Id))
        end)
    end)
    connections[#connections + 1] = connection
    connections[#connections + 1] = Enemy.Added:Connect(function(enemy)
        print(string.format("enemy %d arrived", enemy.Id))
    end)
end

func Count(): number
    -- `count()` and `getAll()` describe the client's own view; they are how a
    -- HUD answers "how many are alive" without keeping its own registry.
    return Enemy.count()
end

func Ids(): { number }
    -- `getAll()` is a snapshot array, so iterating it cannot observe a
    -- half-applied batch: the runtime fires `Added` only after a whole message
    -- has been applied.
    local ids: { number } = {}
    for _, enemy in ipairs(Enemy.getAll()) do
        ids[#ids + 1] = enemy.Id
    end
    return ids
end

func Find(id: number): Enemy?
    return Enemy.getById(id)
end

func _destroy()
    -- The lifecycle hook, not `on Destroy`: `on <Event>` connects a signal named
    -- in `data/events.json`, and destruction is a hook the generated object
    -- calls, not a service event.
    for _, connection in ipairs(connections) do
        connection:Disconnect()
    end
    table.clear(connections)
end
