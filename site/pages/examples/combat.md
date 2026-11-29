# combat

Most of the language in one small project: an enum and a struct, a pooled class with tags, a reactive field, a signal, a frame handler, `match`, the input plugin, and a replicated class with its client side.

```text
examples/combat/src/
  shared/Combatant.mint      pooled, tagged, reactive
  shared/CombatState.mint    enum
  shared/DamageRecord.mint   struct
  server/Enemy.mint          @replicated
  server/CombatService.mint  the server's start-up
  server/EnemySpawner.mint   creates the enemies
  server/StudioProbe.mint    used by the Studio sessions
  client/CombatInput.mint    input
  client/EnemyView.mint      reads replicas
```

## A pooled, tagged class

```mint file=examples/combat/src/shared/Combatant.mint
--!strict
className Combatant
pooled 8
tags Combatant
dynamic tags
tracked tags Combatant, Enraged
reactive var Health: number = 100
var State: CombatState = CombatState.Idle
var Elapsed: number = 0
signal Hit(amount: number)

func ApplyDamage(record: DamageRecord)
    Health -= record.amount
    if Health <= 0 then
        State = CombatState.Defeated
    else
        State = record.state
    end
    Hit:Fire(record.amount)
end

func Enrage()
    AddTag("Enraged")
end

func Describe(): string
    local description: string = "unknown"
    match State
    case CombatState.Idle
        description = "waiting"
    case CombatState.Fighting
        description = "fighting"
    case CombatState.Defeated
        description = "defeated"
    end
    return description
end

on Heartbeat(dt)
    Elapsed += dt
end
```

Line by line: `pooled 8` creates eight objects ahead and reuses destroyed ones. `tags Combatant` gives every object that tag; `dynamic tags` allows `AddTag`; `tracked tags` keeps sets that `Mint.getTagged` can return. `reactive var Health` generates `HealthChanged`. `match State` must cover every member of `CombatState`.

## Input

```mint file=examples/combat/src/client/CombatInput.mint
--!strict
@client
className CombatInput
var Attacks: number = 0

on Input.Attack(pressed: boolean)
    if pressed then
        Attacks += 1
    end
end

func Configure()
    local bindings: {EnumItem} = { Enum.KeyCode.F, Enum.UserInputType.MouseButton1, Enum.KeyCode.ButtonX }
    Input.bind("Attack", bindings, true)
end
```

## A replicated class

```mint file=examples/combat/src/server/Enemy.mint lines=11-34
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
```

The file's own comments explain the kinds of write: a compared assignment, a write through `self`, and further down `replicate(loot)` after `table.insert`. In the current compiler `table.insert` on a replicated field is marked by itself, so that `replicate(loot)` is a second mark and harmless; the call is needed for changes the compiler cannot see.

## The client side

```mint file=examples/combat/src/client/EnemyView.mint lines=16-36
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
```

## What the build writes

The first lines of the generated `Combatant`:

```luau generated-file=examples/combat:shared/shared/Combatant.luau lines=1-24
--!strict
local __mint_Pool = require(script.Parent.Parent.Mint.Pool); local CombatState = require(script.Parent.CombatState); type CombatState = CombatState.CombatState; local DamageRecord = require(script.Parent.DamageRecord); type DamageRecord = DamageRecord.DamageRecord; local __mint_Object = require(script.Parent.Parent.Mint.Object); local __mint_Signal = require(script.Parent.Parent.Mint.Signal); local __mint_Schedule = require(script.Parent.Parent.Mint.MintSchedule); local __mint_Scheduler = require(script.Parent.Parent.Mint.Scheduler); __mint_Scheduler.configure(__mint_Schedule :: any); local __mint_Mint = require(script.Parent.Parent.Mint.Mint); local Combatant = {} :: any; Combatant.__index = Combatant; Combatant.__mint = true; Combatant.Destroy = __mint_Object.Destroy; Combatant.HasTag = __mint_Object.HasTag; Combatant.AddTag = __mint_Object.AddTag; Combatant.RemoveTag = __mint_Object.RemoveTag; Combatant.__tags = {}; Combatant.__tags["Combatant"] = true; Combatant.__trackedTags = {}; Combatant.__trackedTags["Combatant"] = true; Combatant.__trackedTags["Enraged"] = true;





local function __def_State(): CombatState return CombatState.Idle end



function Combatant.ApplyDamage(self: CombatantInternal, record: DamageRecord)
    do local __mint_old = self.Health; self.Health -= record.amount; if self.Health ~= __mint_old then if rawget(self :: any, "__reactive_Health") then  else self.HealthChanged:Fire(self.Health, __mint_old) end end end
    if self.Health <= 0 then
        self.State = CombatState.Defeated
    else
        self.State = record.state
    end
    self.Hit:Fire(record.amount)
end

function Combatant.Enrage(self: CombatantInternal)
    self:AddTag("Enraged")
end
```

## Run it

```sh
mint build examples/combat
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
```

Headless, with mocks instead of the engine:

```sh
mint build examples/combat --target lune
cd examples/combat && lune run run.luau
```

That tests the compiler and the runtime together. It says nothing about physics, real input devices or real networking.

## Verified

Headless: the gate. In Roblox Studio the owner ran this example in debug and release in the first round of sessions (start-up on both sides, the pooled life cycle, signals, the scheduler, tracked tags, input). Its replicated `Enemy` was the subject of a later session with two clients; the record of that session is thin: a first run in which nothing passed, four bugs fixed, and the owner's report that one item passed afterwards. The replication features were then verified with the [arena](./arena) instead. See the [verification status](../project/verification).
