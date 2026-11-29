---
translationOf: guide/tags.md
sourceHash: 96c6d53a4b20feaa
reviewed: false
---

# tag

## ปัญหา {#the-problem}

"ขอศัตรูทุกตัวที่กำลังติดไฟ" ถ้าไม่มีตัวช่วย นั่นคือรายการที่คุณต้องดูแลด้วยมือ และต้องไม่ลืมเก็บกวาดเมื่อศัตรูถูกทำลาย

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

```mint check id=enemy
--!strict
className Enemy
tags Hostile
dynamic tags
tracked tags Burning

func Ignite()
    AddTag("Burning")
end

func Extinguish()
    RemoveTag("Burning")
end

static func BurningCount(): number
    return #Mint.getTagged("Burning")
end
```

| ส่วนหัว | ความหมาย |
|---|---|
| `tags Hostile` | `Enemy` ทุกตัวมี tag นี้เสมอ |
| `dynamic tags` | อนุญาตให้ใช้ `AddTag` และ `RemoveTag` |
| `tracked tags Burning` | Mint เก็บเซตของอ็อบเจกต์ที่มี tag นี้ไว้: `Mint.getTagged("Burning")` |

`HasTag("Burning")` ทดสอบอ็อบเจกต์หนึ่งตัว อ็อบเจกต์ที่ถูกทำลายจะออกจากเซตแบบ tracked ทุกเซตเอง

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

```luau generated=enemy
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Mint = require(script.Parent.Mint.Mint); local Mint = __mint_Mint; local _ = Mint; local Enemy = {} :: any; Enemy.__index = Enemy; Enemy.__mint = true; Enemy.Destroy = __mint_Object.Destroy; Enemy.HasTag = __mint_Object.HasTag; Enemy.AddTag = __mint_Object.AddTag; Enemy.RemoveTag = __mint_Object.RemoveTag; Enemy.__tags = {}; Enemy.__tags["Hostile"] = true; Enemy.__trackedTags = {}; Enemy.__trackedTags["Burning"] = true;




function Enemy.Ignite(self: EnemyInternal)
    self:AddTag("Burning")
end

function Enemy.Extinguish(self: EnemyInternal)
    self:RemoveTag("Burning")
end

function Enemy.BurningCount(): number
    return #Mint.getTagged("Burning")
end
-- [mint] generated
export type Enemy = { Destroy: (self: Enemy) -> (), HasTag: (self: Enemy, tag: string) -> boolean, AddTag: (self: Enemy, tag: string) -> (), RemoveTag: (self: Enemy, tag: string) -> (), Ignite: (self: Enemy) -> (), Extinguish: (self: Enemy) -> () }
type EnemyInternal = Enemy & {  }
function Enemy.new(): Enemy
    local self = (setmetatable({  } :: any, Enemy) :: any) :: EnemyInternal
    if not rawget(self :: any, "__destroyed") then __mint_Mint.trackObject(self) end
    return self
end
function Enemy.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Enemy or (type(mt) == "table" and mt.__parent == Enemy)
end
function Enemy.cast(obj: any): Enemy?
    if Enemy.is(obj) then return obj :: Enemy end
    return nil
end
type EnemyClass = { new: () -> Enemy, is: (obj: any) -> boolean, cast: (obj: any) -> Enemy?, Destroy: (self: Enemy) -> (), HasTag: (self: Enemy, tag: string) -> boolean, AddTag: (self: Enemy, tag: string) -> (), RemoveTag: (self: Enemy, tag: string) -> (), Ignite: (self: Enemy) -> (), Extinguish: (self: Enemy) -> (), BurningCount: () -> number }
return Enemy :: EnemyClass
```

## สิ่งที่ต้องระวัง {#watch-for}

- **tag เหล่านี้ไม่ใช่ tag ของ CollectionService** มันอยู่บนอ็อบเจกต์ของ Mint ในตารางของ Luau ถ้าต้องการตอบสนองต่อ tag บน Instance ของ Roblox ให้ใช้ [`@component`](./components#objects-for-tagged-instances)
- **`AddTag` โดยไม่มี `dynamic tags` เป็นข้อผิดพลาดของการ build** ([`MINT0730`](../reference/errors#MINT0730))
- **ค้นหาได้เฉพาะ tag แบบ tracked** `Mint.getTagged` รู้จัก tag ที่ระบุไว้ในส่วนหัว `tracked tags` ของ class ใด class หนึ่ง
- **จับการพิมพ์ผิด** เมื่อตั้ง `tagsStrict = true` และมีรายการ `tags = ...` ใน `mint.config` tag ในส่วนหัวที่ไม่อยู่ในรายการจะเป็นข้อผิดพลาด ([`MINT0731`](../reference/errors#MINT0731)) ส่วน tag ที่สร้างจากสตริงขณะเกมทำงานตรวจไม่ได้
- **class ลูกสืบทอด tag ของ class แม่**

## ตรวจสอบแล้ว {#verified}

ถูกครอบคลุมด้วยการทดสอบของชุดตรวจ tag แบบ static, dynamic และ tracked เคยรันใน Roblox Studio ในการทดลองรอบแรก ดู[สถานะการตรวจสอบ](../project/verification#tags)
