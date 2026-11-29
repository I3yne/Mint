---
translationOf: guide/classes.md
sourceHash: db376312bc54bd73
reviewed: false
---

# การเขียน class

## ปัญหา {#the-problem}

class ใน Luau ธรรมดาคือพิธีกรรมหนึ่งหน้ากระดาษ: ตารางหนึ่งตัว `__index` constructor ที่สร้างตารางอีกตัว type ที่เขียน field ทุกตัวซ้ำ และ `self.` หน้าทุกอย่าง ไม่มีส่วนใดในนั้นบอกอะไรเกี่ยวกับเกมของคุณ

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

ไฟล์ `.mint` คือ class หนึ่งตัว ประกาศสิ่งที่มันมี แล้วเขียน method

```mint check id=account
--!strict
className Account

var Balance: number = 0
private var History: { number } = {}

func _init(opening: number)
    Balance = opening
end

func Deposit(amount: number)
    Balance += amount
    table.insert(History, amount)
end

func CanAfford(price: number): boolean
    return Balance >= price
end
```

อีกไฟล์หนึ่งใช้มันโดยเรียกชื่อ:

```mint fragment=body id=use-account project=acct
local account = Account.new(100)
account:Deposit(50)
print(account:CanAfford(120))
account:Destroy()
```

```mint check name=Account project=acct
--!strict
className Account

var Balance: number = 0

func _init(opening: number)
    Balance = opening
end

func Deposit(amount: number)
    Balance += amount
end

func CanAfford(price: number): boolean
    return Balance >= price
end
```

- `var` ประกาศ field พร้อม type และค่าเริ่มต้น `private` ซ่อน field จาก type ที่ไฟล์อื่นเห็น
- `_init` คือเนื้อหาของ constructor พารามิเตอร์ของมันคือพารามิเตอร์ของ `Account.new`
- ภายใน method ชื่อ field เปล่า ๆ หมายถึง field ของอ็อบเจกต์นี้ และชื่อ method เปล่า ๆ คือการเรียกบนอ็อบเจกต์นี้
- ไม่มี import: `Account` ถูกหาจากชื่อ

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

```luau generated=account
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local Account = {} :: any; Account.__index = Account; Account.__mint = true; Account.Destroy = __mint_Object.Destroy; Account.HasTag = __mint_Object.HasTag;


local function __def_History() return {} end

function Account._init(self: AccountInternal, opening: number)
    self.Balance = opening
end

function Account.Deposit(self: AccountInternal, amount: number)
    self.Balance += amount
    table.insert(self.History, amount)
end

function Account.CanAfford(self: AccountInternal, price: number): boolean
    return self.Balance >= price
end
-- [mint] generated
export type Account = { Balance: number, Destroy: (self: Account) -> (), HasTag: (self: Account, tag: string) -> boolean, _init: (self: Account, opening: number) -> (), Deposit: (self: Account, amount: number) -> (), CanAfford: (self: Account, price: number) -> boolean }
type AccountInternal = Account & { History: { number } }
function Account.new(opening: number): Account
    local self = (setmetatable({ Balance = 0, History = __def_History() } :: any, Account) :: any) :: AccountInternal
    self:_init(opening)
    return self
end
function Account.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Account or (type(mt) == "table" and mt.__parent == Account)
end
function Account.cast(obj: any): Account?
    if Account.is(obj) then return obj :: Account end
    return nil
end
type AccountClass = { new: (opening: number) -> Account, is: (obj: any) -> boolean, cast: (obj: any) -> Account?, Destroy: (self: Account) -> (), HasTag: (self: Account, tag: string) -> boolean, _init: (self: Account, opening: number) -> (), Deposit: (self: Account, amount: number) -> (), CanAfford: (self: Account, price: number) -> boolean }
return Account :: AccountClass
```

method ของคุณอยู่ตรงที่คุณเขียน บรรทัดต่อบรรทัด เหนือขึ้นไป ในบรรทัดของส่วนหัว คือตารางของ class ใต้เครื่องหมายคือสิ่งที่คุณไม่ต้องเขียนเอง: type ที่ export (ไม่มี `History` เพราะเป็น private), constructor รวมทั้ง `is` และ `cast`

## การสืบทอด {#inheritance}

```mint check id=savings project=inherit
--!strict
className Savings
extends Wallet

var Rate: number = 0.02

override func Describe(): string
    return super.Describe() .. " (savings)"
end

func AddInterest()
    Balance += Balance * Rate
end
```

```mint check id=wallet project=inherit
--!strict
className Wallet

var Balance: number = 0

func Describe(): string
    return "balance " .. Balance
end
```

class หนึ่งตัวมี class แม่ได้หนึ่งตัว ต้องใช้ `override` เมื่อจะแทนที่ method และ `super.Method(...)` เรียก method ของ class แม่ โดยใช้จุด สำหรับการนำกลับมาใช้ซ้ำข้าม class ที่ไม่เกี่ยวข้องกัน [component](./components) มักเป็นเครื่องมือที่เหมาะกว่า

## สิ่งที่ต้องระวัง {#watch-for}

- **เรียก `Destroy`** อ็อบเจกต์ที่มี handler หรือ `maid` จะถือการเชื่อมต่อไว้จนกว่าจะถูกทำลาย
- **ห้ามใช้ชื่อซ้ำกับสมาชิก** ตัวแปร local หรือพารามิเตอร์ต้องไม่มีชื่อเดียวกับสมาชิก: `func SetBalance(Balance: number)` เป็นข้อผิดพลาด ให้ตั้งชื่อพารามิเตอร์เป็นอย่างอื่น
- **method ไม่ใช่ค่า** `button.Activated:Connect(Deposit)` ใช้ไม่ได้ ให้เขียน `function() Deposit(1) end`
- **`local function` ระดับบนสุดมองไม่เห็นสมาชิก** มันเป็น Luau ธรรมดาที่อยู่นอก class ให้ใช้ `private func` เมื่อต้องใช้อ็อบเจกต์
- **ระบุ type ของตาราง** `var Items := {}` อนุมาน type ของสมาชิกไม่ได้ ให้เขียน `var Items: { string } = {}`

## ตรวจสอบแล้ว {#verified}

การคอมไพล์ของทุกอย่างด้านบนถูกครอบคลุมด้วยการทดสอบของชุดตรวจ และด้วยบล็อกของหน้านี้เอง ตัวอย่าง `combat` ซึ่งสร้างจาก class แบบนี้ เจ้าของโปรเจกต์เคยรันใน Roblox Studio แล้ว เช่นเดียวกับการตรวจว่าบรรทัดของข้อผิดพลาดใน Studio คือบรรทัดของไฟล์ `.mint` ดู[สถานะการตรวจสอบ](../project/verification#classes)
