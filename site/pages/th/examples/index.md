---
translationOf: examples/index.md
sourceHash: 6f068304e4dcca60
reviewed: false
---

# ตัวอย่าง

โปรเจกต์เจ็ดตัวในไดเรกทอรี `examples/` ของ repository แต่ละหน้าแสดงข้อความที่ตัดมาจากไฟล์จริง: ชุดตรวจจะไม่ผ่านเมื่อบล็อกในหน้านี้ไม่ตรงกับไฟล์ที่มันอ้างถึงอีกต่อไป

| ตัวอย่าง | แสดงอะไร | plugin | เจ้าของโปรเจกต์เคยรันใน Studio |
|---|---|---|---|
| [basic](./basic) | class แบบ shared ที่ถูกใช้โดย class ฝั่ง server และ class ฝั่ง client | ไม่มี | ไม่เคย |
| [shop](./shop) | remote ทั้งสองทิศทาง ที่มี enum และ struct เป็นพารามิเตอร์ | replication | เคย |
| [combat](./combat) | pool, tag, field แบบ reactive, signal, `match`, อินพุต และ class ที่ replicate | input, replication | เคย |
| [arena](./arena) | เกมขนาดเล็กที่ครบถ้วน: System, replication, view ที่ผูกไว้ และ component | input, replication | เคย ในรูปของโค้ดทดสอบ ไม่ใช่ในรูปของเกมที่เล่นจริง |
| [explain](./explain) | debug build รายงานอะไรเมื่อ handler ล้มเหลว | ไม่มี | เคย เฉพาะ server |
| [replication-measure](./replication-measure) | ชุดเครื่องมือสำหรับวัดปริมาณข้อมูลของ replication | replication | ไม่เคย |
| [plugin](./plugin) | plugin ที่คุณเขียนเองในโปรเจกต์: annotation หนึ่ง, hook สองตัว, provided module หนึ่ง | audit (อยู่ในตัวอย่าง) | ไม่เคย |

วิธี build ตัวอย่างใดก็ได้จาก repository ที่ clone มา:

```sh
mint build examples/combat
mint check examples/combat
rojo build examples/combat/default.project.json -o combat.rbxlx
```

ไฟล์ `mint.config` ของตัวอย่างชี้ไปยัง luau-lsp และไฟล์นิยามของ Roblox ที่เป็นสำเนาของ repository เอง (`../../tools/luau-lsp`) เมื่อคุณคัดลอกตัวอย่างไปไว้ที่อื่น ให้เปลี่ยน `analyzer` และ `definitions` หรือลบสองบรรทัดนั้นแล้ววาง `luau-lsp` ไว้ใน `PATH`

"เคยรันใน Studio" หมายถึงการทดลองของเจ้าของโปรเจกต์ที่มีบันทึก [สถานะการตรวจสอบ](../project/verification) บอกว่าเป็นครั้งไหน และอะไรที่ยังไม่ได้รัน
