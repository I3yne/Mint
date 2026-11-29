---
translationOf: guide/replicated-fields.md
sourceHash: 5c42483392ebb08b
reviewed: false
---

# field ที่ replicate

## ปัญหา {#the-problem}

server รู้พลังชีวิตของศัตรู และ client ทุกเครื่องต้องแสดงค่านั้น ถ้าทำด้วยมือ นั่นคือ remote หนึ่งตัวต่อการเปลี่ยนแปลงแต่ละแบบ ตารางของอ็อบเจกต์ตาม id บน client แต่ละเครื่อง snapshot สำหรับผู้เล่นที่เข้ามาทีหลัง และโค้ดสำหรับลบสิ่งที่ถูกทำลาย

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

กำกับ class และ field ต้องมี `plugins = replication`

```mint check id=enemy project=rep plugins=replication
--!strict
@server
@replicated
className Slime

@replicated var Hp: number = 30
@replicated var Position: Vector3 = Vector3.zero
var Target: Player? = nil

func Damage(amount: number)
    Hp -= amount
    if Hp <= 0 then
        self:Destroy()
    end
end
```

บน server ไม่มีอะไรอื่นเปลี่ยน: `Slime.new()`, `slime:Damage(5)` client แต่ละเครื่องได้ **replica** ของ `Slime` ทุกตัว: เป็นอ็อบเจกต์ที่มี `Hp` และ `Position` ซึ่งถูกปรับให้เป็นปัจจุบันอยู่เสมอ ส่วน `Target` ไม่ได้ถูกกำกับ จึงอยู่บน server เท่านั้น

client อ่าน replica ผ่านชื่อของ class:

```mint check id=counter project=rep plugins=replication
--!strict
@client
className SlimeCounter

on Startup()
    Slime.onEach(function(slime)
        print("a slime with", slime.Hp, "hp")
        slime.HpChanged:Connect(function(new: number, old: number)
            print("hp", old, "->", new)
        end)
        slime.Destroyed:Connect(function()
            print("a slime is gone")
        end)
    end)
end

static func Alive(): number
    return Slime.count()
end
```

| บน client | ความหมาย |
|---|---|
| `Slime.onEach(fn)` | เรียก `fn` สำหรับ replica ทุกตัวที่มีอยู่ และทุกตัวที่จะปรากฏภายหลัง |
| `Slime.getAll()`, `Slime.count()`, `Slime.getById(id)` | สิ่งที่ client เห็นในขณะนั้น |
| `Slime.Added`, `Slime.Removed` | signal |
| `slime.Hp` | field แบบอ่านอย่างเดียว |
| `slime.HpChanged`, `slime.Destroyed` | signal ของ replica หนึ่งตัว |

บน client ไม่มี `Slime.new` และ replica ไม่มี method

## สถานะของ System {#state-of-a-system}

System ที่เป็น `@server` ก็ replicate field ของมันได้เช่นกัน มันมีเพียงตัวเดียว client จึงอ่าน field ได้โดยตรง:

```mint check id=match project=sys plugins=replication
--!strict
@server
@replicated
extends System
className Match

@replicated var Round: number = 0

func Next()
    Round += 1
end
```

```mint check id=matchhud project=sys plugins=replication
--!strict
@client
extends System
className MatchHud

on Startup()
    Match.onReady(function()
        print("round", Match.Round)
    end)
    Match.RoundChanged:Connect(function(new: number)
        print("round", new)
    end)
end
```

ก่อนที่ `onReady` จะถูก fire client มีค่าเริ่มต้น ไม่ใช่ค่าของ server

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

```luau generated=enemy
--!strict
local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Rep = require(game:GetService("ReplicatedStorage").MintShared.Mint.Replication); local Slime = {} :: any; Slime.__index = Slime; Slime.__mint = true; Slime.Destroy = __mint_Object.Destroy; Slime.HasTag = __mint_Object.HasTag; Slime.__repId = 733101947; Slime.__repName = "Slime"; __mint_Rep.describe(733101947, "Slime", { "Hp", "Position" }, 20); local __rmark = __mint_Rep.mark(Slime); Slime.__rregister = __mint_Rep.register; Slime.__runregister = __mint_Rep.unregister;







function Slime.Damage(self: SlimeInternal, amount: number)
    do local __rold1 = self.Hp; self.Hp -= amount; if self.Hp ~= __rold1 then __rmark(self, 0) end end
    if self.Hp <= 0 then
        self:Destroy()
    end
end

function Slime.Destroy(self: any)
    if rawget(self, "__destroyed") then return end
    if rawget(self, "__mintReplicated") then Slime.__runregister(self) end
    __mint_Object.Destroy(self)
end
-- [mint] generated
export type Slime = { Hp: number, Position: Vector3, Target: Player?, Destroy: (self: Slime) -> (), HasTag: (self: Slime, tag: string) -> boolean, Damage: (self: Slime, amount: number) -> () }
type SlimeInternal = Slime & {  }
function Slime.new(): Slime
    local self = (setmetatable({ Hp = 30, Position = Vector3.zero, Target = nil } :: any, Slime) :: any) :: SlimeInternal
    Slime.__rregister(self)
    return self
end
function Slime.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Slime or (type(mt) == "table" and mt.__parent == Slime)
end
function Slime.cast(obj: any): Slime?
    if Slime.is(obj) then return obj :: Slime end
    return nil
end
type SlimeClass = { new: () -> Slime, is: (obj: any) -> boolean, cast: (obj: any) -> Slime?, Destroy: (self: Slime) -> (), HasTag: (self: Slime, tag: string) -> boolean, Damage: (self: Slime, amount: number) -> () }
return Slime :: SlimeClass
```

