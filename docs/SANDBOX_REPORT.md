# Sandbox report — branch `freebuff/91e3c6da954c88863651a4f8`

วันที่: 2026-12-24 · ไม่ได้ merge เข้า `main` · ทำงานเฉพาะบน branch นี้

## สรุปสิ่งที่ทำ

- **M3/M4: in-process Luau engine** (`internal-luau` feature, `luauEngine: "internal"`)
  - เพิ่ม `hover`, `definition` (local/param/member ใน module เดียวกัน), `completion`,
    `signatureHelp`, `inlayHint` ใน `crates/mint-cli/cpp/mint_analysis.cpp` + FFI/Rust
    (`src/lsp/analysis.rs`, `luau.rs`, `features.rs`, `body.rs`, `hints.rs`)
  - `signatureHelp` ของเมธอด (เรียกแบบ `self:Heal(...)`) นับ `self` ในชื่อพารามิเตอร์ให้ถูกต้อง
  - internal mode **ไม่เขียน** generated files ลง `out/` และไม่เขียน
    `.mint/lsp/sourcemap.json` (ข้าม `Preparer` ทั้ง check และ probe)
  - สร้าง node path ของ module จาก `$path` ใน Rojo project โดยตรง
    (`rojo_sourcemap::node_paths`) ทำให้ `require` ข้าม module ทำงานได้โดยไม่มีไฟล์ใน `out/`
  - เพิ่มทุก module เข้า engine ก่อน แล้วจึง check ทีละ module (แก้บั๊ก `Unknown require`
    เมื่อ module ที่ถูก require อยู่ทีหลังในรายการ)
- **M6: references/rename**
  - local variable / parameter: reference + rename ในไฟล์ปัจจุบัน
  - member ของ class และ table: reference + rename ข้ามทุก module ที่โหลดอยู่
    (cursor ที่ use หรือบรรทัดประกาศ `var`/`func` ของ class) รวม declaration ในไฟล์อื่น
    ผ่าน Mint schema
  - แก้ `prepareRename` range คลาดไป 1 ตัวอักษร (รวม class names)
- **แก้บั๊ก/คุณภาพอื่น**
  - แก้ clippy 3 จุดใน `mint-core/src/rojo_sourcemap.rs` (`question_mark`,
    `unnecessary_option_map_or_else`, `expect_used`)
  - แก้ unit test เก่า `setup::tests::required_summary_counts_are_right` ที่ยังคิดว่า
    `rojo` จำเป็น (ตอนนี้ optional แล้ว; `luau-lsp` ยังจำเป็น)
  - อัปเดต `docs/LSP.md` และ `docs/SANDBOX_PLAN.md` (§4.0d)

## ผลการตรวจ (headless, cloud VM)

| Check | ผล |
| --- | --- |
| `cargo test -p mint-cli --features internal-luau --bin mint lsp::analysis` | 6 passed |
| `cargo test -p mint-cli --features internal-luau --test lsp_internal` | 5 passed |
| `cargo test -p mint-cli --test lsp_navigation references_and_rename` | passed |
| default `lsp_hints` / `lsp_body` / `lsp_diagnostics` / `lsp_luau` | 7 / 27 / 6 / 17 passed |
| `cargo test -p mint-core --lib` | 370 passed, 1 ignored |
| `cargo test -p mint-core --lib rojo_sourcemap -- --ignored` (เทียบ Rojo จริง) | passed |
| `cargo test -p mint-cli --bin mint` | 130 passed |
| `cargo clippy -p mint-cli --bin mint -- -D warnings` (มี/ไม่มี `internal-luau`) | ผ่านทั้งคู่ |
| `cargo fmt --all -- --check` | ผ่าน |
| extension: `npm ci`, `npm test`, `npm run package` | 47 tests passed; VSIX 38.11 KB |
| `scripts/zed_check.py` | ผ่านทั้ง 20 checks |

หมายเหตุสภาพแวดล้อม: ติดตั้ง `cmake` ผ่าน pip ที่ `/tmp/cmake-pip` (symlink `tools/cmake`,
gitignored), ติดตั้ง tree-sitter Python binding ผ่าน `scripts/setup-zed-tools.sh` (ใน `tools/python`),
และรัน Zed checks ด้วย `MINT_BIN=/tmp/mint-target/debug/mint` + `GIT_CONFIG_GLOBAL`
ชั่วคราว (`safe.directory`) เพราะ worktree บน cloud มี owner ต่างจากผู้รัน — ไม่ได้แก้ config
ของ repo หรือ global git config

## ยังไม่ได้ตรวจ

- ไม่ได้เปิดหน้าต่าง editor จริง (Zed/VSCodium) เพื่อดู hover / rename / completion ด้วยตา
  และไม่ได้ทดสอบ Studio (ห้ามตามกฎของ branch)
- ไม่ได้วัด latency/หน่วยความจำกับ project ใหญ่ (1,000 classes) — งาน M5 ยังไม่ได้ทำ
- ยังไม่รองรับ: member ของ inherited/external (Roblox) references, definition ที่ชี้ไป
  definitions file หรือ module อื่น, formatting, code actions, Roblox docs, semantic tokens,
  extension wiring สำหรับ formatting/code action, และ M5 incremental Mint index

## ข้อที่ทำไม่ได้ / ต้องให้ local agent ทำต่อ

ไม่มี blocker ที่ต้องส่งต่อเป็นไฟล์แยก — งานที่เหลือเป็นงานต่อยอดตามแผนใน
`docs/SANDBOX_PLAN.md` §4.0d ("Still open") ไม่ใช่สิ่งที่ทำไม่ได้
