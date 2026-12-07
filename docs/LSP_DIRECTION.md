# Language Server Direction (`mint lsp` and `luau-lsp`)

> *AI-authored notice: Mint and its documentation are authored by AI agents under human direction and review; every claim below is restricted to what was measured in this repository (`mint 0.1.0`, `luau-lsp 1.70.1`, `rojo 7.7.0`, `lune 0.11.1`) or explicitly marked unmeasured.*

This document records what Round 15 (`docs/MINT_ROUND15_PLAN.md`, `docs/ROUND15_FINDINGS.md`, `D205`–`D210`) established about relying on `luau-lsp`, compares the three long-term architecture options for `mint lsp`, and states what Round 15 completed, what remains open, and what could not be measured headless. It makes no architectural change beyond Round 15's milestones.

---

## 1. Evidence from Round 15 (M0–M6)

Every issue reported from real editing in Zed (`docs/ROUND15_FINDINGS.md`, Observations 1–6 and Caution 8) fell into one of three buckets rather than a defect inside `luau-lsp`'s type solver itself:

1. **Mint front-end and codegen assumptions that broke before or at the `luau-lsp` boundary:**
   - *Line-based top-level splitting (Observation 1, `D205`):* `skeleton.rs`, `data_file.rs`, and `interface_file.rs` split `var`, `func`, `signal`, and `on` lines without tracking balanced `{}`, `()`, `[]`, or `<>`, rejecting valid multi-line Luau with `MINT0102`.
   - *Single-error early return + whole-project compile pause (Observation 2, `D206`):* Mint's file parsers and `codegen::emit` returned `Err` on the first error in a file, AND `luau-lsp` can analyze only compiled `.luau` output (`type-checking-paused`). Together they hid every subsequent error in the buffer.
   - *Missing class type exports and `init.mint` path mismatch (Observation 5 & Caution 8, `D208`):* When `className != file_stem` (for example `src/x/n.mint` declaring `className NClass`), Mint exported `export type n` while importers referenced `NClass.NClass`. Under `--!strict`, `luau-lsp` emitted `Unknown type 'NClass.NClass'` and poisoned `NClass` to `*error-type*`, **silently disabling member checks** (`arg:BogusParamMethod()` passed with zero diagnostics). Separately, `src/init.mint` mapped to `out/shared/init.luau`, which Rojo 7.7.0 collapses onto its parent `Folder`, breaking `script.Parent` `require` paths in both `luau-lsp` and Lune 0.11.1.
   - *Translation-prologue lint mapping (Observation 4, `D207`):* `codegen/system.rs` emitted `local <ClassName> = <file_stem>; ` at byte 0 when `className != file_stem`, causing `luau-lsp` to report `Luau.LocalUnused` mapped onto line 1.
2. **Positions that never exist as Luau body expressions (Observation 3, `D210`):**
   - Outside function bodies (`var a: `, parameter/return colons, `type Name = `, top-level `type`/`export`), Mint declarations are rewritten during codegen, so `luau-lsp` has no direct cursor mapping while the line is incomplete. Answering from `mint_core::complete` + `data/roblox-types.json` (`907` types verified against both `spikes/roblox/API-Dump.json` and `spikes/analyze/globalTypes.d.luau`) solved this with zero child processes and zero compile latency.
3. **External editor environment collision (Observation 6, `D209`):**
   - `"Failed to load sourcemap.json for workspace 'Mint-Test'..."` comes from `luau-lsp`'s `RobloxLanguageServer.cpp:22–36` when Zed's standalone **Luau** extension attaches to `out/*.luau` using default `sourcemapFile = "sourcemap.json"`. `mint lsp` itself names its workspace `"mint"`, passes `.mint/lsp/sourcemap.json` (now refreshed atomically via temp+rename), and logs child `window/showMessage` notices to `stderr` instead of editor popups.

