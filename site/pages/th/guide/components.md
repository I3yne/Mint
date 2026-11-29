---
translationOf: guide/components.md
sourceHash: 53ff8cb51d36daca
reviewed: false
---

# Component และการประกอบ

## ปัญหา {#the-problem}

พลังชีวิตเป็นของผู้เล่น ศัตรู และถังไม้ การสืบทอดจะบังคับให้สิ่งที่ไม่มีอะไรเหมือนกันเลยต้องมี class แม่ร่วมกัน ส่วนการคัดลอกโค้ดสามรอบนั้นแย่ยิ่งกว่า

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

เขียนส่วนที่ใช้ร่วมกันครั้งเดียวเป็น component แล้ว `use` มัน

```mint check id=health project=compose
--!strict
extends Component
className Health

requires var hp: number
signal Died()

func TakeDamage(amount: number)
    hp -= amount
    if hp <= 0 then
        Died:Fire()
    end
end

func IsAlive(): boolean
    return hp > 0
end
```

```mint check id=barrel project=compose
--!strict
className Barrel
use Health

var hp: number = 20

func _ready()
    Died:Connect(function()
        print("the barrel breaks")
    end)
end
```

ตอนนี้ `Barrel` มี `TakeDamage`, `IsAlive` และ signal `Died` เหมือนกับว่าเขียนไว้ใน `Barrel.mint` เอง `requires var hp: number` บอกว่า component ต้องการอะไรจาก host ถ้า host ไม่มีสิ่งนั้นจะคอมไพล์ไม่ผ่าน

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

component ถูกคอมไพล์ *เข้าไปใน* host แต่ละตัว ขณะเกมทำงานไม่มีอ็อบเจกต์ของ component และไม่มีการเรียกแบบส่งต่อ:

```luau generated=barrel
--!strict
local __mint_component_0 = require(script.Parent.Health); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Mint = require(script.Parent.Mint.Mint); local Barrel = {} :: any; Barrel.__index = Barrel; Barrel.__mint = true; Barrel.Destroy = __mint_Object.Destroy; Barrel.HasTag = __mint_Object.HasTag;




function Barrel._ready(self: BarrelInternal)
    self.Died:Connect(function()
        print("the barrel breaks")
    end)
end
-- [mint] generated
export type Barrel = __mint_component_0.Health & { hp: number, Destroy: (self: Barrel) -> (), HasTag: (self: Barrel, tag: string) -> boolean, _ready: (self: Barrel) -> () }
type BarrelInternal = Barrel & {  }
__mint_Mint.use(Barrel, __mint_component_0)
local __mint_host_destroy: any = nil
Barrel._destroy = function(self: any)
    local root = not rawget(self, "__mintCompositionDestroy")
    if root then rawset(self, "__mintCompositionDestroy", true) end
    if __mint_host_destroy then __mint_host_destroy(self) end
    local parent = rawget(Barrel, "__parent")
    local parent_destroy = if parent then rawget(parent, "_destroy") else nil
    if parent_destroy and not rawget(self, "__parentDestroyCalled") then parent_destroy(self); rawset(self, "__parentDestroyCalled", true) end
    if root then __mint_Mint.componentDestroyAll(Barrel, self); rawset(self, "__mintCompositionDestroy", nil) end
end
if Barrel.__methods then Barrel.__methods._destroy = Barrel._destroy end
function Barrel.new(): Barrel
    local self = (setmetatable({ hp = 20 } :: any, Barrel) :: any) :: BarrelInternal
    __mint_Mint.componentFields(Barrel, self)
    local __mint_signals = {  }
    __mint_Mint.componentSignals(Barrel, self, __mint_signals);
    (self :: any).__signals = __mint_signals;
    __mint_Mint.componentInit(Barrel, self)
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        __mint_Mint.componentReady(Barrel, self)
        self:_ready()
    end)
    return self
end
function Barrel.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Barrel or (type(mt) == "table" and mt.__parent == Barrel)
end
function Barrel.cast(obj: any): Barrel?
    if Barrel.is(obj) then return obj :: Barrel end
    return nil
end
type BarrelClass = { new: () -> Barrel, is: (obj: any) -> boolean, cast: (obj: any) -> Barrel?, Destroy: (self: Barrel) -> (), HasTag: (self: Barrel, tag: string) -> boolean, _ready: (self: Barrel) -> () }
return Barrel :: BarrelClass
```

