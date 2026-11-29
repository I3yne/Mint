---
translationOf: examples/combat.md
sourceHash: 440f3f24e32ea74a
reviewed: false
---

# combat

ภาษาเกือบทั้งหมดในโปรเจกต์เล็ก ๆ หนึ่งตัว: enum และ struct, class ที่ใช้ pool และมี tag, field แบบ reactive, signal, handler ของเฟรม, `match`, plugin input และ class ที่ replicate พร้อมฝั่ง client ของมัน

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

## class ที่ใช้ pool และมี tag {#a-pooled-tagged-class}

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

ทีละบรรทัด: `pooled 8` สร้างอ็อบเจกต์แปดตัวไว้ล่วงหน้า และนำตัวที่ถูกทำลายกลับมาใช้ใหม่ `tags Combatant` ให้อ็อบเจกต์ทุกตัวมี tag นั้น `dynamic tags` อนุญาตให้ใช้ `AddTag` และ `tracked tags` เก็บเซตที่ `Mint.getTagged` คืนได้ `reactive var Health` สร้าง `HealthChanged` ส่วน `match State` ต้องครอบคลุมสมาชิกทุกตัวของ `CombatState`

## อินพุต {#input}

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

## class ที่ replicate {#a-replicated-class}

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

คอมเมนต์ในไฟล์อธิบายชนิดของการเขียนค่า: การกำหนดค่าที่มีการเทียบ การเขียนผ่าน `self` และถัดลงไปคือ `replicate(loot)` หลัง `table.insert` ในคอมไพเลอร์ปัจจุบัน `table.insert` บน field ที่ replicate ถูกทำเครื่องหมายให้เองอยู่แล้ว ดังนั้น `replicate(loot)` ตรงนั้นจึงเป็นเครื่องหมายซ้ำ และไม่มีผลเสีย การเรียกนี้จำเป็นสำหรับการเปลี่ยนแปลงที่คอมไพเลอร์มองไม่เห็น

## ฝั่ง client {#the-client-side}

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

## สิ่งที่การ build เขียนออกมา {#what-the-build-writes}

บรรทัดแรก ๆ ของ `Combatant` ที่สร้างขึ้น:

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

## วิธีรัน {#run-it}

```sh
mint build examples/combat
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
```

แบบ headless โดยใช้ตัวจำลองแทนเอนจิน:

```sh
mint build examples/combat --target lune
cd examples/combat && lune run run.luau
```

สิ่งนี้ทดสอบคอมไพเลอร์กับ runtime ร่วมกัน แต่ไม่ได้บอกอะไรเกี่ยวกับฟิสิกส์ อุปกรณ์อินพุตจริง หรือเครือข่ายจริง

## ตรวจสอบแล้ว {#verified}

แบบ headless: ชุดตรวจ ใน Roblox Studio เจ้าของโปรเจกต์เคยรันตัวอย่างนี้ทั้ง debug และ release ในการทดลองรอบแรก (การเริ่มต้นทั้งสองฝั่ง วงจรของอ็อบเจกต์จาก pool, signal, scheduler, tag แบบ tracked และอินพุต) `Enemy` ที่ replicate ของตัวอย่างนี้เป็นหัวข้อของการทดลองครั้งต่อมาที่ใช้ client สองเครื่อง บันทึกของการทดลองครั้งนั้นมีน้อย: การรันครั้งแรกที่ไม่มีอะไรผ่าน ข้อบกพร่องสี่จุดที่ได้แก้ และรายงานของเจ้าของโปรเจกต์ว่าหลังจากนั้นมีหนึ่งรายการที่ผ่าน ความสามารถด้าน replication จึงถูกตรวจสอบด้วยตัวอย่าง [arena](./arena) แทน ดู[สถานะการตรวจสอบ](../project/verification)
