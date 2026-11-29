---
translationOf: concepts/compilation.md
sourceHash: 8d7f76489cca15fd
reviewed: false
---

# Mint คอมไพล์อย่างไร

Mint เป็นคอมไพเลอร์แบบ source-to-source: อ่านไฟล์ `.mint` แล้วเขียนไฟล์ Luau มันไม่ได้ตีความอะไรขณะเกมทำงาน และไม่ใช่ตัวตรวจ type หน้านี้อธิบายสิ่งที่มันเขียนออกมา และกฎข้อเดียวที่กำหนดรูปร่างของผลลัพธ์

## กฎ: บรรทัดของคุณไม่เลื่อน {#the-rule-your-lines-do-not-move}

โค้ดทุกบรรทัดที่คุณเขียนจะอยู่ที่เลขบรรทัดเดิมในไฟล์ที่สร้างขึ้น

```mint check id=lamp
--!strict
className Lamp

var Lit: boolean = false
signal Switched(lit: boolean)

func Toggle()
    Lit = not Lit
    Switched:Fire(Lit)
end
```

```luau generated=lamp
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Signal = require(script.Parent.Mint.Signal); local Lamp = {} :: any; Lamp.__index = Lamp; Lamp.__mint = true; Lamp.Destroy = __mint_Object.Destroy; Lamp.HasTag = __mint_Object.HasTag;




function Lamp.Toggle(self: LampInternal)
    self.Lit = not self.Lit
    self.Switched:Fire(self.Lit)
end
-- [mint] generated
export type Lamp = { Lit: boolean, Destroy: (self: Lamp) -> (), HasTag: (self: Lamp, tag: string) -> boolean, Switched: __mint_Signal.Signal<boolean>, Toggle: (self: Lamp) -> () }
type LampInternal = Lamp & {  }
function Lamp.new(): Lamp
    local self = (setmetatable({ Lit = false, Switched = __mint_Signal.new() } :: any, Lamp) :: any) :: LampInternal
    (self :: any).__signals = { self.Switched :: any }
    return self
end
function Lamp.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Lamp or (type(mt) == "table" and mt.__parent == Lamp)
end
function Lamp.cast(obj: any): Lamp?
    if Lamp.is(obj) then return obj :: Lamp end
    return nil
end
type LampClass = { new: () -> Lamp, is: (obj: any) -> boolean, cast: (obj: any) -> Lamp?, Destroy: (self: Lamp) -> (), HasTag: (self: Lamp, tag: string) -> boolean, Toggle: (self: Lamp) -> () }
return Lamp :: LampClass
```

`func Toggle()` อยู่บรรทัด 7 ของซอร์ส และ `function Lamp.Toggle(` อยู่บรรทัด 7 ของผลลัพธ์ เนื้อหาของมันอยู่บรรทัด 8 และ 9 ในทั้งสองไฟล์

เพื่อให้เป็นเช่นนั้นเสมอ คอมไพเลอร์ทำสามอย่าง:

1. **แก้ไข ไม่ได้พิมพ์ใหม่** เนื้อหาของฟังก์ชันไม่ถูกจัดรูปแบบใหม่ คอมไพเลอร์แทรก `self.` หน้าชื่อสมาชิก เปลี่ยน `func` เป็น `function Lamp.` และปล่อยส่วนอื่นทั้งหมดไว้ตามที่คุณพิมพ์ รวมทั้งคอมเมนต์และการเว้นวรรค
2. **สิ่งที่ต้องมาก่อนโค้ดของคุณจะอยู่ในบรรทัดที่คุณใช้ไปแล้ว** บรรทัด `require` และตารางของ class ถูกเขียนไว้ในบรรทัดของส่วนหัว `className` การประกาศที่ไม่ได้สร้างโค้ดตรงตำแหน่งนั้น (`var`, `signal`) จะกลายเป็นบรรทัดว่าง
3. **ส่วนอื่นทั้งหมดอยู่หลังบรรทัดสุดท้ายของคุณ** type ที่ export, constructor `Lamp.new`, `Lamp.is` และ `Lamp.cast` อยู่ถัดจากเครื่องหมาย `-- [mint] generated`

ผลที่ตามมาคือเหตุผลของกฎนี้: เมื่อ Roblox พิมพ์ traceback คำว่า `Lamp:8` คือบรรทัด 8 ของ `Lamp.mint` คุณอ่านข้อผิดพลาดจาก Studio ได้โดยไม่ต้องใช้เครื่องมือ

สำหรับตำแหน่งที่กฎนี้รักษาไว้ตรง ๆ ไม่ได้ (คอลัมน์ที่เลื่อนเพราะมีการแทรก `self.` หรือบรรทัดในส่วนที่สร้างขึ้น) การ build จะเก็บ source map ไว้ และ `mint map` ใช้แปลงตำแหน่ง:

```sh
mint map out/shared/Lamp.luau:8
```

`mint check` ใช้ source map ชุดเดียวกันเพื่อรายงานสิ่งที่ luau-lsp พบ ที่บรรทัดและคอลัมน์ของไฟล์ `.mint`

## ขั้นตอนการทำงาน {#what-the-pipeline-does}

