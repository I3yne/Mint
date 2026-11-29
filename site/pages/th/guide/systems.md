---
translationOf: guide/systems.md
sourceHash: b48743f8be30212d
reviewed: false
---

# System

## ปัญหา {#the-problem}

บางสิ่งมีอยู่เพียงหนึ่งเดียว: ตัวจัดการรอบ ร้านค้า คะแนน ใน Luau สิ่งนี้คือโมดูลที่มีสถานะ บวกกับคำถามที่โมดูลมักทำให้เกิดเสมอ: ใคร `require` มันก่อน มัน yield ได้เมื่อไร โมดูลสองตัวที่ต้องใช้กันและกันตัวไหนเริ่มก่อน และเกิดอะไรขึ้นตอนปิดเกม

## วิธีแก้ที่เล็กที่สุด {#the-smallest-solution}

```mint check id=rounds
--!strict
@server
extends System
className Rounds
service Players

reactive var Number: number = 0
signal Started(number: number)

func _ready()
    print("rounds ready")
end

func Begin()
    Number += 1
    Started:Fire(Number)
end

on Players.PlayerAdded(player: Player)
    if Number == 0 then
        Begin()
    end
end

on Shutdown()
    print("last round was", Number)
end
```

`extends System` ทำให้ไฟล์เป็น singleton ทุกอย่างในนั้นเป็น static: ไฟล์อื่นเขียน `Rounds.Begin()` และ `Rounds.Number` และเชื่อมต่อด้วย `Rounds.Started:Connect(...)`

## ลำดับ {#order}

System ที่ใช้ System อื่นถือว่าพึ่งพา System นั้น และ Mint หาลำดับให้เอง:

```mint check id=scores project=deps
--!strict
@server
extends System
className Scores

var Total: number = 0

func _ready()
    task.wait(0.1)
    Total = 10
end
```

```mint check id=board project=deps
--!strict
@server
extends System
className Board

func _ready()
    print("the total is already", Scores.Total)
end
```

`Board` อ่าน `Scores` ดังนั้น `Scores` จะทำ `_ready` ให้เสร็จก่อน แม้ว่าจะมีการ yield ส่วน System ที่ไม่ขึ้นต่อกันจะเริ่มพร้อมกัน `mint build --verbose` พิมพ์ชั้นต่าง ๆ ออกมา System สองตัวที่ต้องใช้กันและกันเป็นข้อผิดพลาดของการ build ([`MINT0601`](../reference/errors#MINT0601)): ให้ย้ายสถานะที่ใช้ร่วมกันไปไว้ในตัวที่สาม หรือเชื่อมทั้งสองด้วย signal

ตอนปิดเกม ลำดับจะกลับกัน: `Board` ก่อน แล้วจึง `Scores`

## สิ่งที่คอมไพล์ออกมา {#what-it-compiles-to}

System กลายเป็นโมดูลที่คืนตารางหนึ่งตัวซึ่งมีฟังก์ชันและ field โดยไม่มี constructor ฟังก์ชันเริ่มต้นและฟังก์ชันปิดตัวของมันถูกลงทะเบียนโดยสคริปต์ bootstrap ที่สร้างขึ้น:

```luau generated=rounds out=server/MintBootstrap.server.luau
--!strict
-- [mint] generated bootstrap
local Mint = require(game:GetService("ReplicatedStorage").MintShared.Mint.Mint)
local _ = require(script.Parent.Classes)
local __mint_system_0 = (require(script.Parent.Rounds) :: any)
local __mint_schedule = require(game:GetService("ReplicatedStorage").MintShared.Mint.MintSchedule)
Mint.configure(__mint_schedule :: any)
if __mint_system_0.__mint_phase_PreStartup then Mint.registerPhase("PreStartup", "Rounds", __mint_system_0.__mint_phase_PreStartup) end
if __mint_system_0.__mint_phase_PostStartup then Mint.registerPhase("PostStartup", "Rounds", __mint_system_0.__mint_phase_PostStartup) end
local __mint_startup_layers = {
    { { name = "Rounds", run = __mint_system_0.__mint_phase_Startup or function() end }, },
}
local __mint_shutdown_layers = {
    { { name = "Rounds", run = __mint_system_0.__mint_phase_Shutdown or function() end }, },
}
game:BindToClose(function() Mint.runSystemShutdown(__mint_shutdown_layers, 25) end)
Mint.runPhases(10, __mint_startup_layers)
```

## สิ่งที่ต้องระวัง {#watch-for}

- **`_init` ของ System ต้องไม่ yield และต้องไม่แตะ System อื่น** มันทำงานเมื่อโมดูลถูก `require` ครั้งแรก ก่อนที่จะมีลำดับใด ๆ ให้ย้ายงานแบบนั้นไปไว้ใน `_ready`
- **`on Shutdown` มีเฉพาะบน server** และ System ทั้งหมดใช้งบเวลาร่วมกันหนึ่งก้อน (`shutdownTimeout` ค่าเริ่มต้น 25 วินาที)
- **การเริ่มต้นที่ช้าจะถูกรายงาน ไม่ได้ถูกหยุด** ชั้นที่ใช้เวลานานกว่า `startupWarnSeconds` จะพิมพ์คำเตือนที่ระบุชื่อ System ที่ยังทำงานอยู่
- **System ไม่มี `new` ไม่มี `Destroy` ไม่มี pool ไม่มี tag และไม่มี class ลูก**
- **field แบบ reactive ของ System จะ fire `Changed` สำหรับการเขียนค่าจากโค้ด Mint** รวมถึง `Rounds.Number = 5` ใน class อื่น ส่วนการเขียนค่าจาก Luau ธรรมดาจะไม่ถูกมองเห็น

## ตรวจสอบแล้ว {#verified}

ลำดับการพึ่งพา การเริ่มพร้อมกัน คำเตือน และการปิดตัว ถูกครอบคลุมด้วยการทดสอบแบบ headless ใน Lune ใน Roblox Studio เจ้าของโปรเจกต์เคยรัน System ที่ yield ใน `_ready` โดยมี System ที่พึ่งพามันรออยู่ และลำดับการปิดของทั้งสองเมื่อกด Stop ส่วน handler ที่ทำงานนานเกิน `shutdownTimeout` ยังไม่เคยรันใน Studio ดู[สถานะการตรวจสอบ](../project/verification#systems)
