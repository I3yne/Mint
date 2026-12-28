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

## ผลการตรวจบนเครื่องเรา (local, 2026-12-28 UTC / 2026-12-29 +07)

เครื่อง: Linux, luau-lsp 1.70.1, rojo 7.7.1, lune 0.11.1, 4 CPUs, Zed 1.33.0, VSCodium 1.143 — ใช้ isolated profile ชั่วคราว (`--user-data-dir`/`--extensions-dir`/`XDG_CONFIG_HOME`) ไม่แตะ profile หรือ clone ของผู้ใช้; ไม่ได้รัน Roblox Studio

### แก้ `ASK_PATIENCE` 5 s → 10 s (`crates/mint-cli/src/lsp/body.rs`)

- อาการเดียวกับที่เคย fail บน VM เกิดบนเครื่องนี้: `round15_real::m5_real_*` และ `round15b_real::r15b_step2_*` ได้ completion ว่าง (`isIncomplete: false, items: []`) เพราะ luau-lsp ตัวที่สอง (โหลด Roblox definitions แบบ cold) ใช้ 3.8–>5.5 s เกิน `ASK_PATIENCE` 5 s
- เปลี่ยนเป็น 10 s เท่ากับ `REQUEST_PATIENCE`; แก้ 2 tests ใน `crates/mint-cli/tests/lsp_body.rs` (คาด 9–15 s) และข้อความใน `docs/LSP.md`
- หลังแก้: `lsp_body` 27 passed, `lsp_body` unit 8 passed, `round15_real --ignored --test-threads=1` 9 passed, `round15b_real --ignored` 6 passed
- real-tool ignored tests อื่นผ่านบนเครื่องนี้: `rojo_sourcemap` (1), `zed_snippets` (1), `lsp_body_real` (1), `lsp_hints_real` (1), `type_strict_real` (4), `check_fresh_real` (3), `packages_rojo_mapping` (2), `round15c_real` (3), `round15d_real` (3; รอบนี้ `r15d_step3` ผ่านใน budget 5 s)
- `lsp_cost --release --ignored` (ใส่ `MINT_COST_LUAU_LSP=$HOME/.rokit/bin/luau-lsp`, `MINT_COST_ROJO=$HOME/.rokit/bin/rojo`, `MINT_COST_DEFINITIONS=spikes/analyze/globalTypes.d.luau`): **ยัง fail ที่ `lsp_cost.rs:195`** (`hover answered nothing; the round trip was not measured`) ใน session "generated (1000 classes): with luau-lsp, debounce 0, loaded" — เหมือนบน VM; session "idle" ของ 1,000 classes ผ่าน (open 10.0 s, didChange median 5.4 s, hover median 1.9 ms / max 5.9 s) — ไม่ได้แก้ hover/luau path ในรอบนี้

### Zed 1.33.0 (ทดสอบสดด้วย Hyprland IPC + screenshot; extension wasm สร้างจาก `zed/` แบบ offline)

- `mint lsp` เริ่มได้และ publish diagnostics (เช่น `src/shared/Messy.mint: Luau.LocalUnused line 7`)
- **Formatting**: `editor: format` เยื้องบรรทัด `local left = hp + amount`, `local unused = 1`, `hp = left` เป็น 4 ช่อง, buffer dirty
- **Quick fix**: `Ctrl+.` ที่ `unused` → `Prefix unused variable 'unused' with '_'` → Enter → `local _unused = 1`, diagnostic หาย
- **Go to definition บน package alias**: `Greeter` ใน `package Greeter` / `Greeter.hello("x")` (`Shop.mint`) → เปิด `lib/Greeter.luau` (proxy log เห็น `REQ textDocument/definition Shop.mint:7:11` และ `1:8`)
- **Semantic tokens**: Zed 1.33.0 ไม่ส่ง `textDocument/semanticTokens/full` ถ้า `semantic_tokens` ยังเป็น default `"off"` (ถึงแม้ Zed จะ advertise capability และ server ประกาศ `semanticTokensProvider` ครบ); เมื่อใส่ `"languages": {"Mint": {"semantic_tokens": "combined"}}` ใน `.zed/settings.json` ของ project แล้ว restart language server → proxy log เห็น `REQ textDocument/semanticTokens/full` และ server ตอบ; บันทึกใน `docs/ZED.md` แล้ว (ของเดิมเขียนว่าไม่ต้องตั้งค่าฝั่ง Zed — ไม่จริงสำหรับ Zed 1.33.0)
- **กับดัก `binary.path`**: ถ้าตั้ง `lsp.mint-lsp.binary.path` อย่างเดียวโดยไม่มี `arguments` Zed 1.33.0 จะสั่ง `mint` ด้วย `args: []` → `mint` พิมพ์ usage แล้ว exit → "Server reset the connection" (Zed เริ่ม program เอง ไม่ผ่าน extension); เมื่อใส่ `"arguments": ["lsp"]` ทำงานได้ (trace ของ `mint lsp` มี `initialize` และ `didOpen` ปกติ) — แก้ `docs/ZED.md` ให้บอกว่าต้องตั้งคู่กัน; ไม่ได้แก้โค้ด extension (พฤติกรรมนี้อยู่ใน Zed เอง)
- ไม่ได้ดูด้วยตา: สีที่ theme ให้ semantic token, `luauEngine: "internal"` ใน Zed

