---
translationOf: reference/packages.md
sourceHash: 236419c81d00bb5b
reviewed: false
---

# Packages

`mint-packages.json`, การ integration กับ Wally และ flow ของ manual-package อธิบายเต็มทุกอย่าง หน้า concept คือ [Packages](../concepts/packages); สอง walkthrough คือ [packages กับ Wally](../guide/packages-with-wally) และ [package ที่ไม่ได้มาจาก manager](../guide/packages-by-hand) ทุกอย่างในหน้านี้ถูกตรวจสอบกับ source (`crates/mint-core/src/packages/`) และ ในส่วนที่แสดง output ตรวจสอบกับการรันจริงของ binary นี้ — stand-ins มีป้ายบอก

::: warning
**`wally install` ลบและสร้าง `Packages/`, `ServerPackages/` และ `DevPackages/` ขึ้นมาใหม่** ทุกอย่างที่อยู่ข้างใน รวมถึงไฟล์ที่วางด้วยมือ จะถูกลบออกทันทีและกู้คืนไม่ได้ วาง package ที่ทำด้วยมือไว้ใน `ManualPackages/` (หรือโฟลเดอร์อื่นที่ Wally ไม่ได้เป็นเจ้าของ) Mint เตือนผ่าน `MINT1608` และสแกนทั้งสามโฟลเดอร์บน disk จากชื่อและชนิดของ entry ระดับบนสุดใน `mint packages sync`, `mint packages` และ `mint doctor` แต่ Mint ห้ามผู้ใช้รัน `wally install` เองไม่ได้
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

พิมพ์ทุก entry ของไฟล์ mapping (alias, `$path`, realm, dev flag, origin) ปัญหาที่ strict reader พบ (`MINT1601`, `MINT1602`, `MINT1603`) จะถูกพิมพ์เป็น diagnostics พร้อม exit code `1` เมื่อมี `wally.toml` และ parse ได้สะอาด `mint packages` (และ `mint doctor`) จะรันการสแกนระดับบนสุดแบบไม่ recursive บน `Packages/`, `ServerPackages/` และ `DevPackages/` และพิมพ์ warning ไปยัง standard error โดยไม่ถามคำถามหากพบ entry ที่ไม่ถูกรู้จักว่าเป็น output ของ Wally โดยยังคง `MINT1602` และ `MINT1608` ไว้ตามเดิม คำสั่งนี้ไม่ติดต่อเครือข่ายและไม่รัน `wally install` เลย exit code คือ `0` ในทุกกรณีอื่น รวมถึงกรณีที่ยังไม่มี `mint-packages.json`

## `mint packages sync` {#the-data-loss-guard-mint-packages-sync}

`mint packages sync` ติดตั้ง Wally packages บน disk และ **เพิ่ม** (หรือเมื่อใช้ `--remove-stale` จึงลบ manager entries ที่ stale) ใน `mint-packages.json` ตามลำดับสิบขั้นตอนเป๊ะ ๆ:

