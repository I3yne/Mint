---
translationOf: guide/input.md
sourceHash: 9e49112e76293b40
reviewed: false
---

# Input

## ปัญหา {#the-problem}

โค้ดรับอินพุตมักกลายเป็นฟังก์ชันยาวหนึ่งตัวที่เทียบรหัสของปุ่ม การเปลี่ยนปุ่ม หรือการเพิ่มปุ่มของเกมแพด หมายถึงต้องไล่หาการเทียบทุกจุด

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

ตั้งชื่อ action หนึ่งครั้ง แล้วรับ action ไม่ใช่รับปุ่ม ต้องมี `plugins = input` ใน `mint.config` และใช้ได้เฉพาะบน client

```mint check id=controls plugins=input
--!strict
@client
className Controls

var Jumps: number = 0

func _init()
    Input.bind("Jump", { Enum.KeyCode.Space, Enum.KeyCode.ButtonA })
    Input.bind("Fire", { Enum.UserInputType.MouseButton1 }, true)
end

on Input.Jump(pressed: boolean)
    if pressed then
        Jumps += 1
    end
end

on Input.Fire(pressed: boolean)
    print("fire", pressed)
end
```

- `Input.bind(action, inputs)` กำหนดปุ่มคีย์บอร์ด ปุ่มเมาส์ หรือปุ่มเกมแพดให้ action เมื่อส่ง `true` เป็น argument ตัวที่สาม เอนจินจะแสดงปุ่มสัมผัสสำหรับ action นั้นบนอุปกรณ์จอสัมผัสด้วย
- `on Input.<Action>(pressed)` ทำงานด้วยค่า `true` หนึ่งครั้งต่อการกดหนึ่งครั้ง และด้วยค่า `false` หนึ่งครั้งเมื่อการกดนั้นสิ้นสุด การ bind เพียงอย่างเดียวไม่ทำให้เกิดอะไร
- `Input.rebind(action, inputs)` แทนที่อินพุตเดิม ส่วน `Input.unbind(action)` ลบ action ถ้า action ถูกกดค้างอยู่ในขณะนั้น จะมีการส่งการปล่อยหนึ่งครั้งก่อน การกดและการปล่อยจึงมาเป็นคู่เสมอ

[ข้อมูลอ้างอิงของ Input](../reference/runtime/input) มีฟังก์ชันอื่น ๆ

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

```luau generated=controls
--!strict
local Input = require(script.Parent.Mint.Input); local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Maid = require(game:GetService("ReplicatedStorage").MintShared.Mint.Maid); local Controls = {} :: any; Controls.__index = Controls; Controls.__mint = true; Controls.Destroy = __mint_Object.Destroy; Controls.HasTag = __mint_Object.HasTag;




function Controls._init(self: ControlsInternal)
    Input.bind("Jump", { Enum.KeyCode.Space, Enum.KeyCode.ButtonA })
    Input.bind("Fire", { Enum.UserInputType.MouseButton1 }, true)
end

function Controls.__on_Input_Jump_0(self: ControlsInternal, pressed: boolean)
    if pressed then
        self.Jumps += 1
    end
end

function Controls.__on_Input_Fire_1(self: ControlsInternal, pressed: boolean)
    print("fire", pressed)
end
-- [mint] generated
export type Controls = { Jumps: number, Destroy: (self: Controls) -> (), HasTag: (self: Controls, tag: string) -> boolean, _init: (self: Controls) -> () }
type ControlsInternal = Controls & { maid: __mint_Maid.Maid }
function Controls.new(): Controls
    local self = (setmetatable({ Jumps = 0 } :: any, Controls) :: any) :: ControlsInternal
    self.maid = __mint_Maid.new() :: any
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((Input.Jump :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Controls.__on_Input_Jump_0(self, ...) end)
        self.maid:Connect((Input.Fire :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; Controls.__on_Input_Fire_1(self, ...) end)
    end)
    return self
end
function Controls.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Controls or (type(mt) == "table" and mt.__parent == Controls)
end
function Controls.cast(obj: any): Controls?
    if Controls.is(obj) then return obj :: Controls end
    return nil
end
type ControlsClass = { new: () -> Controls, is: (obj: any) -> boolean, cast: (obj: any) -> Controls?, Destroy: (self: Controls) -> (), HasTag: (self: Controls, tag: string) -> boolean, _init: (self: Controls) -> () }
return Controls :: ControlsClass
```

## สิ่งที่ต้องระวัง {#watch-for}

- **bind ก่อนที่จะคาดหวัง event** action ที่ไม่มีการ bind จะไม่ทำงานเลย และนั่นไม่ใช่ข้อผิดพลาด
- **เฉพาะ client** class ฝั่ง server หรือ shared รับ `on Input.…` ไม่ได้:

```mint error=MINT0902 plugins=input
--!strict
@server
className ServerControls

on Input.Jump(pressed: boolean)
    print(pressed)
end
```

- **ชื่อ action เป็นสตริงที่ `bind` และเป็น identifier ที่ `on`** การพิมพ์ผิดที่ใดที่หนึ่งจะได้ action ที่ไม่ทำงานเลย ให้รวมการเรียก `bind` ไว้ที่เดียว
- **การปล่อยจะถูกส่งเฉพาะสำหรับการกดที่ถูกเห็น** คุณจะไม่ได้รับ `false` โดยไม่มี `true` มาก่อน

## ตรวจสอบแล้ว {#verified}

ถูกครอบคลุมด้วยการทดสอบของชุดตรวจ และด้วยการทดสอบใน Lune ที่ใช้ตัวแทนของ service ด้าน action ของเอนจิน ใน Roblox Studio เจ้าของโปรเจกต์เคยรัน plugin นี้บนเดสก์ท็อป กับเกมแพด และในตัวจำลองมือถือ และนับการกดกับการปล่อย: ตรงกันทุกที่หลังจากแก้ข้อบกพร่องหนึ่งจุด (การปล่อยที่ไม่มีการกด) ยังไม่เคยลองกับโทรศัพท์จริง ดู[สถานะการตรวจสอบ](../project/verification#input)
