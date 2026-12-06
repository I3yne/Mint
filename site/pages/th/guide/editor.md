---
translationOf: guide/editor.md
sourceHash: c7d423d905410c52
reviewed: false
---

# ตั้งค่า editor

Mint มี language server คือ `mint lsp` ซึ่งใช้ได้กับ editor ใดก็ตามที่รองรับ Language Server Protocol ส่วน Zed มี extension ที่ตั้งค่าให้

## สิ่งที่คุณได้ {#what-you-get}

| ความสามารถ | มาจาก |
|---|---|
| ข้อผิดพลาดและ lint ของ Mint ขณะพิมพ์ | Mint |
| ข้อผิดพลาดของ type ที่บรรทัดของไฟล์ `.mint` | luau-lsp ผ่าน Mint |
| hover ภายในเนื้อหาของฟังก์ชัน และบน annotation ชื่อ `service` และอีเวนต์ของ `on` | Mint + luau-lsp |
| ไปยังนิยาม: class สมาชิก `delegates`, `super`, `override` เป้าหมายของ `on` และ `type`/`const`/`local` ในไฟล์เดียวกัน | Mint |
| ไปยังนิยาม: ตัวแปร local และพารามิเตอร์ | luau-lsp ผ่าน Mint |
| โครงร่าง (outline) ของไฟล์ (`var`, `const`, `local`, `type`, `func`, `signal`, `on`, `requires`, `struct`, `enum`, `interface`) | Mint |
| completion ของ annotation และอาร์กิวเมนต์ คำสงวน ชื่อ type (`var a: `, พารามิเตอร์/ค่าที่คืน, field ของ `struct`, method ของ `interface`, `type Name = `, `local b: `, `{ x: }`) และชื่อหลัง `extends`, `use`, `requires`, `delegates`, `on`, `match`/`case`, `is` และ `replicate(` | Mint |
| completion ในเนื้อหาฟังก์ชันและค่าเริ่มต้นของการประกาศ (`var`, `const`, `local`, `has`, ค่าเริ่มต้นพารามิเตอร์ `func`, ค่าเริ่มต้น field ของ `struct`): สมาชิก ตัวแปร local, global และ `Instance.new("...")` | luau-lsp ผ่าน Mint |
| signature help ในเนื้อหาฟังก์ชันและค่าเริ่มต้นของการประกาศ | luau-lsp ผ่าน Mint |
| inlay hint: type ของ `var` และ `has` (รวมถึงอาเรย์และดิกชันนารี) อาร์กิวเมนต์ของ `<Class>.new(...)` พารามิเตอร์ของ `on` และ `: ()` ของ `func` บนบรรทัดประกาศ; ตัวแปร local การเรียกใช้ และฟังก์ชันย่อยในเนื้อหา | Mint + luau-lsp |
| rename, references, การจัดรูปแบบ และ code action | ยังไม่ได้ทำ |

[ข้อมูลอ้างอิงของ language server](../reference/lsp) มีรายละเอียดและตัวเลือก

## สิ่งที่ต้องมี {#what-it-needs}

- `mint` ใน `PATH`
- สำหรับทุกอย่างที่มาจาก luau-lsp: `luau-lsp` (ใน `PATH` หรือระบุไว้ใน `analyzer` ของ `mint.config`), `rojo` ใน `PATH` และรัน `mint build` ในโปรเจกต์แล้วหนึ่งครั้ง

ถ้าไม่มี luau-lsp ข้อความวินิจฉัยของ Mint เอง โครงร่าง และการไปยังนิยามข้ามไฟล์ยังใช้ได้ และ server จะบอกหนึ่งครั้งว่าขาดอะไร

## Zed {#zed}

extension นี้ไม่ได้อยู่ในทะเบียน extension ของ Zed ต้องติดตั้งจาก repository ที่ clone มา และ Zed เป็นผู้คอมไพล์ คุณจึงต้องมี Rust ที่ติดตั้งด้วย rustup ด้วย

```sh
cd Mint
cargo install --path crates/mint-cli --locked
```

จากนั้นใน Zed ให้รัน `zed: install dev extension` จาก command palette แล้วเลือกไดเรกทอรี `zed` ของ repository ที่ clone มา

Zed ดึง grammar จาก GitHub ที่ commit ที่ `zed/extension.toml` ระบุไว้ repository เป็น public จึงดึงได้โดยไม่ต้องล็อกอิน

ถ้าติดตั้งไม่สำเร็จ สาเหตุอยู่ใน log ของ Zed: `zed: open log`

การตั้งค่าไม่บังคับ id ของ server คือ `mint-lsp`:

```json
{
  "lsp": {
    "mint-lsp": {
      "binary": { "path": "/home/me/.cargo/bin/mint", "arguments": ["lsp"] },
      "initialization_options": { "buildOnSave": false, "inlayHints": true }
    }
  }
}
```

inlay hint ถูกปิดไว้ใน Zed ตามค่าเริ่มต้น ให้เปิดการตั้งค่า `inlay_hints` ของ Zed เองเพื่อให้เห็น extension ยังมี snippet มาให้ด้วย: พิมพ์ `class`, `system`, `remote`, `bind` และอื่น ๆ ในไฟล์ `.mint`

## LSP client ตัวอื่น {#any-other-lsp-client}

client ทุกตัวต้องการข้อมูลสี่อย่างเหมือนกัน:

| การตั้งค่า | ค่า |
|---|---|
| คำสั่ง | `mint lsp` |
| ช่องทางสื่อสาร | stdio |
| ไฟล์ | `*.mint`, language id `mint` |
| รากของ workspace | ไดเรกทอรีที่มี `mint.config` |

