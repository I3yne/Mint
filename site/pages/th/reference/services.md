---
translationOf: reference/services.md
sourceHash: 4ef83e8e0ffcc602
reviewed: false
---

# service ของ Roblox

header `service` บอกคอมไพเลอร์ว่า class นี้ใช้ Roblox services ใดบ้าง ตามชื่อ สิ่งที่คุณได้:

- ชื่อเหล่านั้นกลายเป็นตัวแปร local ที่ bind ด้วย `game:GetService("Name")` ที่ด้านบนของ module ที่ generate ออกมา ดังนั้น Luau ที่ generate ออกมาไม่ต้องมีการเรียก `GetService` ข้างในโค้ดของคุณ;
- ชื่อถูกตรวจ **ตอน build time** กับรายชื่อที่คอมไพเลอร์ฝังไว้ (ดู [Which names are accepted](#accepted-names)) — ชื่อที่สะกดผิดหรือไม่รู้จักคือ build error ไม่ใช่ความประหลาดใจตอน run-time;
- side ของ class ถูกตรวจกับ side ของแต่ละชื่อ — class ฝั่ง client ประกาศ service ฝั่ง server-only ไม่ได้ ([MINT0901](./errors#MINT0901)) และกลับกัน ([MINT0902](./errors#MINT0902));
- language server เสนอชื่อเหล่านั้นในการ declare ผ่าน completion

service คือ engine singleton ของเกม มันไม่ถูก download ไม่ถูก sync และไม่ถูก declare ที่ใดอื่นในโปรเจกต์ของคุณ และไม่เคยอยู่ใน `mint-packages.json` — นั่นคือสิ่งที่ [packages](../concepts/packages) ทำหน้าที่ ดู [Services vs packages](#services-vs-packages)

## Declaring services {#declaring-services}

ทีละชื่อเป็นรูปแบบปกติ; ชื่ออาจคั่นด้วย commas:

```mint check id=services-one-name
--!strict
@server
className FrontDesk

service Players, RunService

func Ping()
    print("ok")
end
```

แบบ block declare ชื่อเดียวกันข้างใน braces อนุญาต comma ท้าย อนุญาต comment ข้าง entry และ block ว่างคือไม่ declare อะไร:

```mint check id=services-block
--!strict
@server
className LobbyHud

service {
    Players, -- the roster
    RunService,
}

func Ping()
    print("ok")
end
```

ลำดับไม่สำคัญและการ declare เป็นต่อ class: สอง classes ในสองไฟล์ declare services ที่แต่ละตัวใช้ module ที่ generate ออกมา bind แต่ละชื่อที่ declare ไว้ เช่น `Players = game:GetService("Players")` ก่อน class body

keywords ของ Mint เป็นแบบ contextual: `service` มีความหมายนี้เฉพาะบนบรรทัดระดับ top-level ของ class เท่านั้น `local service = 1` ข้างใน method คือ Luau ธรรมดา ดู [Keywords and annotations](./keywords#service)

## Which names are accepted {#accepted-names}

Mint ไม่ถาม Roblox ตอน build time คอมไพเลอร์ปรึกษารายชื่อตายตัวที่ฝังอยู่ใน binary (`crates/mint-core/src/sides.rs` อ่าน `data/sides.json` ของ repository) ซึ่ง generate จาก snapshot หนึ่งของ Roblox's API dump (`spikes/roblox/API-Dump.json`; snapshot commit `84e5cc5fd8405e75c9f8c70116e450aef327ff56`, 2026-10-27, schema version 1, status `initial, revisit`)

- **344 service names** ถูก listed ว่า acceptable
- **335 ในนั้นถูก marked ว่าใช้ได้ทั้งสองฝั่ง**; **5 เป็น server-only** — `DataStoreService`, `MemoryStoreService`, `MessagingService`, `ServerScriptService`, `ServerStorage` — และ **4 เป็น client-only** — `ContextActionService`, `GuiService`, `StarterGui`, `UserInputService`
- เพียง **6** entries ที่ถูกตรวจสอบใน Roblox Studio สำหรับ lookup ทั้งสองฝั่ง — `RunService`, `Players`, `UserInputService`, `ContextActionService`, `ServerStorage` และ `ReplicatedStorage` (GetService สำเร็จ; Studio `0.745.0.7451137`) การกำหนด side ของอีก 338 entries มาจาก API dump อย่างเดียวและถูก marked ว่า unverified
- รายชื่อนี้คือทั้งหมดสำหรับ build checks ของ Mint service ที่ Roblox เพิ่มหลัง snapshot หรือตัวที่ snapshot นี้ขาดหายไป จะถูกปฏิเสธว่า unknown ทั้งที่มันอาจมีอยู่ — regenerate `data/sides.json` จาก API dump ปัจจุบันแทนการเถียงกับ error message
- build ตรวจ **การมีอยู่ของชื่อ** และ **side ของชื่อ** มันไม่และไม่สามารถตรวจได้ว่า service นั้นใช้ได้ตามวัตถุประสงค์ของคุณหรือไม่ (permissions, `DataStoreService` ต้อง enable API, network access และอื่น ๆ) failure เหล่านั้นปรากฏเมื่อเกมรัน

## Side rules {#side-rules}

side ของ class มาจากบรรทัดแรกของมัน: `@server` หรือ `@client`; class ที่ไม่มีทั้งคู่ใช้ `defaultSide` จาก `mint.config` (`shared` โดยค่าเริ่มต้น) ดู [Sides](./language#sides) และ [mint.config](./config)

การใช้ server-only service จาก class ฝั่ง client หรือ shared:

```mint error=MINT0901 id=services-server-only
--!strict
@client
className DataVault

service DataStoreService

func Nothing()
end
```

```text diagnostic=services-server-only
error[MINT0901]: service 'DataStoreService' requires the server side
 --> src/DataVault.mint:5:9
  |
5 | service DataStoreService
  |         ^^^^^^^^^^^^^^^^
  |
  = help: move this class to the required side

error: 1 error reported
```

การใช้ client-only service จาก class ฝั่ง server หรือ shared:

```mint error=MINT0902 id=services-client-only
--!strict
@server
className Controls

service UserInputService

func Nothing()
end
```

```text diagnostic=services-client-only
error[MINT0902]: service 'UserInputService' requires the client side
 --> src/Controls.mint:5:9
  |
5 | service UserInputService
  |         ^^^^^^^^^^^^^^^^
  |
  = help: move this class to the required side

error: 1 error reported
```

class แบบ `shared` ตามกฎเดียวกับฝั่งที่ผลิต: class แบบ shared ประกาศได้เฉพาะ shared services เท่านั้น; การประกาศ server-only service ใน class แบบ shared ถูกปฏิเสธเหมือนใน class ฝั่ง client ทุกประการ และเหมือนกันสำหรับชื่อ client-only

## When Mint rejects a declaration {#rejections}

**ชื่อที่ไม่รู้จัก.** ชื่อไม่อยู่ในรายชื่อ — ส่วนใหญ่คือสะกดผิด:

```mint error=MINT0320 id=services-unknown
--!strict
@server
className FrontDesk

service Playerss

func Ping()
end
```

```text diagnostic=services-unknown
error[MINT0320]: unknown Roblox service 'Playerss'
 --> src/FrontDesk.mint:5:9
  |
5 | service Playerss
  |         ^^^^^^^^
  |
  = possible causes (Mint cannot tell which applies; check each):
    - the name is misspelled
    - the local, member or class has not been declared
    - the class exists but is not visible from this side
    - it is a Roblox global or service that Mint's data does not list

error: 1 error reported
```

`MINT0320` เป็น diagnostic แบบ *probable*: Mint ไม่สามารถบอกได้ว่าชื่อสะกดผิด เป็นของ class ที่ declare ไว้ที่อื่น มองไม่เห็นจาก side นี้ หรือแค่ไม่อยู่ใน snapshot ของข้อมูล Roblox ของ Mint ไม่มี auto-fix; possible causes ถูกพิมพ์ออกมาเพื่อให้คุณตรวจทีละข้อ

**file-local binding ของชื่อเดียวกัน.** `local` ระดับ top-level ที่มีชื่อเดียวกันในไฟล์เดียวกันจะทับ service ข้างใน class:

```mint error=MINT0311 id=services-conflict
--!strict
@server
className FrontDesk

service Players

local Players = 42

func Ping()
end
```

```text diagnostic=services-conflict
error[MINT0311]: service 'Players' conflicts with a file-local binding
 --> src/FrontDesk.mint:5:9
  |
5 | service Players
  |         ^^^^^^^
  |
  = help: rename the local or remove the explicit service declaration

error: 1 error reported
```

`MINT0311` เป็นแบบ *definite*: เปลี่ยนชื่อหนึ่งในสอง หรือลบการประกาศแล้วเรียก `GetService` เองข้างใน body

## Services vs packages {#services-vs-packages}

| | Roblox service | Mint package |
|---|---|---|
| คืออะไร | Singleton ที่ engine เป็นเจ้าของ เข้าถึงด้วย `game:GetService` | Luau module ธรรมดาในโปรเจกต์ของคุณ เข้าถึงด้วย mapping |
| ประกาศใน | header `service` (หน้านี้) | `mint-packages.json`, ประกาศในโค้ดด้วย `package` |
| ความพร้อมใช้ | ทุก place ไม่ต้อง install | ไฟล์บน disk; sync จาก Wally หรือวางด้วยมือ |
| ชื่อที่ Mint รู้จัก | รายชื่อที่ฝังไว้ (`data/sides.json`) | อะไรก็ตามที่ mapping ประกาศ (readers เป็นแบบ strict) |
| ตรวจตอน build | ชื่อมีอยู่และ side ตรงกัน | entry มีอยู่ ไฟล์มีอยู่ side ตรงกัน |
| Cross-talk | alias ของ package ที่เท่ากับชื่อ service ถูกปฏิเสธ ([MINT1603](./errors#MINT1603)) | ชื่อ service ในตำแหน่ง alias ถูกปฏิเสธ ([MINT1603](./errors#MINT1603)) |

ทั้งสอง declare ใน header area ของ class ในลำดับใดก็ได้ ทีละบรรทัดหรือใน block form ดู [Packages](../concepts/packages) และ [ข้อมูลอ้างอิง packages](./packages)

## How completion behaves {#completion}

ใน mint language server หลัง `service ` และบนทุกบรรทัดข้างใน block `service { }` (รวมถึงหลัง comma บนบรรทัดเดียวกันและบนบรรทัดว่าง) completion เสนอ Roblox services ที่ใช้ได้สำหรับ side ของ class: shared services บวกชุดของ side ของตัวเอง โดย side ของ class เป็นตัวตัดสิน (client class → ชุด client, server class → ชุด server; shared → ชุด shared) ชื่อที่ถูก declare ไว้ในไฟล์แล้วจะไม่ถูกเสนออีก และชื่อที่ไม่สามารถเป็น service ได้ (เช่น `ClassName`) จะไม่ถูกเสนอเลย เรื่องนี้ถูกครอบคลุมโดย protocol tests ของ LSP ไม่ใช่โดย editor session ที่ถูกบันทึกไว้ใน Studio; ถือว่า wording ที่แน่นอนของเมนู entries เป็นของ editor แต่ละตัว

## What has been verified {#verified}

- หก services ที่ระบุชื่อไว้ข้างบน: `GetService` สำเร็จทั้งสองฝั่งใน Roblox Studio `0.745.0.7451137` (บันทึกเป็น S13 ใน records ของ repository) ที่มา: `data/sides.json`, `notes.services`
- build-time side check และ error messages สองตัวในหน้านี้ถูก reproduce ด้วย compiler ที่เว็บไซต์นี้ build ขึ้นมา; ตัวอย่าง blocks ข้างบนถูกตรวจโดย docs gate
- entries อีก 338 และการกำหนด side ทั้งหมดนอกเหนือจากหกข้างบน: unverified; มาจาก API dump snapshot อย่างเดียว

ดู [สถานะการตรวจสอบ](../project/verification) สำหรับภาพรวมทั้งหมด