1. อ่าน `mint.config` และหาไฟล์ซอร์ส
2. แยกวิเคราะห์ส่วนหัวและการประกาศสมาชิกของแต่ละไฟล์ แล้วสร้างดัชนีของ class ทั้งหมด พร้อมฝั่ง class แม่ และสิ่งที่แต่ละ class พึ่งพา
3. แยกวิเคราะห์เนื้อหาของแต่ละฟังก์ชันเป็น Luau (ด้วยตัวแยกวิเคราะห์ full-moon) หาความหมายของชื่อในนั้น และรวบรวมรายการแก้ไข: การแทรก `self.`, การทดสอบ `is`, บล็อก `match` และการเขียนค่าที่ถูกเสริมโค้ด
4. นำรายการแก้ไขไปใช้กับข้อความต้นฉบับ แล้วเพิ่มส่วนที่สร้างขึ้น
5. เขียนไฟล์ Luau หนึ่งไฟล์ต่อหนึ่ง class ลงใน `out/shared`, `out/server` หรือ `out/client` เขียนโมดูลทะเบียนหนึ่งตัวต่อฝั่ง และเขียนสคริปต์ bootstrap เว้นแต่จะปิดไว้ จากนั้นคัดลอกโมดูลของ runtime ที่โปรเจกต์ใช้จริงลงใน `out/shared/Mint`
6. เก็บ schema, source map และ manifest ไว้ในไดเรกทอรีแคช (`.mint/`) ซึ่งอยู่นอก `out/`

การ build รายงานข้อผิดพลาดที่ไม่ขึ้นต่อกันทุกรายการในการรันครั้งเดียว และไม่เขียนอะไรเลยถ้ามีข้อผิดพลาด ดู[การ debug](../guide/debugging)

## debug และ release {#debug-and-release}

`mode` ใน `mint.config` หรือ `--mode` ในบรรทัดคำสั่ง ใช้เลือกระหว่างผลลัพธ์สองแบบของซอร์สเดียวกัน

```luau generated=lamp mode=debug
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local __mint_Signal = require(script.Parent.Mint.Signal); local Lamp = {} :: any; Lamp.__index = Lamp; Lamp.__mint = true; Lamp.Destroy = __mint_Object.Destroy; Lamp.HasTag = __mint_Object.HasTag;




function Lamp.Toggle(self: LampInternal)
    self.Lit = not self.Lit
    self.Switched:Fire(self.Lit)
end
-- [mint] generated
export type Lamp = { Lit: boolean, Destroy: (self: Lamp) -> (), HasTag: (self: Lamp, tag: string) -> boolean, Switched: __mint_Signal.Signal<boolean>, Toggle: (self: Lamp) -> () }
type LampInternal = Lamp & {  }
-- [mint:debug]
Lamp.__debug = true
function Lamp.new(): Lamp
    local self = (setmetatable({ Lit = false, Switched = __mint_Signal.new() } :: any, Lamp) :: any) :: LampInternal
    (self :: any).__signals = { self.Switched :: any }
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function Lamp.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Lamp or (type(mt) == "table" and mt.__parent == Lamp)
end
function Lamp.cast(obj: any): Lamp?
    if Lamp.is(obj) then return obj :: Lamp end
    return nil
end
type LampClass = { new: () -> Lamp, is: (obj: any) -> boolean, cast: (obj: any) -> Lamp?, Destroy: (self: Lamp) -> (), HasTag: (self: Lamp, tag: string) -> boolean, Toggle: (self: Lamp) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Lamp",file="src/Lamp.mint",side="shared",lines=10,parent=nil,fields={Lit=""},methods={{"Toggle","7","10"}}} end end
return Lamp :: LampClass
```

debug build เพิ่มการตรวจและข้อมูล: แต่ละอ็อบเจกต์ถูกสร้างที่ไหน (สำหรับรายงานการรั่ว) ข้อมูลของแต่ละ method สำหรับ[รายงานข้อผิดพลาดขณะทำงาน](../guide/debugging) การป้องกัน replica จากการเขียนค่า และระดับของ lint ฝั่ง runtime ส่วน release build ไม่มีสิ่งเหล่านี้เลย กฎเรื่องบรรทัดเป็นจริงในทั้งสองแบบ

ผลลัพธ์ทั้งสองชุดด้านบนคอมไพเลอร์เป็นผู้เขียน ในตอนที่หน้านี้ถูก build

## type {#types}

Mint ไม่ตรวจ type มันเขียน type annotation ของ Luau จากการประกาศของคุณ: type ที่ export หนึ่งตัวต่อ class ซึ่งมี field, method และ signal ที่เป็น public และ type ภายในอีกหนึ่งตัวซึ่งมีสมาชิกที่เป็น private ด้วย จากนั้น `mint check` จะเรียก luau-lsp กับผลลัพธ์

เรื่องนี้มีผลที่ควรรู้: type ที่ถูกตรวจคือ type ของโค้ดที่ทำงานจริง ไม่มีระบบ type ชุดที่สองที่อาจขัดแย้งกับของ Luau

## สิ่งที่ไม่ได้รักษาไว้ {#what-is-not-preserved}

- ส่วนที่สร้างขึ้นหลังโค้ดของคุณไม่มีบรรทัดในซอร์ส ข้อผิดพลาดตรงนั้นจะถูกรายงานที่ส่วนหัวของ class
- ไฟล์ `.luau` ในไดเรกทอรีซอร์สจะถูกคัดลอก ไม่ได้ถูกคอมไพล์
- คอลัมน์อาจเลื่อนในบรรทัดที่คอมไพเลอร์แทรกข้อความ traceback ไม่มีคอลัมน์ เรื่องนี้จึงสำคัญเฉพาะกับเครื่องมือ ซึ่งใช้ source map อยู่แล้ว
