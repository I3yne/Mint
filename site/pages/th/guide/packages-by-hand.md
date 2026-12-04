---
translationOf: guide/packages-by-hand.md
sourceHash: e8613a44521f5eac
reviewed: false
---

# ใช้ package ที่ไม่ได้มาจาก package manager

ไม่ใช่ทุกโปรเจกต์บนโลกจะใช้ Wally package ที่คุณ vendor เอง — `.luau` ไฟล์เดียว หรือ tree เล็ก ๆ ที่คุณคัดลอกมา — ใช้ได้แบบเดียวกับ package ที่จัดการโดย manager ต่างกันอย่างเดียว: entry ใน mapping file เป็นของคุณที่จะเขียน (`mint packages sync` จะไม่สร้างมันขึ้นมา เพราะมันไม่มี manager ให้อ่าน)

ตัวอย่างที่ทำงานได้จริงของเรื่องนี้คือ package `Greeter` ใน `examples/packages/`: module ที่ทำด้วยมือหนึ่งตัวใต้ `lib/` ใช้โดย class ทั้งสองฝั่ง คู่มือนี้สร้างมันขึ้นมาใหม่จากศูนย์

::: warning
**`wally install` ลบและสร้าง `Packages/`, `ServerPackages/` และ `DevPackages/` ขึ้นมาใหม่** ทุกอย่างที่อยู่ข้างใน รวมถึงไฟล์ที่วางไว้ด้วยมือ จะถูกลบออกทันทีและกู้คืนไม่ได้ วาง package ที่ทำด้วยมือไว้ในโฟลเดอร์ของคุณเอง (`ManualPackages/`, `lib/`, ที่ใดก็ตามที่ Wally ไม่ได้เป็นเจ้าของ) Mint เตือนผ่าน `MINT1608` และสแกนทั้งสามโฟลเดอร์บน disk จากชื่อและชนิดของ entry ระดับบนสุดใน `mint packages sync`, `mint packages` และ `mint doctor` (แม้ก่อนที่ไฟล์จะถูกเพิ่มลงใน `mint-packages.json`) แต่ Mint ห้ามผู้ใช้รัน `wally install` เองไม่ได้
:::

## 1. เขียนหรือ vendor module {#_1-write-or-vendor-the-module}

สร้างโฟลเดอร์ที่คุณจะเป็นเจ้าของ `ManualPackages/` คือสิ่งที่ docs และเครื่องมือของ Mint เรียกว่า "โฟลเดอร์ที่ Wally ไม่ได้เป็นเจ้าของ"; ตัวอย่างใช้ `lib/` และมันทำงานเหมือนกัน:

```text
ManualPackages/Greeter.luau
```

```luau hand
--!strict
local Greeter = {}

function Greeter.hello(name: string): string
	return "Hello, " .. name .. "!"
end

return Greeter
```

`.luau` ไฟล์ธรรมดาก็ใช้ได้; `.lua` ก็ได้เช่นกัน module นี้คือ ModuleScript ในมุมมองของ Roblox: `require` ที่ Mint emit ออกมาทุกตัวต้องเจอมันในที่นั้นเป๊ะ ๆ ดังนั้นจงเก็บโฟลเดอร์ไว้ให้นิ่ง และอยู่นอกสิ่งใดก็ตามที่ package manager เขียนซ้ำ (กล่องข้างบน)

## 2. Map โฟลเดอร์ใน `default.project.json` {#_2-map-the-folder-in-default-project-json}

ใต้ parent ที่ฝั่งตรงกับที่ package อยู่ — ที่นี่คือ `ReplicatedStorage` เหมือนในตัวอย่าง:

```json
"ReplicatedStorage": {
  "SharedContent": { "$path": "out/shared" },
  "Lib": { "$path": "lib" }
}
```

ถ้ามันขาดหายไป `mint packages sync` จะเสนอให้เขียน mapping ให้โปรเจกต์ที่ตั้งค่าไว้ (ที่ terminal) และ `mint check` จะรายงาน MINT0602 พร้อม gap เดียวกัน snippet ที่มันพิมพ์ออกมาสำหรับโฟลเดอร์ `ManualPackages`; แทนที่ path ด้วยของคุณเองถ้าคุณเก็บโฟลเดอร์ในชื่ออื่น (`Lib` ของตัวอย่างคือแนวคิดเดียวกัน)

## 3. ประกาศมันใน `mint-packages.json` {#_3-declare-it-in-mint-packages-json}

`mint packages sync` รู้จักเฉพาะ manager; manual entry ต้องเขียนเอง รูปแบบคือไฟล์ mapping แบบ strict โดยมี `source = "manual"` และไม่มี `from`:

