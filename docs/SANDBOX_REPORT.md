# Sandbox report — branch `freebuff/91e3c6da954c88863651a4f8`

วันที่: 2026-12-26 · ไม่ได้ merge เข้า `main` · ทำงานเฉพาะบน branch นี้
commits: `1d75df8` (รอบ 8), `426ca8b` (แก้ test helper ของ round15_real), เอกสารนี้

## สรุปสิ่งที่ทำ (รอบ 4–8 รวมกัน)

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
  - `package` alias (`package X` / `package { X, }`): กระโดดไปไฟล์ `$path` ใน `mint-packages.json` หรือไปบรรทัด alias ใน mapping file ถ้าไฟล์ปลายทางไม่มี/ mapping ผิด — รอบ 8 (`features::package_aliases`, `Server::package_definition`)
- **M6: references / rename / document highlights**
  - local, parameter, class member และ table field: references + rename (ไฟล์เดียว/ข้ามไฟล์), cursor ที่ declaration line ของ class member ก็ได้
  - member ของ parent class ผ่าน subclass (`Hero extends Base` ใช้ `level`, `hero.level`) ค้นเจอพร้อม definition และ rename (รอบ 7)
  - แก้ `prepareRename` range คลาดไป 1 ตัวอักษร
  - เพิ่ม `textDocument/documentHighlight` (`documentHighlightProvider`): ชื่อ class/struct/enum/interface ในไฟล์ปัจจุบันทุก build; internal engine เพิ่ม local/parameter/member (declaration kind 3, use kind 2) และ extension เชื่อม provider นี้แล้ว
- **M5 (บางส่วน): index cache สำหรับ project ใหญ่** — รอบ 7
  - class index ของ project ถูกสร้างใหม่ทุก request (definition/hover/references/documentSymbol/completion) โดย copy ข้อความและ schema ของทุกไฟล์; ตอนนี้เก็บแคชไว้ใน `Server::index_cache` (`features::CachedIndex`) ใช้ซ้ำจนกว่า check หรือข้อความใน open buffer จะเปลี่ยน (hash open docs) และล้างเมื่อปล่อย project
  - วัดด้วย session LSP บน project 1,000 classes (debug build, internal engine, 200 definition requests): 5.0–6.2 ms/request → 1.15–1.25 ms/request; 100 classes 0.52 ms/request
- **Formatting** — รอบ 8 (`crates/mint-cli/src/lsp/format.rs`, `textDocument/formatting`)
  - formatter แก้แค่ whitespace: indent 4 ช่องตาม block (`func`/`on`/`function`/statement `if`/`for … do`/`while … do`/`repeat`/`match` เปิด; `end`/`until` ปิด; `else`/`elseif`/`case` ถอยหนึ่งระดับ; `if … then … else` expression ไม่ใช่ block), enum/struct indent หนึ่งระดับ, interface คอลัมน์ 0, ตัด trailing whitespace, จบด้วย newline เดียว, คง line ending เดิม
  - บรรทัดใน bracket ต่อเนื่อง / long string คงข้อความเดิม (ยังนับ block depth ให้บรรทัดถัดไปตรง), `if` expression บนบรรทัด `return`/`=` ไม่ถูกนับเป็น statement
  - ทุก `.mint` ใต้ `examples/` ต้อง format แล้วเหมือนเดิม (หรือต่างแค่ tab เดิม) และ idempotent — มี unit test ครอบ
- **Code actions** — รอบ 8 (`actions.rs`, `textDocument/codeAction`)
  - quick fix เดียวจาก `context.diagnostics`: `Luau.LocalUnused` / `Luau.ImportUnused` ที่ข้อความมีการ quote ชื่อผู้ใช้ → เติม `_` นำหน้า (`_name`) เมื่อ range เริ่มตรงที่คำนั้นและชื่อไม่ขึ้นต้นด้วย `_`; code/range อื่นได้ `[]`; diagnostic ซ้ำได้ action เดียว
  - ประกาศ `codeActionProvider` (`codeActionKinds: ["quickfix"]`), extension เชื่อม `registerCodeActionsProvider`
