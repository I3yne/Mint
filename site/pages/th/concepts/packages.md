---
translationOf: concepts/packages.md
sourceHash: ff9b8be2b72ce2e9
reviewed: false
---

# Packages

package คือ Luau module ที่ class `.mint` ใช้ โดย source ของมันอยู่ข้างนอก tree `src/` ของคุณ ใน Mint packages มาจาก **package manager** (วันนี้: [Wally](https://github.com/UpliftGames/wally)) หรือ **ด้วยมือ** และทั้งสองแบบถูกบันทึกไว้ในไฟล์เดียว: `mint-packages.json` หน้านี้อธิบาย model ทั้งสองคู่มือแบบ how-to คือ [ใช้ packages กับ Wally](../guide/packages-with-wally) และ [package ที่ไม่ได้มาจาก manager](../guide/packages-by-hand); รูปแบบไฟล์และรหัส error อยู่ใน [ข้อมูลอ้างอิง packages](../reference/packages)

::: warning
**`wally install` ลบและสร้าง `Packages/`, `ServerPackages/` และ `DevPackages/` ขึ้นมาใหม่** ทุกอย่างที่อยู่ข้างใน รวมถึงไฟล์ที่วางด้วยมือ จะถูกลบออกทันทีและกู้คืนไม่ได้ วาง package ที่ทำด้วยมือไว้ใน `ManualPackages/` (หรือโฟลเดอร์อื่นที่ Wally ไม่ได้เป็นเจ้าของ) Mint เตือนผ่าน `MINT1608` และสแกนทั้งสามโฟลเดอร์บน disk จากชื่อและชนิดของ entry ระดับบนสุดใน `mint packages sync`, `mint packages` และ `mint doctor` แต่ Mint ห้ามผู้ใช้รัน `wally install` เองไม่ได้
:::

## การ declare package {#declaring-a-package}

class `.mint` ระบุ packages ที่มันใช้ด้วย header `package` ทีละบรรทัดหรือเป็น block ชื่อใน header ต้องถูก declare ใน `mint-packages.json`; มิฉะนั้น build จะหยุดด้วย error unknown-package

```mint no-check reason="the snippet project has no mint-packages.json; the declaration only resolves in a project that has one (see examples/packages)"
package Greeter
```

และแบบ block (ชื่อละบรรทัด อนุญาตให้มี comma ท้าย อนุญาต comment และ block ว่างคือไม่ declare อะไร):

```mint no-check reason="the snippet project has no mint-packages.json, so a declared package would not resolve"
package {
    Greeter,
    -- a comment is fine here
    Promise,
}
```

แบบ one-name รับชื่อเดียวเท่านั้น ชื่อคือ alias ที่ package ถูกเรียกในไฟล์: ไฟล์ mapping สามารถ map ชื่อหนึ่งในโค้ด `.mint` (`alias`) ไปยังชื่ออีกชื่อหนึ่งใน manifest ของ manager (`from`) และไปยัง path ที่ต่างกัน

## package ไปถึง compiled code อย่างไร {#how-a-package-reaches-the-compiled-code}

Mint ไม่ bundle package เข้าไปใน output ของคุณ Luau ที่ generate ออกมา require package ด้วย path ผ่าน Rojo tree ที่คุณตั้งค่าไว้ สำหรับโปรเจกต์ตัวอย่างใต้ `examples/packages/` module ที่คอมไพล์แล้วมีเนื้อหาดังนี้ ตรงตัว:

```luau generated-file=examples/packages:shared/common/GreetUser.luau lines=4-5
local Greeter = require(script.Parent.Parent.Parent.Lib.Greeter);
local Promise = require(script.Parent.Parent.Parent.Packages.Promise);
```

บรรทัดนั้นถูกผลิตจาก `mint-packages.json` (`$path` ถูก map ไปยังตำแหน่งของมันในไฟล์ project ของ Rojo) — Mint ไม่ evaluate package และ `mint build` สำเร็จไม่ว่า package จะมีอยู่บน disk หรือไม่ `mint check` คือสิ่งที่พิสูจน์ว่า path resolve: มันตรวจ generated requires กับ Rojo sourcemap ด้วย alias ที่ผิดมันล้มเหลวด้วย `Luau.TypeError: Unknown require` (exit 1); ด้วย alias ที่ถูกต้องมันผ่าน

## `mint-packages.json` {#mint-packages-json}

JSON object เดียวที่ root หนึ่ง entry ต่อหนึ่ง alias Mint เขียนไฟล์นี้ (`mint packages sync`) คุณแก้ได้ และทุกการแก้ของคุณถูกเก็บไว้: sync ไม่เขียนทับ entry ที่คุณแก้ด้วยมือ (rename, `$path`, `realm`, `dev`) การไม่มีไฟล์ไม่ใช่ error; คำสั่งต่าง ๆ บอกแบบนั้นและระบุชื่อ `mint packages sync`

```json
{
  "Promise": {
    "$path": "Packages/Promise.lua",
    "from": "Promise",
    "realm": "shared",
    "source": "wally"
  }
}
```

| Key | ความหมาย | ใครเขียน |
|---|---|---|
| `$path` | module ที่จะ require สัมพัทธ์กับ root ของโปรเจกต์ | sync (จาก layout ของ manager); คุณแก้ได้ |
| `source` | `"manual"` สำหรับ package ที่คุณเก็บด้วยมือ หรือชื่อของ manager (`"wally"`) | ถูกกำหนดตายตัวตามที่ entry ถูกสร้าง; คุณแก้ได้ |
| `from` | dependency key ใน manifest ของ manager ให้ sync รู้จัก alias ที่ถูกเปลี่ยนชื่อโดยผู้พัฒนา | sync; ไม่มีสำหรับ manual entries; คุณแก้ได้ |
| `realm` | `"shared"` (ค่าเริ่มต้น) หรือ `"server"` สำหรับ package `server` ใช้ได้เฉพาะจาก class ฝั่ง server; คอมไพเลอร์ปฏิเสธ class ฝั่ง client หรือ shared ที่ declare มัน ([MINT1606](../reference/errors#MINT1606)) | sync (จากตาราง realm ใน manifest); คุณแก้ได้ |
| `dev` | ทำเครื่องหมาย entry ที่มาจาก development dependencies ของ manager Mint ไม่ sync dev dependencies เลย (D194) ดังนั้นอันนี้ไม่เคยปรากฏจาก sync | ไม่มีใคร ในเวอร์ชันนี้ |

ไฟล์นี้เป็นแบบ strict: JSON ที่ไม่ถูกต้อง, alias ซ้ำ, key ที่ไม่รู้จัก, type ที่ผิด, alias ที่ไม่ใช่ identifier ที่ถูกต้อง หรือ `$path` ที่ไม่มีอยู่ ล้วนเป็น error แบบ locate ได้ ([MINT1601](../reference/errors#MINT1601)–[MINT1607](../reference/errors#MINT1607); path ที่หายไปคือ [MINT1602](../reference/errors#MINT1602)) ไม่มีอะไรถูกเดาและไม่มี entry ใดถูกซ่อมเงียบ ๆ

โฟลเดอร์ไหนคือ package อยู่ในโฟลเดอร์ใด?

| Folder | ใครเป็นเจ้าของ | ใครเขียน |
|---|---|---|
| `Packages/` | Wally (shared dependencies) | `wally install` — ถูกลบและสร้างใหม่ทุกครั้ง |
| `ServerPackages/` | Wally (server dependencies) | `wally install` — ไม่ถูกสร้าง map หรือจัดการโดย Mint เลย |
| `DevPackages/` | Wally (dev dependencies) | `wally install` — ไม่ถูก sync โดย Mint เลย |
| `ManualPackages/` | คุณ | คุณ; Mint map มันเมื่อร้องขอและไม่เขียนข้างในมันเลย |

## Realms {#realms}

Wally dependencies คือ `[dependencies]` (shared — มีอยู่ทั้งสองฝั่ง) หรือ `[server-dependencies]` (server-only) Mint ส่งต่อ realm เข้าไปในไฟล์ mapping (`realm`) และคอมไพเลอร์บังคับใช้มัน: class ที่อยู่ผิดฝั่งที่ declare package ฝั่ง server คือ error ไม่ใช่ warning dev dependencies ถูกดรอปที่ sync พร้อมบรรทัดเดียวบอกจำนวนที่ถูกข้าม

## เครื่องมือทำอะไร เมื่อไหร่ {#what-the-tools-do-and-when}

| Command | อ่าน | เขียน | รัน `wally install`? |
|---|---|---|---|
| `mint build` | ไฟล์ mapping | ไม่มีอะไรเกี่ยวกับ package | ไม่เคย |
| `mint check` | ไฟล์ mapping | ไม่มีอะไร | ไม่เคย |
| `mint lsp` | ไฟล์ mapping | ไม่มีอะไร | ไม่เคย |
| `mint doctor` | `wally.toml`, ไฟล์ mapping และโฟลเดอร์ Wally ระดับบนสุด (warnings เท่านั้น) | ไม่มีอะไร | ไม่เคย |
| `mint setup` | ไม่มีอะไรของคุณ | ไม่มีอะไร | ไม่เคย |
| `mint packages` | `wally.toml`, ไฟล์ mapping และโฟลเดอร์ Wally ระดับบนสุด (warnings เท่านั้น) | ไม่มีอะไร | ไม่เคย |
| `mint packages sync` | `wally.toml`, ไฟล์ mapping และโฟลเดอร์ Wally ระดับบนสุด | ไฟล์ mapping (แบบ atomic) และด้วยคำตอบ yes ของคุณกับ project ของ Rojo | **ใช่ ทุกครั้งก่อนเขียน `mint-packages.json`** — เว้นแต่ `--check`, `--no-install`, ไม่มี `wally.toml`, ไม่มี `wally` บน `PATH` หรือ [data-loss scan](../reference/packages#the-data-loss-guard-mint-packages-sync) ตอบ no |
| `mint packages sync --check` | `wally.toml`, ไฟล์ mapping และโฟลเดอร์ Wally ระดับบนสุด | ไม่มีอะไร | ไม่เคย (`--check` เป็น read-only ทุกประการ) |

เมื่อ `wally` หายไปจาก `PATH`, เริ่มทำงานไม่ได้ หรือจบด้วยรหัสที่ไม่ใช่ศูนย์ `mint packages sync` จะพิมพ์ warning พร้อมคำสั่ง, working directory, lookup หรือ executable ที่ใช้, `PATH` ที่ค้นหา, output ของ Wally, หมายเหตุว่าความล้มเหลวนี้ไม่ได้พิสูจน์ว่า Wally หายไปจากเครื่อง และคำแนะนำให้รัน `wally install` เอง — จากนั้นยังคงเขียน `mint-packages.json` โดยไม่เปลี่ยน exit code

## ลำดับขั้นตอนใน `mint packages sync` {#order-of-operations-in-mint-packages-sync}

1. ค้นหา root ของโปรเจกต์และตรวจสอบ `mint.config`;
2. อ่าน `wally.toml` (ถ้าไม่มี ให้ข้ามข้อ 4 ถึง 7 จัดการ manual entries ตามปกติ และระบุว่าไม่มี `wally.toml` จึงไม่มีอะไรถูกติดตั้ง);
3. อ่าน `mint-packages.json` ที่มีอยู่โดยข้ามการตรวจ link-path ที่หายไป (`MINT1602`) — ถ้าไฟล์อ่านไม่ได้หรือไม่ถูกต้องเชิงโครงสร้าง (`MINT1601`, `MINT1603`) ให้หยุด **ก่อน** การสแกนหรือการติดตั้งใด ๆ และบอกว่า sync ไม่สามารถ merge เข้าไปได้และไม่มีอะไรถูกรันหรือเขียน;
4. สแกน `Packages/`, `ServerPackages/` และ `DevPackages/` แบบไม่ recursive จากชื่อและชนิดของ entry ระดับบนสุดเท่านั้น: ข้าม `_Index/` โดยไม่เข้าไปอ่านข้างใน ยอมรับ `<alias>.lua` และ `<alias>.luau` แบบตรงตัวพิมพ์ใหญ่-เล็กตามตาราง `wally.toml` ของ realm นั้น ไม่เปิดอ่านไฟล์หรือเข้าไปในโฟลเดอร์ย่อย และติดป้าย entries ที่ declare เป็น `manual` ใน `mint-packages.json` (`MINT1608`);
5. หากพบ entries ที่ไม่รู้จัก ให้พิมพ์เตือนแยกตามโฟลเดอร์ (รายการที่มีป้ายขึ้นก่อน) ระบุว่า Mint ห้ามการรัน `wally install` ด้วยมือในภายหลังไม่ได้ แนะนำ `ManualPackages/` และถาม `run wally install anyway? [y/N]` ที่ interactive terminal (ค่าเริ่มต้น **No**) หรือข้ามการติดตั้งในโหมด non-interactive;
6. รัน `wally install` ในไดเรกทอรีของ `wally.toml` (ข้ามเมื่อใช้ `--check`, `--no-install` หรือเลือก No ในข้อ 5; เป็นเพียง warning หากล้มเหลว);
7. ตรวจว่ามี `<alias>.lua` หรือ `<alias>.luau` สำหรับแต่ละ Wally dependency ที่ถูก map หรือไม่ (โดยไม่ดูข้างใน `_Index/` เลย) และแสดง link files ที่หายไปใน `note:` แบบไม่ทำให้ล้มเหลว;
8. merge และเขียน `mint-packages.json` แบบ atomic (คง manual entries, การเปลี่ยนชื่อ และการแก้ `$path` ไว้);
9. เสนอให้เขียน Rojo mapping สำหรับ `Packages/` และ `ManualPackages/` (ที่ terminal เท่านั้น; gap เดียวกับที่ `mint check` รายงานเป็น `MINT0602`);
10. พิมพ์สรุปและจบด้วยรหัสตาม D180 (`--check` รันข้อ 1 ถึง 4 และ 7 แบบ read-only ไม่ถาม ไม่รัน `wally` ไม่เขียนไฟล์ และจบด้วยรหัส `1` เมื่อข้อมูลล้าหลัง)

::: warning
**Mint ไม่สร้างและไม่ map `ServerPackages/` (หรือ `DevPackages/`) เลย** ถ้าโปรเจกต์ของคุณมี server dependency คุณต้องเขียน Rojo mapping สำหรับ `ServerPackages` ใน `default.project.json` ด้วยมือ `mint packages` พิมพ์ snippet แบบ read-only ที่ตรงเป๊ะ และ `mint check` ก็พิมพ์เช่นกันเมื่อมันรายงาน MINT0602 ทั้งนี้ `mint packages sync` ยังคงสแกน `ServerPackages/` และ `DevPackages/` เพื่อหา entries ที่ไม่รู้จักก่อนรัน `wally install` และตรวจ link files `<alias>.lua` / `.luau` ใน `ServerPackages/` class ฝั่ง server ใช้ package ได้เมื่อ Rojo mapping มีอยู่แล้ว; class ที่อยู่ผิดฝั่งใช้ไม่ได้
:::

::: warning
**หลัง `mint packages sync --no-install` ไฟล์ `mint-packages.json` จะถูกเขียนก่อนที่ Wally จะสร้าง link files บน disk** ระหว่างการรัน `--no-install` นั้น Step 7 จะพิมพ์ `note:` แบบไม่ทำให้ล้มเหลวเพื่อแสดงรายการ link files `<alias>.lua` (หรือ `.luau`) ที่ยังไม่มีและเตือนให้รัน `wally install` จนกว่า link files เหล่านั้นจะมีอยู่ `mint build` (เมื่อมี class ที่ declare package นั้น), `mint check`, `mint lsp` และ `mint packages` จะรายงาน `MINT1602` การรัน `mint packages sync` ธรรมดาตามหลัง (หรือรัน `wally install` เอง พร้อมกฎการลบในกล่องแรกด้านบน) จะติดตั้ง link files ได้สะอาดโดยไม่ล้มเหลวด้วย `MINT1602`
:::

ดูเพิ่มเติม: [ทัวร์พร้อม Wally](../guide/packages-with-wally), [ทัวร์ package ที่ทำด้วยมือ](../guide/packages-by-hand), [ข้อมูลอ้างอิง packages](../reference/packages) และ [Rewriter's guide (Route D)](../guide/use-luau-or-packages)
