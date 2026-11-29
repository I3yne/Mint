---
translationOf: guide/from-luau.md
sourceHash: b2762efbad8c13a2
reviewed: false
---

# สำหรับคนที่มาจาก Luau

Mint คือ Luau ที่มีระบบ class อยู่ด้านหน้า ทุกอย่างภายในฟังก์ชันเป็น Luau: ไวยากรณ์เดิม type เดิม และ API ของ Roblox เดิม สิ่งที่เปลี่ยนคือทุกอย่างที่อยู่ *รอบ ๆ* ฟังก์ชัน

## class เดียวกัน สองแบบ {#the-same-class-twice}

ใน Luau:

```luau hand
--!strict
local Counter = {}
Counter.__index = Counter

export type Counter = typeof(setmetatable({} :: { Count: number, Step: number }, Counter))

function Counter.new(step: number): Counter
    local self = setmetatable({ Count = 0, Step = 1 }, Counter)
    self.Step = step
    return self
end

function Counter.Increment(self: Counter)
    self.Count += self.Step
end

function Counter.Destroy(self: Counter)
end

return Counter
```

ใน Mint:

```mint check id=counter
--!strict
className Counter

var Count: number = 0
var Step: number = 1

func _init(step: number)
    Step = step
end

func Increment()
    Count += Step
end
```

และสิ่งที่ Mint สร้างจากมัน ซึ่งใกล้เคียงกับที่คุณจะเขียนเอง:

```luau generated=counter
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local Counter = {} :: any; Counter.__index = Counter; Counter.__mint = true; Counter.Destroy = __mint_Object.Destroy; Counter.HasTag = __mint_Object.HasTag;




function Counter._init(self: CounterInternal, step: number)
    self.Step = step
end

function Counter.Increment(self: CounterInternal)
    self.Count += self.Step
end
-- [mint] generated
export type Counter = { Count: number, Step: number, Destroy: (self: Counter) -> (), HasTag: (self: Counter, tag: string) -> boolean, _init: (self: Counter, step: number) -> (), Increment: (self: Counter) -> () }
type CounterInternal = Counter & {  }
function Counter.new(step: number): Counter
    local self = (setmetatable({ Count = 0, Step = 1 } :: any, Counter) :: any) :: CounterInternal
    self:_init(step)
    return self
end
function Counter.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Counter or (type(mt) == "table" and mt.__parent == Counter)
end
function Counter.cast(obj: any): Counter?
    if Counter.is(obj) then return obj :: Counter end
    return nil
end
type CounterClass = { new: (step: number) -> Counter, is: (obj: any) -> boolean, cast: (obj: any) -> Counter?, Destroy: (self: Counter) -> (), HasTag: (self: Counter, tag: string) -> boolean, _init: (self: Counter, step: number) -> (), Increment: (self: Counter) -> () }
return Counter :: CounterClass
```

## สิ่งที่ต่าง {#what-is-different}

| ใน Luau คุณเขียน | ใน Mint |
|---|---|
| `local X = require(path.to.X)` | ไม่ต้องเขียนอะไร ใช้ `X` ได้เลย |
| `local Players = game:GetService("Players")` | `service Players` ในส่วนหัว |
| `self.Count` | `Count` (หรือ `self.Count` ใช้ได้ทั้งสองแบบ) |
| `self:Increment()` | `Increment()` |
| `function Class.new(...)` และ `setmetatable` | `func _init(...)` |
| `function Class:Method()` | `func Method()` |
| `function Class.Static()` | `static func Static()` |
| `setmetatable(Child, { __index = Parent })` | `extends Parent` |
| `Parent.Method(self, ...)` | `super.Method(...)` |
| การเชื่อมต่อที่เก็บไว้แล้วตัดทีหลัง | `on Event(...)` ซึ่งถูกตัดการเชื่อมต่อให้ |
| `RunService.Heartbeat:Connect(...)` ต่ออ็อบเจกต์ | `on Heartbeat(dt)` หนึ่งการเชื่อมต่อต่อ class |
| โมดูลที่มีสถานะ ซึ่งต้อง `require` ตามลำดับที่ถูก | `extends System` |
| `export type` ที่ต้องคอยแก้ให้ตรงกับ field | ถูกสร้างให้ |
| `return Class` | ไม่ต้องเขียนอะไร |

## สิ่งที่เหมือนเดิม {#what-is-the-same}

