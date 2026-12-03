---
translationOf: guide/index.md
sourceHash: a95aff9509163a99
reviewed: false
---

# คู่มือ

หนึ่งคู่มือต่อหนึ่งงาน ทุกคู่มือมีรูปแบบเดียวกัน: ปัญหา วิธีแก้ด้วย Mint ที่เล็กที่สุด สิ่งที่คอมไพล์ออกมา สิ่งที่ต้องระวัง และสิ่งที่ตรวจสอบแล้ว

**ตัวภาษา**

- [service ของ Roblox](../reference/services): service ของ Roblox ที่ class ประกาศได้ และกฎด้าน side
- [การเขียน class](./classes): field, method, การสร้างอ็อบเจกต์ และการสืบทอด
- [System](./systems): singleton ที่มีการเริ่มต้นและการปิดตัว
- [Component และการประกอบ](./components): การนำกลับมาใช้ซ้ำโดยไม่ต้องสืบทอด
- [signal และ event](./signals): event ของคุณเอง และของเอนจิน
- [tag](./tags): ติดป้ายอ็อบเจกต์แล้วค้นหากลับมา
- [การใช้ pool](./pooling): นำอ็อบเจกต์กลับมาใช้ใหม่แทนการสร้างใหม่
- [Timer, tween และ spring](./timers): ตัวช่วยสามตัวที่มีมาให้

**plugin**

- [Input](./input): action ที่มีชื่อบน client
- [remote](./remotes): การเรียกแบบมี type ระหว่าง server กับ client
- [field ที่ replicate](./replicated-fields): สถานะของ server ที่ client อ่านได้
- [view ฝั่ง client](./views): อ็อบเจกต์ฝั่ง client สำหรับอ็อบเจกต์ฝั่ง server ที่ replicate ทุกตัว

**การทำงานกับ Mint**

- [การ debug](./debugging): ข้อความวินิจฉัย รายงานข้อผิดพลาด และ source map
- [ความเข้มงวดและ lint](./lints): ตรวจมากแค่ไหน และเลือกอย่างไร
- [ตั้งค่า editor](./editor): Zed, LSP client ตัวใดก็ได้ และ VS Code

**มาจากที่อื่น**

- [สำหรับคนที่มาจาก Luau](./from-luau)
- [สำหรับคนที่มาจาก GDScript](./from-gdscript)

บล็อกโค้ด `mint` ทุกบล็อกในคู่มือเหล่านี้ถูกคอมไพล์โดยชุดตรวจของโปรเจกต์ บล็อกของ Luau ที่สร้างขึ้นคือผลลัพธ์จริงของคอมไพเลอร์ หัวข้อ "ตรวจสอบแล้ว" ท้ายแต่ละคู่มือบอกว่าหลักฐานไปถึงระดับไหน: การทดสอบ การรันแบบ headless ใน Lune หรือการทดลองใน Roblox Studio ที่มีบันทึก [สถานะการตรวจสอบ](../project/verification) มีรายละเอียด
