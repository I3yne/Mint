---
translationOf: concepts/plugins.md
sourceHash: 8ce737fa50f38d19
reviewed: false
---

# การทำงานของ plugin

plugin คือไดเรกทอรีหนึ่งในโปรเจกต์ของคุณบวกกับสวิตช์หนึ่งตัวใน `mint.config` มันให้สิ่งสามอย่างแก่ Mint ได้แก่ **annotation** ใหม่ (จัดการตอน build โดย **template** ของ plugin นั้น) **runtime module** (ไฟล์ Luau ที่ถูกคัดลอกเข้าไปใน output) และรายชื่อ plugin อื่นที่มันพึ่งพา นั่นคือ model ทั้งหมด ส่วนที่เหลือของหน้านี้คือรายละเอียดและข้อจำกัดที่พูดตรงๆ

plugin มีอยู่เพราะ Mint เปิดกว้างในเรื่องที่โปรเจกต์ได้รับอนุญาตให้รู้ คอมไพเลอร์มาพร้อมกับสามตัว (`input`, `component`, `replication`) เพราะเอกสาร runtime และ analyzer ของ Mint เองต้องใช้มัน สิ่งที่ plugin ตัวใดทำได้ plugin ของคุณก็ทำได้ — ยกเว้นส่วนของ built-in ที่เป็นความรู้ของคอมไพเลอร์ ไม่ใช่ความสามารถของ plugin (ดู [Built-in plugins](../reference/plugins-built-in))

## ชื่อใน `plugins` มาจากไหน {#where-a-name-in-plugins-comes-from}

```ini
-- mint.config
plugins = input, audit
```

สำหรับแต่ละชื่อ Mint ค้นตามลำดับดังนี้

1. **ไดเรกทอรี `plugins/<name>/` ในโปรเจกต์ของคุณ** — ชนะเสมอ ถ้าคุณเขียน `plugins/input/` ของตัวเอง built-in `input` จะถูกบังเงาไปเงียบๆ ไม่มีอะไรเตือนคุณ
2. **built-in** — `input`, `component`, `replication` ถูกคอมไพล์อยู่ในตัวคอมไพเลอร์ descriptor ของมันถูกประกาศไว้ใน source ของคอมไพเลอร์ (`builtin` ใน `crates/mint-core/src/plugins/mod.rs`) และไม่มีไฟล์ descriptor ที่คอมไพเลอร์อ่านเลย: `plugins/input/plugin.config` และ `plugins/component/plugin.config` ใน repository เป็นสำเนาอ้างอิงเท่านั้น ส่วน `replication` ไม่มีไฟล์แบบนั้น ตัว module ถูกฝังมาจากไฟล์ใน repository ด้วย `include_str!` ดังนั้น bytes ของไฟล์เหล่านั้นคือสิ่งที่ทำงานจริง
3. ไม่มีอย่างอื่น ชื่อที่ไม่มีทั้งไดเรกทอรีและ built-in คือข้อผิดพลาด (`cannot read plugin '<name>'` โค้ด `MINT0001`) ไดเรกทอรีที่ไม่ได้ระบุใน `mint.config` จะไม่ถูกอ่านเลย แม้ว่าเนื้อหาข้างในจะเสีย

ไฟล์ของ plugin มีเพดานขนาดหนึ่งเมกะไบต์ `mint.config` คั่นด้วยจุลภาคและมีคอมเมนต์ `--` ได้ ส่วน descriptor (`plugins/<name>/plugin.config`) ใช้ไวยากรณ์เดียวกัน

## อะไรไปอยู่ที่ไหน {#what-lands-where}

descriptor ประกาศ module ด้วย `provides = Name:side:path` โดยที่ `side` เป็น `shared`, `server` หรือ `client` เมื่อ (และเมื่อนั้นเท่านั้น) มี class ใดอ้างอิงถึง module นั้นด้วยชื่อ:

- ไฟล์ถูกคัดลอกแบบ **verbatim** ไปยัง `out/<side>/Mint/<Name>.luau` — Mint ไม่เคยแยกวิเคราะห์มันเลย;
- โค้ดที่สร้างขึ้น require มันด้วย `require(script.Parent.Mint.<Name>)` (require แบบ Rojo instance ธรรมดา);
- marker `__MINT_REQUIRE_<RuntimeName>__` ภายในไฟล์ที่ provide — และเฉพาะสิบเอ็ดชื่อของ runtime เท่านั้น — ถูกแทนที่ด้วย require แบบ Rojo-relative (`require(script.Parent.TableUtil)` และที่คล้ายกัน) marker ที่ไม่รู้จักทำให้ build ล้มเหลว (`MINT0001`) แต่เฉพาะเมื่อ module ถูก emit ออกมาจริงๆ เท่านั้น module ที่ provide แล้วไม่มี class ใดอ้างอิง จะไม่ถูกคัดลอก ไม่ถูกแยกวิเคราะห์ และไม่ถูกตรวจสอบเลย — แต่ไฟล์ต้องมีอยู่จริง: ไฟล์ที่ประกาศไว้ทุกไฟล์ถูกตรวจว่ามีอยู่ตอนโหลด plugin ถ้าไฟล์นั้นเป็น Luau ที่ไม่ถูกต้อง `mint build` จะเงียบ และ `mint check` จะชี้ไปที่สำเนาใน `out/`

ใน Rojo tree module เหล่านี้อยู่ที่ `MintShared.Mint.<Name>`, `MintServer.Mint.<Name>` และฝั่ง client ที่เทียบเท่ากัน — เป็นพี่น้องกับโมดูล class ที่สร้างขึ้น ดังนั้น relative require จึง resolve ได้

