---
translationOf: guide/lints.md
sourceHash: 6400dcdb5d4b8f67
reviewed: false
---

# ความเข้มงวดและ lint

Mint มีสิ่งที่ตรวจพบสองชนิด **ข้อผิดพลาด**คือกฎของภาษา และปิดไม่ได้ **lint** คือการตรวจที่โปรเจกต์ของคุณเลือกระดับได้ หน้านี้ว่าด้วยการเลือก

## เริ่มแบบเข้มงวดหรือเริ่มแบบผ่อนคลาย {#start-strict-or-start-relaxed}

สวิตช์สามตัวที่ไม่ขึ้นต่อกันกำหนดว่าจะตรวจมากแค่ไหน:

| สวิตช์ | ใน `mint.config` | เปลี่ยนอะไร |
|---|---|---|
| ชุดค่าของ lint (preset) | `lints = relaxed`, `default` หรือ `strict` | ระดับของ lint ทุกตัว |
| การตรวจ type | `typeStrict = true` | luau-lsp ตรวจทุกไฟล์ในโหมด strict รวมถึงไฟล์ที่ไม่มี `--!strict` |
| ฝั่ง | `defaultSide = none` | ทุก class ต้องระบุ `@server`, `@client` หรือ `@shared` |

โปรเจกต์ที่สร้างด้วย `mint init` เริ่มต้นด้วย `typeStrict = true` ส่วนค่าเริ่มต้นของ key นี้ สำหรับโปรเจกต์ที่ตั้งค่าเอง คือ `false` เส้นทางที่สมเหตุสมผล: เริ่มต้นแบบต้นแบบด้วยสิ่งที่ `mint init` ให้มา ถ้าโปรเจกต์มี `typeStrict = false` ให้เปิดเมื่อความผิดพลาดด้าน type ครั้งแรกทำให้คุณเสียเวลาไปทั้งค่ำ และใช้ `lints = strict` กับ `mint check --deny-warnings` เมื่อคุณตั้งค่า CI (ใช้ `mint build --deny-warnings` ในที่ที่ไม่ได้ติดตั้ง luau-lsp และ Rojo ซึ่งจะเห็นเฉพาะคำเตือนของ Mint)

`typeStrict` เปลี่ยนสิ่งที่ถูกรายงาน และไม่เปลี่ยนโค้ดที่ถูกสร้าง ไฟล์เดียวที่มันทำให้การ build เขียนคือ `out/.luaurc` ซึ่งเป็นการตั้งค่า strict สำหรับเครื่องมือที่อ่าน `out/` โดยตรง และเขียนเฉพาะเมื่อไฟล์นั้นหายไป ยังไม่เคยลองกับเกมเต็มรูปแบบ

## ระดับ {#levels}

| ระดับ | ผล |
|---|---|
| `allow` | ไม่รายงาน |
| `warn` | รายงาน และการ build สำเร็จ |
| `deny` | เป็นข้อผิดพลาด การ build ล้มเหลวและไม่เขียนอะไร |
| `forbid` | เหมือน `deny` และไม่มีการตั้งค่าที่เจาะจงกว่ามาลดระดับได้ |

## การตั้งระดับ {#setting-levels}

```text
lints = strict                -- a preset
lint.network = deny           -- a whole category
lint.yield-in-init = allow    -- one lint, by name or by code
```

บรรทัดที่เจาะจงกว่าชนะ: preset แล้วหมวด แล้ว lint `mint lints` พิมพ์ lint ทุกตัวพร้อมระดับในโปรเจกต์นี้ และบรรทัดที่เป็นตัวกำหนด

preset เป็นไปตามความมั่นใจของ Mint `strict` ทำให้ lint ที่ Mint แน่ใจกลายเป็นข้อผิดพลาด ส่วน lint ที่อาจเป็นการเตือนผิดจะไม่ถูก preset ใดทำให้เป็นข้อผิดพลาด `relaxed` ปิด lint ที่อาจเตือนผิด

## อนุญาตเฉพาะจุด {#allowing-one-place}

```mint check id=allow
--!strict
className Loader
service ReplicatedStorage

var Model: Instance = nil :: any

-- mint:allow(yield-in-init, "the model must exist before the object does")
func _init()
    Model = ReplicatedStorage:WaitForChild("Model")
end
```

เหตุผลในเครื่องหมายคำพูดเป็นสิ่งที่ต้องมี คอมเมนต์ท้ายบรรทัดครอบคลุมบรรทัดนั้น ถ้าอยู่ในบรรทัดของตัวเองจะครอบคลุมบรรทัดถัดไป และครอบคลุมทั้งฟังก์ชันเมื่อบรรทัดนั้นเป็นจุดเริ่มของฟังก์ชัน

## lint ฝั่ง runtime {#runtime-lints}

lint บางตัวคอมไพเลอร์ตัดสินไม่ได้ runtime เป็นผู้ตรวจพบขณะเกมทำงาน ใน debug build สำหรับ lint เหล่านั้น ระดับมีความหมายดังนี้:

| ระดับ | ใน debug build |
|---|---|
| `allow` | ไม่พิมพ์อะไร |
| `warn` | หนึ่งบรรทัดในหน้าต่าง Output: `[MINT21xx] message` |
| `deny` | ข้อความเดียวกันถูกโยนเป็นข้อผิดพลาด ณ จุดที่ Mint ตรวจพบ |

release build ไม่อ่านระดับเหล่านี้ `mint:allow` แบบ inline ระบุ lint ฝั่ง runtime ไม่ได้ เพราะไม่มีบรรทัดของซอร์สให้มันครอบคลุม

[ข้อมูลอ้างอิงของ lint](../reference/lints) มีรายการ lint ทุกตัวพร้อมหมวด ค่าเริ่มต้น และระดับความแน่นอน

## สิ่งที่ต้องระวัง {#watch-for}

- **lint ที่เป็น `allow` ไม่ได้แปลว่าปัญหาหายไป** ควรใช้รูปแบบ inline ที่มีเหตุผล มากกว่าการปิด lint ทั้งโปรเจกต์
- **คำเตือนของ luau-lsp ไม่ใช่ lint ของ Mint** มันมีชื่อแบบ `Luau.*` และควบคุมด้วยวิธีของ luau-lsp เอง กับ `--!strict` / `--!nonstrict` ในบรรทัดที่ 1
- **`--deny-warnings` มีสองความหมาย** กับ `mint build` คำสั่งจะล้มเหลวเมื่อมีคำเตือนของ Mint กับ `mint check` คำสั่งจะล้มเหลวเมื่อมีคำเตือนของ luau-lsp ในโค้ดของคุณด้วย ส่วนข้อผิดพลาดด้าน type ที่ทราบอยู่แล้วของไลบรารี signal ที่นำมาใช้ไม่เข้าข่ายทั้งสองแบบ: `mint check` ระบุไว้ในบรรทัด `note:` บรรทัดเดียวและไม่นับรวม ดังนั้นทั้งสองคำสั่งจึงผ่านในโปรเจกต์ใหม่

## ตรวจสอบแล้ว {#verified}

ระดับ preset และคอมเมนต์แบบ inline ถูกครอบคลุมด้วยการทดสอบของชุดตรวจ ในบรรดา lint ฝั่ง runtime มีสองตัวที่เคยเห็นใน Roblox Studio (`use-after-destroy` ที่ระดับ `warn` และ `double-destroy-pooled` ที่ระดับ `deny`) ตัวอื่นเคยรันเฉพาะใน Lune ดู[สถานะการตรวจสอบ](../project/verification#lints)
