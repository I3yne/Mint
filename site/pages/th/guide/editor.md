---
translationOf: guide/editor.md
sourceHash: a01e89035c5fb482
reviewed: false
---

# ตั้งค่า editor

Mint มี language server คือ `mint lsp` ซึ่งใช้ได้กับ editor ใดก็ตามที่รองรับ Language Server Protocol ส่วน Zed มี extension ที่ตั้งค่าให้

## สิ่งที่คุณได้ {#what-you-get}

| ความสามารถ | มาจาก |
|---|---|
| ข้อผิดพลาดและ lint ของ Mint ขณะพิมพ์ | Mint |
| ข้อผิดพลาดของ type ที่บรรทัดของไฟล์ `.mint` | luau-lsp ผ่าน Mint |
| hover ภายในเนื้อหาของฟังก์ชัน | luau-lsp ผ่าน Mint |
| ไปยังนิยาม: class และสมาชิก ข้ามไฟล์ | Mint |
| ไปยังนิยาม: ตัวแปร local และพารามิเตอร์ | luau-lsp ผ่าน Mint |
| โครงร่าง (outline) ของไฟล์ | Mint |
| completion ของ annotation คำสงวน และชื่อหลัง `extends`, `use`, `on` และคำทำนองเดียวกัน | Mint |
| completion ภายในเนื้อหาของฟังก์ชัน: สมาชิก ตัวแปร local และ global | luau-lsp ผ่าน Mint |
| signature help และ inlay hint | luau-lsp ผ่าน Mint |
| completion ของ type, rename, references, การจัดรูปแบบ และ code action | ยังไม่ได้ทำ |

[ข้อมูลอ้างอิงของ language server](../reference/lsp) มีรายละเอียดและตัวเลือก

## สิ่งที่ต้องมี {#what-it-needs}

- `mint` ใน `PATH`
- สำหรับทุกอย่างที่มาจาก luau-lsp: `luau-lsp` (ใน `PATH` หรือระบุไว้ใน `analyzer` ของ `mint.config`), `rojo` ใน `PATH` และรัน `mint build` ในโปรเจกต์แล้วหนึ่งครั้ง

ถ้าไม่มี luau-lsp ข้อความวินิจฉัยของ Mint เอง โครงร่าง และการไปยังนิยามข้ามไฟล์ยังใช้ได้ และ server จะบอกหนึ่งครั้งว่าขาดอะไร

## Zed {#zed}

extension นี้ไม่ได้อยู่ในทะเบียน extension ของ Zed ต้องติดตั้งจาก repository ที่ clone มา และ Zed เป็นผู้คอมไพล์ คุณจึงต้องมี Rust ที่ติดตั้งด้วย rustup ด้วย

```sh
cd Mint-Extension
cargo install --path crates/mint-cli --locked
python3 scripts/zed_check.py local-grammar
```

จากนั้นใน Zed ให้รัน `zed: install dev extension` จาก command palette แล้วเลือกไดเรกทอรี `zed` ของ repository ที่ clone มา

คำสั่งที่สามชี้ extension ไปยัง grammar ใน repository ที่คุณ clone มา ถ้าไม่ทำ Zed จะพยายามดึง grammar จาก GitHub ซึ่งใช้ได้เฉพาะเมื่อ `git` ของ Zed ล็อกอินเข้า repository ได้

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
- **completion ภายในฟังก์ชันต้องการโปรเจกต์ที่คอมไพล์ผ่าน** ยกเว้นบรรทัดที่คุณกำลังพิมพ์
- **hover แสดง type ไม่ใช่เอกสาร** สำหรับ API ของ Roblox
- **ข้อผิดพลาดในการประกาศจะบังข้อผิดพลาดอื่น** คำสงวนที่สะกดผิดหรือสมาชิกที่ซ้ำกันจะถูกรายงานเพียงรายการเดียวจนกว่าจะแก้ เพราะตรวจฟังก์ชันใดไม่ได้เลยถ้าไม่มีการประกาศ
- **ใน Zed เมนู completion ไม่ได้เปิดเองเสมอไป** หลังเว้นวรรค กด `ctrl-space` เพื่อเปิด

## ตรวจสอบแล้ว {#verified}

server ถูกทดสอบโดยไม่ใช้ editor ในชุดตรวจ: การทดสอบสื่อสารด้วยโพรโทคอลกับ `mint lsp` ตัวจริง บางรายการมี luau-lsp ตัวจริงอยู่เบื้องหลัง ใน Zed เจ้าของโปรเจกต์ไล่ทดลองความสามารถด้วยมือบน Linux: การเน้นสี โครงร่าง ข้อความวินิจฉัย ข้อผิดพลาดของ type, hover, การไปยังนิยาม ข้อความเมื่อขาดเครื่องมือ snippet, completion, signature help และ inlay hint บน Zed 1.29.3 และ 1.30.2 **ยังไม่ได้ตรวจสอบ:** Zed บน macOS หรือ Windows, Zed เวอร์ชันอื่น, LSP client ตัวอื่น รวมทั้งหน่วยความจำและเวลาเริ่มต้นของ server ดู[สถานะการตรวจสอบ](../project/verification#editor)