## การเป็นเจ้าของอ็อบเจกต์อื่น {#owning-another-object}

เมื่อส่วนนั้นควรเป็นอ็อบเจกต์แยกต่างหาก ให้เป็นเจ้าของมัน:

```mint check id=inventory project=owned
--!strict
className Inventory

var Items: { string } = {}

func Add(item: string)
    table.insert(Items, item)
end

func Count(): number
    return #Items
end
```

```mint check id=hero project=owned
--!strict
className Hero
has inventory := Inventory.new() delegates Add, Count
```

`Hero` แต่ละตัวสร้าง `Inventory` ของตัวเอง และทำลายมันไปพร้อมกับตัวเอง `delegates` เพิ่ม `Hero:Add` และ `Hero:Count` ซึ่งส่งต่อการเรียก

## สัญญา (contract) {#contracts}

interface บอกว่า class ทำอะไรได้ โดยไม่บอกว่าทำอย่างไร:

```mint check id=iface project=contract name=Damageable
interface Damageable
func TakeDamage(amount: number)
end
```

```mint check id=crate project=contract
--!strict
className Crate
implements Damageable

var Planks: number = 4

func TakeDamage(amount: number)
    Planks -= amount
end
```

```mint check id=explosion project=contract
--!strict
className Blast

func Hit(target: any)
    if target is Damageable then
        target:TakeDamage(10)
    end
end
```

## อ็อบเจกต์สำหรับ Instance ที่มี tag {#objects-for-tagged-instances}

อีกสิ่งหนึ่งที่ชื่อคล้ายกัน: plugin `component` สร้างอ็อบเจกต์ของ Mint ให้ Instance ของ Roblox ทุกตัวที่มี tag ของ CollectionService

```mint check id=spinner plugins=component
--!strict
@client
@component("Spinner")
className Spinner

var Model: Instance = nil :: any

func _init(instance: Instance)
    Model = instance
end

on RenderStepped(dt: number)
    local part = Model :: BasePart
    part.CFrame *= CFrame.Angles(0, dt, 0)
end
```

ติด tag `Spinner` ให้ part ใน Studio แล้วมันจะหมุน เอา tag ออกแล้วอ็อบเจกต์จะถูกทำลาย `ComponentService.get(Spinner, part)` คืนอ็อบเจกต์ของ Instance นั้น

## สิ่งที่ต้องระวัง {#watch-for}

- **component หรืออ็อบเจกต์ที่เป็นเจ้าของ?** component ใช้ field ร่วมกับ host และไม่มีต้นทุนขณะเกมทำงาน แต่เปลี่ยนเป็นรายอ็อบเจกต์ไม่ได้ ส่วนอ็อบเจกต์ที่เป็นเจ้าของเป็นอิสระ และมีต้นทุนเป็นตารางหนึ่งตัวกับการเรียกแบบส่งต่อหนึ่งครั้ง
- **ลำดับ** `_init` และ `_ready` ของ component ทำงานก่อนของ host ส่วนการทำลายเริ่มที่ host ก่อน
- **สิ่งที่ใช้ใน component ไม่ได้:** สมาชิกแบบ static, field ที่เป็น `@ready`, tag แบบ dynamic หรือ tracked และ field ที่ replicate ให้ใส่ไว้ที่ host
- **component สองตัวที่มีสมาชิก public ชื่อเดียวกัน** คอมไพล์ไม่ผ่าน เช่นเดียวกับ component ที่มีสมาชิกชื่อชนกับของ host
- **`@component` ไม่เกี่ยวกับ `extends Component`** อย่างแรกผูกกับ Instance ที่มี tag ขณะเกมทำงาน อย่างหลังคือการประกอบตอนคอมไพล์

## ตรวจสอบแล้ว {#verified}

การประกอบ การเป็นเจ้าของ และ interface ถูกครอบคลุมด้วยการทดสอบของชุดตรวจและการรันใน Lune ใน Roblox Studio เจ้าของโปรเจกต์เคยรันโค้ดทดสอบที่สร้าง host ที่มี component อ็อบเจกต์ที่เป็นเจ้าของพร้อม method ที่ส่งต่อ และการทดสอบ interface รวมถึงบรรทัดของ traceback จากภายใน component ส่วน plugin `component` กับ Instance ที่มี tag เคยรันใน Studio ในการทดลองรอบแรก ดู[สถานะการตรวจสอบ](../project/verification#components)