การมองเห็นข้ามฝั่งถูกบังคับที่จุดใช้งาน ในทั้งสองทิศทาง: class ฝั่ง server อ้างชื่อ module ของ client ไม่ได้ (`MINT0902`), class ฝั่ง client อ้างชื่อ module ของ server ไม่ได้ (`MINT0901`) และ class แบบ shared อ้างไม่ได้ทั้งคู่ (`MINT0903`) module ที่เป็น side `shared` มองเห็นได้ทุกที่

## hook คืออะไร {#what-a-hook-is}

**hook** คือส่วนของข้อความ Luau ที่ถูกห่อด้วย template แล้วแทรกโดย Mint ณ จุดตายตัวสี่จุด:

- `hook.init` — เข้าไปใน `__plugin_init(self)` ที่สร้างขึ้น: ทำงานใน `Class.new()` ก่อน `_init` ต่อหนึ่ง instance;
- `hook.ready` — เข้าไปใน `__plugin_ready(self)` ที่สร้างขึ้น: ทำงานในเฟส ready หลัง `_init` ใน thread ใหม่;
- `hook.destroy` — เข้าไปใน `__plugin_destroy(self)` ที่สร้างขึ้น: ทำงานภายใน `Destroy()` และมีการป้องกันการเข้าซ้ำ;
- `hook.epilogue` — ถูกต่อท้ายแบบ verbatim ตรงท้ายโมดูลที่สร้างขึ้น (หลัง type ที่ export ก่อน `return`): ทำงานครั้งเดียวต่อโมดูล class ตอน require.

hook ทำงานกับ **ทุก class ในโปรเจกต์** ตามลำดับใน `mint.config` (hook ประเภท destroy ทำงานย้อนลำดับ) ไม่มีการ opt-in เป็นราย class สิ่งเดียวที่ป้องกันได้คือการเขียนเงื่อนไขไว้ใน template (`{% if class.annotationArgs.audit %}…{% endif %}`) ซึ่งเป็นวิธีที่ component plugin ในตัวใช้ซ่อนบรรทัด `register(...)` ของมันไว้หลัง `@component(...)`

ภายใน hook `self` เป็น `any` และไม่ได้รับการตรวจสอบใดๆ เกินกว่าที่ analyzer ทำกับไฟล์ที่สร้างขึ้น body ของ hook ไม่เคยถูกคอมไพล์โดย Mint แต่ถูกแทนที่แล้วค่อยให้ analyzer ตรวจ (ถ้าคุณรัน `mint check`)

## annotation คืออะไร {#what-an-annotation-is}

annotation (`@audit("combat")`) คือรายการ argument ที่ผูกติดกับการประกาศ class, field หรือ method Mint รวบรวมมันไว้ใน schema ของ class annotation **ไม่ทำอะไรเลย** ด้วยตัวมันเอง ผู้บริโภคเพียงรายเดียวของมันคือ template ของ plugin นั้นเอง ผ่าน schema JSON: อาร์เรย์ `annotations` และสตริง `annotationArgs.audit` (argument ในรูปข้อความต้นฉบับดิบ ไม่เคยถูกประเมินค่า — `"combat"` รวมเครื่องหมายคำพูดมาด้วยเมื่อคุณ splice มันลงในตำแหน่ง string ซึ่งเป็นสิ่งที่ [ตัวอย่าง](../examples/plugin) แสดงพอดี)

annotation ที่ไม่มี plugin ตัวไหนที่เปิดใช้งานเป็นเจ้าของคือข้อผิดพลาด (`MINT0120`) ชื่อที่สงวนไว้ (`ready`, `server`, `client`, `remote`, `replicated`, `bind`) คือข้อผิดพลาด และ plugin สองตัวที่เป็นเจ้าของชื่อเดียวกันคือข้อผิดพลาด annotation ที่อยู่ผิดชนิดของสมาชิกคือข้อผิดพลาดสำหรับเป้าหมาย `field` และ `func` (`MINT0120`) แต่ถูก**ยอมรับแบบเงียบๆ** สำหรับเป้าหมาย `class`

## เส้นเดียวที่ plugin ข้ามไม่ได้ {#the-one-line-a-plugin-cannot-cross}

built-in เปลี่ยนวิธีคอมไพล์ class — replication plugin รวบรวม field ที่เป็น `@replicated` และฟังก์ชันที่เป็น `@remote` เข้าด้วยกันเป็นระบบ replication ทั้งระบบ ส่วน component plugin ตรวจสอบ `@component` และลายเซ็น `_init(instance: Instance)` plugin ของคุณเองไม่ได้สิ่งเหล่านั้นเลย: ไม่มี syntax ใหม่ ไม่มีการเขียนเนื้อความของสมาชิกใหม่ ไม่มี build stage ใหม่ ไม่มี diagnostic ของตัวเอง และไม่มี type surface สำหรับ module ของมัน plugin ของคุณเองคือ: **ไดเรกทอรีหนึ่ง, `plugin.config` หนึ่ง, verbatim Luau module กี่ตัวก็ได้, template กี่ไฟล์ก็ได้ และรายชื่อ annotation สำหรับ class/field/method ที่ template ของคุณเลือกตอบสนองได้**

สำหรับไวยากรณ์ที่แน่นอนของ descriptor ภาษา template และทุก error code ที่ descriptor สร้างได้ ดูที่ [ข้อมูลอ้างอิง plugin.config](../reference/plugin-config) สำหรับ plugin ที่ครบถ้วน รันได้จริง และเล็กอย่างตั้งใจ ดูที่ [คู่มือเขียน plugin ของคุณเอง](../guide/write-a-plugin) และ [ตัวอย่าง plugin](../examples/plugin)