- คำสั่ง นิพจน์ ตัวดำเนินการ string interpolation นิพจน์ `if` generic ใน signature ของฟังก์ชัน และ alias ของ `type` ที่ด้านบนของไฟล์
- type annotation ซึ่ง Mint ไม่ตรวจ แต่ luau-lsp ตรวจบนโค้ดที่สร้างขึ้น และข้อผิดพลาดปรากฏที่บรรทัดของคุณ
- API ของ Roblox, `task`, `math`, `table` และ global อื่นทุกตัว
- `local function` ที่ด้านบนของไฟล์: เป็นตัวช่วยธรรมดาที่อยู่นอก class และมองไม่เห็นอ็อบเจกต์
- ไฟล์ `.luau` ใน `src/` ถูกคัดลอกไปยัง `out/` โดยไม่เปลี่ยนแปลง โมดูลที่มีอยู่จึงคงไว้ตามเดิมได้

## สิ่งที่ทำให้คนเขียน Luau แปลกใจ {#what-surprises-luau-programmers}

- **ชื่อเปล่า ๆ อาจเป็นสมาชิก** `Count` ใน method คือ `self.Count` ด้วยเหตุนี้ตัวแปร local หรือพารามิเตอร์ต้องไม่มีชื่อเดียวกับสมาชิก คอมไพเลอร์จะปฏิเสธแทนที่จะเดา
- **หนึ่ง class ต่อไฟล์ และลำดับของส่วนหัวมีความสำคัญ** annotation, `extends`, `className` แล้วจึงเป็นบรรทัดส่วนหัวอื่น ๆ แล้วจึงเป็นสมาชิก
- **ไม่อนุญาตให้มีคำสั่งที่ระดับบนสุด** โค้ดที่ทำงานตอนโหลดควรอยู่ใน `_init`, `_ready` หรือ handler ของ `on Startup()`
- **method ไม่ใช่ค่า** ให้ส่ง `function() Method() end` ไม่ใช่ `Method`
- **ชื่อ class เป็น global ของทั้งโปรเจกต์** class สองตัวที่ชื่อเดียวกันเป็นข้อผิดพลาด เช่นเดียวกับ class ที่ตั้งชื่อเหมือน global ของ Roblox
- **`require` ยังใช้ได้** สำหรับโมดูล Luau ธรรมดาที่ Mint ไม่รู้จัก: `local Lib = require(path)` ที่ด้านบนของไฟล์

## ใช้ class ของ Mint จาก Luau และในทางกลับกัน {#using-mint-classes-from-luau-and-the-reverse}

โมดูลที่สร้างขึ้นเป็น ModuleScript ธรรมดา:

```luau hand
local Counter = require(game.ReplicatedStorage.MintShared.Counter)
local counter = Counter.new(2)
counter:Increment()
```

ข้อควรระวังสองข้อ: การเขียนค่าจาก Luau ธรรมดาลง field ที่เป็น `reactive` หรือ `@replicated` จะไม่ถูก Mint มองเห็น จึงไม่มี signal ถูก fire และไม่มีอะไรถูกส่ง และข้อผิดพลาดในโค้ดที่ Mint ไม่ได้เป็นผู้เริ่มจะถูกรายงานโดยเอนจิน ไม่ใช่โดยรายงานของ debug build

## การย้ายโปรเจกต์ {#moving-a-project-over}

ทำทีละ class ได้ เก็บโมดูล `.luau` ไว้ใน `src/` แปลงโมดูลเป็นไฟล์ `.mint` เมื่อคุณต้องแก้มัน และแทนที่ `require` ของมันที่จุดเรียกด้วยชื่อเปล่า ๆ เมื่อผู้เรียกเป็นไฟล์ `.mint` แล้วเช่นกัน รัน `mint check` หลังแต่ละขั้น

## ตรวจสอบแล้ว {#verified}

คำกล่าวว่า "สิ่งที่คุณจะเขียนเอง" ถูกตรวจ ไม่ใช่แค่กล่าวอ้าง: บล็อกที่สร้างขึ้นด้านบนคือผลลัพธ์ของคอมไพเลอร์ ซึ่งชุดตรวจคอยทำให้เป็นปัจจุบัน benchmark ของ constructor ที่สร้างขึ้นเทียบกับที่เขียนด้วยมืออยู่ใน[บันทึกด้านประสิทธิภาพ](../concepts/performance)
