---
translationOf: reference/packages.md
sourceHash: 78410b3dd63a905c
reviewed: false
---

# Packages

`mint-packages.json`, การ integration กับ Wally และ flow ของ manual-package อธิบายเต็มทุกอย่าง หน้า concept คือ [Packages](../concepts/packages); สอง walkthrough คือ [packages กับ Wally](../guide/packages-with-wally) และ [package ที่ไม่ได้มาจาก manager](../guide/packages-by-hand) ทุกอย่างในหน้านี้ถูกตรวจสอบกับ source (`crates/mint-core/src/packages/`) และ ในส่วนที่แสดง output ตรวจสอบกับการรันจริงของ binary นี้ — stand-ins มีป้ายบอก

::: warning
**`wally install` ลบและสร้าง `Packages/`, `ServerPackages/` และ `DevPackages/` ขึ้นมาใหม่** ทุกอย่างที่อยู่ข้างใน รวมถึงไฟล์ที่วางด้วยมือ จะถูกลบออกทันทีและกู้คืนไม่ได้ วาง package ที่ทำด้วยมือไว้ใน `ManualPackages/` (หรือโฟลเดอร์อื่นที่ Wally ไม่ได้เป็นเจ้าของ) Mint เตือน (MINT1608 และ guard ใน `mint packages sync`) แต่ Mint ห้ามผู้ใช้รัน `wally install` เองไม่ได้
:::

## ไฟล์ mapping {#the-mapping-file}

JSON object เดียวที่ root หนึ่ง entry ต่อหนึ่ง alias Key ตามลำดับ canonical ตามที่เขียน:

| Key | Required | เขียนโดย | ความหมาย |
|---|---|---|---|
| `$path` | ใช่ | sync / คุณ | module ที่จะ require สัมพัทธ์กับ root ของโปรเจกต์ |
| `dev` | ไม่ | sync / คุณ | `true` เมื่อ entry มาจาก development dependencies ของ manager sync ไม่เคยสร้างอันนี้ (dev dependencies ถูกดรอป พร้อมจำนวนที่พิมพ์ออกมา) |
| `from` | สำหรับ entry ที่ sync มา | sync | dependency key ใน manifest ของ manager sync รู้จัก alias ที่ผู้พัฒนาเปลี่ยนชื่อโดย key นี้ Manual entries ไม่มี `from` |
| `realm` | ไม่ (ค่าเริ่มต้น `shared`) | sync / คุณ | `shared` หรือ `server` |
| `source` | ใช่ | กำหนดตายตัวตามที่ entry มาจากไหน | `manual` หรือชื่อของ manager (`wally`) |

