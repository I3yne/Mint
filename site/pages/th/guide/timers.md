---
translationOf: guide/timers.md
sourceHash: 639706a383245407
reviewed: false
---

# Timer, tween และ spring

ตัวช่วยขนาดเล็กสามตัวที่ Mint import ให้เมื่อคุณเรียกชื่อ ทั้งหมดเป็นโมดูลธรรมดา [Runtime API](../reference/runtime/) มีรายการของทุกอย่างในนั้น

## Timer {#timers}

**ปัญหา** `task.delay` ไม่สามารถถูกยกเลิกโดยอ็อบเจกต์ที่เริ่มมันได้ ตัวจับเวลาของอ็อบเจกต์ที่ถูกทำลายแล้วจึงยังทำงาน

```mint check id=bomb
--!strict
className Bomb

var Armed: boolean = true

func _init(fuse: number)
    local timer = Timer.after(fuse, function()
        Explode()
    end)
    maid:Add(function()
        timer:Cancel()
    end)
end

func Explode()
    if Armed then
        print("boom")
    end
end
```

`Timer.after(seconds, fn)` ทำงานหนึ่งครั้ง ส่วน `Timer.every(seconds, fn)` ทำงานซ้ำ ทั้งสองคืน handle ที่มี `Cancel()` การมอบการยกเลิกให้ `maid` จะผูกตัวจับเวลาเข้ากับอายุของอ็อบเจกต์

ตัวจับเวลาทั้งหมดใช้การเชื่อมต่อ Heartbeat ร่วมกันหนึ่งอัน ตัวจับเวลาไม่ทำงานก่อนเวลา: มันทำงานในเฟรมแรกที่ถึงเวลาหรือเลยเวลาแล้ว ตัวจับเวลาแบบซ้ำทำงานไม่เกินหนึ่งครั้งต่อเฟรม

## tween {#tweens}

```mint check id=fader
--!strict
@client
className Fader

func FadeOut(frame: Frame)
    TweenHelper.play(frame, TweenInfo.new(0.3), { BackgroundTransparency = 1 }, maid)
end
```

`TweenHelper.play(instance, info, goals, maid?)` สร้าง tween เล่น แล้วคืน tween นั้นกลับมา เมื่อส่ง `maid` ไปด้วย tween จะถูกยกเลิกเมื่ออ็อบเจกต์ถูกทำลาย

## spring {#springs}

```mint check id=follower
--!strict
@client
className Follower

var Offset: Spring.Spring<number> = Spring.new(0, 120, 14)

func MoveTo(target: number)
    Offset.Target = target
end

on RenderStepped(dt: number)
    local position = Offset:Step(dt)
    print(position)
end
```

`Spring.new(initial, stiffness, damping)` ใช้ได้กับตัวเลข `Vector2` และ `Vector3` ตั้งค่า `Target` เรียก `Step(dt)` ทุกเฟรม แล้วใช้ตำแหน่งที่คืนกลับมา `Spring.critical(initial, stiffness)` เลือกค่า damping ที่ทำให้เข้าที่โดยไม่แกว่งเลยเป้า

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

```luau generated=bomb
--!strict
local Timer = require(script.Parent.Mint.Timer); local __mint_Object = require(script.Parent.Mint.Object); local __mint_Maid = require(script.Parent.Mint.Maid); local Bomb = {} :: any; Bomb.__index = Bomb; Bomb.__mint = true; Bomb.Destroy = __mint_Object.Destroy; Bomb.HasTag = __mint_Object.HasTag;



function Bomb._init(self: BombInternal, fuse: number)
    local timer = Timer.after(fuse, function()
        self:Explode()
    end)
    self.maid:Add(function()
        timer:Cancel()
    end)
end

function Bomb.Explode(self: BombInternal)
    if self.Armed then
        print("boom")
    end
end
-- [mint] generated
export type Bomb = { Armed: boolean, Destroy: (self: Bomb) -> (), HasTag: (self: Bomb, tag: string) -> boolean, _init: (self: Bomb, fuse: number) -> (), Explode: (self: Bomb) -> () }
type BombInternal = Bomb & { maid: __mint_Maid.Maid }
function Bomb.new(fuse: number): Bomb
    local self = (setmetatable({ Armed = true } :: any, Bomb) :: any) :: BombInternal
    self.maid = __mint_Maid.new() :: any
    self:_init(fuse)
    return self
end
function Bomb.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Bomb or (type(mt) == "table" and mt.__parent == Bomb)
end
function Bomb.cast(obj: any): Bomb?
    if Bomb.is(obj) then return obj :: Bomb end
    return nil
end
type BombClass = { new: (fuse: number) -> Bomb, is: (obj: any) -> boolean, cast: (obj: any) -> Bomb?, Destroy: (self: Bomb) -> (), HasTag: (self: Bomb, tag: string) -> boolean, _init: (self: Bomb, fuse: number) -> (), Explode: (self: Bomb) -> () }
return Bomb :: BombClass
```

ร่องรอยเดียวของตัวช่วยคือ `require` หนึ่งตัวในบรรทัดของส่วนหัว

## สิ่งที่ต้องระวัง {#watch-for}

- **ยกเลิกสิ่งที่คุณเริ่ม** ตัวจับเวลาไม่ได้ผูกกับอ็อบเจกต์ เว้นแต่คุณจะมอบการยกเลิกของมันให้ `maid`
- **ทันทีหลังกด Play ใน Studio ตัวจับเวลาจะช้า** Studio หน่วงเฟรมในวินาทีแรก ๆ ของเซสชัน ตัวจับเวลาทุกตัวได้รับผลกระทบ รวมถึง `task.delay`
- **เรียกชื่อ `TableUtil` ในไฟล์ `.mint` ไม่ได้** ในเวอร์ชันนี้: ในบรรดาตัวช่วยของ runtime มีเพียง `Timer`, `Spring` และ `TweenHelper` ที่ถูก import ตามชื่อ ดู[หน้าอ้างอิงของมัน](../reference/runtime/tableutil)

## ตรวจสอบแล้ว {#verified}

ถูกครอบคลุมด้วยการทดสอบของชุดตรวจและการรันใน Lune เจ้าของโปรเจกต์เคยรัน Timer, spring และ tween ใน Roblox Studio `Timer.after(0.5, ...)` ทำงานที่ระหว่าง 0.503 ถึง 0.549 วินาทีเมื่อเซสชันนิ่งแล้ว และไม่เคยทำงานก่อนเวลา ในวินาทีแรก ๆ หลังกด Play มันทำงานช้าไปได้ถึงสองวินาที และ `task.delay` ธรรมดาก็เป็นเช่นเดียวกัน นั่นเป็นเรื่องของ Studio ไม่ใช่ของตัวจับเวลา ดู[สถานะการตรวจสอบ](../project/verification#timers)
