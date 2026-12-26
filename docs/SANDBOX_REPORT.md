# Sandbox report — branch `freebuff/91e3c6da954c88863651a4f8`

วันที่: 2026-12-26 · ไม่ได้ merge เข้า `main` · ทำงานเฉพาะบน branch นี้

## สรุปสิ่งที่ทำ (รอบ 4–7 รวมกัน)

- **M3/M4: in-process Luau engine** (`internal-luau` feature, `luauEngine: "internal"`)
  - `hover`, `definition`, `completion`, `signatureHelp`, `inlayHint`,
    `references`/`rename` ทำงานในโปรเซสเดียว (`cpp/mint_analysis.cpp` + `src/lsp/analysis.rs`, `luau.rs`, `features.rs`, `body.rs`, `hints.rs`)
  - `signatureHelp` ของเมธอด (`self:Heal(...)`) นับ `self` ในชื่อพารามิเตอร์ให้ถูกต้อง
  - internal mode ไม่เขียน generated files ลง `out/` และไม่เขียน `.mint/lsp/sourcemap.json` (ข้าม `Preparer` ทั้ง check และ probe)
  - สร้าง node path ของ module จาก `$path` ใน Rojo project (`rojo_sourcemap::node_paths`) และเพิ่ม module ทั้งหมดก่อน check (แก้ `Unknown require`)
- **Go-to-definition**
  - definition ชี้ไป module อื่นที่โหลดอยู่ (required package) ได้ ผ่าน sourcemap ของ module ปลายทาง
  - class member ที่ประกาศใน type header ของ generated code ใช้ Mint schema เป็น fallback (`shop.hp` → `var hp` ใน `Shop.mint`)
  - property/global ที่ประกาศใน definitions file เปิดไฟล์ definitions ที่ตำแหน่งนั้น (`@roblox` target, แปลง byte column → encoding ของ editor)
  - `lookupProperty`/`ownerInfo` รองรับ `ExternType` (Roblox properties) ด้วย
  - `Class.new`, `Class.is`, `Class.cast` (ที่ Mint generate) ชี้ไปบรรทัด `className` ของ class (และ `enum`/`struct`/`interface` ชี้ไปบรรทัดประกาศ) — รอบ 7
- **M6: references / rename / document highlights**
  - local, parameter, class member และ table field: references + rename (ไฟล์เดียว/ข้ามไฟล์), cursor ที่ declaration line ของ class member ก็ได้
  - member ของ parent class ผ่าน subclass (`Hero extends Base` ใช้ `level`, `hero.level`) ค้นเจอพร้อม definition และ rename (รอบ 7 เพิ่ม test คุมไว้)
  - แก้ `prepareRename` range คลาดไป 1 ตัวอักษร
  - เพิ่ม `textDocument/documentHighlight` (`documentHighlightProvider`): ชื่อ class/struct/enum/interface ในไฟล์ปัจจุบันทุก build; internal engine เพิ่ม local/parameter/member (declaration kind 3, use kind 2) และ extension เชื่อม provider นี้แล้ว
- **M5 (บางส่วน): index cache สำหรับ project ใหญ่** — รอบ 7
  - class index ของ project ถูกสร้างใหม่ทุก request (definition/hover/references/documentSymbol/completion) โดย copy ข้อความและ schema ของทุกไฟล์; ตอนนี้เก็บแคชไว้ใน `Server::index_cache` (`features::CachedIndex`) ใช้ซ้ำจนกว่า check หรือข้อความใน open buffer จะเปลี่ยน (hash open docs) และล้างเมื่อปล่อย project
  - วัดด้วย session LSP บน project 1,000 classes (debug build, internal engine, 200 definition requests): 5.0–6.2 ms/request → 1.15–1.25 ms/request; 100 classes 0.52 ms/request
- **Extension (VS Code)**
  - เพิ่ม provider สำหรับ `textDocument/signatureHelp` และ `textDocument/inlayHint`
  - เพิ่ม setting `mint.luauEngine` (`luau-lsp` หรือ `internal`) ส่ง `initializationOptions.luauEngine: "internal"` เมื่อเลือก internal