**Key operational costs of `luau-lsp` measured in this repo (Round 6 M6, Round 8, Round 15):**
- **Definitions & API surface `luau-lsp` already handles for free:** `spikes/analyze/globalTypes.d.luau` (`20,016` lines, `851 KB` of `declare extern type` class hierarchies, overloaded methods, callbacks, and enums) + full Luau `--!strict` inference, narrowing, generics, type packs, table types, and `Luau.*` lints.
- **Process memory & cold start:** `~140 MB` RSS per `luau-lsp` child on a 30-class project (`327 MB` on 1,000 classes), doubled once the second body-completion `luau-lsp` starts (`+143 MB` on 2 classes; `~1.5–2.0 s` first-menu cold start).
- **Edit-to-diagnostic latency:** `~45 ms` end-to-end on 30 classes (`mint` + `luau-lsp`), vs `1.7 s` (`mint` alone) and `2.4 s` (`mint` + `luau-lsp`) idle on 1,000 classes (`~4.8 s` under load), where Mint's non-incremental cross-file passes (`D136`) account for `70%` of the 1,000-class wall time.
- **Body completion cost:** 1–3 in-memory full-project compiles (`17–85 ms` on 2 classes) per body completion/signature-help request, and unavailable whenever another file in the project fails to compile.

---

## 2. What Round 15 Did (`D205`–`D210`)

- **M1 (`D205`):** Delimiter-, string-, and comment-aware multi-line scanning across all Mint parsers plus line-preserving Luau emission across all 25 Luau-valid multi-line syntax cells (`docs/ROUND15_SYNTAX.md`).
- **M2 (`D206`):** Intra-file declaration-boundary and semantic/body recovery so independent errors in one file appear together in `mint check` and `mint lsp`, plus a non-blank-anchored `type-checking-paused` diagnostic naming the blocking `[CODE] MESSAGE`.
- **M3 (`D207`):** Live Mint-native closed-world checks on unsaved buffers (`Enum.<Variant>`, `Struct.<Member>`, `System.<Member>`, `Class.<Member>`, `self.<member>`/`self:<Method>()`, and literal `game:GetService("<Name>")` -> `MINT0320`) without `out/`, `rojo`, or `luau-lsp`; `source: "luau-lsp"` tagging and `luauDiagnostics` routing (`"on-save"` default, `"live"`, `"build-only"`); narrow trace-logged suppression of the `extends System` alias `Luau.LocalUnused` artefact.
- **M4 (`D208`):** Line-preserving `export type <ClassName>` (with `<file_stem>` alias when `className != file_stem`) for classes and components, plus exact Rojo 7.7.0 / Lune 0.11.1 `init.mint` require resolution and collision validation (`MINT0101`), restoring `--!strict` cross-class member checking without filtering `script` errors.
- **M5 (`D209`):** Atomic temp+rename `.mint/lsp/sourcemap.json` generation and documented `.zed/settings.json` isolation for Zed's external Luau extension.
- **M6 (`D210`):** Compiler-verified lexical completion outside functions (`type`, `export`) and in bare type/wire-type positions (`907` verified Roblox types, `10` Luau built-ins, file-local aliases, and visible Mint types; `5,715` property-test compiles with `0` failures).

---

## 3. Options for the Future

