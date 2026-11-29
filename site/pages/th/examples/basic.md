---
translationOf: examples/basic.md
sourceHash: 67d6c183ed81984b
reviewed: false
---

# basic

โปรเจกต์ที่เล็กที่สุดซึ่งมีครบทั้งสามฝั่ง: class แบบ shared หนึ่งตัว class ฝั่ง server หนึ่งตัวที่เป็นเจ้าของอ็อบเจกต์ของ class นั้น และ class ฝั่ง client หนึ่งตัวที่ทดสอบ type ของมัน

```text
examples/basic/src/
  common/Score.mint           shared
  server/ScoreManager.mint    @server
  client/ScoreDisplay.mint    @client
```

ชื่อไดเรกทอรีมีไว้สำหรับผู้อ่านเท่านั้น ฝั่งถูกกำหนดจาก annotation

## class แบบ shared {#the-shared-class}

```mint file=examples/basic/src/common/Score.mint
--!strict
className Score
var points := 0

func Add(amount: number)
    points += amount
end

func Get(): number
    return points
end
```

`var points := 0` อนุมานเป็น `number` ไม่มีอะไรบอกว่า `Score` ทำงานที่ไหน มันจึงเป็น shared: server และ client แต่ละเครื่องได้สำเนาของโมดูลเป็นของตัวเอง และอ็อบเจกต์ของแต่ละฝั่งเป็นของฝั่งนั้น

## class ฝั่ง server {#the-server-class}

```mint file=examples/basic/src/server/ScoreManager.mint
--!strict
@server
className ScoreManager
var score := Score.new()

func Award(amount: number): number
    score:Add(amount)
    return score:Get()
end
```

`Score` ถูกใช้โดยเรียกชื่อ ไม่มี import `var score := Score.new()` สร้าง `Score` หนึ่งตัวสำหรับ `ScoreManager` ทุกตัว

## class ฝั่ง client {#the-client-class}

```mint file=examples/basic/src/client/ScoreDisplay.mint
--!strict
@client
className ScoreDisplay

func IsScore(value: any): boolean
    return value is Score
end
```

`value is Score` คือ[การทดสอบ type](../reference/language#type-tests)

## สิ่งที่การ build เขียนออกมา {#what-the-build-writes}

class แบบ shared:

```luau generated-file=examples/basic:shared/common/Score.luau
--!strict
local __mint_Object = require(script.Parent.Parent.Mint.Object); local Score = {} :: any; Score.__index = Score; Score.__mint = true; Score.Destroy = __mint_Object.Destroy; Score.HasTag = __mint_Object.HasTag;


function Score.Add(self: ScoreInternal, amount: number)
    self.points += amount
end

function Score.Get(self: ScoreInternal): number
    return self.points
end
-- [mint] generated
export type Score = { points: number, Destroy: (self: Score) -> (), HasTag: (self: Score, tag: string) -> boolean, Add: (self: Score, amount: number) -> (), Get: (self: Score) -> number }
type ScoreInternal = Score & {  }
function Score.new(): Score
    local self = (setmetatable({ points = 0 } :: any, Score) :: any) :: ScoreInternal
    return self
end
function Score.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Score or (type(mt) == "table" and mt.__parent == Score)
end
function Score.cast(obj: any): Score?
    if Score.is(obj) then return obj :: Score end
    return nil
end
type ScoreClass = { new: () -> Score, is: (obj: any) -> boolean, cast: (obj: any) -> Score?, Destroy: (self: Score) -> (), HasTag: (self: Score, tag: string) -> boolean, Add: (self: Score, amount: number) -> (), Get: (self: Score) -> number }
return Score :: ScoreClass
```

## วิธีรัน {#run-it}

```sh
mint build examples/basic
mint check examples/basic
```

`examples/basic/run.luau` รัน class ที่ build แล้วใน Lune และ `scripts/check-examples.sh` ทำทั้งหมดนี้ให้

## ตรวจสอบแล้ว {#verified}

ชุดตรวจ build ตรวจ type ด้วยตัวแก้ type ทั้งสองแบบของ luau-lsp และรันใน Lune ตัวอย่างนี้เองยังไม่เคยถูกเปิดใน Studio
