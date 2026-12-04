---
translationOf: start/first-project.md
sourceHash: 0c65c6fd630b4960
reviewed: false
---

# โปรเจกต์แรกของคุณ

จากศูนย์จนได้ class ที่ทำงานใน Roblox Studio คุณต้องมี `mint` ใน `PATH` ([ติดตั้ง](./index)) และสองขั้นตอนสุดท้ายต้องใช้ Rojo กับ luau-lsp ด้วย

หน้านี้ผ่านการทดสอบ: ชุดตรวจของโปรเจกต์รันคำสั่งด้านล่างในไดเรกทอรีว่าง เขียนไฟล์ตรงตามที่แสดงไว้ แล้วเทียบผลลัพธ์กับสิ่งที่หน้านี้บอก ถ้าขั้นตอนใดในหน้านี้ใช้ไม่ได้ ชุดตรวจจะไม่ผ่าน

## 1. สร้างโปรเจกต์ {#_1-create-the-project}

```sh firstrun
mint init my-game
cd my-game
```

`mint init` เขียนโปรเจกต์ขนาดเล็ก และไม่เขียนทับไฟล์ที่มีอยู่แล้ว:

| ไฟล์ | คืออะไร |
|---|---|
| `mint.config` | การตั้งค่าของโปรเจกต์: ทุกคีย์เป็นค่าเริ่มต้น ยกเว้น `analyzer`, `definitions` และ `typeStrict = true` |
| `default.project.json` | โปรเจกต์ของ Rojo: ไดเรกทอรีผลลัพธ์แต่ละอันไปอยู่ตรงไหนในเกม |
| `src/Hello.mint` | class แรก |
| `out/.luaurc` | ทำให้ luau-lsp ตรวจผลลัพธ์ในโหมด strict ถ้าไฟล์นี้หายไป การ build จะเขียนให้ใหม่ |
| `definitions/globalTypes.d.luau` | นิยาม type ของ Roblox สำหรับ luau-lsp |
| `.gitignore` | ไม่ให้ git ติดตามผลลัพธ์และแคช |

หน้า [mint init โดยละเอียด](./init) อธิบายคำถามที่ถาม ทุก flag และทุกอย่างบนดิสก์ ส่วน [Install the tools](./tools) อธิบายเครื่องมือที่ขั้นตอนข้างล่างนี้ต้องใช้และวิธีหาเครื่องมือเหล่านั้น

class ที่ถูกเขียนให้:

```mint check name=Hello project=first firstrun-same=src/Hello.mint
--!strict
className Hello

var message := "Hello, Mint!"

func GetMessage(): string
    return message
end
```

ไฟล์ `.mint` หนึ่งไฟล์คือหนึ่ง class ไฟล์นี้มี field หนึ่งตัวคือ `message` และ method หนึ่งตัวคือ `GetMessage` ภายใน method คำว่า `message` หมายถึง field ของอ็อบเจกต์นี้

## 2. Build {#_2-build}

```sh firstrun
mint build
```

```text firstrun-output
Compiled 1 class(es); reused 0 cached class(es); wrote 15 file(s).
out/shared/Mint/Explain.luau
out/shared/Mint/Mint.luau
out/shared/Mint/Object.luau
out/shared/Mint/Signal.luau
out/shared/Mint/vendor/LICENSE-SignalPlus.txt
out/shared/Mint/vendor/SignalPlus.luau
out/shared/Hello.luau
out/shared/Classes.luau
out/server/Classes.luau
out/client/Classes.luau
out/server/MintBootstrap.server.luau
out/client/MintBootstrap.client.luau
out/shared/MintBuildInfo.luau
Built 13 file(s).
```

class ของคุณกลายเป็น `out/shared/Hello.luau` มันอยู่ใน `shared` เพราะไม่ได้ระบุฝั่ง ทั้ง server และ client จึงใช้ได้ ส่วนที่เหลือคือสิ่งที่โปรเจกต์ Mint ต้องมีเพื่อทำงาน ได้แก่ โมดูลของ runtime ที่ใช้ (`out/shared/Mint/`) ทะเบียนของ class แยกตามฝั่ง (`Classes.luau`) และสคริปต์สองตัวที่เริ่มทุกอย่าง (`MintBootstrap`)

เปิด `out/shared/Hello.luau` ดู มันเป็น Luau ธรรมดา และ `func GetMessage()` อยู่บรรทัดเดียวกับในซอร์สของคุณ [Mint คอมไพล์อย่างไร](../concepts/compilation) อธิบายเหตุผล

## 3. เพิ่ม class ของคุณเอง {#_3-add-a-class-of-your-own}

สร้างไฟล์ `src/Greeter.mint`:

```mint check name=Greeter project=first firstrun=src/Greeter.mint
--!strict
@server
extends System
className Greeter
service Players

var Greeted: number = 0

on Startup()
    local hello = Hello.new()
    print(hello:GetMessage())
end

on Players.PlayerAdded(player: Player)
    Greeted += 1
    print("Welcome,", player.Name, "you are visitor", Greeted)
end
```

สิ่งใหม่ในไฟล์นี้:

- `@server` กำหนดให้ class อยู่บน server
- `extends System` ทำให้เป็น singleton: มี `Greeter` เพียงตัวเดียว ถูกสร้างตอนเริ่มเกม และคุณไม่ต้องเรียก `new` เอง
- `service Players` ทำให้ไฟล์นี้ใช้ service ชื่อ Players ได้โดยเรียกชื่อตรง ๆ
- `on Startup()` ทำงานหนึ่งครั้งเมื่อเกมเริ่มแล้ว ส่วน `on Players.PlayerAdded(...)` ทำงานทุกครั้งที่มีผู้เล่นเข้ามา
- `Hello.new()` ใช้ class อีกตัวหนึ่ง ไม่มีบรรทัด import เพราะ Mint หา class จากชื่อ