- **Semantic tokens** — รอบ 8 (`semantic.rs`, `textDocument/semanticTokens/full`)
  - legend: `namespace`, `class`, `enum`, `interface`, `struct`, `property`, `method`, `event`, `enumMember`
  - ลงสีชื่อ class/enum/interface/struct ของ project ในโค้ด, package alias, และ field/method/signal/enum variant ของไฟล์ที่เปิด (ทั้ง declaration และ use); ข้าม comment/string/long bracket; encode ตาม position encoding ที่ต่อรองไว้
  - ประกาศ `semanticTokensProvider` (`full: true`); extension ไม่ได้ลงทะเบียน semantic token provider ของ server (ยังใช้ `mintProperty` ของตัวเอง)
- **Extension (VS Code)**
  - เพิ่ม provider สำหรับ `textDocument/signatureHelp`, `textDocument/inlayHint`, `textDocument/formatting` และ `textDocument/codeAction` (quickfix)
  - เพิ่ม setting `mint.luauEngine` (`luau-lsp` หรือ `internal`) ส่ง `initializationOptions.luauEngine: "internal"` เมื่อเลือก internal
- **แก้บั๊ก/คุณภาพอื่น**
  - แก้ clippy 3 จุดใน `mint-core/src/rojo_sourcemap.rs`
  - แก้ unit test เก่า `setup::tests::required_summary_counts_are_right` (rojo เป็น optional แล้ว)
  - รอบ 7: แก้ `zed_extension` test ที่พังอยู่ (`luauEngine` ไม่อยู่ใน `INITIALIZATION_OPTION_KEYS` ของ `zed/src/logic.rs` และตารางใน `docs/ZED.md`), เพิ่มคีย์ให้ครบ 10 และแก้ข้อความ rename ใน `docs/ZED.md` ที่ล้าสมัย
  - รอบ 8: `lsp_session` ใช้ `textDocument/documentColor` เป็นตัวอย่าง method ที่ไม่รู้จัก (formatting มีแล้ว); เพิ่ม test `crates/mint-cli/tests/lsp_extras.rs` (6 tests); `round15_real` helper เดิมหยุดรอ 3 วินาทีหลังตอบ `workspace/configuration` ทำให้พลาด popup ของ standalone luau-lsp ที่มาหลังโหลด definitions ~4.5 วินาที → แก้ให้รอต่อจนครบ 15 วินาที (`426ca8b`; ตอนนี้ test ผ่านเมื่อรันเดี่ยว)
  - อัปเดต `docs/LSP.md`, `docs/ZED.md`, `docs/SANDBOX_PLAN.md` (§4.0d–§4.0g), `extension/README.md`, รายงานนี้

## ผลการตรวจ (headless, cloud VM, 2026-12-26)

| Check | ผล |
| --- | --- |
| `cargo test -p mint-cli --bin mint` (default) | 135 passed |
| `cargo test -p mint-cli --features internal-luau --bin mint` | 142 passed |
| `cargo test -p mint-cli --features internal-luau --test lsp_internal` | 9 passed |
| `cargo test -p mint-cli --tests` (default, ทุก suite รวม `lsp_extras` 6 tests) | exit 0 |
| `cargo test -p mint-core --lib` | 370 passed, 1 ignored |
| `cargo clippy -p mint-cli --bin mint -- -D warnings` (default + `internal-luau`) | ผ่านทั้งคู่ |
| `cargo fmt --all -- --check` และ `cargo fmt --manifest-path zed/Cargo.toml -- --check` | ผ่านทั้งคู่ |
| `cargo build -p mint-cli --bin mint` (default) | ผ่าน |
| `scripts/zed_check.py` | 19 passed, 1 skipped (ไม่มี tree-sitter CLI สำหรับ regenerate parser) |
| extension: `npm test`, `npm run package` | 47 passed; VSIX 40 KB (16 files) |

Ignored real-tool tests (รันบน VM นี้ด้วย `tools/luau-lsp` 1.70.1, `tools/rojo` 7.7.1, `tools/lune`, 2 CPUs):

