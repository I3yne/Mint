---
translationOf: guide/use-luau-or-packages.md
sourceHash: 09735f38cb7e732f
reviewed: false
---

# ใช้ไฟล์ Luau หรือ package

มีอยู่สี่วิธีเท่านั้นที่จะนำ Luau ซึ่ง Mint ไม่ได้คอมไพล์เข้ามาในโปรเจกต์ของคุณ วิธีทั้งหมดถูกเรียงจากที่ support มากที่สุดไปน้อยที่สุด และทุกวิธีแคบกว่าที่คุณนึกไว้เสมอ ฉบับย่อ:

| เส้นทาง | ตรวจโดย `mint check` | ตรวจโดย `mint build` | มี type | สถานะ support |
|---|---|---|---|---|
| A. module แบบ `provides` ของ plugin | ใช่ (มันอยู่ใน output tree) | ไม่ (คัดลอกแบบ verbatim) | ไม่ | support |
| B. `local` ระดับ top-level ในไฟล์ `.mint` | ใช่ (path ผ่าน Rojo sourcemap) | **ไม่** | ไม่ | ทางผ่านแบบไม่เป็นทางการ |
| C. ไฟล์ `.luau` ธรรมดาใต้ `src/` | ใช่ (เหมือนกัน) | **ไม่** | ไม่ | ทางผ่านแบบไม่เป็นทางการ |
| D. tree ของ package manager ที่ map เข้า `default.project.json` | ใช่ (path ผ่าน sourcemap) | **ไม่** | ไม่ | ไม่ support, ยังไม่เคยตรวจสอบกับ Wally |

คอลัมน์ "ตรวจโดย `mint build`" เป็น **ไม่** ทั้งสี่วิธี: คอมไพเลอร์ไม่เคยรัน analyzer ระหว่าง build ถ้าคุณพึ่ง `mint check` ใน CI ทั้งสี่เส้นทางจะได้รับการตรวจ path แต่ถ้าไม่ ไม่มีเส้นทางไหนได้ตรวจเลย

## Route A: ส่งมันเป็น plugin (เส้นทางที่ support) {#route-a-ship-it-as-a-plugin-the-supported-route}

key `provides` ของ plugin เป็นวิธีเดียวที่จะให้ชื่อเข้าสู่การ resolve ชื่อของ Mint — จากนั้น module จะมองเห็นได้ด้วย bare name ในเนื้อความของทุก class พร้อมกฎฝั่ง (`MINT0901`–`MINT0903`) บังคับที่จุดใช้งาน ถ้าไฟล์ Luau ของคุณตั้งใจให้เป็นส่วนหนึ่งของโปรเจกต์ถาวร นี่คือเส้นทางของคุณ ดูที่ [เขียน plugin ของคุณเอง](./write-a-plugin)

## Route B: `local` ระดับ top-level ในไฟล์ `.mint` {#route-b-a-top-level-local-in-a-mint-file}

`local` statement, type และฟังก์ชันระดับ top-level ในไฟล์ `.mint` เป็น Luau ธรรมดาและถูกคัดลอกไปยังโมดูล output โดยไม่เปลี่ยนรูป (หลังบรรทัดประกาศ class):

```mint check id=routebproject
--!strict
className Hello
local Helper = require(script.Parent.util.Helper)
func Get(): number
	return Helper.answer()
end
```

- ชื่อ `Helper` ไม่มีความหมายกับ Mint เลย มันเป็นแค่ Luau ในไฟล์ output
- Mint ไม่เคยประเมิน require นั้น `mint build` สำเร็จไม่ว่า path จะเขียนว่าอะไร
- `mint check` ตรวจ instance path กับ Rojo project ของคุณจริง (`require` ที่อ้าง module ที่ไม่มีอยู่ จะล้มเหลวด้วย `Luau.TypeError: Unknown require: game/...` และ exit 1) มันยังเตือนเรื่อง unused local และ resolve ส่วนอื่นทั้งหมดในไฟล์ตามปกติ
- วาง `local` **หลัง** บรรทัดประกาศ class เสมอ ถ้าวางก่อนหน้า parser จะรายงาน `code outside func` ที่หัวประกาศ class
- require ต้องเป็นแบบ instance-relative (`script.Parent...`) หรือผ่าน Rojo tree — ไฟล์บนดิสก์ไม่สามารถเข้าถึงได้จาก Roblox ด้วย path อื่นใด

## Route C: ไฟล์ `.luau` ธรรมดาใต้ `src/` {#route-c-a-plain-luau-file-under-src}

ไฟล์ `.luau` ที่อยู่ที่ไหนก็ได้ใต้ `src/` จะถูกคัดลอกไปยัง output โดยสะท้อน path ของมันแบบ relative กับ `src/` **รวม component แรกด้วย**:

```text
src/util/Helper.luau            ->  out/shared/util/Helper.luau
src/shared/util/Helper.luau     ->  out/shared/shared/util/Helper.luau
src/server/util/Helper.luau     ->  out/shared/server/util/Helper.luau   (side comes from defaultSide, not the folder)
```