### VSCodium 1.143 (ติดตั้ง `extension/mint-language-0.1.0.vsix` ใน isolated profile)

- `mint lsp` เริ่มจาก extension (`mint.executablePath` = debug build ของ branch นี้)
- diagnostic `Luau.LocalUnused` ที่ `local unused = 1` แสดงหลัง save (ค่า default `luauDiagnostics = on-save`)
- **Format Document** (command palette) เยื้องบรรทัดใน buffer เป็น 4 ช่อง (tab dirty) และมี inlay hint `: number` ที่ `local left`
- **Quick fix**: `Ctrl+.` → `Prefix unused variable 'unused' with '_'` → Enter → `local _unused`; warning count 0
- **Find Definition (F12)** บน `Greeter` (`Shop.mint` บรรทัด 8) → เปิด `lib/Greeter.luau` บรรทัด 1
- extension นี้ไม่ลงทะเบียน semantic token provider ของ server (ใช้สี `mintProperty` เดิมของ extension ตามที่ออกแบบ) — ไม่ได้ตรวจ semantic token ของ server ใน VSCodium
- ไม่ได้ดูด้วยตา: hover / completion / signature help ครบทุกชนิด / inlay hints / document highlight / rename / `mint.luauEngine = internal`

## ยังไม่ได้ตรวจ — ต้องตรวจบนเครื่องเรา (editor จริง / Studio)

- **VSCodium จริง (ยังไม่ครบ)**: ที่ตรวจแล้วบนเครื่องนี้ — `mint lsp` เริ่ม, diagnostic `Luau.LocalUnused` หลัง save, Format Document, quick fix → `_unused`, package alias definition → `lib/Greeter.luau`; **ยังไม่ได้ดูด้วยตา**: semantic token ของ server (extension ไม่ได้ลงทะเบียน provider นี้), hover / completion / signature help / inlay hints ครบทุกชนิด / document highlight / rename, และ `mint.luauEngine = internal`
- **Zed จริง (ยังไม่ครบ)**: ที่ตรวจแล้วบน Zed 1.33.0 — `mint lsp` เริ่ม, diagnostics, format, quick fix, package alias definition, `semanticTokens/full` ถูก request และตอบเมื่อเปิด `languages.Mint.semantic_tokens`; **ยังไม่ได้ดูด้วยตา**: สีที่ theme ให้ semantic token, hover / signature help / inlay hints / highlight / rename, `luauEngine: "internal"`, และ Zed เวอร์ชันอื่น
- **Roblox Studio**: ตามกฎของ branch นี้ห้ามรัน Studio probe — ไม่มีการทดสอบใด ๆ กับ Studio; เว้นไว้ให้เจ้าของทดสอบเอง
- **Real-tool tests ที่ยังไม่ผ่านบนเครื่องนี้**: `lsp_cost --release --ignored` ยัง fail ที่ `lsp_cost.rs:195` (hover timeout 10 s ใน 1,000-class loaded session ที่ทุก CPU ถูกใช้เต็มที่) — `round15_real`, `round15b_real`, `round15d_real` ผ่านแล้วหลังเพิ่ม `ASK_PATIENCE` เป็น 10 s
- **ยังไม่ได้ทำทางเทคนิค (documented limits)**: Roblox API docs (ไม่มี docs file/source; `--docs` และ internal engine ไม่มี), external/Roblox member references (ไม่มี type-aware cross-file symbol search สำหรับ external types), Mint-wide incremental compiler (check ยัง compile ทั้ง project; cache แค่ navigation index), internal engine `Alias.member` definition (มีแค่ generated modules — package alias jump ได้)

## ข้อที่ทำไม่ได้ / ต้องให้ local agent ทำต่อ

ไม่มี blocker — งานที่เหลือเป็นงานต่อยอดตาม `docs/SANDBOX_PLAN.md` §4.0g ("Still open") และการตรวจด้วย editor จริง/Studio ที่ยังเหลือตามรายการข้างบน