- **แก้บั๊ก/คุณภาพอื่น**
  - แก้ clippy 3 จุดใน `mint-core/src/rojo_sourcemap.rs`
  - แก้ unit test เก่า `setup::tests::required_summary_counts_are_right` (rojo เป็น optional แล้ว)
  - รอบ 7: แก้ `zed_extension` test ที่พังอยู่ (`luauEngine` ไม่อยู่ใน `INITIALIZATION_OPTION_KEYS` ของ `zed/src/logic.rs` และตารางใน `docs/ZED.md`), เพิ่มคีย์ให้ครบ 10 และแก้ข้อความ rename ใน `docs/ZED.md` ที่ล้าสมัย
  - อัปเดต `docs/LSP.md`, `docs/ZED.md`, `docs/SANDBOX_PLAN.md` (§4.0d–§4.0f), `extension/README.md`, รายงานนี้

## ผลการตรวจ (headless, cloud VM)

| Check | ผล |
| --- | --- |
| `cargo test -p mint-cli --features internal-luau --bin mint lsp::analysis` | 7 passed |
| `cargo test -p mint-cli --features internal-luau --test lsp_internal` | 9 passed |
| default `lsp_navigation` | 13 passed |
| default `lsp_session` / `lsp_hints` / `lsp_body` / `lsp_diagnostics` / `lsp_luau` | 10 / 7 / 27 / 6 / 17 passed |
| `cargo test -p mint-core --lib` (+ ignored Rojo parity) (ทำในรอบ 5) | 370 passed, 1 ignored; parity passed |
| `cargo test -p mint-cli --bin mint` | 130 passed |
| `cargo test -p mint-cli --test zed_extension` | 13 passed |
| default `lsp_completion` / `lsp_load` / `lsp_paused` / `lsp_step3` / `lsp_trace` / `lsp_fuzz` | 12 / 2 / 11 / 11 / 7 / 2 passed |
| default `zed_snippets` | 5 passed, 1 ignored |
| `cargo clippy -p mint-cli --bin mint -- -D warnings` (มี/ไม่มี `internal-luau`) | ผ่านทั้งคู่ |
| `cargo fmt --all -- --check` | ผ่าน |
| extension: `npm test`, `npm run package` | 47 passed; VSIX 39.03 KB |
| `scripts/zed_check.py` | 19 passed, 1 skipped (ไม่มี tree-sitter CLI สำหรับ regenerate parser) |

หมายเหตุสภาพแวดล้อม: ติดตั้ง `cmake` ผ่าน pip ที่ `/tmp/cmake-pip` (symlink `tools/cmake`, gitignored), tree-sitter Python binding ผ่าน `scripts/setup-zed-tools.sh` (ใน `tools/python`), รัน Zed checks ด้วย `MINT_BIN=/tmp/mint-target/debug/mint` + `GIT_CONFIG_GLOBAL` ชั่วคราว (`safe.directory`) — ไม่ได้แก้ config ของ repo หรือ global git config

## ยังไม่ได้ตรวจ

- ไม่ได้เปิดหน้าต่าง editor จริง (Zed/VSCodium) เพื่อดู hover / rename / completion / highlight / inlay hints / signature help ด้วยตา และไม่ได้ทดสอบ Studio (ห้ามตามกฎของ branch)
- ไม่ได้วัด latency/หน่วยความจำของ `mint check` กับ project ใหญ่ — M5 ที่ทำรอบนี้แคชเฉพาะ navigation index ไม่ได้ทำ incremental compiler (check ยัง compile ทั้ง project)
- ยังไม่รองรับ: formatting, code actions, Roblox API docs, semantic tokens, extension wiring สำหรับ formatting/code action, member references ของ external/Roblox, definition ของ generated-only code อื่นที่มีไม่มีข้อความ `.mint` รองรับ, jump ไป module จาก `require(...)`

## ข้อที่ทำไม่ได้ / ต้องให้ local agent ทำต่อ

ไม่มี blocker — งานที่เหลือเป็นงานต่อยอดตามแผนใน `docs/SANDBOX_PLAN.md` §4.0f ("Still open") ไม่ใช่สิ่งที่ทำไม่ได้
