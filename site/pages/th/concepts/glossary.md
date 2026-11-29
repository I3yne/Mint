---
translationOf: concepts/glossary.md
sourceHash: f92d74fc23f52e00
reviewed: false
---

# อภิธานศัพท์

คำที่เว็บไซต์นี้ใช้ พร้อมความหมายที่ใช้ในที่นี้ คำศัพท์เฉพาะของ Mint คงไว้เป็นภาษาอังกฤษในหน้าภาษาไทย เพื่อให้ตรงกับสิ่งที่คุณพิมพ์ในโค้ดและเห็นในข้อความของเครื่องมือ

| คำ | ความหมาย |
|---|---|
| **bootstrap** | สคริปต์ที่สร้างขึ้นของแต่ละฝั่ง (`MintBootstrap`) ซึ่งโหลด class และรันลำดับการเริ่มต้น |
| **class** | สิ่งที่ไฟล์ `.mint` ประกาศ: field, method, signal และ handler คอมไพล์เป็นโมดูล Luau ที่มี metatable |
| **client view** | อ็อบเจกต์ฝั่ง client ที่ถูกสร้างสำหรับ replica แต่ละตัวของ class ฝั่ง server ประกาศด้วย `@bind` |
| **component** | ไฟล์ที่มี `extends Component`: ส่วนที่นำกลับมาใช้ซ้ำได้ ซึ่ง `use` คอมไพล์รวมเข้าไปใน class อย่าสับสนกับ `@component` ซึ่งผูกอ็อบเจกต์กับ Instance ของ Roblox ที่มี tag |
| **debug build, release build** | ผลลัพธ์สองแบบของซอร์สเดียวกัน debug เพิ่มการตรวจและรายงาน ส่วน release ไม่มีสิ่งเหล่านั้น |
| **facade** | โมดูลที่สร้างขึ้น ซึ่งฝั่งหนึ่งใช้มองเห็น class ของอีกฝั่ง: remote ของมัน หรือ replica ของมัน |
| **gate** (ชุดตรวจ) | การตรวจเต็มรูปแบบของ repository คือ `scripts/check-all.sh` ทุกอย่างที่เว็บไซต์นี้บอกว่า "ตรวจแล้ว" ถูกตรวจที่นี่ |
| **generated Luau** (Luau ที่สร้างขึ้น) | Luau ที่การ build เขียนลงใน `out/` |
| **handler** | สมาชิกที่ประกาศด้วย `on`: โค้ดที่ทำงานเมื่อ signal หรือ event ถูก fire |
| **header** (ส่วนหัว) | บรรทัดที่อยู่ด้านบนของไฟล์ `.mint` ซึ่งอธิบาย class ทั้งตัว (`className`, `extends`, `tags`) |
| **lint** | การตรวจที่โปรเจกต์เลือกระดับได้: `allow`, `warn`, `deny` หรือ `forbid` |
| **Lune** | runtime ของ Luau แบบ headless การทดสอบของโปรเจกต์รันโค้ดที่สร้างขึ้นในนั้น โดยใช้ตัวแทนของ service ของ Roblox |
| **luau-lsp** | language server และตัววิเคราะห์ของ Luau ซึ่ง Mint ใช้ตรวจ type |
| **maid** | ตัวเก็บกวาดที่ใช้ได้ภายใน class สิ่งที่มันถืออยู่จะถูกเก็บกวาดเมื่ออ็อบเจกต์ถูกทำลาย |
| **plugin** | ส่วนขยายของคอมไพเลอร์ที่เปิดใช้ใน `mint.config`: `input`, `component`, `replication` |
| **pool** | ที่เก็บอ็อบเจกต์ที่ถูกทำลายแล้วของ class แบบ `pooled` เพื่อนำกลับมาใช้ใหม่ |
| **ready phase** (ช่วง ready) | ขั้นตอนแบบ asynchronous หลังการสร้างอ็อบเจกต์ ซึ่ง field ที่เป็น `@ready` ถูกตั้งค่า handler ถูกเชื่อมต่อ และ `_ready` ทำงาน |
| **remote** | `static func` ที่มี `@remote` กำกับ เรียกได้จากอีกฝั่ง |
| **replica** | สำเนาแบบอ่านอย่างเดียวบน client ของอ็อบเจกต์ฝั่ง server ที่ replicate |
| **replicated field** | field ที่มี `@replicated` กำกับ: ค่าของมันถูกส่งไปยัง client ทุกเครื่อง |
| **Rojo** | เครื่องมือที่ซิงก์ไฟล์บนดิสก์เข้า Roblox Studio |
| **runtime** | โมดูล Luau ที่ Mint คัดลอกลงใน `out/shared/Mint`: scheduler, signal, class ฐานของอ็อบเจกต์ และอื่น ๆ |
| **side** (ฝั่ง) | ที่ที่โค้ดทำงาน: `server`, `client` หรือ `shared` (ทั้งสองฝั่ง) |
| **signal** | event ที่มีชื่อของอ็อบเจกต์หรือ System ประกาศด้วย `signal` |
| **sitting** (การทดลองหนึ่งครั้ง) | หนึ่งช่วงเวลาที่เจ้าของโปรเจกต์รันการตรวจใน Roblox Studio และบันทึกผล |
| **source map** | ความสัมพันธ์ที่เก็บไว้ระหว่างตำแหน่งใน Luau ที่สร้างขึ้นกับตำแหน่งในไฟล์ `.mint` |
| **System** | ไฟล์ที่มี `extends System`: singleton ที่มีการเริ่มต้นและการปิดตัว |
| **tag** | ป้ายบนอ็อบเจกต์ของ Mint ประกาศด้วย `tags` หรือเพิ่มขณะเกมทำงาน |