1. **ค้นหา root ของโปรเจกต์และตรวจ `mint.config`** หยุดด้วย exit `2` หากไม่อยู่ในโปรเจกต์ Mint
2. **อ่าน `wally.toml`** ถ้าไม่มี ให้ข้ามข้อ 4 ถึง 7 (ไม่สแกนโฟลเดอร์ ไม่รัน `wally install` ไม่ตรวจ link files) คง manual entries ใน `mint-packages.json` ไว้เหมือนเดิม และระบุว่าไม่มี `wally.toml` จึงไม่มีอะไรถูกติดตั้ง ถ้ามีและถูกต้อง จะคำนวณชุด alias แยกตามสาม realm ในหน่วยความจำ (`[dependencies]` → `Packages`, `[server-dependencies]` → `ServerPackages`, `[dev-dependencies]` → `DevPackages`; ชุดว่างถือว่าถูกต้อง) ถ้าไม่ถูกต้อง (`MINT1607`) จะหยุดด้วย exit `1` และไม่เขียนอะไร
3. **อ่าน `mint-packages.json` ที่มีอยู่ (ถ้ามี)** ตรวจไวยากรณ์ JSON, schema, คีย์ซ้ำ, กฎ identifier (`MINT1601`) และการชนชื่อ Roblox service (`MINT1603`) ผ่าน `Mapping::parse_for_sync` โดยข้ามการตรวจ link-path ที่หายไป (`MINT1602` ซึ่งตรวจในข้อ 7) หากอ่านไม่ได้หรือไม่ถูกต้อง จะหยุด **ก่อน** การสแกนหรือติดตั้งใด ๆ และรายงานว่า sync ไม่สามารถ merge เข้า `mint-packages.json` ได้และไม่มีอะไรถูกรันหรือเขียน
4. **การสแกนป้องกันข้อมูลสูญหายระดับบนสุดในโฟลเดอร์ Wally** แสดงรายการระดับบนสุดของ `Packages/`, `ServerPackages/` และ `DevPackages/` แบบไม่ recursive หากมีอยู่บน disk โดยตรวจเฉพาะชื่อและชนิดของ entry เท่านั้น (ไม่เปิดอ่านไฟล์และไม่เข้าไปใน `_Index/` หรือโฟลเดอร์ย่อยใด ๆ) ข้าม `_Index` (ตัวพิมพ์ตรงเป๊ะ) เมื่อเป็นโฟลเดอร์; ยอมรับไฟล์ `<alias>.lua` และ `<alias>.luau` เมื่อ `<alias>` ตรงตัวพิมพ์กับคีย์ในตาราง `wally.toml` ของโฟลเดอร์นั้น (รวมถึง `[dev-dependencies]` สำหรับ `DevPackages`) แสดงรายการอื่นทั้งหมดตามโฟลเดอร์ ชื่อ entry และชนิด (`file`, `folder`, `symlink`, `other`) ว่า `"not recognised as Wally output"` โดยใช้การตรวจจับ `MINT1608` เดิมเพื่อติดป้าย `"declared as a manual package in mint-packages.json"` พร้อมระบุว่า `"not recognised as Wally output"` อธิบายเฉพาะสิ่งที่ Mint รู้จักจากชื่อและชนิดของ entry โดยไม่เปิดอ่านไฟล์ และไฟล์ `.lua` หรือ `.luau` ที่ไม่รู้จักอาจเป็น link file ที่ค้างจาก dependency ที่ถูกลบออกจาก `wally.toml` (หรือ `Packages/.gitkeep` ที่สร้างโดย `mint init --packages wally`) ไม่ย้าย คัดลอก หรือลบสิ่งใดเลย
5. **จัดการผลการสแกน** เมื่อพบรายการที่ไม่รู้จัก จะพิมพ์แยกตามโฟลเดอร์ (รายการที่มีป้ายขึ้นก่อน) ระบุว่า `wally install` ลบและสร้างทั้งสามโฟลเดอร์ใหม่และ Mint ห้ามการรัน `wally install` ด้วยมือในภายหลังไม่ได้ พร้อมแนะนำ `ManualPackages/` (หรือโฟลเดอร์อื่นนอกเหนือจากของ Wally) ที่ interactive terminal (`stdin` และ `stdout` เป็น terminal ทั้งคู่ โดยไม่มี `--check` หรือ `--no-install`) จะถาม `run wally install anyway? [y/N]: ` (ค่าเริ่มต้น **No**); ในโหมด non-interactive จะพิมพ์คำเตือนเดียวกันและข้ามการติดตั้ง หากตอบ No หรือข้าม จะไปต่อที่ข้อ 7 โดยไม่ติดตั้ง
6. **รัน `wally install`** รัน `wally install` ในไดเรกทอรีที่มี `wally.toml` ทุกครั้ง เว้นแต่ใช้ `--check`, `--no-install`, ไม่มี `wally.toml`, ไม่มี `wally` หรือข้อ 5 ข้ามไป (แสดง output สด, `stdin` เป็น null, ส่งต่อ Ctrl-C ผ่าน process group) หาก `wally` หายไป เริ่มไม่ได้ หรือจบด้วยรหัสที่ไม่ใช่ศูนย์ จะพิมพ์ warning พร้อมคำสั่ง, working directory, executable หรือ lookup ที่ใช้, `PATH` ที่ค้นหา, output ของ Wally, หมายเหตุว่าความล้มเหลวนี้ไม่ได้พิสูจน์ว่า Wally หายไป และคำแนะนำให้รัน `wally install` เอง — โดยไม่ทำให้ `sync` ล้มเหลว
7. **ตรวจ link files** ตรวจว่ามี `<alias>.lua` หรือ `<alias>.luau` อยู่ใน `Packages/` หรือ `ServerPackages/` สำหรับแต่ละ Wally dependency ที่ถูก map หรือไม่ (โดยไม่ดูข้างใน `_Index/` เลย) link files ที่หายไปไม่ทำให้ `sync` ล้มเหลว แต่จะแสดงใน `note:` พร้อมระบุ alias, ไฟล์ที่คาดหวัง, โฟลเดอร์ และเตือนให้รัน `wally install` ทั้งนี้ `mint build`, `mint check`, `mint lsp` และ `mint packages` ยังคงรายงาน `MINT1602`
8. **เขียน `mint-packages.json` แบบ atomic** คง manual entries, การเปลี่ยนชื่อโดยผู้พัฒนา (จับคู่ด้วย `from`), การแก้ `$path`/`realm`/`dev` และ entries ที่ stale (เว้นแต่ใส่ `--remove-stale`) ไม่เขียนทับ conflicts และดรอป `[dev-dependencies]` พร้อมบรรทัดบอกจำนวน ไม่มีการอ่านซ้ำหลังเขียนไฟล์ที่จะกั้นการติดตั้งหรือทำให้ `sync` ล้มเหลวเพราะ link files หาย
9. **ข้อเสนอ Rojo mapping** ที่ terminal เมื่อมีสิ่งที่จะ map และไม่มี conflict จะเสนอแทรก mappings ของ `Packages` / `ManualPackages` ที่ยังขาดในโปรเจกต์ Rojo ที่ตั้งค่าไว้ (`shared` → `ReplicatedStorage`, `server` → `ServerScriptService`, แสดงตัวอย่างก่อนถาม `[y/N]` โดยรักษาลำดับคีย์และ formatting เดิม)
10. **สรุปและ exit code** พิมพ์สรุปและจบตาม D180 (`--check` รันข้อ 1 ถึง 4 และ 7 แบบ read-only ไม่ถาม ไม่รัน `wally` ไม่เขียนไฟล์ อาจพิมพ์คำเตือนจากข้อ 4 และจบด้วย exit `1` เมื่อข้อมูลล้าหลัง รวมถึงเมื่อใช้คู่กับ `--no-install`)