การเขียนค่าลง field ที่ replicate แต่ละครั้ง กลายเป็นการเขียนค่าบวกกับเครื่องหมายว่า field เปลี่ยน เครื่องหมายถูกรวบรวมแล้วส่งพร้อมกัน `replicationRate` ครั้งต่อวินาที (ค่าเริ่มต้น 20) ดังนั้นการเขียน `Hp` สิบครั้งภายในช่วงเดียวจะส่งค่าเดียว

## สิ่งที่ต้องระวัง {#watch-for}

- **เขียนค่าผ่านตัวอ็อบเจกต์เอง** คอมไพเลอร์ทำเครื่องหมายการเขียนค่าที่มันมองเห็น: `Hp -= 1` หรือ `self.Hp = 1` ภายใน class การเขียนค่าจากไฟล์อื่น (`slime.Hp = 1`) เป็นข้อผิดพลาดของการ build ส่วนการเขียนผ่านชื่ออื่น (alias) ภายใน class จะไม่ถูกมองเห็น
- **ตารางถูกส่งทั้งตัว และการเปลี่ยนแปลงบางแบบต้องใช้ `replicate(field)`** คอมไพเลอร์ทำเครื่องหมายการเขียนค่าในที่เดิมที่มันมองเห็นภายใน class: `Loot[1] = item`, `Position.x = 4`, `table.insert(Loot, item)`, `table.remove(Loot)` ตารางเทียบค่ากันไม่ได้ จึงถูกส่งหลังการเขียนค่าแบบนี้ทุกครั้ง ส่วนการเปลี่ยนแปลงที่มันมองไม่เห็น เช่น ฟังก์ชันอื่นที่รับตารางไปแล้วแก้ไข ต้องเรียก `replicate(Loot)` หลังจากนั้น
- **ทุกอย่างที่ถูกกำกับจะไปถึง client ทุกเครื่อง** ไม่มีการกรองเป็นรายผู้เล่น อย่า replicate สิ่งที่ผู้เล่นต้องไม่รู้
- **มี field ที่ replicate ได้ไม่เกิน 32 ตัวต่อ class**
- **type ที่ใช้ได้** เหมือนกับของ remote ไม่รองรับ Instance
- **อย่าอ่าน replica ก่อนการเริ่มต้น** ให้เชื่อมต่อใน `on Startup` ตามตัวอย่างด้านบน
- **client เขียนค่าไม่ได้** ใน debug build การเขียนค่าลง replica จะเกิดข้อผิดพลาด ส่วนใน release build จะเปลี่ยนเฉพาะสำเนาของ client เครื่องนั้น server ไม่อ่านสถานะของ client เลย
- **`@replicated(rate = 5)`** ที่ class ทำให้ส่งด้วยอัตราที่ต่างจากของโปรเจกต์

ใน debug build จะมีการตรวจสอบ (audit) ทุกไม่กี่วินาที เพื่อหา field ที่ replicate ซึ่งมีค่าต่างจากที่ส่งไป และรายงานเป็น [`replication-desync`](../reference/lints#replication-desync) นั่นคือวิธีที่การลืมเรียก `replicate(...)` จะปรากฏให้เห็น

## ตรวจสอบแล้ว {#verified}

รูปแบบข้อมูลที่ส่ง การรวมเป็นชุด การเข้าร่วมทีหลัง และการทำลาย ถูกครอบคลุมด้วยการทดสอบแบบ headless ที่ใช้ server และ client จำลอง ใน Roblox Studio กับ client สองเครื่อง เจ้าของโปรเจกต์เคยรันการสร้าง การ update การทำลาย การเข้าร่วมทีหลัง อัตราสองแบบ และ System ที่มีสถานะที่ replicate ยังไม่ได้ตรวจสอบใน Studio: ผู้เล่นที่ออกแล้วเข้าใหม่ และ server ที่ kick ผู้เล่น ดู[โมเดลของ replication](../concepts/replication) และ[สถานะการตรวจสอบ](../project/verification#replication)
