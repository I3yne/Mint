---
translationOf: concepts/lifecycle.md
sourceHash: d6ed00d47e497fbc
reviewed: false
---

# lifecycle และลำดับการทำงาน

อะไรทำงานเมื่อไร: สำหรับอ็อบเจกต์หนึ่งตัว สำหรับทั้งเกมตอนเริ่มต้น ในทุกเฟรม และตอนปิดเกม

## อ็อบเจกต์หนึ่งตัว {#one-object}

```mint check id=life project=life
--!strict
className Turret

local function computeRange(): number
    task.wait()
    return 50
end

var Ammo: number = 0
@ready var Range: number = computeRange()

func _init(ammo: number)
    Ammo = ammo
end

func _ready()
    print("ready with range", Range)
end

on Heartbeat(dt: number)
    Ammo += 0
end

func _destroy()
    print("turret removed")
end
```

1. `Turret.new(10)` ตั้งค่า field เป็นค่าเริ่มต้นแล้วรัน `_init(10)` แบบ synchronous จากนั้น `new` คืนอ็อบเจกต์กลับมา `_init` ต้องไม่ yield
2. ช่วง ready ตามมาใน thread ใหม่: field ที่เป็น `@ready` ถูกคำนวณค่า (yield ได้) handler ของอ็อบเจกต์ถูกเชื่อมต่อ แล้ว `_ready` ทำงาน
3. นับจากนั้น handler ของอ็อบเจกต์จะทำงาน: handler ของเฟรมทำงานทุกเฟรม และ handler ของ signal ทำงานเมื่อ signal ถูก fire
4. `turret:Destroy()` รัน `_destroy` จากนั้นทำลายสิ่งที่อ็อบเจกต์เป็นเจ้าของ (field แบบ `has`) แล้วตัดการเชื่อมต่อ handler และเก็บกวาด `maid` การเรียก `Destroy` ครั้งที่สองไม่ทำอะไร

เมื่อมี component (`use`) `_init` และ `_ready` ของแต่ละ component จะทำงานก่อนของ host ตามลำดับในบรรทัด `use` การทำลายเป็นลำดับตรงข้าม: host ก่อน แล้วตามด้วย component ย้อนลำดับ

เมื่อใช้ `pooled` การเรียก `Destroy` จะคืนอ็อบเจกต์กลับเข้า pool และ `new` ครั้งถัดไปจะนำกลับมาใช้ใหม่: ตั้งค่าเริ่มต้นอีกครั้ง และรัน `_init` อีกครั้ง ถ้าอ็อบเจกต์ถูกทำลายและถูกนำกลับมาใช้ก่อนที่ช่วง ready จะทำงาน งานของช่วง ready ที่ค้างอยู่จะถูกทิ้ง

## การเริ่มต้น {#start-up}

สคริปต์ bootstrap ที่สร้างขึ้นของแต่ละฝั่ง (`MintBootstrap`) รันลำดับนี้หนึ่งครั้ง:

1. ลงทะเบียน remote และ view ฝั่ง client (`MintRemotes.load()`) เมื่อโปรเจกต์มี เพื่อให้สิ่งเหล่านี้มีอยู่ก่อนที่โค้ดช่วงเริ่มต้นของคุณจะทำงาน
2. `require` ทะเบียน ซึ่งโหลด class ทั้งหมด `_init` ของ System ทำงานเมื่อโมดูลของมันถูก `require`
3. handler ของ `on PreStartup` ทำงาน
4. `on Startup`: System เริ่มทำงานทีละชั้น System ที่ใช้ System อื่นจะเริ่มหลัง System นั้น ส่วน System ที่ไม่ขึ้นต่อกันจะเริ่มพร้อมกัน สำหรับแต่ละ System นั้น `_ready` ทำงานก่อน แล้วตามด้วย `on Startup` ของมันเอง handler ของ `on Startup` ใน class ธรรมดาก็ทำงานในช่วงนี้เช่นกัน
5. handler ของ `on PostStartup` ทำงาน
6. `Mint.started` กลายเป็น true และ `Mint.Started` ถูก fire
7. เมื่อใช้ plugin `replication` ตอนนี้ client จะบอก server ว่าพร้อมแล้ว และได้รับสถานะปัจจุบันของอ็อบเจกต์ที่ replicate ทุกตัว ดู[โมเดลของ replication](./replication)

ช่วงใดหรือชั้นใดของ System ที่ใช้เวลานานกว่า `startupWarnSeconds` (ค่าเริ่มต้น 10) จะทำให้เกิดคำเตือนที่ระบุว่าอะไรยังทำงานอยู่ `mint build --verbose` พิมพ์ชั้นต่าง ๆ ออกมา

เมื่อตั้ง `bootstrap = false` จะไม่มีการเขียนสคริปต์ bootstrap คุณต้อง `require` โมดูล `MintLifecycle` จาก `out/<side>/` เองแล้วเรียก `.load()` เรียก `MintRemotes.load()` หนึ่งครั้งต่อฝั่ง และเรียก `Mint.runPhases(...)`

## ทุกเฟรม {#every-frame}

อ็อบเจกต์ทั้งหมดของ class หนึ่งที่รับ event ของเฟรมเดียวกัน ใช้การเชื่อมต่อกับเอนจินร่วมกันเพียงหนึ่งการเชื่อมต่อ scheduler เรียก class ตามลำดับที่เคารพ `before`, `after` และ `priority` และภายใน class หนึ่งจะเรียก handler ของอ็อบเจกต์ที่ยังมีชีวิตอยู่ทีละตัว

ข้อผิดพลาดถูกแยกออกจากกัน: ข้อผิดพลาดใน handler หนึ่งไม่ทำให้ตัวอื่นหยุด debug build แยกเป็นรายอ็อบเจกต์และพิมพ์รายงาน ส่วน release build แยกเป็นรายชุดของ class ซึ่งถูกกว่า ตัวเลขอยู่ใน[บันทึกด้านประสิทธิภาพ](./performance)

## การปิดเกม {#shutdown}

`on Shutdown` มีบน server เท่านั้น bootstrap ลงทะเบียน `game:BindToClose` ไว้ เมื่อ server ปิด System จะปิดตัวในลำดับย้อนกลับของลำดับการเริ่มต้น โดย System ที่ไม่ขึ้นต่อกันทำงานพร้อมกัน งบเวลาเดียวคือ `shutdownTimeout` (ค่าเริ่มต้น 25 วินาที) ครอบคลุมทั้งลำดับ ส่วน Roblox เองให้เวลาประมาณ 30 วินาที ข้อผิดพลาดใน handler หนึ่งจะถูกรายงาน และตัวอื่นยังทำงานต่อ

## อะไรที่เคยเห็นใน Studio {#what-has-been-seen-in-studio}

สิ่งที่เจ้าของโปรเจกต์เคยรันใน Roblox Studio ตามที่บันทึกไว้ใน repository: ช่วงเริ่มต้นผ่าน bootstrap ช่วง ready ที่ `_ready` มีการ yield System ที่รอ System ที่มันพึ่งพา และลำดับการปิดของ System สองตัวที่ขึ้นต่อกันเมื่อกดปุ่ม Stop

ยังไม่เคยตรวจสอบใน Studio: handler ของการปิดเกมที่ใช้เวลานานกว่า `shutdownTimeout` เวลารวมของการปิดเกม การ kick ที่ server เป็นผู้สั่ง และการเก็บกวาดบน client เมื่อผู้เล่นตัดการเชื่อมต่อ [สถานะการตรวจสอบ](../project/verification) มีรายการแต่ละข้อพร้อมบันทึก
