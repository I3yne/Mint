---
translationOf: start/init.md
sourceHash: 72c0322a845a98be
reviewed: false
---

# `mint init` ในรายละเอียด

[โปรเจกต์แรกของคุณ](./first-project) คือทัวร์สิบนาที หน้านี้คือข้อมูลอ้างอิงของคำสั่ง: ไฟล์ทุกไฟล์ที่มันเขียน คำถามที่มันถามและลำดับของคำถาม ธง (flag) แต่ละตัวตอบคำถามใด เกิดอะไรขึ้นเมื่อไม่มี terminal และการรันที่ยกเลิกไปเปลี่ยนอะไร (ไม่เปลี่ยนอะไรเลย)

## ไฟล์ที่มันเขียน {#the-files-it-writes}

`mint init my-game` ตรวจสอบทุกอย่างก่อน และจะยังไม่เขียนอะไรจนกว่าทุกการตรวจสอบจะผ่าน ดังนั้นการเรียกที่ล้มเหลวจึงไม่ทิ้งโปรเจกต์ที่สร้างครึ่ง ๆ ไว้เบื้องหลัง สิ่งที่โปรเจกต์ใหม่ประกอบด้วย:

| Path | คืออะไร |
|---|---|
| `mint.config` | การตั้งค่าของโปรเจกต์ ทุกคีย์อยู่ที่ค่าเริ่มต้น ยกเว้น `analyzer` (`luau-lsp` ไม่ใช่ `tools/luau-lsp`), `definitions` (`definitions/globalTypes.d.luau`) และ `typeStrict = true` |
| `default.project.json` | โปรเจกต์ Rojo: `out/shared` อยู่ใต้ `ReplicatedStorage` (ในชื่อ `MintShared`), `out/server` อยู่ใต้ `ServerScriptService`, `out/client` อยู่ใต้ `StarterPlayerScripts`; บวกกับโฟลเดอร์ package ที่คุณเลือก map |
| `src/Hello.mint` | class แรก |
| `out/.luaurc` | ไดเรกทอรี out ต้องมีไฟล์นี้; การ build เขียนมันกลับมาเมื่อมันหายไป |
| `definitions/globalTypes.d.luau` | type definitions ของ Roblox สำหรับ luau-lsp |
| `.gitignore` | ละเว้น `/out/*` (ยกเว้น `out/.luaurc`), `/.mint/` และ build artifacts ของ Roblox |
| `Packages/.gitkeep` | เฉพาะเมื่อ choice ของ package map `Packages` (ดู [packages](../guide/packages-with-wally); ในการรัน `mint packages sync` ครั้งแรก `.gitkeep` จะถูกแจ้งโดยการสแกนโฟลเดอร์ Wally ระดับบนสุดว่าไม่ถูกรู้จักว่าเป็น output ของ Wally — ตอบ `y` ที่คำถามหรือลบ `Packages/.gitkeep` ก่อน) |
| `ManualPackages/.gitkeep` | เฉพาะเมื่อคุณตอบ yes (หรือส่ง `--manual-packages`) |

ถ้าไฟล์ใดที่มีอยู่แล้วทำให้การรันหยุดด้วย `already exists; refusing to overwrite` และจะไม่มีอะไรถูกเขียน

## คำถาม ตามลำดับ {#the-questions-in-order}

คำถามจะถูกถามเฉพาะเมื่อทั้ง stdin และ stdout เป็น terminal และไม่ได้ส่ง `--no-prompt` มา แต่ละคำถามถามซ้ำสูงสุดสามครั้ง; EOF (คุณเดินจากไป) จะยกเลิกการรันและไม่มีอะไรถูกสร้าง

1. **Which package manager should this project use?** — `1) none` (ค่าเริ่มต้น ตอบ `[1]`), `2) wally` ถามเฉพาะเมื่อมี package manager ลงทะเบียนกับ Mint (วันนี้คือ Wally) การเลือก Wally map `Packages` ใน `default.project.json` ให้อัตโนมัติ — ไม่มีคำถามสำหรับมัน — และสร้าง `Packages/` พร้อม `.gitkeep`; จากนั้น `wally init` จะถูกพยายามภายใต้ timeout 15 วินาที:
   - `wally init wrote wally.toml.` — เครื่องมือรันและเขียน manifest;
   - `wally init left a wally.toml in place; keeping it.` — เครื่องมือออกด้วยรหัสไม่ใช่ศูนย์ แต่ manifest ปรากฏ;
   - `<reason>; wrote a placeholder wally.toml — set name and registry, then run \`wally install\`.` — เครื่องมือหายไป เริ่มไม่ได้ ล้มเหลว หรือหมดเวลา placeholder คือค่าเริ่มต้นก่อน substitution ของ Wally เอง (docs ของมัน ดึงเมื่อ 2026-12-02) พร้อม `name` และ `registry` ให้แก้