| Suite | ผล |
| --- | --- |
| `mint-core --lib rojo_sourcemap -- --ignored` | 1 passed |
| `zed_snippets -- --ignored` | 1 passed |
| `lsp_body_real -- --ignored` | 1 passed |
| `lsp_hints_real -- --ignored` | 1 passed |
| `type_strict_real -- --ignored` | 4 passed |
| `check_fresh_real -- --ignored` | 3 passed |
| `packages_rojo_mapping -- --ignored` | 2 passed |
| `round15b_real -- --ignored` | 6 passed |
| `round15c_real -- --ignored` | 3 passed |
| `round15d_real -- --ignored` | 3 passed (รันเดี่ยว); รอบแรกในชุด 2 passed 1 failed — `r15d_step3_real_all_gaps_and_latency` cold luau-lsp ตัวที่สองใช้ 5005 ms เกิน budget 5000 ms ของ test |
| `round15_real -- --ignored` | 8 passed, 1 failed ในชุด (`m5_real_*`); รันเดี่ยวผ่าน 20.5 s หลังแก้ helper — ในชุด/second luau-lsp cold ไม่พร้อมภายใน 5 s (`ASK_PATIENCE` ของ `body.rs`) จน completion ว่าง |
| `lsp_cost -- --ignored` (debug และ release) | failed ที่ assertion เดียวกัน (`hover answered nothing`, `lsp_cost.rs:195`) ใน session "with luau-lsp, debounce 0, loaded" ของ project 1,000 classes: บน VM นี้ release idle hover max 5.6 s (ตัวเลขเดิมใน `docs/PROGRESS.md` 2.9 s) และ loaded เกิน `REQUEST_PATIENCE` 10 s ของ `luau.rs` → ตอบ null; ไม่ได้แก้ hover/luau path ในรอบ 8 |

หมายเหตุสภาพแวดล้อม: ติดตั้ง `cmake` ผ่าน pip ที่ `/tmp/cmake-pip` (symlink `tools/cmake`, gitignored), tree-sitter Python binding ผ่าน `scripts/setup-zed-tools.sh` (ใน `tools/python`), รัน Zed checks ด้วย `MINT_BIN=/tmp/mint-target/debug/mint` + `GIT_CONFIG_GLOBAL` ชั่วคราว (`safe.directory`) — ไม่ได้แก้ config ของ repo หรือ global git config

## ยังไม่ได้ตรวจ — ต้องตรวจบนเครื่องเรา (editor จริง / Studio)

- **VS Code / VSCodium จริง** (ติดตั้ง `extension/mint-language-0.1.0.vsix` ใหม่): ยังไม่เคยเปิดดูหน้าจอจริงสำหรับ format document, quick fix (`Luau.LocalUnused`/`Luau.ImportUnused` → `_name`), semantic token colours จาก server (class/enum/interface/struct/field/method/signal/enumMember) ว่าไม่ชนกับสี `mintProperty` เดิม, package alias go-to-definition, hover / completion / signature help / inlay hints / document highlight / rename และ `mint.luauEngine = internal`
- **Zed จริง**: ยังไม่เคยเปิดดูด้วยตาสำหรับ format, quick fix, package alias definition, hover / signature help / inlay hints / highlight / rename และการตั้งค่าตาม `docs/ZED.md` (semantic tokens: Zed ไม่ใช้ LSP semantic tokens จาก server — ยังใช้ tree-sitter เดิม)
- **Roblox Studio**: ตามกฎของ branch นี้ห้ามรัน Studio probe — ไม่มีการทดสอบใด ๆ กับ Studio; ถ้าจะตรวจ build/plugin/runtime ต้องทำบนเครื่องเราเอง
- **Real-tool tests ที่ผูกกับความเร็วเครื่อง**: `round15_real` (`m5_real_*` cold second luau-lsp 5 s) และ `lsp_cost` (hover timeout 10 s ใน loaded session) ต้อง rerun บนเครื่องเรา:
  - `cargo test -p mint-cli --release --test lsp_cost -- --ignored --nocapture`
  - `cargo test -p mint-cli --test round15_real -- --ignored --test-threads=1`
  - `cargo test -p mint-cli --test round15d_real -- --ignored`
- **ยังไม่ได้ทำทางเทคนิค (documented limits)**: Roblox API docs (ไม่มี docs file/source; `--docs` และ internal engine ไม่มี), external/Roblox member references (ไม่มี type-aware cross-file symbol search สำหรับ external types), Mint-wide incremental compiler (check ยัง compile ทั้ง project; cache แค่ navigation index), internal engine `Alias.member` definition (มีแค่ generated modules — package alias jump ได้)

## ข้อที่ทำไม่ได้ / ต้องให้ local agent ทำต่อ

ไม่มี blocker — งานที่เหลือเป็นงานต่อยอดตาม `docs/SANDBOX_PLAN.md` §4.0g ("Still open") และการตรวจด้วย editor จริง/Studio บนเครื่องเรา ตามรายการข้างบน