```json
{
  "Greeter": {
    "$path": "lib/Greeter.luau",
    "source": "manual"
  }
}
```

กฎที่ใช้กับ entry ที่เขียนด้วยมือตรงกับ entry ที่ sync มาทุกประการ: alias เป็น identifier ที่ถูกต้อง, `$path` มีอยู่จริงสัมพัทธ์กับ root ของโปรเจกต์, key คือ `$path`, `source`, `realm`, `dev`, `from` (manual entry ไม่มี `from`) และ key ที่ไม่รู้จักคือ error แบบ locate ได้ ([MINT1601](../reference/errors#MINT1601)/[MINT1602](../reference/errors#MINT1602)) ถ้าคุณวางไฟล์หรือโฟลเดอร์ใด ๆ ข้างใน `Packages/`, `ServerPackages/` หรือ `DevPackages/` ในโปรเจกต์ที่มี `wally.toml` คำสั่ง `mint packages sync` จะแจ้งในขั้นตอนการสแกนโฟลเดอร์ระดับบนสุดของ Step 4 (พร้อมติดป้าย `declared as a manual package in mint-packages.json` เมื่อมันมี manual entry แบบ `MINT1608` ด้วย) และถามก่อนรัน `wally install` ที่ terminal หรือข้ามการติดตั้งในโหมด non-interactive — ย้ายไฟล์ไปยัง `ManualPackages/` แทน

## 4. ใช้มันใน class {#_4-use-it-in-a-class}

```mint no-check reason="the snippet project has no mint-packages.json; the declaration only resolves in a project that has one (see examples/packages)"
--!strict
className GreeterUser
package Greeter
```

ดู [หน้า concept](../concepts/packages#declaring-a-package) สำหรับรูปแบบการประกาศและ output ที่คอมไพล์แล้ว; ไฟล์ `src/common/GreetUser.mint` ของโปรเจกต์ตัวอย่างใช้ block form พร้อม package ที่ทำด้วยมือและ package ที่จัดการโดย manager ด้วยกัน

## 5. ตรวจ {#_5-check}

```sh
mint check
```

และนั่นแหละ จบแล้ว path ที่หายไปคือ MINT1602; alias ที่ไม่รู้จักใน header `package` คือ MINT1605 พร้อมรายชื่อชื่อที่อยู่ในไฟล์; manual entry ที่เป็น server-realm ใช้จากโค้ดฝั่ง client หรือ shared คือ MINT1606

## เมื่อมี manager เข้ามาเกี่ยวข้องในภายหลัง {#when-a-manager-is-involved-after-all}

ถ้าขั้นตอนภายหลังเพิ่ม Wally เข้าโปรเจกต์นี้ (`mint init --packages wally` ใช้ได้เฉพาะโปรเจกต์ใหม่): รัน `wally init` เอง เพิ่ม dependencies ของคุณใน `wally.toml` แล้วรัน `mint packages sync` sync จะเพิ่ม entry ของ manager ไว้ข้าง ๆ manual entry ของคุณ และเก็บทุกอย่างที่คุณเขียนไว้: manual entry จะไม่ถูกแตะต้อง และ alias ที่ manager ต้องการแต่ไฟล์ map ไว้แล้วคือ conflict ที่ถูกรายงาน — ไม่มีอะไรถูก overwrite

::: warning
**หลัง `mint packages sync --no-install` ไฟล์ `mint-packages.json` จะถูกเขียนก่อนที่ Wally จะสร้าง link files บน disk** ระหว่างการรัน `--no-install` นั้น Step 7 จะพิมพ์ `note:` แบบไม่ทำให้ล้มเหลวเพื่อแสดงรายการ link files `<alias>.lua` (หรือ `.luau`) ที่ยังไม่มีและเตือนให้รัน `wally install` จนกว่า link files เหล่านั้นจะมีอยู่ `mint build` (เมื่อมี class ที่ declare package นั้น), `mint check`, `mint lsp` และ `mint packages` จะรายงาน `MINT1602` การรัน `mint packages sync` ธรรมดาตามหลัง (หรือรัน `wally install` เอง พร้อมกฎการลบในกล่องด้านบนสุด) จะติดตั้ง link files ได้สะอาดโดยไม่ล้มเหลวด้วย `MINT1602` หากโปรเจกต์ไม่มี `wally.toml` คำสั่ง `mint packages sync` จะข้ามการสแกน การติดตั้ง และการตรวจ link files และระบุว่าไม่มี `wally.toml` จึงไม่มีอะไรถูกติดตั้ง
:::

ดูเพิ่มเติม: [ใช้ packages กับ Wally](./packages-with-wally), [หน้า concept ของ packages](../concepts/packages) และ [ข้อมูลอ้างอิง packages](../reference/packages)
