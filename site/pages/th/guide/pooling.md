---
translationOf: guide/pooling.md
sourceHash: e45ace35495d9770
reviewed: false
---

# การใช้ pool

## ปัญหา {#the-problem}

เกมที่ยิงกระสุนหลายร้อยนัดต่อวินาที สร้างและทิ้งตารางหลายร้อยตัวต่อวินาที และ garbage collector เป็นผู้จ่ายต้นทุนนั้น

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

ส่วนหัวหนึ่งบรรทัด:

```mint check id=bullet
--!strict
className Bullet
pooled 64

var Speed: number = 0
var Distance: number = 0

func _init(speed: number)
    Speed = speed
end

on Heartbeat(dt: number)
    Distance += Speed * dt
    if Distance > 500 then
        self:Destroy()
    end
end
```

ไม่มีอะไรอื่นเปลี่ยน: ยังใช้ `Bullet.new(120)` และ `bullet:Destroy()` เหมือนเดิม เมื่อมี `pooled` การเรียก `Destroy` จะใส่อ็อบเจกต์ลงใน pool และ `new` ครั้งถัดไปจะหยิบออกมา ตั้งค่า field เป็นค่าเริ่มต้น แล้วรัน `_init` อีกครั้ง ตัวเลขคือจำนวนอ็อบเจกต์ที่จะสร้างไว้ล่วงหน้า ไม่ใช่ขีดจำกัด

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

```luau generated=bullet
--!strict
local __mint_Pool = require(script.Parent.Mint.Pool); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Schedule = require(script.Parent.Mint.MintSchedule); local __mint_Scheduler = require(script.Parent.Mint.Scheduler); __mint_Scheduler.configure(__mint_Schedule :: any); local Bullet = {} :: any; Bullet.__index = Bullet; Bullet.__mint = true; Bullet.Destroy = __mint_Object.Destroy; Bullet.HasTag = __mint_Object.HasTag;





function Bullet._init(self: BulletInternal, speed: number)
    self.Speed = speed
end

function Bullet.__on_Heartbeat_0(self: BulletInternal, dt: number)
    self.Distance += self.Speed * dt
    if self.Distance > 500 then
        self:Destroy()
    end
end

Bullet.__pool = __mint_Pool.new(64)
function Bullet.Destroy(self: any)
    if rawget(self, "__destroyed") then
        if Bullet.__debug then warn("double Destroy on pooled Bullet") end
        return
    end
    local __thread = rawget(self, "__mintReadyThread")
    if type(__thread) == "thread" and __thread ~= coroutine.running() and coroutine.status(__thread) == "suspended" then task.cancel(__thread) end
    __mint_Object.Destroy(self)
    if rawget(self, "__destroyed") then Bullet.__pool:Put(self) end
end
-- [mint] generated
export type Bullet = { Speed: number, Distance: number, Destroy: (self: Bullet) -> (), HasTag: (self: Bullet, tag: string) -> boolean, _init: (self: Bullet, speed: number) -> () }
type BulletInternal = Bullet & {  }
local __mint_batch_0 = __mint_Scheduler.register("Heartbeat", 0, Bullet, "__on_Heartbeat_0", false, "Bullet")
function Bullet.new(speed: number): Bullet
    local self = (setmetatable(Bullet.__pool:Take(), Bullet) :: any) :: BulletInternal
    self.Speed = 0
    self.Distance = 0
    local __mint_generation = rawget(self :: any, "__mintGeneration");
    self:_init(speed)
    if rawget(self :: any, "__mintGeneration") ~= __mint_generation or rawget(self :: any, "__destroyed") then return self end
    local __mint_ready_thread = task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        if rawget(self :: any, "__mintGeneration") ~= __mint_generation then return end
        __mint_Scheduler.add(__mint_batch_0, self)
    end)
    if rawget(self :: any, "__mintGeneration") == __mint_generation and not rawget(self :: any, "__destroyed") then rawset(self :: any, "__mintReadyThread", __mint_ready_thread) elseif coroutine.status(__mint_ready_thread) == "suspended" then task.cancel(__mint_ready_thread) end
    return self
end
function Bullet.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Bullet or (type(mt) == "table" and mt.__parent == Bullet)
end
function Bullet.cast(obj: any): Bullet?
    if Bullet.is(obj) then return obj :: Bullet end
    return nil
end
type BulletClass = { new: (speed: number) -> Bullet, is: (obj: any) -> boolean, cast: (obj: any) -> Bullet?, Destroy: (self: Bullet) -> (), HasTag: (self: Bullet, tag: string) -> boolean, _init: (self: Bullet, speed: number) -> () }
return Bullet :: BulletClass
```

## สิ่งที่ต้องระวัง {#watch-for}

**กฎข้อเดียว: หลัง `Destroy` อ็อบเจกต์นั้นไม่ใช่ของคุณแล้ว** ตารางตัวเดียวกันอาจกลายเป็นกระสุนอีกนัดหนึ่งไปแล้ว

```mint no-check reason="shows a mistake; the commented line is the bug"
local bullet = Bullet.new(120)
bullet:Destroy()
-- print(bullet.Distance)   -- wrong: this may be another bullet by now
```

วิธีที่มักทำให้ผิดกฎนี้:

- เก็บอ็อบเจกต์ไว้ในรายการหลังจากทำลายมันแล้ว
- callback (`task.delay` หรือการเชื่อมต่อ) ที่จับอ็อบเจกต์ไว้แล้วทำงานทีหลัง
- เจ้าของสองรายที่ต่างก็เรียก `Destroy` การเรียกครั้งที่สองกับอ็อบเจกต์ที่ยังอยู่ใน pool ไม่ทำอะไร แต่การเรียกครั้งที่สองที่เกิดหลังจาก pool แจกตารางนั้นออกไปอีกครั้ง จะทำลายอ็อบเจกต์ของคนอื่น

debug build มี lint ฝั่ง runtime หนึ่งตัวสำหรับเรื่องนี้: [`double-destroy-pooled`](../reference/lints#double-destroy-pooled) รายงานการเรียก `Destroy` กับอ็อบเจกต์ที่อยู่ใน pool แล้ว ไม่มีอะไรรายงานการอ่านอ็อบเจกต์จาก pool หลัง `Destroy`: lint [`use-after-destroy`](../reference/lints#use-after-destroy) ครอบคลุม class ที่**ไม่ได้**ใช้ pool ดังนั้นความผิดพลาดกับอ็อบเจกต์จาก pool อาจเกิดขึ้นเงียบ ๆ ได้ในทั้งสองโหมดของการ build

นอกจากนี้:

- **field ถูกรีเซ็ต แต่สถานะอื่นไม่ถูกรีเซ็ต** สิ่งที่คุณแนบไว้กับอ็อบเจกต์นอกเหนือจาก field ของมัน จะอยู่ต่อไปถึงชีวิตถัดไป
- **System ใช้ pool ไม่ได้** และ class ที่ผูกด้วย `@bind` ก็ใช้ไม่ได้เช่นกัน

## ตรวจสอบแล้ว {#verified}

ถูกครอบคลุมด้วยการทดสอบของชุดตรวจและการรันใน Lune วงจรของอ็อบเจกต์จาก pool และการนำกลับมาใช้ใหม่เคยรันใน Roblox Studio ในการทดลองรอบแรก ส่วนการเรียก `Destroy` ครั้งที่สองกับอ็อบเจกต์จาก pool เมื่อตั้ง lint เป็น `deny` เคยรันใน Studio ทั้งแบบ debug และ release ในการทดลองครั้งล่าสุด ดู[สถานะการตรวจสอบ](../project/verification#pooling)