และ class ที่ต้องการใช้มันก็ใช้ Route B require มัน layout ของโฟลเดอร์ถูกสะท้อนเสมอ ไม่เคยถูกแปลความหมาย ฝั่งของ class ที่สร้างขึ้นถูกกำหนดโดย `@server`/`@client` และ `defaultSide` เท่านั้น ไฟล์นี้เป็น Luau ธรรมดา Mint ไม่สนใจเนื้อในของมัน และ analyzer มองมันเป็น ModuleScript ธรรมดา

## Route D: tree ของ package manager (แบบ Wally) — ไม่ support และยังไม่เคยตรวจสอบ {#route-d-a-package-manager-tree-wally-style-—-unsupported-and-unverified}

Mint ไม่มีระบบจัดการ dependency ทั่วไปและไม่มี `mint plugin add` และ `mint.config` ยังไม่มี key `packages` สำหรับ package ที่ใช้ร่วมกับ Wally หรือเก็บไว้ด้วยตัวเอง ให้ดู [ใช้ Package ร่วมกับ Wally](./packages-with-wally) หรือ [ใช้ Package ที่ไม่ได้มาจาก package manager](./packages-by-hand) — ทั้งสองหน้าครอบคลุม header `package` และ `mint-packages.json` หน้านี้ครอบคลุมเส้นทางสำหรับกรณีที่ไม่ได้ใช้คำสั่งเหล่านั้น สิ่งที่คุณทำได้ โดยรับความเสี่ยงเอง คือสิ่งที่โปรเจกต์ Roblox ที่เป็น Luau ล้วนๆ ทำกัน:

1. ติดตั้ง package ของคุณด้วย package manager ที่คุณเลือก ได้โฟลเดอร์ประมาณ `Packages/` ออกมา;
2. map โฟลเดอร์นั้นเข้า `default.project.json` เช่นภายใต้ `ReplicatedStorage`:
   ```json
   "ReplicatedStorage": { "MintShared": { "$path": "out/shared" }, "Packages": { "$path": "Packages" } }
   ```
3. require package ด้วย path แบบ instance-relative จาก `local` ของ Route B

layout ด้านล่างคือสิ่งที่ **Wally** สร้าง จาก source ของ installer ของมัน (`UpliftGames/wally`, `src/installation.rs` อ่านเมื่อ 2026-12-01 — ไม่ใช่จากความจำ และ Wally ไม่เคยถูกรันใน sandbox นี้; registry ของมันเข้าไม่ถึงจากที่นี่ เช่นเดียวกับ crates.io): dependency แบบ shared ไปอยู่ที่ `Packages/` แบบ server ไปที่ `ServerPackages/` แบบ dev ไปที่ `DevPackages/`; แต่ละ realm มี `_Index/<scope>_<name>@<version>/<name>/` พร้อมเนื้อหาของ package บวกกับ proxy ระดับ root `Packages/<Alias>.lua` (เป็น `.lua` ไม่ใช่ `.luau`) ในรูปแบบ:

```text
return require(script.Parent._Index["scope_name@1.2.3"]["name"])
```

ด้วย tree ที่จัดแบบนั้นพอดี `local` ระดับ top-level ในไฟล์ `.mint` resolve มันได้ ตรวจสอบแบบ end to end ในโปรเจกต์ทดลองแล้ว:

```mint no-check reason="requires a hand-assembled Packages tree; builds fine, verified by `mint check`, not by this snippet runner"
--!strict
className Hello
local Acme = require(script.Parent.Parent.Packages.acme)
func Get(): number

	return Acme.answer()
end
```

- `mint build`: สำเร็จไม่ว่า package จะมีอยู่หรือไม่ก็ตาม
- `mint check`: **ผ่าน** เมื่อ tree ถูกต้อง; ล้มเหลวด้วย `Luau.TypeError: Unknown require: game/ReplicatedStorage/Packages/typo_alias` (exit 1) เมื่อ alias ผิด — ตรวจสอบทั้งสองทางแล้ว
- ทั้งหมดนี้ไม่ใช่ฟีเจอร์ที่ Mint support: ไม่มีอะไรตรวจ layout นี้ proxy ถูกดูแลโดย package manager เอง `mint.config` ไม่รู้ว่าโฟลเดอร์นี้มีอยู่ และไม่มีใครเคยรันสิ่งนี้กับการติดตั้ง Wally จริงหรือ session ของ Roblox จริง ให้ถือว่า "เหมือน Luau ล้วนๆ ลึกขึ้นหนึ่งชั้น" ถ้าคุณต้องการ package ที่เชื่อถือได้ในโปรเจกต์ Mint ทางเลือกที่ตรงไปตรงมาในตอนนี้คือ vendor source ของ Luau (Route C) หรือ Route A

## แล้วการ require จากภายในไฟล์ `provides` ล่ะ? {#what-about-requiring-from-inside-a-provides-file}

ไฟล์ provides require สิบเอ็ด runtime module ตัวไหนก็ได้ด้วย marker `__MINT_REQUIRE_<Name>__` (ดูที่ [ตัวอย่าง plugin](../examples/plugin#the-runtime-module)) การ require provided module ของ *plugin ตัวอื่น* ไม่มี marker; การวางไฟล์ข้างกันใน `out/<side>/Mint/` ทำให้ relative require แบบ `require(script.Parent.Other)` ทำงานได้ตอน runtime แต่ไม่มีอะไรตรวจมัน และยังไม่เคยถูกรันในเกม — ให้ถือว่ายังไม่เคยตรวจสอบ