Build อีกครั้ง:

```sh firstrun
mint build
```

```text firstrun-tree=out
out/.luaurc
out/client/Classes.luau
out/client/MintBootstrap.client.luau
out/client/MintSchedule.luau
out/server/Classes.luau
out/server/Greeter.luau
out/server/MintBootstrap.server.luau
out/server/MintSchedule.luau
out/shared/Classes.luau
out/shared/Hello.luau
out/shared/Mint/Explain.luau
out/shared/Mint/Maid.luau
out/shared/Mint/Mint.luau
out/shared/Mint/MintSchedule.luau
out/shared/Mint/Object.luau
out/shared/Mint/Services.luau
out/shared/Mint/Signal.luau
out/shared/Mint/vendor/LICENSE-SignalPlus.txt
out/shared/Mint/vendor/LICENSE-Trove.txt
out/shared/Mint/vendor/SignalPlus.luau
out/shared/Mint/vendor/Trove.luau
out/shared/MintBuildInfo.luau
```

`Greeter.luau` อยู่ใต้ `out/server` ไฟล์ใหม่อื่น ๆ คือโมดูลของ runtime ที่ class ใหม่ต้องใช้: System รับ event และมี `maid` เป็นของตัวเอง การ build จึงเพิ่มตัวเข้าถึง service (`Services`) ตัวเก็บกวาด (`Maid` พร้อมไลบรารี Trove ที่มันห่อไว้และสัญญาอนุญาตของไลบรารีนั้น) และตารางของช่วงเริ่มต้น (`MintSchedule`) การ build จะคัดลอกเฉพาะโมดูลของ runtime ที่โปรเจกต์ใช้

ถ้าการ build พบข้อผิดพลาด จะพิมพ์ออกมาทั้งหมด แต่ละรายการมีไฟล์ บรรทัด และสิ่งที่ควรทำ และจะไม่เขียนอะไรเลย ลองดูได้: เปลี่ยน `Hello.new()` เป็น `Helo.new()` แล้ว build

## 4. ตรวจ type {#_4-check-the-types}

Mint ไม่ตรวจ type เอง `mint check` จะ build แล้วเรียก luau-lsp กับ Luau ที่สร้างขึ้น และรายงานสิ่งที่พบที่บรรทัดของไฟล์ `.mint`:

```sh firstrun needs=luau-lsp,rojo
mint check
```

```text firstrun-output
Mint check passed.
note: 15 known type errors in the unmodified vendored SignalPlus (out/shared/Mint/vendor/SignalPlus.luau) are not reported; see decisions D018 and D021
```

ในโปรเจกต์ใหม่ คำสั่งนี้ไม่พิมพ์คำเตือนและไม่พิมพ์ข้อผิดพลาด บรรทัด `note:` พูดถึง `SignalPlus` ซึ่งเป็นไลบรารี signal ที่ Mint นำมาใช้โดยไม่แก้ไข: luau-lsp พบข้อผิดพลาดด้าน type 15 รายการในไลบรารีนี้ ที่บรรทัดซึ่งโปรเจกต์บันทึกไว้แล้ว ข้อผิดพลาดเหล่านี้ไม่เกี่ยวกับโค้ดของคุณและคุณแก้เองไม่ได้ Mint จึงนับรวมไว้ในบรรทัดเดียวนั้นและไม่รายงานรายการใดเลย คำสั่งจบด้วยรหัส 0 แม้จะใส่ `--deny-warnings` ก็ตาม ถ้าพบปัญหาในโค้ดของคุณเอง รายงานจะระบุชื่อไฟล์ `.mint` ของคุณ

## 5. นำเข้า Roblox Studio {#_5-into-roblox-studio}

วิธีดูผลที่เร็วที่สุดคือ build ไฟล์ place แล้วเปิด

```sh firstrun needs=rojo
rojo build default.project.json -o my-game.rbxlx
```

เปิด `my-game.rbxlx` ใน Roblox Studio แล้วกด Play หน้าต่าง Output ควรแสดง:

```text
Hello, Mint!
Welcome, YourName you are visitor 1
```

ขั้นตอนสุดท้ายนี้ คือการเปิดไฟล์และอ่าน Output เป็นสิ่งเดียวในหน้านี้ที่ชุดตรวจทำไม่ได้ และยังไม่มีใครเปิดโปรเจกต์นี้ตรงตามนี้ใน Studio กลไกเดียวกัน (สคริปต์ bootstrap ที่รันช่วงเริ่มต้น) เคยรันใน Studio แล้วกับตัวอย่างของโปรเจกต์ ดู[สถานะการตรวจสอบ](../project/verification) ในการทำงานประจำวันคุณไม่ต้อง build ไฟล์ place ใหม่ทุกครั้ง ดูวิธีซิงก์สดได้ที่[นำเข้า Roblox Studio](./studio)

## ไปต่อที่ไหน {#where-to-go-next}

- [โครงสร้างโปรเจกต์และการ build](./layout): มีอะไรอยู่ในโปรเจกต์ และวิธี build ใหม่โดยอัตโนมัติ
- [การเขียน class](../guide/classes): คู่มือแรก
- [สำหรับคนที่มาจาก Luau](../guide/from-luau) ถ้าคุณเขียน Luau อยู่แล้ว
