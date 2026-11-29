---
layout: home
title: Mint
titleTemplate: Luau ที่มี class คอมไพล์เป็น Luau ที่อ่านได้
hero:
  name: Mint
  text: Luau ที่มี class คอมไพล์เป็น Luau ที่คุณอ่านได้
  tagline: คอมไพเลอร์แบบ source-to-source สำหรับ Roblox คุณเขียนไฟล์ .mint แล้ว Mint จะเขียน Luau แบบเดียวกับที่คุณจะเขียนเองด้วยมือ
  actions:
    - theme: brand
      text: เริ่มต้นใช้งาน
      link: ./start/
    - theme: alt
      text: คู่มือ
      link: ./guide/
    - theme: alt
      text: อะไรที่ตรวจสอบแล้ว
      link: ./project/
features:
  - title: เขียน class ไม่ใช่โค้ดซ้ำ ๆ
    details: field, method, signal, lifecycle hook และ handler ของแต่ละเฟรม เขียนเป็นการประกาศ ส่วน metatable, constructor, type และการเก็บกวาด Mint สร้างให้
  - title: ผลลัพธ์ที่อ่านและ debug ได้
    details: ทุกบรรทัดของซอร์สอยู่ที่เลขบรรทัดเดิมใน Luau ที่สร้างขึ้น traceback ใน Studio จึงชี้ไปยังบรรทัดที่คุณเขียน
  - title: ไม่ใช่ตัวตรวจ type
    details: Mint สร้าง Luau แล้วให้ luau-lsp เป็นผู้ตรวจ type ของคุณจึงถูกตรวจบนโค้ดที่ทำงานจริง
  - title: บอกตามจริงว่าทดสอบอะไรแล้วบ้าง
    details: โค้ดทุกบล็อกในเว็บไซต์นี้ถูกคอมไพล์โดยชุดตรวจของโปรเจกต์ สิ่งที่เคยเห็นใน Roblox Studio และสิ่งที่ยังไม่เคยเห็น มีรายการแยกตามความสามารถ
translationOf: index.md
sourceHash: 8ffc00f619f2781a
reviewed: false
---

## Mint คืออะไร {#what-mint-is}

- Mint เป็นคอมไพเลอร์ สิ่งที่รับเข้าคือไฟล์ `.mint` ซึ่งก็คือ Luau ที่เพิ่มการประกาศ class, lifecycle hook, signal, handler ของแต่ละเฟรม, tag, pool, remote แบบมี type และ field ที่ replicate
- สิ่งที่ได้ออกมาคือโมดูล Luau ธรรมดากับ runtime ขนาดเล็ก ซึ่งส่งเข้า Roblox Studio ด้วย Rojo
- ไฟล์ `.mint` หนึ่งไฟล์ประกาศหนึ่ง class ภายใน method คุณเขียน Luau ตามปกติ
- `mint check` จะ build แล้วเรียก luau-lsp กับผลลัพธ์ ข้อผิดพลาดจะถูกแปลงตำแหน่งกลับมาที่บรรทัดของไฟล์ `.mint`
- เป็นโปรเจกต์ส่วนตัว เผยแพร่ตามสภาพภายใต้สัญญาอนุญาต MIT ไม่รับประกันการสนับสนุนหรือความเสถียร

## หนึ่ง class และสิ่งที่คอมไพล์ออกมา {#one-class-and-what-it-compiles-to}

::: code-group

```mint check id=door [Door.mint]
--!strict
@server
className Door

var Open: boolean = false
var Uses: number = 0
signal Toggled(open: boolean)

func Toggle()
    Open = not Open
    Uses += 1
    Toggled:Fire(Open)
end
```

```luau generated=door [Door.luau (generated, release mode)]
--!strict
local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Signal = require(game:GetService("ReplicatedStorage").MintShared.Mint.Signal); local Door = {} :: any; Door.__index = Door; Door.__mint = true; Door.Destroy = __mint_Object.Destroy; Door.HasTag = __mint_Object.HasTag;






function Door.Toggle(self: DoorInternal)
    self.Open = not self.Open
    self.Uses += 1
    self.Toggled:Fire(self.Open)
end
-- [mint] generated
export type Door = { Open: boolean, Uses: number, Destroy: (self: Door) -> (), HasTag: (self: Door, tag: string) -> boolean, Toggled: __mint_Signal.Signal<boolean>, Toggle: (self: Door) -> () }
type DoorInternal = Door & {  }
function Door.new(): Door
    local self = (setmetatable({ Open = false, Uses = 0, Toggled = __mint_Signal.new() } :: any, Door) :: any) :: DoorInternal
    (self :: any).__signals = { self.Toggled :: any }
    return self
end
function Door.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Door or (type(mt) == "table" and mt.__parent == Door)
end
function Door.cast(obj: any): Door?
    if Door.is(obj) then return obj :: Door end
    return nil
end
type DoorClass = { new: () -> Door, is: (obj: any) -> boolean, cast: (obj: any) -> Door?, Destroy: (self: Door) -> (), HasTag: (self: Door, tag: string) -> boolean, Toggle: (self: Door) -> () }
return Door :: DoorClass
```

:::

แท็บซ้ายคือไฟล์ซอร์สทั้งไฟล์ แท็บขวาคือสิ่งที่ `mint build --mode release` เขียนออกมาโดยไม่ได้แก้ไข method อยู่ที่บรรทัด 9 ถึง 13 ในทั้งสองไฟล์ การประกาศ field และ signal (บรรทัด 5 ถึง 7) กลายเป็นบรรทัดว่าง แล้วไปปรากฏอีกครั้งใน constructor `Door.new` ซึ่งอยู่ใต้โค้ดของคุณ บรรทัดที่ 2 ยาวโดยตั้งใจ ทุกอย่างที่ Mint ต้องวางไว้เหนือโค้ดของคุณจะอยู่ในบรรทัดเดียวนั้น บรรทัดของคุณจึงไม่เลื่อนไปไหน

## สถานะ {#status}

Mint 0.1.0 คอมไพเลอร์ โมดูลของ runtime และส่วนสนับสนุน editor ถูกครอบคลุมด้วยการทดสอบในชุดตรวจของ repository พฤติกรรมของ runtime บางส่วนเจ้าของโปรเจกต์เคยรันใน Roblox Studio แล้ว และบางส่วนยังไม่เคย [หน้าโปรเจกต์](./project/) บอกว่าส่วนไหนเป็นแบบไหน