| Option | What it means | Strengths | Costs and risks | Verdict from evidence |
| --- | --- | --- | --- | --- |
| **(a) Live `luau-lsp` as primary feedback** *(pre-Round-15 model)* | Run `luau-lsp` on every edit and rely on it for almost all body/type errors. | Zero duplication of Luau rules; immediate Luau lints on small projects when the whole project compiles. | Blocks on any syntax error anywhere in the project (`type-checking-paused`); noisy mid-typing diagnostics; `2.4–4.8 s` lag on 1,000 classes; blind on rewritten declaration lines. | **Superseded by (b) in Round 15.** |
| **(b) Mint-native checks & completion + routed `luau-lsp` (`on-save` default)** *(Round 15 architecture)* | Mint answers unsaved syntax, declaration, closed-world member/service checks, cross-file navigation, and top-level/type completion directly; `luau-lsp` provides `--!strict` type checking (on save by default, or live/build-only by setting), hover, signature help, inlay hints, and `.` / `:` body completion. | Works live without `out/`, `rojo`, or `luau-lsp` and while other files are broken; preserves 100% parity with Luau `--!strict` and Roblox's 20,016-line `globalTypes.d.luau`; small maintenance footprint inside `mint-core`. | Still requires `luau-lsp` + `rojo` + an initial `mint build` for full type errors, hover, and `.` / `:` body completion; two `luau-lsp` children use `~280–650 MB` RSS; body completion still pauses when another file fails to compile. | **Recommended current direction.** Solves all six Round 15 owner issues without solver drift. |
| **(c) Mint-owned Luau type checker** *(replace `luau-lsp`)* | Implement Luau's type representation, inference, `--!strict` narrowing, generics/type packs, and `@roblox` `declare extern type` loader inside `mint-core`. | Eliminates `luau-lsp` and `rojo sourcemap` runtime dependencies, `out/` bootstrap requirement, dual-process memory, and `.mint` <-> `.luau` mapping seams; could type-check partial ASTs while other files have errors. | Multi-round compiler project that must re-implement and perpetually track upstream Luau `--!strict` semantics (bidirectional inference, refinements, overloaded methods, table indexers, generics) and `20,016` lines of Roblox definitions; any divergence creates false positives or missed bugs against `mint check` / Studio Luau. | **Not justified by current evidence.** No Round 15 defect required replacing `luau-lsp`'s solver. Revisit only if partial-program body completion or `luau-lsp` scaling becomes a proven bottleneck after Mint's own `D136` passes are made incremental. |

---

## 4. What Remains Open Under Option (b)

1. **Incremental cross-file compilation (`D136`):** On 1,000 classes, `mint` itself spends `1.7 s` per check re-running whole-project discovery and `emit_classes` (`docs/LSP.md#limits`). Making Mint's cross-file index incremental is prerequisite to live large-project editing regardless of whether `luau-lsp` stays or goes, and would also cut the 1–3 speculative compiles inside body completion.
2. **First-run `out/` requirement for `luau-lsp` features:** Hover, inlay hints, body `.` / `:` completion, and `--!strict` type checking still require `mint build` to have created `out/` at least once plus `luau-lsp` and `rojo` on `PATH`.
3. **Richer completion & navigation outside bodies:** Compound type expressions (`{ field: ... }`, `(T) -> U`), declaration-initializer completion (`var`, `const`, `local`, `has`, `func` defaults, `struct` defaults), and `struct`/`interface` member completion were subsequently implemented in Rounds 15B and 15D (`D212`, `D218`); generic `<T>` parameter-list completion, hover on rewritten declaration-line types, and workspace `references` / `rename` / formatting / code actions remain unimplemented.
4. **Targeted Mint-native check extensions (within Option (b), not Option (c)):** Cheap high-certainty checks such as literal member-type mismatches on Mint fields with explicit scalar annotations or invalid `@bind` / `has` wiring could be added incrementally without building a full Luau solver, if real usage shows demand.

---

## 5. What Is Still Unknown / Unmeasured Here

- **Live Zed interactive verification (`R15-01`–`R15-08`, `R15B-01`–`R15B-05`, `R15C-01`–`R15C-04`, `R15D-01`–`R15D-13`):** Subsequently verified by the owner on Linux in live Zed (`docs/PROGRESS.md`, "Round 15D owner verification": all items passed, with `R15D-12` `const`/`phase` keyword highlighting accepted as plain text until `tree-sitter-cli@0.25.10` grammar regeneration).
- **Large-project body completion:** Latency and dual-`luau-lsp` resident memory when triggering `.` / `:` body completion on a 1,000-class project were not measured (`docs/PROGRESS.md`, Round 8).
- **Windows live-editor behavior:** Automated Rust suites run on `windows-latest` in CI (with fake `luau-lsp`), whereas live editing on Windows with real `luau-lsp.exe`, `rojo.exe`, and Zed remains unmeasured.
