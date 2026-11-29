---
translationOf: start/studio.md
sourceHash: 0c64f05eb749c166
reviewed: false
---

# นำเข้า Roblox Studio

Mint เขียนไฟล์ ส่วน [Rojo](https://rojo.space) เป็นตัวเปลี่ยนไฟล์ให้เป็น Instance ใน Studio หน้านี้ว่าด้วยขั้นตอนสุดท้ายนั้น

## อะไรไปอยู่ที่ไหน {#where-things-go}

`mint init` เขียนโปรเจกต์ของ Rojo ไว้ในไฟล์ `default.project.json` ดังนี้:

```json
{
  "name": "MintProject",
  "tree": {
    "$className": "DataModel",
    "ReplicatedStorage": { "MintShared": { "$path": "out/shared" } },
    "ServerScriptService": { "MintServer": { "$path": "out/server" } },
    "StarterPlayer": { "StarterPlayerScripts": { "MintClient": { "$path": "out/client" } } }
  }
}
```

| ผลลัพธ์ | ในเกม | ใครเห็น |
|---|---|---|
| `out/shared` | `ReplicatedStorage.MintShared` | server และ client |
| `out/server` | `ServerScriptService.MintServer` | เฉพาะ server |
| `out/client` | `StarterPlayer.StarterPlayerScripts.MintClient` | client แต่ละเครื่อง |

Mint อ่านไฟล์นี้เพื่อเขียนพาธของ `require` ให้ถูกต้อง ทั้งสองจึงต้องตรงกัน ถ้าคุณย้ายโฟลเดอร์ในโปรเจกต์ของ Rojo ให้ build ใหม่

## สองวิธีในการนำเข้า {#two-ways-to-get-there}

**ซิงก์สด** สำหรับงานประจำวัน ใช้เทอร์มินัลสองหน้าต่าง:

```sh
mint build --watch
```

```sh
rojo serve
```

จากนั้นเชื่อมต่อจาก plugin ของ Rojo ใน Studio เมื่อบันทึกไฟล์ `.mint` ระบบจะ build `out/` ใหม่ แล้ว Rojo จะส่งการเปลี่ยนแปลงไปยัง Studio

**ไฟล์ place** สำหรับดูผลเร็ว ๆ หรือส่งให้คนอื่น:

```sh
mint build
rojo build default.project.json -o my-game.rbxlx
```

## เพิ่ม Mint เข้าไปใน place ที่มีอยู่แล้ว {#adding-mint-to-an-existing-place}

เก็บ place ของคุณไว้ตามเดิม แล้วให้ Rojo จัดการเฉพาะสามโฟลเดอร์ของ Mint ไฟล์โปรเจกต์ด้านบนไม่แตะส่วนอื่นเลย สคริปต์ที่คุณมีอยู่สามารถ `require` โมดูลที่สร้างขึ้นได้เหมือน ModuleScript ทั่วไป เช่น `require(game.ReplicatedStorage.MintShared.Hello)`

มีเรื่องหนึ่งที่ควรรู้: อ็อบเจกต์ที่ถูกสร้างจากโค้ดที่ Mint ไม่ได้เป็นผู้เริ่ม ก็ยังเป็นอ็อบเจกต์ของ Mint แต่ข้อผิดพลาดในโค้ดแบบนั้นเอนจินจะเป็นผู้พิมพ์เอง รายงานของ [debug build](../guide/debugging) ครอบคลุมเฉพาะโค้ดที่ scheduler และ bootstrap ของ Mint เป็นผู้เรียก

## สิ่งที่มักทำให้แปลกใจใน Studio {#things-that-surprise-people-in-studio}

ทั้งหมดนี้มาจากการทดลองใน Studio ของโปรเจกต์เอง

- **Command Bar เป็นอีกโลกหนึ่ง** `require` ใน Command Bar ได้สำเนาของโมดูลเป็นของตัวเอง พร้อมสถานะของตัวเอง การอ่านตัวนับของโมดูล Mint จากตรงนั้นจะเห็นเป็นศูนย์ ทั้งที่เกมที่กำลังรันนับอยู่ ให้ดูสถานะจาก Script ในเกมแทน
- **วินาทีแรก ๆ หลังกด Play จะช้า** Studio หน่วงเฟรมในช่วงไม่กี่วินาทีแรกของการ Play เคยพบช่องว่างหนึ่งถึงสองวินาที ซึ่งกระทบตัวจับเวลาทุกชนิด รวมถึง `task.delay` ไม่ใช่เฉพาะของ Mint อย่าวัดอะไรในช่วงเวลานั้น
- **`out/` ที่ค้างเก่าจะรันโค้ดเก่า** ถ้าคุณสลับระหว่าง debug กับ release หรือดึงการเปลี่ยนแปลงมาใหม่ แล้ว Studio ทำงานเหมือนเวอร์ชันเก่า ให้ build อีกครั้ง `out/shared/MintBuildInfo.luau` บอกว่าไฟล์บนดิสก์เป็นแบบไหน
- **Rojo ไม่เก็บ attribute ที่คุณตั้งใน Studio บน Script ที่ซิงก์อยู่** หลังเชื่อมต่อใหม่ attribute จะหายไป
- **เมื่อใช้ Vinegar บน Linux** Studio มีหน่วยความจำให้ใช้น้อยกว่า ให้เพิ่ม client ทดสอบทีละเครื่อง

## อะไรที่เคยรันใน Studio {#what-was-run-in-studio}

บางส่วนของ Mint เจ้าของโปรเจกต์เคยรันใน Roblox Studio และจดบันทึกไว้ และบางส่วนยังไม่เคย [สถานะการตรวจสอบ](../project/verification) มีรายการทั้งหมด ไม่มีที่ใดในเว็บไซต์นี้บอกว่า "ใช้ได้ใน Studio" โดยไม่มีบันทึกแบบนั้นรองรับ
