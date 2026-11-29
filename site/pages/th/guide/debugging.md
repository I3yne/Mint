---
translationOf: guide/debugging.md
sourceHash: e475de91e12f5436
reviewed: false
---

# การ debug

Mint พยายามบอกคุณสามอย่างเกี่ยวกับปัญหา: มัน**อยู่ที่ไหน**ในไฟล์ `.mint` ของคุณ **สังเกตเห็นอะไร** และ Mint **มั่นใจแค่ไหน**เกี่ยวกับสาเหตุ มันไม่เดาสาเหตุแล้วนำเสนอเหมือนเป็นข้อเท็จจริง

## ตอน build {#at-build-time}

```mint error=MINT0320 id=typo
--!strict
className Wallet

var Balance: number = 0

func Deposit(amount: number)
    Balanse += amount
end
```

```text diagnostic=typo
error[MINT0320]: unknown name 'Balanse'; did you mean 'Balance'?
 --> src/Wallet.mint:7:5
  |
7 |     Balanse += amount
  |     ^^^^^^^
  |
  = possible causes (Mint cannot tell which applies; check each):
    - the name is misspelled
    - the local, member or class has not been declared
    - the class exists but is not visible from this side
    - it is a Roblox global or service that Mint's data does not list

error: 1 error reported
```

ข้อผิดพลาดมีรหัส ตำแหน่ง และมีวิธีแก้ (เมื่อกฎและสาเหตุแน่นอน) หรือรายการสาเหตุที่เป็นไปได้ (เมื่อ Mint รู้ไม่ได้ว่าข้อไหนตรง) `mint explain MINT0320` พิมพ์คำอธิบายแบบยาว และ[รายการข้อผิดพลาด](../reference/errors)มีทุกรหัสพร้อมระดับความแน่นอน

การ build ที่มีข้อผิดพลาดจะไม่เขียนอะไรเลย ข้อผิดพลาดทั้งหมดถูกแสดงในการรันครั้งเดียว เรียงตามไฟล์และบรรทัด

## ข้อผิดพลาดของ type {#type-errors}

Mint ไม่ตรวจ type `mint check` จะ build แล้วเรียก luau-lsp กับ Luau ที่สร้างขึ้น และรายงานสิ่งที่พบที่บรรทัดของไฟล์ `.mint` ในชื่อ `Luau.TypeError` และชื่อที่คล้ายกัน ใน [editor](./editor) สิ่งเดียวกันนี้เกิดขึ้นขณะที่คุณพิมพ์

## ขณะเกมทำงาน: debug build {#when-the-game-runs-debug-builds}

ใน debug build โค้ดที่ Mint เป็นผู้เริ่มจะถูกห่อไว้ ข้อผิดพลาดจึงกลายเป็นรายงานในหน้าต่าง Output:

```text
[MINT2001] Mint scheduler: a Heartbeat handler of Ticker raised an error
  where: src/Ticker.mint:7, in Ticker.Heartbeat
  error: out/shared/Ticker:7: attempt to index nil with 'ticks'
  possible causes (Mint cannot tell which applies; check each):
    - field `target` is declared `Ticker?` and is read on line 7; `ticks` is a member of that class
  traceback:
    out/shared/Ticker:7 function __on_Heartbeat_0
    out/shared/Mint/Scheduler:83 function dispatch
```

(ตัวอย่างจากรายการข้อผิดพลาดของ `MINT2001`)

- `where` คือไฟล์ `.mint` และบรรทัด
- `error` คือข้อความของ Luau VM โดยไม่เปลี่ยนแปลง
- `possible causes` แสดงสิ่งที่ Mint มองเห็นใน method นั้นซึ่งอาจเป็น nil หรือไม่ได้ตรวจ สาเหตุจริงอาจไม่ใช่ข้อใดเลยก็ได้ ถ้าข้อผิดพลาดถูกสร้างด้วย `error(...)` หรือ `assert` รายงานจะบอกว่า Mint ไม่มีคำใบ้

สิ่งที่ครอบคลุม:

