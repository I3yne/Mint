# Round 15 M0 Findings — Reproduction, Classification, and Root Causes

Measured on branch `arena/2610c88b-mint` at base commit `56425af5c040f39279a404bd4b551c770f043767` against real tools:
- `mint 0.1.0` (`cargo build --bin mint`)
- `luau-lsp 1.70.1` (`tools/luau-lsp`)
- `rojo 7.7.0` (`tools/rojo`)
- Roblox global definitions `spikes/analyze/globalTypes.d.luau`

Automated M0 red-first tests added before any fix:
- `crates/mint-cli/tests/round15_red.rs` (`cargo test -p mint-cli --test round15_red -- --ignored`)
- `crates/mint-cli/tests/round15_real.rs` (`cargo test -p mint-cli --test round15_real -- --ignored`)

---

## Summary Table

| Item | Classification | Root Cause | Red / Characterization Test | Target Milestone |
| --- | --- | --- | --- | --- |
| **1. Multi-line table types, table literals, signatures, annotations** | **bug** | `skeleton.rs`, `data_file.rs`, and `interface_file.rs` split declarations line-by-line instead of scanning across balanced `{}`, `()`, `[]`, `<>` delimiters (`type`/`export type` and `local` already scan multi-line via `skeleton.rs:956–998`, proving the inconsistency). | `round15_red::obs1_owner_multiline_var_and_func_table_types_and_literal` (RED), `round15_real::obs1_owner_numebr_typo_reports_only_luau_typo_not_mint0102` (RED) | **M1** |
| **2. Only one error reported at a time** | **bug** (intra-file Mint syntax & semantic checking) + **by design** (Luau type-checking pauses while Mint compile fails, surfaced as `type-checking-paused`) | Both `skeleton::parse_skeleton` / `data_file::parse` / `interface_file::parse` and `codegen::emit` return `Err(Diagnostic)` on the first error in a file via `?`. Multi-file orchestration (`build::load_sources`) already collects one error per file, but single-file editing stops at error #1 and pauses `luau-lsp`. | `round15_red::obs2_multiple_independent_declaration_and_semantic_errors_reported_together` (RED) | **M2** |
| **3. Autocomplete outside functions** | **missing feature** | `mint_core::complete` (`crates/mint-core/src/complete.rs`) returns `None` after `:` / `->` / `type Name =` (leaving `mint lsp` to return `0` items outside bodies) and offers only Mint declaration keywords on top-level lines (`type` and `export` are missing). | `round15_red::obs3_completion_offers_types_and_top_level_luau_constructs` (RED) | **M6** |
| **4. `extends System` false unused warning** | **bug** | When a System's `className` differs from its file stem (e.g. `src/CombatFile.mint` with `className CombatSystem`), `codegen/system.rs:744` emits `local CombatSystem = CombatFile; ` at byte 0 of generated Luau; when the System body does not reference `CombatSystem` as a value, `luau-lsp` reports `Luau.LocalUnused` (`Variable 'CombatSystem' is never used; prefix with '_' to silence`) mapped to line 1. In addition, an unused `service Players` in a System maps to line 1 instead of the `service` declaration line. | `round15_real::obs4_system_with_distinct_class_name_has_no_unused_warning_while_real_unused_local_warns` (RED) | **M3 / M4** |
| **5. Class types (`Unknown global 'script'`, `Unknown type`, member typing)** | **bug** (when `className != file_stem` or `src/init.mint` is used) + **environment or external LSP** (unbuilt `out/`, unmapped Rojo tree, or standalone Luau LSP inspecting `out/` without Mint's `.mint/lsp/sourcemap.json`) | (a) `codegen.rs:648,681,1327` and `codegen/component.rs:208` export `export type <file_stem>` while importers emit `type <ClassName> = <ClassName>.<ClassName>`, failing with `Unknown type '<ClassName>.<ClassName>'` whenever `className != file_stem` (including subfolder files like `src/x/n.mint` declaring `className NClass`). (b) `src/init.mint` emits `out/shared/init.luau`, which Rojo collapses onto its parent Folder, breaking `RojoMap::module_require`. (c) Standalone `luau-lsp` without Mint's sourcemap/definitions emits `Unknown global 'script'` and `Unknown require: unsupported path`. | `round15_real::obs5_cross_class_reference_with_distinct_class_name_and_subfolder_resolves_strict_types_and_hover` (RED) | **M4 / M5** |
| **6. `"Failed to load sourcemap.json for workspace 'Mint-Test'..."` popup** | **environment or external LSP** | Exact string comes from `luau-lsp` `RobloxLanguageServer.cpp:34–35` when a standalone Luau language server (Zed's Luau extension) starts on `Mint-Test` with `luau-lsp.platform.type = "roblox"` and default `luau-lsp.sourcemap.enabled = true`, looking for `<root>/sourcemap.json`. `mint lsp` itself sets `sourcemap.enabled = false`, passes `--sourcemap .mint/lsp/sourcemap.json`, and swallows child `window/showMessage`, so `mint lsp` never emits this popup. | `round15_real::obs6_mint_lsp_never_emits_sourcemap_popup_on_mint_test_workspace` (PASS characterization) + owner check `R15-06` | **M5** |
| **Caution 8. Are cross-class types really checked or silently `any`?** | **bug** (under `className != file_stem` or broken sourcemap) / **verified working** (when `className == file_stem` and sourcemap resolves) | When `className == file_stem` and `mint build` + Rojo sourcemap succeed, cross-class types are **not** `any`: `codegen.rs` exports structural `export type <Class>` and imports `type <Class> = <Class>.<Class>`, catching misspelled methods under both `typeStrict = true` and `typeStrict = false`. **However**, whenever `className != file_stem`, `Unknown type '<Class>.<Class>'` poisons `<Class>` to Luau's `*error-type*`, **silently disabling strict member checks on all fields and parameters typed as `<Class>`**! | `round15_real::obs5_cross_class_reference_with_distinct_class_name_and_subfolder_resolves_strict_types_and_hover` (`arg:BogusParamMethod()`, RED) | **M4** |

---

## Detailed Findings

### Observation 1 — Multi-line table types, table literals, and declarations

- **Classification:** `bug`
- **Commands & LSP sequence:**
  ```sh
  mint init /tmp/r15-m0/exp1-owner --no-prompt
  # Write owner's exact snippet from docs/MINT_ROUND15_PLAN.md §0.1 to src/Hello.mint
  PATH="/home/user/Mint/tools:$PATH" mint check --message-format json
  # Also open src/Hello.mint via mint lsp (initialize -> didOpen -> mint/debug/settled)
  ```
- **Exact observed output (`mint check` and `mint lsp`):**
  - `mint check` exits `1` and reports only:
    ```text
    error[MINT0102]: code outside func
     --> src/Hello.mint:4:5
      |
    4 |     x: numebr,
      |     ^
    ```
  - `mint lsp` publishes `MINT0102` on line 4 (`code outside func`) plus `type-checking-paused` (`Type checking is paused until the compile error in Hello.mint is fixed (1 error in the project).`). The intentional Luau typo `numebr` is **never reported** until the user collapses the declaration onto one line (`var Position: { x: numebr, y: number } = { x = 2, y = 6 }`), at which point `luau-lsp` immediately reports `Luau.TypeError: Unknown type 'numebr'`.
- **Full multi-line audit across Mint grammar constructs:**
  - Multi-line `var` with table type or table initializer -> **FAILS** (`MINT0102: code outside func` in `skeleton.rs`).
  - Multi-line `func` parameter list (`func move(\n    x: number,\n    y: number\n)`) -> **FAILS** (`MINT0101: func parameters must be enclosed in (...)` in `skeleton.rs:647`).
  - Multi-line `func` return type (`func getPos(): {\n    x: number,\n    y: number\n}`) -> **FAILS** (`MINT0301: Luau syntax error in generated output` because only `{` was captured as return type).
  - Multi-line `signal` / `on` parameter list -> **FAILS** (`MINT0101`).
  - Multi-line `@attribute(\n    1,\n    2\n)` -> **FAILS** (`MINT0120: unclosed '(' in attribute arguments` in `skeleton.rs:274`).
  - Multi-line `struct` field type in `data` file -> **FAILS** (`MINT0101: field type is missing` in `data_file.rs`).
  - Multi-line `interface` method signature -> **FAILS** (`MINT0101` in `interface_file.rs`).
  - Multi-line `type` / `export type` and top-level `local` -> **ALREADY PASS** (`skeleton.rs:956–998` uses `luau_statement_complete`), confirming that single-line scanning elsewhere was an implementation shortcut rather than a language rule.
- **Red tests:**
  - `crates/mint-cli/tests/round15_red.rs::obs1_owner_multiline_var_and_func_table_types_and_literal`
  - `crates/mint-cli/tests/round15_real.rs::obs1_owner_numebr_typo_reports_only_luau_typo_not_mint0102`

---

### Observation 2 — Only one error reported at a time

- **Classification:** `bug` (single-file Mint declaration/semantic recovery) + `by design` (Luau analysis pauses on broken Mint compilation, surfaced explicitly via `type-checking-paused`)
- **Commands & LSP sequence:**
  ```sh
  # Single file with 3 declaration syntax errors:
  #   line 2: var first =
  #   line 3: var second =
  #   line 4: func Bad(x:)
  PATH="/home/user/Mint/tools:$PATH" mint check --message-format json
  # Single file with 2 semantic field errors + 3 body errors (Sem.mint):
  #   line 2: var a
  #   line 3: var b
  #   lines 5-7: self.nope = 1; clientOnly = 2; wait(1)
  PATH="/home/user/Mint/tools:$PATH" mint check --message-format json
  ```
- **Exact observed output:**
  - `BrokenSyntax.mint` reports **only** line 2 (`MINT0101: incomplete field declaration`); lines 3 and 4 only appear one by one as earlier lines are fixed.
  - `Sem.mint` reports **only** line 2 (`MINT0401: cannot infer type for field 'a'`); line 3 (`MINT0401` for `'b'`) and lines 5–7 (`MINT0402` / `MINT0407`) are all hidden because `codegen::emit` returns `Err(Diagnostic)` on the first error.
  - Across distinct files (`ErrA.mint` + `ErrB.mint`), `build::load_sources` already reports one error per file (`2` diagnostics total), and when a file compiles cleanly, `luau-lsp` already reports multiple `Luau.TypeError` diagnostics in the same file (`3` diagnostics in `LuauMulti.mint`).
  - While any `.mint` file fails to compile, `mint lsp` cannot refresh `out/` for `luau-lsp`, so `luau-lsp` type errors on open files are replaced by `type-checking-paused` until Mint compilation succeeds (`D182`). That cross-stage dependency is architectural, which makes intra-file Mint error recovery in M2 essential so users fix all Mint errors in one pass instead of whack-a-mole.
- **M2 recovery boundaries & cases that deliberately still stop early (`D206`):**
  - After M2 (`parse_header_recovering`, `skeleton::parse_class_recovering`, `data_file::parse_recovering`, `interface_file::parse_recovering`, `project_loader::local_class_semantic_errors`, and collect-all field/body passes in `codegen.rs`, `codegen/system.rs`, and `codegen/component.rs`), all independent header, declaration, field/signature semantic, and body errors in one file are reported in one pass while keeping one-mistake-one-error.
  - Only **three provably unsafe cases** still stop further intra-file declaration scanning after reporting their diagnostic, because token or block boundaries past the error are ambiguous and continuing would emit cascading false errors:
    1. **Lexer error (`lexer::tokenize`, `MINT0101`):** an unterminated string literal (`"`, `'`, `` ` ``, `[[...`) or unclosed `--[[` block comment consumes the remainder of the source buffer, so no reliable token stream exists after the opener.
    2. **`func` / `on` / `local function` / `const function` missing its closing `end` (`block_end == None`):** without the matching `end`, Mint cannot distinguish statements inside the unclosed body from subsequent top-level member declarations without guessing indentation and cascading false `MINT0102` / `MINT0301` errors.
    3. **Unclosed `(`, `{`, or `[` in a `struct` or `interface` member reaching `end` / EOF (`E03`):** when an unclosed delimiter swallows the file's closing `end`, scanning stops at `end`/EOF after reporting the single unclosed-delimiter error so a spurious `"missing end"` error is not added on top of the unclosed delimiter.
- **Red & M2 regression tests:**
  - `crates/mint-cli/tests/round15_red.rs::obs2_multiple_independent_declaration_and_semantic_errors_reported_together`
  - `crates/mint-cli/tests/round15_red.rs::m2_single_file_mixed_header_declaration_semantic_and_body_errors`
  - `crates/mint-cli/tests/round15_red.rs::m2_semantic_only_file_reports_all_field_and_body_errors_at_once`
  - `crates/mint-cli/tests/round15_red.rs::m2_struct_and_interface_report_multiple_member_errors_at_once`
  - `crates/mint-cli/tests/round15_red.rs::m2_lsp_paused_notice_is_visible_on_blank_line_one_and_explains_what_and_why`

---

### Observation 3 — Autocomplete outside functions

- **Classification:** `missing feature`
- **LSP sequence:**
  Initialized `mint lsp` on a built project containing `Enemy`, `Hero`, `@shared struct Vec2`, `interface Damageable`, and `Fighter.mint`; sent `textDocument/completion` across 11 cursor positions outside and inside `func` bodies.
- **Exact observed output:**
  - `0` completion items returned at every type position:
    - `var target: |` -> `0` items
    - `var target: En|` -> `0` items
    - `func Hit(victim: |)` -> `0` items
    - `func Hit(victim: En|)` -> `0` items
    - `func Hit(victim: Enemy): |` -> `0` items
    - `type Target = |` -> `0` items
    - `export type PubTarget = |` -> `0` items
    - `local v: |` (inside `func`) -> `0` items
    - `local v: Vec|` (inside `func`) -> `0` items
  - Top-level blank line (`|`) returns `19` Mint declaration keywords (`className`, `extends`, `implements`, `use`, `service`, `var`, `const`, `func`, `new`, `signal`, `on`, `local`, `private`, `@server`, `@client`, `@shared`, `@replicated`, `@unreliable`, `@ratelimit`) — **missing `type` and `export`**, and `mint_core::complete` has no type-position completion provider at all (`crates/mint-core/src/complete.rs`).
- **Red test:** `crates/mint-cli/tests/round15_red.rs::obs3_completion_offers_types_and_top_level_luau_constructs`
- **M6 resolution (`D210`):** `mint_core::complete` (`crates/mint-core/src/complete.rs`, `complete/probe.rs`, and `crates/mint-cli/src/lsp/complete.rs`) now offers `"type"` and `"export"` at member-line start, `"type"` after `"export "`, and bare type completions (`ItemKind::Type` -> `TYPE_PARAMETER`) across `[private|static|reactive] var <name>: `, `requires var <name>: `, parameter/return colons (including mid-line before `)` / `,`), `[export] type <Name> = `, `local <name>: ` inside function bodies, and flat `A | ` unions — drawing from Luau's `10` built-in types, file-local `type` aliases, visible non-cyclic Mint types, wire-serializable types on `@replicated` / `@remote` (`Player` first on server remotes), and `907` verified bare Roblox types in `data/roblox-types.json` (`scripts/gen-data.py`). Verified across `49` line beginnings and `5,715` compiled projects (`complete_properties.rs`, `0` failures) and `round15_red::{obs3_*,m6_*}`.

---

### Observation 4 — `extends System` unused warning

- **Classification:** `bug`
- **Commands & LSP sequence:**
  Tested 7 `extends System` shapes (`CombatSystem.mint` where `className == stem`, `CombatFile.mint` where `className CombatSystem != stem`, `private func`, `@server` lifecycle `OnStart` + `on`, unused `service Players`, `use`d component, and top-level `local` helper) via both `mint check --message-format json` and `mint lsp` with `luau-lsp 1.70.1` (`--enable-all-lints` in `mint check` and default lints in `mint lsp`).
- **Exact observed output:**
  - When `src/CombatFile.mint` declares `className CombatSystem\nextends System`:
    `codegen/system.rs:744` emits `local CombatSystem = CombatFile; ` at byte 0 of `out/shared/CombatFile.luau`.
    Both `mint check` and `mint lsp` emit:
    ```json
    {
      "code": "Luau.LocalUnused",
      "line": 1,
      "column": 1,
      "end_column": 13,
      "message": "Variable 'CombatSystem' is never used; prefix with '_' to silence",
      "severity": "warning"
    }
    ```
  - Secondary finding in `codegen/system.rs:640`: `service Players` in a System is emitted in the unmapped preamble without `w.at_span(svc.span, ...)`, so when a user declares an unused `service Players` in a System, `Luau.LocalUnused` (`Variable 'Players' is never used`) maps to line 1 (`className ...`) instead of the `service Players` line (whereas normal classes map `service` spans accurately).
  - Near-misses verified clean (`0` warnings): `CombatSystem.mint` when `className == stem`, `private func Helper()`, `@server` System with `OnStart()` and `on Tick`.
- **Red test:** `crates/mint-cli/tests/round15_real.rs::obs4_system_with_distinct_class_name_has_no_unused_warning_while_real_unused_local_warns`
- **M3 resolution (`D207`):** `mint_core::codegen::filtered_alias_unused_artefact` (wired into both `crates/mint-cli/src/lsp/luau.rs` and `crates/mint-cli/src/check.rs`, and logged to the LSP trace whenever fired) drops `Luau.LocalUnused` only on the exact compiler-emitted `local <alias> = <file_stem>; ` prologue of an `extends System` file whose `className != file_stem`, while preserving genuine unused locals (`realUnused`) and user-written near-misses (`local CombatSystem = 1` on a body line).

---

### Observation 5 & Caution 8 — Class types, `Unknown global 'script'`, `Unknown type`, and cross-class strict checking

- **Classification:** `bug` (M4 codegen/Rojo path bugs) + `environment or external LSP` (M5 setup/external Luau LSP on `out/` or unbuilt project)
- **Commands & LSP sequence:**
  Tested 6 configurations in `/tmp/r15-m0`:
  1. `exp5-unbuilt`: fresh project before `mint build`, `buildOnSave = false`.
  2. `exp5-built`: built project (`mint init` layout, `className == file_stem`), `typeStrict = true` and `typeStrict = false`.
  3. `exp5-distinct-classname`: `src/HeroFile.mint` (`className Hero`), `src/CompFile.mint` (`className HealthComp\nextends Component`), referenced from `src/Caller.mint`.
  4. `exp5-subfolders`: `src/x/n.mint` (`className NClass`), referenced from `src/Caller.mint` via `var ref: NClass?` and `func Test(arg: NClass)`.
  5. `exp5-init-mint`: `src/init.mint` (`className RootInit`) alongside `src/x/n.mint`.
  6. `exp5-raw-luau` & `rojo-src-tree`: standalone `luau-lsp lsp` without Mint's `.mint/lsp/sourcemap.json` / `globalTypes.d.luau`, and `default.project.json` pointing `$path` at `src` instead of `out/shared`.
- **Exact observed outputs:**
  1. **When `className == file_stem` and `out/` + Rojo sourcemap are valid (`exp5-built`):**
     - `codegen.rs` emits structural `export type Enemy = { hp: number, TakeDamage: (self: Enemy, amount: number) -> (), ... }` and in importers emits `local Enemy = require(script.Parent.Enemy); type Enemy = Enemy.Enemy;`.
     - Zero `Unknown global 'script'`, zero `Unknown type`, zero false `Luau.LocalUnused` on the generated `local Enemy = require(...)` when `Enemy` is used only as a type annotation (`luau-lsp` counts `type Enemy = Enemy.Enemy` as a use of `local Enemy`!).
     - **Caution 8 verification:** Cross-class types are genuinely checked (NOT `any`) under both `typeStrict = true` and `typeStrict = false`: `e:TakeDamge(5)` reports `Luau.TypeError: Key 'TakeDamge' not found in table 'Enemy'`, and `textDocument/hover` on `local e = Enemy.new()` returns `Enemy`'s structural table type with its fields and methods. (Note: hover on the type identifier in `var target: Enemy?` currently returns `null` because `var target` is not emitted as a top-level Luau annotation at that span.)
  2. **Real Bug 5A (`className != file_stem`, including subfolders like `src/x/n.mint` with `className NClass`):**
     - `codegen.rs:648,681,1327` exports `export type HeroFile` / `export type n` (using `file_stem`), and `codegen/component.rs:208` exports `export type CompFile = { ... }` (using `file_stem`), **while** `codegen.rs:582` in every importing file emits:
       ```luau
       local NClass = require(script.Parent.x.n); type NClass = NClass.NClass;
       ```
     - Result in `mint check` and `mint lsp`:
       ```text
       Luau.TypeError (Caller.mint:1:1): Unknown type 'NClass.NClass'
       Luau.TypeError (Caller.mint:1:1): Unknown type 'Hero.Hero'
       ```
     - **Caution 8 failure mode proven:** Because `NClass.NClass` fails to resolve, Luau binds `type NClass = *error-type*`. Every field (`var ref: NClass?`) and parameter (`func CheckParam(arg: NClass)`) typed as `NClass` silently accepts bogus calls like `arg:CompletelyBogusMethod()` and `ref:AnotherBogusMethod()` with **zero diagnostics**!
  3. **Real Bug 5B (`src/init.mint`):**
     - `src/init.mint` compiles to `out/shared/init.luau`. Rojo collapses `init.luau` onto the `MintShared` ModuleScript node itself instead of creating a child `init`, so `RojoMap::module_require` produces broken paths and `luau-lsp` reports `Unknown require: game/ReplicatedStorage/x/n` and `Unknown require: game/ReplicatedStorage/MintShared/init`.
  4. **Environment / External LSP causes of `Unknown global 'script'`:**
     - **Standalone `luau-lsp` inspecting `out/*.luau` without Mint's sourcemap/definitions** (e.g. Zed's Luau extension activating on `.luau` files or workspace root without `sourcemap.json`) produces byte-for-byte:
       - `Unknown global 'script'; consider assigning to it first`
       - `Unknown require: unsupported path`
       - `Unknown type 'Enemy.Enemy'`
     - **Unmapped Rojo `default.project.json`** (e.g. `$path = "src"` instead of `out/shared`, `out/server`, `out/client`) causes `mint check` / `mint lsp` to report `MINT0602` on `default.project.json` (which an editor with only `src/*.mint` open does not highlight inline unless surfaced clearly).
- **Red test:** `crates/mint-cli/tests/round15_real.rs::obs5_cross_class_reference_with_distinct_class_name_and_subfolder_resolves_strict_types_and_hover`
- **M4 resolution (`D208`):** `codegen.rs` and `codegen/component.rs` now export `export type <ClassName>` (plus `export type <file_stem> = <ClassName>` when `className != file_stem`, keeping all existing golden files byte-identical and `.mintmap` strictly line-preserving) and bind `<ClassName>` inside the declaring class's own scope; `rojo.rs`, `build/mod.rs` (`lune_require`), and `build/validate.rs` (`check_init_module_collisions`) align `init.mint` (`<dir>/init.luau`) module-node paths with Rojo 7.7.0 (`script.<child>`, `script.Parent`) and Lune 0.11.1 (`@self/<child>`, `../<dir>`). Verified under `--!strict` with real `luau-lsp 1.70.1`, `rojo 7.7.0`, and `lune 0.11.1` (`obs5_*`, `m4_real_*`).

---

### Observation 6 — `"Failed to load sourcemap.json for workspace 'Mint-Test'..."` popup

- **Classification:** `environment or external LSP`
- **Commands & LSP sequence:**
  1. Searched `Mint` and `luau-lsp 1.70.1` sources for `Failed to load` / `Studio Plugin`.
  2. Located exact source in `luau-lsp` `src/RobloxLanguageServer.cpp:22–36`:
     ```cpp
     client->sendWindowMessage(lsp::MessageType::Warning,
         "Failed to load " + config.sourcemap.sourcemapFile + " for workspace '" + name +
             "'. You can use the Studio Plugin for DataModel info instead");
     ```
  3. Started `tools/luau-lsp lsp` directly with workspace folder `name = "Mint-Test"` and `luau-lsp.platform.type = "roblox"` (no `sourcemap.json` in `Mint-Test/`).
  4. Started `mint lsp` on the same `Mint-Test` workspace (both before `mint build` and after `mint build`).
- **Exact observed output:**
  - Standalone `luau-lsp lsp` immediately sends `window/showMessage` (`type = 1`/`2`):
    `"Failed to load sourcemap.json for workspace 'Mint-Test'. You can use the Studio Plugin for DataModel info instead"` — **100% character-for-character match** with the owner's report!
  - `mint lsp` sends **zero** such popups: both managed `luau-lsp` children (`luau.rs` and `body.rs`) pass `"workspaceFolders": [{"uri": root_uri, "name": "mint"}]` (`crates/mint-cli/src/lsp/luau.rs:344`), write and configure `"sourcemapFile": ".mint/lsp/sourcemap.json"` (`luau.rs:132,159`) only after `out/` exists and `rojo sourcemap` succeeds (`luau.rs:174–255`), and log child `window/showMessage` notifications to `stderr` (`luau.rs:1520`) without forwarding popups.
  - Therefore, in Zed on `Mint-Test`, a separate standalone `luau-lsp` instance (from Zed's Luau extension, started when a `.luau` file such as `out/*.luau` is opened) was active alongside `mint lsp`, both explaining Observation 6's popup **and** explaining `Unknown global 'script'` when standalone `luau-lsp` checked `.luau` files without a root `sourcemap.json`.
- **M5 resolution (`D209`) & tests:**
  - Hardened `Preparer::prepare` (`crates/mint-cli/src/lsp/luau.rs`) to write `rojo sourcemap` to a unique temporary sibling (`sourcemap.json.tmp.<pid>.<n>`) and atomically `std::fs::rename` onto `.mint/lsp/sourcemap.json`, so an existing valid sourcemap is never truncated on failure or torn-read by `luau-lsp` (`round15_red::m5_atomic_sourcemap_write_preserves_valid_sourcemap_and_never_emits_popup`). Child `luau-lsp` `stderr` warnings remain unfiltered so genuine sourcemap failures are never hidden.
  - Added end-to-end real-tool verification in `crates/mint-cli/tests/round15_real.rs`: `obs6_mint_lsp_never_emits_sourcemap_popup_on_mint_test_workspace` and `m5_real_mint_lsp_lifecycle_and_standalone_luau_lsp_popup_reproduction` (proving `mint lsp` emits zero `Failed to load sourcemap.json` messages across pre-build, build, hover, and body-completion on `Mint-Test`, reproducing the exact popup with standalone `luau-lsp`, and proving `.zed/settings.json` `sourcemapFile = ".mint/lsp/sourcemap.json"` suppresses it).
  - Documented the cause and `.zed/settings.json` configurations in `docs/ZED.md`, `docs/LSP.md`, and `site/pages/guide/editor.md` (+ Thai mirror `site/pages/th/guide/editor.md`, `reviewed: false`), paired with live-Zed owner check **`R15-06`**.
