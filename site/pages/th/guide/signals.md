---
translationOf: guide/signals.md
sourceHash: c73663c431ddaaba
reviewed: false
---

# signal และ event

## ปัญหา {#the-problem}

การเชื่อมต่อกับ event ใน Luau หมายถึงต้องจำการเชื่อมต่อทุกอันไว้เพื่อจะตัดการเชื่อมต่อได้ ลืมไปอันเดียว อ็อบเจกต์ที่ควรหายไปแล้วก็จะยังตอบสนองอยู่

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

ประกาศ signal แล้วรับด้วย `on` Mint จะเชื่อมต่อเมื่ออ็อบเจกต์พร้อม และตัดการเชื่อมต่อเมื่ออ็อบเจกต์ถูกทำลาย

```mint check id=door
--!strict
@server
className Door
service Players

var Open: boolean = false
signal Toggled(open: boolean)

func Toggle()
    Open = not Open
    Toggled:Fire(Open)
end

on Toggled(open: boolean)
    print("the door is", if open then "open" else "closed")
end

on Players.PlayerRemoving(player: Player)
    print(player.Name, "left; closing")
    Open = false
end
```

สิ่งที่ตามหลัง `on` ได้มีสามชนิด:

| รูปแบบ | รับอะไร |
|---|---|
| `on Toggled(...)` | signal ของ class นี้ |
| `on Players.PlayerRemoving(...)` | event ของ service ของ Roblox ที่ระบุไว้ใน `service` |
| `on Heartbeat(dt)`, `on Startup()` | event ของเฟรม หรือช่วงเริ่มต้น ดู[lifecycle และลำดับการทำงาน](../concepts/lifecycle) |

เมื่อมองจากภายนอก signal คือ field ตัวหนึ่ง: `door.Toggled:Connect(function(open) ... end)` การเชื่อมต่อแบบนั้นคุณต้องจัดการเอง ให้มอบให้ `maid`

## field แบบ reactive {#reactive-fields}

field ที่ควรประกาศเมื่อค่าของมันเปลี่ยน:

```mint check id=meter
--!strict
className Meter

reactive var Level: number = 0

func Fill(amount: number)
    Level = math.min(Level + amount, 100)
end

on LevelChanged(new: number, old: number)
    print("level went from", old, "to", new)
end
```

`reactive var Level` สร้าง signal `LevelChanged(new, old)` ซึ่งถูก fire เมื่อโค้ด Mint กำหนดค่าที่ต่างจากเดิม

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

```luau generated=meter
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local __mint_Signal = require(script.Parent.Mint.Signal); local Meter = {} :: any; Meter.__index = Meter; Meter.__mint = true; Meter.Destroy = __mint_Object.Destroy; Meter.HasTag = __mint_Object.HasTag;



function Meter.Fill(self: MeterInternal, amount: number)
    do local __mint_old = self.Level; self.Level = math.min(self.Level + amount, 100); if self.Level ~= __mint_old then if rawget(self :: any, "__reactive_Level") then  else self.LevelChanged:Fire(self.Level, __mint_old) end end end
end

function Meter.__on_LevelChanged_0(self: MeterInternal, new: number, old: number)
    print("level went from", old, "to", new)
end
-- [mint] generated
export type Meter = { Level: number, Destroy: (self: Meter) -> (), HasTag: (self: Meter, tag: string) -> boolean, LevelChanged: __mint_Signal.Signal<number, number>, Fill: (self: Meter, amount: number) -> () }
type MeterInternal = Meter & { maid: __mint_Maid.Maid }
function Meter.new(): Meter
    local self = (setmetatable({ Level = 0, LevelChanged = __mint_Signal.new() } :: any, Meter) :: any) :: MeterInternal
    (self :: any).__signals = { self.LevelChanged :: any }
    self.maid = __mint_Maid.new() :: any
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((self.LevelChanged :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; (self :: any).__reactive_Level = true; local __ok, __error = pcall(Meter.__on_LevelChanged_0, self, ...); (self :: any).__reactive_Level = nil; if not __ok then error(__error, 0) end end)
    end)
    return self
end
function Meter.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Meter or (type(mt) == "table" and mt.__parent == Meter)
end
function Meter.cast(obj: any): Meter?
    if Meter.is(obj) then return obj :: Meter end
    return nil
end
type MeterClass = { new: () -> Meter, is: (obj: any) -> boolean, cast: (obj: any) -> Meter?, Destroy: (self: Meter) -> (), HasTag: (self: Meter, tag: string) -> boolean, Fill: (self: Meter, amount: number) -> () }
return Meter :: MeterClass
```

การกำหนดค่าใน `Fill` กลายเป็นการเขียนค่าแบบมีการตรวจ ซึ่ง fire signal เฉพาะเมื่อค่าต่างจากเดิม

## handler ของเฟรม {#frame-handlers}

```mint check id=mover
--!strict
className Mover

var Position: number = 0
var Speed: number = 4

on Heartbeat(dt: number)
    Position += Speed * dt
end
```

อ็อบเจกต์ `Mover` หนึ่งพันตัวไม่ได้สร้างการเชื่อมต่อหนึ่งพันอัน อ็อบเจกต์ทั้งหมดของ class หนึ่งใช้การเชื่อมต่อร่วมกันหนึ่งอันต่อ event และ scheduler เรียก handler ของอ็อบเจกต์ที่ยังมีชีวิตอยู่ทีละตัว ข้อผิดพลาดใน handler ของอ็อบเจกต์ตัวหนึ่งไม่ทำให้ตัวอื่นหยุด

## สิ่งที่ต้องระวัง {#watch-for}

- **`Changed` ถูก fire สำหรับโค้ด Mint เท่านั้น** สคริปต์ Luau ธรรมดาที่ตั้ง `meter.Level = 5` จะเปลี่ยนค่าไปเงียบ ๆ
- **handler ถูกเชื่อมต่อในช่วง ready** ซึ่งเกิดหลัง `new` คืนค่าเพียงชั่วครู่ signal ที่ถูก fire ภายใน `_init` จะไม่ถูกเห็นโดย handler `on` ของอ็อบเจกต์เอง
- **handler ที่เปลี่ยน field ของตัวเอง** อาจเรียกตัวเองซ้ำได้ ให้ป้องกันไว้
- **ข้อผิดพลาดใน handler ของ signal เอนจินเป็นผู้รายงาน** รายงานข้อผิดพลาดของ debug build ครอบคลุม handler ของเฟรมและช่วงเริ่มต้น ไม่ครอบคลุม handler ของ signal ดู[การ debug](./debugging)

## ตรวจสอบแล้ว {#verified}

ถูกครอบคลุมด้วยการทดสอบของชุดตรวจและการรัน scheduler ใน Lune ใน Roblox Studio เจ้าของโปรเจกต์เคยรันพฤติกรรมและ type ของไลบรารี signal ลำดับและต้นทุนของ scheduler และข้อผิดพลาดที่จงใจใส่ไว้ใน handler ของเฟรมในทั้งสองโหมดของการ build ดู[สถานะการตรวจสอบ](../project/verification#signals)