| รหัส | เกิดใน |
|---|---|
| [`MINT2001`](../reference/errors#MINT2001) | handler ของเฟรม (`on Heartbeat` และตัวอื่น ๆ) |
| [`MINT2002`](../reference/errors#MINT2002) | handler ของช่วงเริ่มต้น |
| [`MINT2003`](../reference/errors#MINT2003), [`MINT2004`](../reference/errors#MINT2004) | การเริ่มต้นหรือการปิดตัวของ System |
| [`MINT2005`](../reference/errors#MINT2005) | handler ของ remote |
| [`MINT2006`](../reference/errors#MINT2006) | constructor หรือ `Destroy` ของ view ที่ผูกไว้ |

ในทุกกรณีเหล่านี้ข้อผิดพลาดถูกกักไว้: อ็อบเจกต์ handler และ System ตัวอื่นยังทำงานต่อ

**ไม่ครอบคลุม:** ข้อผิดพลาดในโค้ดที่ Mint ไม่ได้เป็นผู้เริ่ม เช่น callback ที่คุณส่งให้ `task.spawn` หรือ `task.delay` ฟังก์ชันที่เชื่อมกับ signal ด้วย `:Connect` หรือ method ที่ถูกเรียกจากสคริปต์ Luau ธรรมดา ข้อผิดพลาดเหล่านั้นเอนจินเป็นผู้พิมพ์ พร้อมบรรทัดของไฟล์ที่สร้างขึ้น หัวข้อถัดไปแปลงบรรทัดนั้นเป็นบรรทัดของไฟล์ `.mint`

## จาก traceback ใน Studio ไปยังบรรทัดของคุณ {#from-a-studio-traceback-to-your-line}

method รักษาเลขบรรทัดไว้ ดังนั้น `out/shared/Ticker:7` ใน traceback คือบรรทัด 7 ของ `Ticker.mint` เมื่อมันอยู่ภายใน method สำหรับกรณีอื่น:

```sh
mint map out/shared/Ticker.luau:7
```

พิมพ์ไฟล์ `.mint` บรรทัด และคอลัมน์ คำสั่งนี้ต้องการให้โปรเจกต์ถูก build แล้ว

## lint ฝั่ง runtime {#runtime-lints}

debug build ยังคอยดูเงื่อนไขบางอย่างที่ไม่ใช่ข้อผิดพลาดในตัวเอง เช่น การอ่าน field หลัง `Destroy` หรือการเรียก `Destroy` ครั้งที่สองกับอ็อบเจกต์จาก pool แต่ละตัวมีระดับที่คุณเลือกได้ ดู[ความเข้มงวดและ lint](./lints)

## release build {#release-builds}

release build ไม่มีรายงานและไม่มีการตรวจเหล่านี้เลย ซึ่งเป็นจุดประสงค์ของมัน ข้อผิดพลาดใน handler ของเฟรมยังถูกกักไว้ และพิมพ์หนึ่งบรรทัดที่ขึ้นต้นด้วย `Mint scheduler:` ให้ทำให้ปัญหาเกิดซ้ำใน debug build ก่อนจะศึกษามัน

## debug build มีต้นทุนเท่าไร {#what-a-debug-build-costs}

รายงานถูกเตรียมไว้ตอน build และถูกค้นเฉพาะเมื่อเกิดข้อผิดพลาด แต่การห่อเองมีต้นทุนด้านเวลาใน handler ของเฟรมทุกตัว ในการวัดเรื่องนี้ใน Studio ครั้งเดียวที่มี (อ็อบเจกต์ 2000 ตัว รันหนึ่งครั้ง) การเรียก handler หนึ่งครั้งใช้ 209 ns ใน debug build และ 79 ns ใน release build ดู[บันทึกด้านประสิทธิภาพ](../concepts/performance)ว่าตัวเลขนั้นหมายถึงอะไรและไม่ได้หมายถึงอะไร

## ตรวจสอบแล้ว {#verified}

รายงานถูกครอบคลุมด้วยการทดสอบแบบ headless ใน Lune ใน Roblox Studio (การทดลองหนึ่งครั้งที่มีเฉพาะ server ทั้ง debug และ release) เจ้าของโปรเจกต์เห็น `MINT2001` สำหรับการ index ค่า nil และสำหรับการเรียก `error(...)` เห็น lint ฝั่ง runtime สองตัวคือ `use-after-destroy` และ `double-destroy-pooled` และเห็นข้อความบรรทัดเดียวของ release build **ไม่เคยเห็นใน Studio:** `MINT2002` ถึง `MINT2006` lint ฝั่ง runtime ตัวอื่นทั้งหมด อะไรก็ตามบน client และข้อผิดพลาดที่ไม่ถูกจับ ดู[สถานะการตรวจสอบ](../project/verification#debugging)
