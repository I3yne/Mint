---
translationOf: guide/views.md
sourceHash: 89ddac82a4872092
reviewed: false
---

# view ฝั่ง client

## ปัญหา {#the-problem}

สำหรับศัตรูที่ replicate ทุกตัว client ต้องการบางอย่างของตัวเอง: โมเดล แถบพลังชีวิต เสียง นั่นหมายถึงต้องสร้างมันเมื่อ replica ปรากฏ ปรับมันเมื่อ field เปลี่ยน และทำลายมันเมื่อ replica หายไป สำหรับทุก class โดยไม่มีการรั่ว

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

class ฝั่ง client ที่ผูกกับ class ที่ replicate ต้องมี `plugins = replication`

```mint check id=view project=view plugins=replication
--!strict
@client
@bind(Slime)
className SlimeView

var Label: string = ""

func _init()
    Label = "slime " .. target.Id
    Show(target.Hp)
end

func Show(hp: number)
    print(Label, "has", hp, "hp")
end

on target.HpChanged(new: number, old: number)
    Show(new)
end

func _destroy()
    print(Label, "removed")
end
```

```mint check id=slime project=view plugins=replication
--!strict
@server
@replicated
className Slime

@replicated var Hp: number = 30

func Damage(amount: number)
    Hp -= amount
end
```

- Mint สร้าง `SlimeView` หนึ่งตัวสำหรับ replica ของ `Slime` แต่ละตัว และทำลายมันเมื่อ replica ถูกลบ
- `target` คือ replica: `target.Hp`, `target.Id`
- `on target.<Field>Changed(new, old)` รับการเปลี่ยนแปลงของ field หนึ่งตัว
- เก็บกวาดใน `_destroy` หรือมอบสิ่งต่าง ๆ ให้ `maid`

คุณไม่ต้องเขียน `SlimeView.new` เลย

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

```luau generated=view
--!strict
local Slime = require(game:GetService("ReplicatedStorage").MintShared.SlimeReplica); type Slime = Slime.SlimeReplica; local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Maid = require(game:GetService("ReplicatedStorage").MintShared.Mint.Maid); local __mint_Binding = require(game:GetService("ReplicatedStorage").MintShared.Mint.Binding); local SlimeView = {} :: any; SlimeView.__index = SlimeView; SlimeView.__mint = true; SlimeView.Destroy = __mint_Object.Destroy; SlimeView.HasTag = __mint_Object.HasTag;





function SlimeView._init(self: SlimeViewInternal)
    self.Label = "slime " .. self.target.Id
    self:Show(self.target.Hp)
end

function SlimeView.Show(self: SlimeViewInternal, hp: number)
    print(self.Label, "has", hp, "hp")
end

function SlimeView.__on_target_HpChanged_0(self: SlimeViewInternal, new: number, old: number)
    self:Show(new)
end

function SlimeView._destroy(self: SlimeViewInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= SlimeView._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    print(self.Label, "removed")
end
-- [mint] generated
export type SlimeView = { Label: string, target: Slime, Destroy: (self: SlimeView) -> (), HasTag: (self: SlimeView, tag: string) -> boolean, _init: (self: SlimeView) -> (), Show: (self: SlimeView, hp: number) -> (), _destroy: (self: SlimeView) -> () }
type SlimeViewInternal = SlimeView & { maid: __mint_Maid.Maid }
function SlimeView.new(__mint_target: Slime): SlimeView
    local self = (setmetatable({ Label = "", target = nil } :: any, SlimeView) :: any) :: SlimeViewInternal
    self.target = __mint_target;
    self.maid = __mint_Maid.new() :: any
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((self.target.HpChanged :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; SlimeView.__on_target_HpChanged_0(self, ...) end)
    end)
    return self
end
function SlimeView.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == SlimeView or (type(mt) == "table" and mt.__parent == SlimeView)
end
function SlimeView.cast(obj: any): SlimeView?
    if SlimeView.is(obj) then return obj :: SlimeView end
    return nil
end
__mint_Binding.register(SlimeView, Slime, "SlimeView")
type SlimeViewClass = { new: (__mint_target: Slime) -> SlimeView, is: (obj: any) -> boolean, cast: (obj: any) -> SlimeView?, Destroy: (self: SlimeView) -> (), HasTag: (self: SlimeView, tag: string) -> boolean, _init: (self: SlimeView) -> (), Show: (self: SlimeView, hp: number) -> (), _destroy: (self: SlimeView) -> () }
return SlimeView :: SlimeViewClass
```

## สิ่งที่ต้องระวัง {#watch-for}

- **view เป็น class ราก (root) ธรรมดา** ใช้ pool ไม่ได้ มี class แม่หรือใช้ component ไม่ได้ และ `_init` ของมันไม่รับพารามิเตอร์
- **`_init` ทำงานเมื่อ replica มาถึง** พร้อมค่า field ที่มีในขณะนั้น สำหรับผู้เล่นที่เข้ามาทีหลัง นั่นคือสถานะปัจจุบัน ไม่ใช่ประวัติ
- **ข้อผิดพลาดใน `_init` หรือ `_destroy` ของ view** จะถูกจับไว้: view ตัวอื่นยังถูกสร้างและถูกลบตามปกติ debug build รายงานเป็น [`MINT2006`](../reference/errors#MINT2006)
- **class ของ view หนึ่งตัวต่อ class ที่ replicate หนึ่งตัว** คือกรณีที่ทดสอบแล้ว
- **view เป็นสถานะของ client** ไม่มีอะไรในนั้นย้อนกลับไปยัง server ถ้าต้องการเช่นนั้นให้เรียก [remote](./remotes)

## ตรวจสอบแล้ว {#verified}

ถูกครอบคลุมด้วยการทดสอบแบบ headless ที่ใช้ client จำลอง ใน Roblox Studio กับ client สองเครื่อง เจ้าของโปรเจกต์เคยรัน view ที่ถูกสร้างสำหรับ replica ที่มีอยู่แล้วและที่มาใหม่ ถูกปรับ และถูกทำลาย ในตัวอย่าง arena ส่วนรายงานข้อผิดพลาดของ view (`MINT2006`) ยังไม่เคยเห็นใน Studio ดู[สถานะการตรวจสอบ](../project/verification#views)