```json
{
  "command": ["mint", "lsp"],
  "filetypes": ["mint"],
  "rootPatterns": ["mint.config"]
}
```

ชื่อของคีย์เหล่านี้ต่างกันไปในแต่ละ client การเน้นสีไวยากรณ์ไม่ได้เป็นส่วนหนึ่งของโพรโทคอล ถ้าไม่มี extension สำหรับ editor ของคุณ ไฟล์ `.mint` จะเป็นข้อความธรรมดาที่มีข้อความวินิจฉัย repository มี grammar ของ Tree-sitter อยู่ใน `tree-sitter-mint/` สำหรับ editor ที่ใช้ได้

## VS Code {#vs-code}

repository มี extension ของ VS Code ตัวเก่าอยู่ใน `extension/` ซึ่งเก็บไว้ตามเดิมและไม่ได้พัฒนาต่อ มันมีการเน้นสี snippet ข้อความวินิจฉัยของคอมไพเลอร์ completion จาก schema ของโปรเจกต์ และคำสั่งที่แปลงข้อผิดพลาดของ Roblox เป็นบรรทัดของไฟล์ `.mint` มันไม่ได้ใช้ `mint lsp` เจ้าของโปรเจกต์เคยลองบน VS Code 1.144.1 บน Windows และ WSL

## สิ่งที่ต้องระวัง {#watch-for}

- **"Type checking is paused."** ขณะที่ไฟล์ใดก็ตามของโปรเจกต์มีข้อผิดพลาดของ Mint จะไม่มีการสร้างอะไรใหม่ luau-lsp จึงตรวจไฟล์ที่เปลี่ยนไปไม่ได้ ไฟล์เหล่านั้นจะแสดงบรรทัดข้อมูลหนึ่งบรรทัดแทนข้อผิดพลาดของ type ให้แก้ข้อผิดพลาดของ Mint
- **"Failed to load sourcemap.json for workspace '...' ... Studio Plugin".** ถ้าติดตั้ง Luau extension แยกต่างหากของ Zed ไว้ แล้วเปิดไฟล์ `.luau` (เช่น `out/*.luau`) Zed จะรัน `luau-lsp` แยกอีกตัวที่มองหา `sourcemap.json` ที่รากของโปรเจกต์ (`mint lsp` เก็บ sourcemap ของตัวเองไว้ที่ `.mint/lsp/sourcemap.json`) ใน `.zed/settings.json` ให้ตั้งค่า `"languages": { "Luau": { "language_servers": ["!luau-lsp", "..."] } }` หรือชี้ `lsp.luau-lsp.settings.luau-lsp.sourcemap.sourcemapFile` ไปที่ `".mint/lsp/sourcemap.json"`
- **completion ของนิพจน์ผ่าน luau-lsp (ในเนื้อหาฟังก์ชันและค่าเริ่มต้นของการประกาศ) ต้องการโปรเจกต์ที่คอมไพล์ผ่าน** ยกเว้นบรรทัดที่คุณกำลังพิมพ์ ส่วนชื่อในโปรเจกต์และสมาชิกที่ Mint รู้จักเองยังใช้ได้เสมอ
- **hover แสดง type ไม่ใช่เอกสาร** สำหรับ API ของ Roblox
- **เครื่องหมายวงเล็บหรือสตริงที่ไม่ได้ปิดจะหยุดการอ่านส่วนที่เหลือของไฟล์** ข้อผิดพลาดของการประกาศและเนื้อหาฟังก์ชันที่เป็นอิสระต่อกันในไฟล์เดียวกันจะถูกรายงานพร้อมกัน แต่ `{`, `(` หรือสตริงที่ไม่ได้ปิดจะหยุดการอ่านส่วนที่เหลือของไฟล์นั้นจนกว่าจะปิดให้ครบ
- **การเว้นวรรคในจุดประกาศเปิดเมนู completion โดยอัตโนมัติ** การพิมพ์ `: ` หลัง `var` พารามิเตอร์ ค่าที่คืน หรือ `local` การพิมพ์ `= ` / `:= ` ในค่าเริ่มต้นของการประกาศ หรือเว้นวรรคหลัง `extends`, `use`, `implements`, `requires` หรือ `on` จะเปิดเมนู completion ทันที ส่วนต้นบรรทัดว่างให้กด `ctrl-space` หรือเริ่มพิมพ์คำสงวน

## ตรวจสอบแล้ว {#verified}

server ถูกทดสอบโดยไม่ใช้ editor ในชุดตรวจ: การทดสอบสื่อสารด้วยโพรโทคอลกับ `mint lsp` ตัวจริง บางรายการมี luau-lsp ตัวจริงอยู่เบื้องหลัง ใน Zed เจ้าของโปรเจกต์ไล่ทดลองความสามารถด้วยมือบน Linux: การเน้นสี โครงร่าง ข้อความวินิจฉัย ข้อผิดพลาดของ type, hover, การไปยังนิยาม ข้อความเมื่อขาดเครื่องมือ snippet, completion, signature help และ inlay hint บน Zed 1.29.3 และ 1.30.2 **ยังไม่ได้ตรวจสอบ:** Zed บน macOS หรือ Windows, Zed เวอร์ชันอื่น, LSP client ตัวอื่น รวมทั้งหน่วยความจำและเวลาเริ่มต้นของ server ดู[สถานะการตรวจสอบ](../project/verification#editor)