::: warning
**Mint ไม่สร้างและไม่ map `ServerPackages/` (หรือ `DevPackages/`) เลย** ถ้าโปรเจกต์ของคุณมี server dependency คุณต้องเขียน Rojo mapping สำหรับ `ServerPackages` ใน `default.project.json` ด้วยตัวเอง `mint packages` พิมพ์ snippet แบบ read-only และ `mint check` ก็พิมพ์เช่นกันเมื่อมันรายงาน MINT0602 ทั้งนี้ `mint packages sync` ยังคงสแกน `ServerPackages/` และ `DevPackages/` ในข้อ 4 และตรวจ link files `<alias>.lua` / `.luau` ใน `ServerPackages/` ในข้อ 7 Client packages ไม่มีใน Wally: dependencies เป็น shared (`Packages/`) หรือ server (`ServerPackages/`); dev dependencies ไม่ถูก sync เลย
:::

::: warning
**หลัง `mint packages sync --no-install` ไฟล์ `mint-packages.json` จะถูกเขียนก่อนที่ Wally จะสร้าง link files บน disk** ระหว่างการรัน `--no-install` นั้น Step 7 จะพิมพ์ `note:` แบบไม่ทำให้ล้มเหลวเพื่อแสดงรายการ link files `<alias>.lua` (หรือ `.luau`) ที่ยังไม่มีและเตือนให้รัน `wally install` จนกว่า link files เหล่านั้นจะมีอยู่ `mint build` (เมื่อมี class ที่ declare package นั้น), `mint check`, `mint lsp` และ `mint packages` จะรายงาน `MINT1602` การรัน `mint packages sync` ธรรมดาตามหลัง (หรือรัน `wally install` เอง พร้อมกฎการลบในกล่องแรกด้านบน) จะติดตั้ง link files ได้สะอาดโดยไม่ล้มเหลวด้วย `MINT1602`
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

จาก installer source ของ Wally (`UpliftGames/wally`, `v0.3.2` / `main` `src/installation.rs`, `src/manifest.rs`, `src/resolution.rs`, อ่านเมื่อ 2026-12-01 และตรวจทานซ้ำ — ไม่ได้รัน Wally จริงที่นี่) และการสังเกตของ owner จากการรัน `wally install` จริง: `wally install` ลบและสร้าง `Packages/`, `ServerPackages/` และ `DevPackages/` ขึ้นมาใหม่ (หมายเหตุ: `src/resolution.rs` และ `minimal.snap` ของ Wally ไม่สร้าง realm folder เมื่อตาราง dependency ของมันว่างเปล่า ในขณะที่ owner สังเกตเห็น `Packages/` ถูกลบและสร้างใหม่ในการใช้งานจริง; ข้อความที่แสดงต่อผู้ใช้ของ Mint ยึดตามการสังเกตของ owner) แต่ละ realm ที่มีข้อมูลจะมี `_Index/<scope>_<name>@<version>/<name>/` (ตัวพิมพ์ `_Index` ตรงเป๊ะ และ Mint ไม่เคยเข้าไปอ่านหรือตรวจข้างใน) เก็บเนื้อหาจริงของ package และมี link files ระดับบนสุด `<alias>.lua` (`[dependencies]` → `Packages`, `[server-dependencies]` → `ServerPackages`, `[dev-dependencies]` → `DevPackages`; ทั้งนี้ Mint ยอมรับ `<alias>.luau` ด้วย) ในรูป `return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])` ส่วน `wally.lock` จะถูกเขียนที่ root ของโปรเจกต์ และ Wally ไม่สร้างสิ่งอื่นใดในสามโฟลเดอร์นั้น link files ใต้ `examples/packages/Packages/` และ `ServerPackages/` ของโปรเจกต์ตัวอย่างคือ stand-ins ที่ทำด้วยมือใน layout นี้

## Exit codes {#exit-codes}

| Invocation | Exit |
|---|---|
| `mint packages` (mapping โหลดได้) | `0` |
| `mint packages` (mapping โหลดไม่ได้) | `1` |
| `mint packages sync` (สำเร็จ) | `0` |
| `mint packages sync --check` (ไฟล์ล้าหลัง) | `1` |
| `mint packages sync` (ปัญหา mapping หรือ conflict — ไม่มีอะไรถูก overwrite) | `1` |
| `mint packages sync` (install ล้มเหลว) | `0` — ความล้มเหลวเป็น warning; exit code ไม่เปลี่ยน |
