--!strict
-- A replicated enemy: every field is server-authoritative and arrives on each
-- client as a read-only replica. `@replicated` is what makes the class exist on
-- the client at all; a client reaches instances through `Enemy.onEach`,
-- `Enemy.getAll` or `Enemy.getById(id)` rather than `new`.
--
-- Fields are in mask order: `hp` is bit 0, `state` bit 1, `position` bit 2,
-- `loot` bit 3. The order is the declaration order, and a client that receives
-- an update reads the mask against its own copy of this list, so reordering the
-- fields changes the wire format and rebuilds every client.
@server
@replicated
className Enemy
pooled 16

@replicated var hp: number = 100
@replicated var state: CombatState = CombatState.Idle
@replicated var position: Vector3 = Vector3.zero
@replicated var loot: { string } = {}

func _init()
    position = Vector3.new(0, 5, 0)
end

func Damage(amount: number)
    -- The comparison form: the marker is emitted only when the value actually
    -- changed, so writing the same hp twice costs one message in total.
    hp -= amount
    if hp <= 0 then
        state = CombatState.Defeated
    else
        state = CombatState.Fighting
    end
end

func Move(delta: Vector3)
    -- An in-place member write (`self.position = ...` is a plain assignment, so
    -- this is the ordinary form; the mutating form is documented in the design
    -- doc as `self.position.x = 1`, which cannot be value-compared).
    position = position + delta
end

func ResetHealth(value: number)
    -- Used when an object is created or recycled. A `enemy.hp = 100` at the call
    -- site is the aliased form and emits no marker; through `self` it does.
    self.hp = value
end

func Tick()
    -- The per-frame unit of work the Studio probe drives at 20 Hz over 1,000
    -- objects. It is a method rather than `enemy.hp -= 1` at the call site because
    -- the collector only instruments `self.<field>` writes: a write through a loop
    -- local (`local e = list[i]; e.hp -= 1`) is the aliased form, emits no marker,
    -- and would show up in the auditor as a desync of the probe's own making.
    self.hp -= 1
end

func AddLoot(item: string)
    -- `table.insert` on a replicated field is a mutating call, and the compiler
    -- marks the field itself. `replicate(loot)` below is therefore redundant; it
    -- stays as the example of the intrinsic for writes the compiler cannot see.
    table.insert(loot, item)
    replicate(loot)
end