2. **Create a ManualPackages folder?** `[y/N]` (ค่าเริ่มต้น **No**) — คำถาม package ข้อเดียว การตอบ yes สร้าง `ManualPackages/` map มัน และเพิ่ม `.gitkeep`

เมื่อเลือก Wally แล้ว สองบรรทัดหลังข้อความแจ้งการสร้างจะระบุชื่อ manifest และการ map ตัวอย่างเช่น (การรันจริงด้วย `wally` แบบ stand-in):

```text
Initialized Mint project in my-game
wally init wrote wally.toml.
default.project.json maps: Packages.
```

## ธง (flags) {#the-flags}

จาก `mint init --help`:

| Flag | ทำอะไร |
|---|---|
| `[directory]` | ที่ที่โปรเจกต์จะถูกสร้าง; ค่าเริ่มต้น: ไดเรกทอรีปัจจุบัน |
| `--packages none\|wally` | ตั้งค่า (หรือไม่ตั้ง) package manager ตอบคำถามผู้จัดการ; อะไรก็ตามที่ไม่ใช่ `wally` หมายถึง `none` |
| `--manual-packages` | สร้างและ map `ManualPackages` โดยไม่ถาม; ต้องใช้คู่กับ `--packages` (usage error ถ้าไม่มี) |
| `--no-prompt` | ไม่ถามคำถามใด ๆ; คำถามที่ไม่ได้ตอบใช้ค่าเริ่มต้น (manager: none; ManualPackages: No) |

Exit codes: `0` โปรเจกต์ถูกสร้าง; `2` การใช้งานผิด (ค่า `--packages` ที่ไม่ถูกต้อง, `--manual-packages` โดยไม่มี `--packages`), ไฟล์มีอยู่แล้ว หรือการเขียนล้มเหลว; `3` ข้อผิดพลาดภายในของคอมไพเลอร์

## เมื่อไม่มี terminal {#without-a-terminal}

จะไม่มีคำถามถูกถาม; ทุกคำถามที่ไม่ได้ตอบใช้ค่าเริ่มต้น หากไม่มีธงเลย ผลลัพธ์คือ layout แบบดั้งเดิม เหมือนที่ทุกประการกับที่ Mint เวอร์ชันก่อนหน้าเขียน (flow แบบโต้ตอบถูกเพิ่มเข้ามาโดยไม่เปลี่ยน path นั้น) `mint init my-game --packages wally` ยังคงรัน `wally init` แม้ไม่มี terminal ด้วย timeout แบบเดิมและการ fallback ไป placeholder แบบเดิม

## เมื่อเกิดข้อผิดพลาด {#when-something-goes-wrong}

- **มีไฟล์อยู่แล้ว** — `<path> already exists; refusing to overwrite`; exit `2`; ไม่มีอะไรถูกเขียน ลบหรือย้ายไฟล์ออกไป หรือเลือกไดเรกทอรีอื่น
- **ยกเลิกที่คำถาม (EOF)** — `cancelled before any answer was given; nothing was created` (ก่อนคำตอบของ manager) หรือ `cancelled before any file was created; nothing was created` (ที่คำถาม ManualPackages); exit `2`; ไม่มีอะไรถูกสร้าง
- **สามคำถามที่ไม่ได้รับคำตอบติดต่อกัน** — `no valid answer after 3 attempts`; ไม่มีอะไรถูกสร้าง
- **`wally init` หมดเวลาหรือล้มเหลว** — โปรเจกต์ถูกสร้าง; manifest เป็น placeholder พร้อม `name` และ `registry` ให้แก้ (ดูด้านบน) ความล้มเหลวไม่ยกเลิกโปรเจกต์
- **ยังไม่ใช่โปรเจกต์ Mint** — `mint init` ไม่ต้องการโปรเจกต์ที่มีอยู่แล้ว; มันสร้างโปรเจกต์เอง

## อ่านต่อ {#see-also}

[ติดตั้งเครื่องมือ](./tools) — เครื่องมือแต่ละตัวมีไว้ทำอะไรและติดตั้งอย่างไร [โปรเจกต์แรกของคุณ](./first-project) — ทัวร์นำทาง [Packages with Wally](../guide/packages-with-wally) — ทำอะไรต่อกับ `wally.toml` ที่มันเขียน [การแก้ปัญหา](./troubleshooting) — เมื่อคำสั่งบอกว่าหาบางอย่างไม่พบ
