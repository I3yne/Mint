---
translationOf: examples/explain.md
sourceHash: e23cc71d15860289
reviewed: false
---

# explain

place ที่มีเฉพาะ server สร้างขึ้นสำหรับการทดลองใน Studio หนึ่งครั้ง: Mint พิมพ์อะไรเมื่อ handler ล้มเหลว ใน debug build และใน release build และ debug build มีต้นทุนเท่าไร

## handler ที่ล้มเหลวตามสั่ง {#the-handler-that-fails-on-request}

```mint file=examples/explain/src/ProbeTicker.mint
@server
className ProbeTicker
var target: ProbeTicker?
var ticks: number = 0
var fault: number = 0

on Heartbeat(dt: number)
    ticks += 1
    if fault == 1 then
        fault = 0
        ticks = target.ticks + 1
    elseif fault == 2 then
        fault = 0
        error("probe failure 4711, raised on purpose")
    end
end
```

การตั้ง `fault` เป็น 1 ทำให้บรรทัด 11 อ่าน field ของ `target` ซึ่งเป็น nil การตั้งเป็น 2 จะโยนข้อผิดพลาดโดยตั้งใจที่บรรทัด 14 ความผิดพลาดที่บรรทัด 11 อยู่ในโปรเจกต์โดยเจตนา: `mint check examples/explain` รายงานมัน (`Value of type 'ProbeTicker?' could be nil`) และ `mint build` ก็ยัง build ได้ เพราะ Mint ไม่ตรวจ type

ไฟล์อื่น ๆ: `ProbeLoadA`, `ProbeLoadB`, `ProbeLoadC` จับเวลาอ็อบเจกต์ 2000 ตัวที่มี handler ของเฟรม ส่วน `ProbeBullet` (ใช้ pool) และ `ProbeEnemy` ทำให้เกิด lint ฝั่ง runtime สองตัวที่ `mint.config` ตั้งไว้:

```text
lint.use-after-destroy = warn
lint.double-destroy-pooled = deny
```

## วิธีรัน {#run-it}

```sh
mint build examples/explain --mode debug
rojo build examples/explain/studio.project.json -o explain-debug.rbxlx
mint build examples/explain --mode release
rojo build examples/explain/studio.project.json -o explain-release.rbxlx
```

เปิดไฟล์ใน Studio แล้วกด Run สคริปต์ทดสอบจะพิมพ์บรรทัด `RESULT` และสรุปผล

## ตรวจสอบแล้ว {#verified}

เจ้าของโปรเจกต์รันทั้งสองไฟล์ใน Roblox Studio (เฉพาะ server การทดลองหนึ่งครั้ง) ทั้งแปดรายการผ่านใน debug และใน release: รายงาน `MINT2001` สำหรับการ index ค่า nil และสำหรับการเรียก `error` lint ฝั่ง runtime สองตัวตามระดับของมัน ข้อความสั้นของ release build และการจับเวลา (209 ns ต่อการเรียก handler ใน debug และ 79 ns ใน release อ็อบเจกต์ 2000 ตัว รันหนึ่งครั้ง) ดู[การ debug](../guide/debugging) และ[สถานะการตรวจสอบ](../project/verification#debugging)
