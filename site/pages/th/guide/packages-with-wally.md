---
translationOf: guide/packages-with-wally.md
sourceHash: 5f5cbc8c752db424
reviewed: false
---

# ใช้ packages กับ Wally

จากศูนย์สู่ class ที่ใช้ package ที่ Wally จัดการ บนโปรเจกต์ที่เริ่มจาก `mint init` คุณต้องมี [Wally](https://github.com/UpliftGames/wally) (package manager สำหรับโปรเจกต์ Roblox) และ Mint ทุกอย่างในคู่มือนี้ถูกตรวจสอบเท่าที่ตรวจได้โดยไม่รัน Wally จริงที่นี่; จุดที่คู่มือแสดง output จาก **stand-in** (สคริปต์ `wally` จำลองใน `PATH` ชั่วคราว) มีการติดป้ายไว้ และไม่ได้รัน `wally install` จริงที่นี่ (ดูหน้า [สถานะการตรวจสอบ](../project/verification))

::: warning
**`wally install` ลบและสร้าง `Packages/`, `ServerPackages/` และ `DevPackages/` ขึ้นมาใหม่** ทุกอย่างที่อยู่ข้างใน รวมถึงไฟล์ที่วางด้วยมือ จะถูกลบออกทันทีและกู้คืนไม่ได้ วาง package ที่ทำด้วยมือไว้ใน `ManualPackages/` แทน Mint เตือนผ่าน `MINT1608` และสแกนทั้งสามโฟลเดอร์บน disk จากชื่อและชนิดของ entry ระดับบนสุดใน `mint packages sync`, `mint packages` และ `mint doctor` แต่ Mint ห้ามผู้ใช้รัน `wally install` เองไม่ได้
:::

## 1. สร้างโปรเจกต์พร้อม Wally ตั้งไว้ {#_1-create-the-project-with-wally-wired-up}

```sh
mint init --packages wally my-game
cd my-game
```

สิ่งที่มันทำ (การรันเดียวกันใช้ได้โดยไม่มีธง และตอบคำถามแบบโต้ตอบ):

- สร้างโปรเจกต์ (เหมือน `mint init` ทุกอย่าง) โดยมี `wally.toml` ที่ `wally init` เขียน (Mint รัน `wally init` ภายใต้ timeout 15 วินาที; ถ้ามันรันไม่ได้หรือไม่เสร็จ Mint เขียน placeholder manifest ของ Wally เองแทน — output บอกว่าต้องแก้สองคีย์ใด);
- map `Packages` ใน `default.project.json` ใหม่ให้อัตโนมัติ และสร้าง `Packages/` พร้อม `.gitkeep` เพื่อให้ `$path` ที่ถูก map มีอยู่จริงก่อนการ install ครั้งแรก (หมายเหตุ: `.gitkeep` ไม่ใช่ link file ของ Wally หรือ `_Index/` ดังนั้นในการรัน `mint packages sync` ครั้งแรก การสแกนระดับบนสุดของ Mint จะแสดง `.gitkeep` ว่าไม่ถูกรู้จักว่าเป็น output ของ Wally และถาม `run wally install anyway? [y/N]` ที่ terminal — ตอบ `y` หรือลบ `Packages/.gitkeep` ก่อน);
- ถาม `Create a ManualPackages folder?` (ค่าเริ่มต้น **No**) — Wally ไม่ต้องมีคำถามสำหรับ `Packages`;
- ไม่สร้างและไม่ map `ServerPackages/` หรือ `DevPackages/`

output ด้านล่างเป็นการรันจริงของ mint build นี้ด้วย `wally` **แบบ stand-in** บน `PATH` (ติดป้ายไว้ตามนั้น); ด้วย Wally จริง `wally init` จะถามคำถามของมันเอง:

```text
Initialized Mint project in my-game
wally init wrote wally.toml.
default.project.json maps: Packages.
```

ตอนนี้ `default.project.json` map `Packages` ใต้ `ReplicatedStorage` และมี `out/shared` อยู่ข้าง ๆ; ไม่มีอะไรอื่นเปลี่ยน

## 2. เพิ่ม dependency {#_2-add-a-dependency}

ไม่มี `wally add`: Wally มี `init`, `install`, `login`, `logout`, `update`, `search`, `package`, `publish` และ `manifest-to-json` (จาก `src/commands/mod.rs` ของมัน อ่านจาก source) คุณเพิ่ม dependency โดยแก้ `wally.toml`

```toml
[package]
name = "myuser/my-game"
version = "0.1.0"
registry = "https://github.com/upliftgames/wally-index"
realm = "shared"

[dependencies]
Promise = "evaera/promise@2.0.1"
```

`evaera/promise` คือ dependency ตัวอย่างใน Wally README Wally ยังมี `[server-dependencies]` สำหรับโมดูลฝั่ง server เท่านั้น และ `[dev-dependencies]` สำหรับ tooling; ตัว dev จะไม่ถูก map โดย Mint เลย

## 3. Install แล้ว sync {#_3-install-then-sync}

```sh
mint packages sync
```

`mint packages sync` รันขั้นตอนติดตั้งและเขียน mapping ในคำสั่งเดียว:

1. อ่าน `wally.toml` (strict reader: manifest ที่ parse ไม่ได้ทำให้ sync หยุด พิมพ์ปัญหา และไม่รันหรือเขียนอะไร) และตรวจ `mint-packages.json` ที่มีอยู่โดยไม่ล้มเหลวกับ link paths ที่ยังไม่มี (`MINT1602`);
2. สแกน `Packages/`, `ServerPackages/` และ `DevPackages/` จากชื่อและชนิดของ entry ระดับบนสุดเท่านั้น (ข้าม `_Index/` โดยไม่เข้าไปอ่านข้างใน และยอมรับ `<alias>.lua` และ `<alias>.luau` ที่ตรงกับ `wally.toml`) โดยถาม `run wally install anyway? [y/N]` ที่ terminal (ค่าเริ่มต้น **No**) หรือข้ามการติดตั้งในโหมด non-interactive หากพบ entry ที่ไม่รู้จัก;
3. รัน `wally install` **ก่อน** เขียน `mint-packages.json` (ข้ามเมื่อใช้ `--no-install` และ `--check` หรือเมื่อไม่มี `wally`) จากนั้นตรวจว่า link file `<alias>.lua` หรือ `<alias>.luau` ที่ถูก map มีอยู่บน disk (โดยไม่ดูข้างใน `_Index/` เลย);
4. เขียน `mint-packages.json` แบบ atomic — ที่นี่คือ entry `Promise` หนึ่งอัน โดยมี `source = "wally"`;
5. ที่ terminal: เสนอให้เขียน Rojo mapping สำหรับโฟลเดอร์ที่โปรเจกต์ที่ตั้งค่าไว้ยังไม่ map (gap เดียวกับที่ `mint check` รายงานเป็น MINT0602)

output ด้านล่างเป็นการรันจริงของ binary นี้ด้วยสคริปต์ `wally` จำลองบน `PATH` ที่สร้าง `Packages/Promise.lua` (ไม่ได้รัน `wally install` จริงที่นี่):

```text
installing 1 package (stand-in wally)
added Promise
mint-packages.json written (added 1, removed 0).
```

ด้วย Wally จริง (ไม่ได้รันที่นี่) ข้อ 3 จะสตรีม output ของ Wally สดขณะดึง packages ลงใน `Packages/_Index/` และเขียน link file ระดับบนสุด `Packages/Promise.lua` จากนั้นข้อ 4 จะเขียน `mint-packages.json` ให้ชี้ไปยัง link file นั้น — ตัวอย่างด้านล่างคือ layout ที่ Wally สร้าง ในที่นี้ด้วย stand-in ที่ทำด้วยมือใน `examples/packages/` (ไม่ได้มาจาก install จริง):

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

::: warning
**เมื่อใช้ `mint packages sync --no-install` ไฟล์ `mint-packages.json` จะถูกเขียนโดยไม่รัน `wally install`** เมื่อ link files ยังไม่มีอยู่บน disk Step 7 จะพิมพ์ `note:` แบบไม่ทำให้ล้มเหลวเพื่อแสดงรายการไฟล์เหล่านั้น (การรันจริงของ binary นี้ด้วย `wally` จำลองบน `PATH` ที่ไม่ถูกเรียกเพราะ `--no-install`):

```text
note: some Wally link files were not found on disk (run `wally install` to create them):
  Promise -> Promise.lua (or Promise.luau) in Packages/
added Promise
mint-packages.json written (added 1, removed 0).
```

จนกว่า `Packages/Promise.lua` จะมีอยู่บน disk ทั้ง `mint build` (เมื่อมี class ที่ declare `Promise`), `mint check`, `mint lsp` และ `mint packages` จะรายงาน `MINT1602` การรัน `mint packages sync` ธรรมดาตามหลัง (หรือรัน `wally install` เอง พร้อมกฎการลบในกล่องด้านบนสุด) จะติดตั้ง link files ได้สะอาดโดยไม่ล้มเหลวด้วย `MINT1602`
:::

sync ยังดรอป dev dependencies โดยไม่ map พวกมัน พร้อมบรรทัดเดียวบอกจำนวนที่ถูกข้าม server dependencies ถูก map เป็น entry ที่มี `realm = "server"`

## 4. ใช้ package ใน class {#_4-use-the-package-in-a-class}

ประกาศมันใน header; ชื่อคือ alias:

```mint no-check reason="the snippet project has no mint-packages.json; the declaration only resolves in a project that has one"
--!strict
className Loader
package Promise

func Load(): any
    return Promise.resolved(nil)
end
```

รูปแบบทั้ง one-name และ block ใช้ได้ทั้งคู่; ดู [หน้า concept ของ packages](../concepts/packages#declaring-a-package) และ [ข้อมูลอ้างอิงของภาษา](../reference/language#headers) ใน Luau ที่ generate ออกมา package จะถูก require ด้วย path ผ่าน Rojo tree ของคุณ; module ที่ generate สำหรับการใช้ `Promise` ข้างต้น require `Packages/Promise` สัมพัทธ์กับ tree เป๊ะ ๆ ไม่ใช่ alias

package ที่เป็น server-realm ประกาศได้เฉพาะจาก class ฝั่ง server; class ที่เป็น client หรือ shared ที่ประกาศมันคือ [MINT1606](../reference/errors#MINT1606)

## 5. ตรวจว่าทุกอย่าง resolve {#_5-check-that-everything-resolves}

```sh
mint check
```

`mint check` ตรวจ type ของโค้ดที่ generate และตรวจ `require` ที่ generate ทุกตัวกับ Rojo sourcemap ด้วย tree ที่ถูกต้องมันผ่าน; ด้วย tree ที่ผิดมันล้มเหลว เช่น `Luau.TypeError: Unknown require: game/ReplicatedStorage/Packages/Typo_alias` (exit 1) `mint build` ไม่ตรวจ packages เลย — build สำเร็จกับไฟล์ mapping ที่เสียก็ต่อเมื่อ mapping ไม่ได้ถูกใช้

## 6. สิ่งที่ mapping ไม่ได้ทำ {#_6-what-the-mapping-does-not-do}

- `wally install` ลบและสร้าง `Packages/`, `ServerPackages/` และ `DevPackages/` ขึ้นมาใหม่ทุกครั้ง (กล่องข้างบนสุด) หลังการแก้ด้วยมือใด ๆ ที่คุณทำใต้โฟลเดอร์เหล่านั้น — การแก้นั้นจะหายไปในการ install ครั้งถัดไป
- Mint ไม่สร้างและไม่ map `ServerPackages/` ใด ๆ เลย เมื่อมี server dependency ให้เขียน mapping ด้วยมือ (หรือใช้ snippet จาก `mint packages` / MINT0602):

```json
"ServerPackages": { "$path": "ServerPackages" }
```

วางใต้ parent ของฝั่ง server ใน `default.project.json` (`ServerScriptService` ในเทมเพลตใหม่)
- dev dependencies (`[dev-dependencies]`) จะไม่ถูก sync เลย; มันใช้สำหรับ tooling ไม่ใช่เกม
- `Cargo`/`rojo`/manager อื่น ๆ: มี boundary แบบ manager-agnostic หนึ่งจุดใน source (`Mint`'s `packages::source`) มี manager หนึ่งตัวที่ต่อสายไว้วันนี้ — Wally เครื่องมืออื่นที่ผลิต layout แบบ `wally.toml`-compatible ใช้ path เดียวกันได้; ไม่มีตัวใดถูกตรวจสอบ

โปรเจกต์ตัวอย่างที่ทำงานได้จริง `examples/packages/` (build โดย `scripts/check-examples.sh`) แสดงทั้งสอง source รวมกัน — entry แบบ Wally และแบบทำด้วยมือ — พร้อม class ที่ใช้แต่ละอันบนฝั่งที่ตรงกัน README ของมันระบุว่า fixtures เป็นของที่ทำด้วยมือและไม่ได้รัน install จริงที่นี่

## ถ้าไม่พบ `wally` {#if-wally-is-not-found}

sync จะทำทุกอย่างยกเว้น install และพิมพ์ notice หนึ่งบรรทัดที่ระบุชื่อ `mint setup` `mint setup` พิมพ์เส้นทางการติดตั้ง Wally ซึ่งคอมไพล์มาจาก tool table เดียวกับที่คำสั่งใช้ (`crates/mint-cli/src/tools.rs`) ไม่ใช่รายการที่คัดลอกด้วยมือ: Rokit (`rokit init` แล้ว `rokit add wally` หรือ `rokit add --global wally`; docs ของ Wally เรียกสิ่งนี้ว่าเส้นทางที่แนะนำ), pre-built binaries จาก [หน้า releases ของ Wally](https://github.com/UpliftGames/wally/releases) หรือ build จาก source (`cargo install --locked --path .` หลัง clone; docs ของ Wally ทดสอบมันด้วย Rust รุ่นล่าสุด) คำสั่งเหล่านั้นไม่ถูกรันใน sandbox นี้; ตรวจ [สถานะการตรวจสอบ](../project/verification) ก่อนเชื่อใจคำสั่งใด ๆ บนเครื่องที่เรายังไม่เคยเห็น
