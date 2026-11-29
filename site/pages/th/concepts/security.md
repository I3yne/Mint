---
translationOf: concepts/security.md
sourceHash: d5cab9ad217884d3
reviewed: false
---

# replication กับความปลอดภัย

Mint สร้างท่อเชื่อมระหว่าง server กับ client ให้ แต่ไม่ได้ทำให้เกมปลอดภัย หน้านี้บอกให้ชัดว่าเส้นแบ่งอยู่ตรงไหน

## สิ่งที่ Mint ทำ {#what-mint-does}

**สำหรับ remote ที่ client เรียก:**

- runtime ตรวจ argument ทุกตัวกับ type ที่ประกาศไว้ก่อนที่ฟังก์ชันของคุณจะทำงาน: ตัวเลขต้องเป็นตัวเลข สตริงต้องเป็นสตริงที่ยาวไม่เกินขอบเขต array ต้องมีสมาชิกไม่เกินขอบเขต ค่าของ enum ต้องเป็นสมาชิกของ enum นั้น และ struct ต้องมี field ตามที่ประกาศ
- จำกัดอัตราการเรียกของผู้เล่นแต่ละคนต่อ remote แต่ละตัว (`remoteRate` ครั้งต่อ `remoteWindow` วินาที)
- การเรียกที่ไม่ผ่านการตรวจข้อใดข้อหนึ่งจะถูกทิ้ง ฟังก์ชันของคุณไม่ถูกเรียก และ `Net.Violation` ถูก fire เพื่อให้เกมตอบสนองได้
- ข้อผิดพลาดภายในฟังก์ชันของคุณจะถูกจับไว้ ไม่ไปถึงผู้เรียก และ request จะคืนค่า `nil`

**สำหรับ field ที่ replicate:**

- server ไม่รับสถานะจาก client เลย ไม่มีข้อความใดที่ client ใช้ตั้งค่า field ที่ replicate ได้

## สิ่งที่ Mint ไม่ทำ {#what-mint-does-not-do}

- **ไม่ตรวจว่าการเรียกสมเหตุสมผลหรือไม่** การเรียก `Shop.Buy("sword")` ที่ถูกรูปแบบ จากผู้เล่นที่ไม่มีเงิน ไม่ได้อยู่ใกล้ร้าน หรือส่งมาสามสิบครั้งต่อวินาทีโดยยังไม่เกินขีดจำกัดอัตรา จะไปถึงฟังก์ชันของคุณ ความเป็นเจ้าของ ราคา ระยะทาง cooldown และสถานะของเกม เป็นสิ่งที่คุณต้องตรวจเอง ในฟังก์ชัน บน server
- **ไม่ซ่อนอะไรเลย** field ที่ replicate ทุกตัวถูกส่งไปยัง client ทุกเครื่อง อย่า replicate ความลับ เช่น ของในกระเป๋าของผู้เล่นคนอื่น บทบาทที่ซ่อนอยู่ หรือคำตอบของปริศนา ค่าที่ client ไม่ควรรู้ต้องไม่อยู่ใน field ที่ replicate
- **ไม่ป้องกันหน่วยความจำของ client** replica เป็นตารางบนเครื่องของผู้เล่น ผู้ใช้โปรแกรมโกงอ่านได้ทั้งหมดและแก้สำเนาของตัวเองได้ สิ่งที่ client ถืออยู่ใช้เป็นหลักฐานของอะไรไม่ได้
- **ไม่ kick และไม่ ban** การละเมิดจะถูกรายงาน ส่วนนโยบายเป็นเรื่องของเกม
- **ไม่ยืนยันตัวตนเกินกว่าที่ Roblox ทำ** argument `player` คือตัวที่ Roblox แนบมากับ remote event
- **ทำให้ remote ที่เปิดไว้กลายเป็นไม่เปิดไม่ได้** `@remote` ทุกตัวของ class ฝั่ง server ถูก client เครื่องใดก็ได้ fire ได้ทุกเมื่อ ด้วย argument อะไรก็ได้ จึงควรประกาศเฉพาะสิ่งที่ client มีสิทธิ์ขอ

## หลักจำง่าย ๆ {#a-rule-of-thumb}

ให้มอง `@remote` ใน class ฝั่ง server เป็นเหมือน endpoint สาธารณะของเว็บ และมอง field ที่เป็น `@replicated` เป็นเหมือนข้อความบนหน้าเว็บสาธารณะ Mint ตรวจรูปร่างของคำขอและส่งหน้าเว็บให้ ส่วนคำขอควรได้รับอนุมัติหรือไม่ และข้อความควรเป็นสาธารณะหรือไม่ เป็นการตัดสินใจที่มีแต่คุณเท่านั้นที่ทำได้

```mint check id=secure plugins=replication
--!strict
@server
className Vault

static var Gold: number = 100
static var LastUse: { [Player]: number } = {}

@remote(amount = { min = 1, max = 10 })
static func Withdraw(player: Player, amount: number)
    -- Mint has checked: amount is a number from 1 to 10, and the rate limit.
    -- Everything below is the game's own check.
    local now = os.clock()
    if now - (LastUse[player] or 0) < 2 then
        return
    end
    if amount > Gold then
        return
    end
    LastUse[player] = now
    Gold -= amount
end
```

## อะไรที่ตรวจสอบแล้ว {#what-is-verified}

การตรวจความถูกต้อง การจำกัดอัตรา และการแยกข้อผิดพลาด ถูกครอบคลุมด้วยการทดสอบแบบ headless ใน Lune ใน Roblox Studio เจ้าของโปรเจกต์เคยรันสิ่งเหล่านี้ระหว่าง server กับ client จริง: payload ที่ถูกปฏิเสธ ขีดจำกัดอัตรา signal ของการละเมิด และข้อผิดพลาดใน handler ที่ไม่ออกจาก server ระหว่างการเขียนขั้นตอนสำหรับการทดลองครั้งนั้นพบช่องโหว่จริงหนึ่งจุด คือ argument แบบ struct ที่ถูกยอมรับแม้มี field เกินมา ซึ่งได้แก้ไขก่อนการรัน ยังไม่เคยมีการตรวจทานด้านความปลอดภัยโดยบุคคลอื่น และยังไม่เคยทดสอบกับเครื่องมือโกง ดู[สถานะการตรวจสอบ](../project/verification)