reader เป็นแบบ strict และปฏิเสธไฟล์ (ไม่มีอะไรถูกเดา ไม่มีอะไรถูกซ่อม): JSON ที่ไม่ถูกต้อง, alias ซ้ำ, `$` key ที่ไม่รู้จัก, ค่าที่ type ผิด, alias ที่ไม่ใช่ identifier ที่ถูกต้อง และ — แยกต่างหาก, [MINT1602](./errors#MINT1602) — `$path` ที่ map ไว้ไม่มีอยู่จริง กลุ่มแรกคือ [MINT1601](./errors#MINT1601); alias ที่เท่ากับชื่อ Roblox service คือ [MINT1603](./errors#MINT1603), alias ที่เป็นชื่อ class ที่รู้จักคือ [MINT1604](./errors#MINT1604) การไม่มีไฟล์ไม่ใช่ error; คำสั่งพิมพ์บรรทัดเดียวและระบุชื่อ `mint packages sync`

ไฟล์นี้ถูกเขียนแบบ atomic (temp file + rename ในไดเรกทอรีเดียวกัน) และถูก render ใหม่ในรูป canonical (คีย์เรียงลำดับ, indent สองช่องว่าง, trailing newline); ค่าของคุณถูกเก็บไว้เพราะมันเป็นของ entries

## `mint packages` {#mint-packages}

พิมพ์ทุก entry ของไฟล์ mapping (alias, `$path`, realm, dev flag, origin) ปัญหาที่ reader พบจะถูกพิมพ์เป็น diagnostics พร้อม exit code `1` output อ่านเฉพาะไฟล์ mapping — ไม่เกี่ยวกับ manifest ไม่เกี่ยวกับเครือข่าย exit code คือ `0` ในทุกกรณีอื่น รวมถึงกรณีที่ไม่มีไฟล์

## `mint packages sync` {#the-data-loss-guard-mint-packages-sync}

Sync **เพิ่ม** อย่างเดียว ตามลำดับ:

1. อ่าน manifest และไฟล์ mapping; พิมพ์ทุกปัญหา; หยุดที่ failure ใด ๆ (ไม่มีอะไรถูกเขียน);
2. คำนวณสิ่งที่ manager ต้องการ โดย realm มาจากตาราง realm ใน manifest;
3. เพิ่ม entries สำหรับ dependencies ที่ไฟล์ขาด — รายงาน dev dependencies ทุกที่และไม่ map พวกมันเลย;
4. เก็บทุกอย่างที่เหลือไว้: การแก้ของคุณ (`$path`, realm, dev flag), alias ที่เปลี่ยนชื่อ (รู้จักโดย `from`), manual entries (ไม่ถูกแตะเลย), entries ที่ stale (รายงาน เก็บไว้ — ลบเฉพาะด้วย `--remove-stale`) และ conflict เมื่อ manager ต้องการ alias ที่ไฟล์ map ไว้แล้ว (รายงาน ไม่มี overwrite);
5. เขียนไฟล์แบบ atomic;
6. ที่ terminal เสนอให้เขียน Rojo mapping สำหรับ realm folders ที่โปรเจกต์ที่ตั้งค่าไว้ยังไม่ map (gap เดียวกับที่ `mint check` รายงานเป็น MINT0602) — `shared` → `ReplicatedStorage`, `server` → `ServerScriptService` และตั้งใจไม่มีตัวเลือก client; เฉพาะ yes เท่านั้นที่เปลี่ยนไฟล์ และ members ถูกแทรกเข้าไปใน text เดิม (ลำดับ key และ formatting ถูกรักษาไว้);
7. รัน `wally install` **เป็นลำดับสุดท้าย** — หลังจาก mapping อยู่บน disk แล้ว — เพื่อให้ packages บน disk ตรงกับ manifest

`--check` เป็น read-only ทุกประการ: มันพิมพ์สิ่งที่จะทำ ไม่เขียนอะไร ไม่รัน install เลย และ exit `1` เมื่อไฟล์ล้าหลัง manifest (สำหรับ CI) `--no-install` เขียน mapping แต่ไม่รัน install เลย หากไม่มี `wally.toml` ก็ไม่มีอะไรให้ sync (คำสั่งบอกแบบนั้น); หากไม่มี `wally` ที่ใช้งานได้ sync ทำทุกอย่างยกเว้น install และพิมพ์ notice หนึ่งบรรทัดที่ระบุชื่อ `mint setup`

data-loss guard ทำงานอยู่ข้างในขั้นตอน install: เมื่อไฟล์ mapping ถือ manual entry ที่อยู่ใน `Packages/`, `ServerPackages/` หรือ `DevPackages/` sync ธรรมดาที่ terminal จะถามก่อนรัน `wally install` (ค่าเริ่มต้น **No**; เฉพาะ `y`/`yes` เท่านั้นที่ทำต่อ) และในสถานการณ์ที่ไม่ใช่ terminal มันจะพิมพ์ warning และข้าม install `--no-install` และ `--check` ข้าม guard ทั้งหมด (ไม่มีอะไรถูก install) guard ไม่เคยเปลี่ยน exit code

::: warning
**Mint ไม่สร้างและไม่ map `ServerPackages/` (หรือ `DevPackages/`) เลย** ถ้าโปรเจกต์ของคุณมี server dependency คุณต้องเขียน Rojo mapping สำหรับ `ServerPackages` ใน `default.project.json` ด้วยตัวเอง `mint packages` พิมพ์ snippet แบบ read-only และ `mint check` ก็พิมพ์เช่นกันเมื่อมันรายงาน MINT0602 Client packages ไม่มีใน Wally: dependencies เป็น shared (`Packages/`) หรือ server (`ServerPackages/`); dev dependencies ไม่ถูก sync เลย
:::

::: warning
**หลัง `mint packages sync --no-install` การรัน `mint packages sync` ธรรมดาในภายหลังจะพิมพ์ notice รูปแบบ error บอกให้คุณรัน `wally install` เอง** มันปรากฏเพราะไฟล์ mapping ตอนนี้อ้างถึง `Packages/Promise.lua` และบนโปรเจกต์ใหม่ไฟล์นั้นยังไม่มีอยู่ — sync ล้มเหลวด้วย `MINT1602` และ note ของมันบอกให้รัน `wally install` ก่อน นี่ไม่ใช่ error ของ sync และไม่ได้หมายความว่าโปรเจกต์ของคุณเสีย การรัน `wally install` ด้วยมือมีผลเหมือนกับปล่อยให้ sync รันให้ทุกประการ (พร้อมกฎการลบข้างบน); จากนั้น entries จะ resolve และ notice ก็หายไป
:::

## รหัสของตระกูล packages {#the-codes-of-the-packages-family}

จาก error catalog ที่ generate ไว้ ([Error catalog](./errors) — title ในนั้นเป็น wording ที่เป็นทางการ):

| Code | Title |
|---|---|
| [MINT1601](./errors#MINT1601) | Invalid mapping file |
| [MINT1602](./errors#MINT1602) | Mapped path does not exist |
| [MINT1603](./errors#MINT1603) | Package alias is a Roblox service name |
| [MINT1604](./errors#MINT1604) | Package alias is a class name |
| [MINT1605](./errors#MINT1605) | Declared package is not in the mapping file |
| [MINT1606](./errors#MINT1606) | Server-realm package used from client or shared code |
| [MINT1607](./errors#MINT1607) | wally.toml could not be read |
| [MINT1608](./errors#MINT1608) | Manual package points inside a Wally-managed folder |

[MINT0602](./errors#MINT0602) (Invalid Rojo mapping) คือรหัสที่เกี่ยวกับ mapping ที่คุณพบบ่อยที่สุดเมื่อ packages เข้ามามีส่วนเกี่ยวข้อง: `mint check` รายงานมันเมื่อ generated path ไม่สามารถ map ได้แบบไม่กำกวม รวมถึงเมื่อ realm folder มีอยู่บน disk แต่โปรเจกต์ Rojo ไม่ map มัน เมื่อ gap คือ Wally realm folder note จะพิมพ์บรรทัด member ที่ตรงเป๊ะให้เพิ่ม เช่น:

```text
note: the configured Rojo project does not map the ServerPackages folder on disk; add "ServerPackages": { "$path": "ServerPackages" } under "ServerScriptService" in <project> — Mint does not offer to write it and does not create ServerPackages; add it by hand
```

(wording มาจาก `note_wally_rojo_gap` ใน `crates/mint-cli/src/packages.rs`; gap ของ `Packages`/`ManualPackages` บอกแทนว่า `mint packages sync` เสนอให้เขียนมัน)

ธงต่าง ๆ พร้อม help text ที่ generate มาตรงเป๊ะ อยู่ใน [Command line → mint packages sync](./cli#packages-sync) — หน้านั้น generate จาก help ของ binary เองและล้มเหลว gate เมื่อ drift

## Wally's folder ownership {#wally-s-folder-ownership}

| Folder | ใครเป็นเจ้าของ | ใครเขียน |
|---|---|---|
| `Packages/` | Wally (shared dependencies) | `wally install` — ถูกลบและสร้างใหม่ทุกครั้ง |
| `ServerPackages/` | Wally (server dependencies) | `wally install` — ถูกลบและสร้างใหม่ทุกครั้ง; ไม่ถูกสร้าง map หรือจัดการโดย Mint เลย (ดูกล่อง warning ที่สอง) |
| `DevPackages/` | Wally (dev dependencies) | `wally install` — ไม่ถูก sync โดย Mint เลย |
| `ManualPackages/` | คุณ | คุณ; Mint map มันเมื่อร้องขอ (ข้อเสนอของ `mint packages sync`) และไม่เขียนข้างในมันเลย |

manual entry ที่ `$path` ชี้เข้าไปในโฟลเดอร์ที่ Wally จัดการคือ [MINT1608](./errors#MINT1608) ตอนอ่านไฟล์ (และ guard ตอน install)

## Source layout บน disk หลัง `wally install` {#source-layout-on-disk-after-wally-install}

จาก installer source ของ Wally (`UpliftGames/wally`, `src/installation.rs`, อ่านเมื่อ 2026-12-01 — Wally ไม่เคยถูกรันใน sandbox นี้): แต่ละ realm มี `_Index/<scope>_<name>@<version>/<name>/` พร้อมเนื้อหาของ package; realm roots ถือ proxies ตามชื่อ dependency key, ไฟล์ `.lua` (ไม่ใช่ `.luau`) ในรูป `return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])` link files ใต้ `examples/packages/Packages/` และ `ServerPackages/` ของโปรเจกต์ตัวอย่างคือ stand-ins ที่ทำด้วยมือใน layout นี้เป๊ะ ๆ

## Exit codes {#exit-codes}

| Invocation | Exit |
|---|---|
| `mint packages` (mapping โหลดได้) | `0` |
| `mint packages` (mapping โหลดไม่ได้) | `1` |
| `mint packages sync` (สำเร็จ) | `0` |
| `mint packages sync --check` (ไฟล์ล้าหลัง) | `1` |
| `mint packages sync` (ปัญหา mapping หรือ conflict — ไม่มีอะไรถูก overwrite) | `1` |
| `mint packages sync` (install ล้มเหลว) | `0` — ความล้มเหลวเป็น warning; exit code ไม่เปลี่ยน |
