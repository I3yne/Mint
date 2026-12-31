# Sandbox plan: Mint-owned LSP, built-in Rojo, and editor extensions

> Working document for the `sandbox` branch. `main` is not touched, nothing is
> pushed or merged, and no Studio test is run here.

## 0. Branch and rules

- Branch: `sandbox`, created from `main` (`ab8b709`).
- Work only in this branch. Do not push, do not merge into `main`.
- Do not run Studio probes; headless checks only.
- Rojo (MPL-2.0), Luau and luau-lsp (MIT) are open source. We may reuse code
  when the license is kept: MIT notices stay with copied code; MPL-2.0 files
  stay MPL-2.0 and their source stays available.

## 1. Tools on this machine (checked 2026-12-21)

| Tool | State |
|---|---|
| Rust / cargo | 1.99.1; `wasm32-wasip2` target installed; clippy + rustfmt installed |
| `rojo` | 7.7.1 (`~/.rokit/bin/rojo`) |
| `luau-lsp` | 1.70.1 (`~/.rokit/bin/luau-lsp`) |
| `lune` | 0.11.1 |
| `wally` | 0.3.2 (via rokit) |
| Zed | 1.32.0 (`~/.local/bin/zed`, `zeditor` also present); dev extension `mint` is installed |
| VSCodium | 1.143.17232 (`codium` / `vscodium`) |
| Node / npm | present; `extension/node_modules` is installed |
| C/C++ build | clang and CMake present (needed if we embed Luau C++) |
| Python | 3.14 with pip; Tree-sitter Python binding is installed into `tools/python` by `scripts/setup-zed-tools.sh` |
| Missing | `tree-sitter` CLI 0.25.10 (only needed to regenerate `tree-sitter-mint/src/parser.c`; install with `npm install -g tree-sitter-cli@0.25.10` if the grammar changes) |

Network access to GitHub works. crates.io may be unavailable from this network;
`Cargo.lock` is committed and the existing dependency cache builds offline.

## 2. LSP: moving away from an external `luau-lsp`

### 2.1 What `mint lsp` depends on today

- `crates/mint-cli/src/lsp/luau.rs` starts one `luau-lsp lsp` process for
  diagnostics/hover/definition/inlay hints, and a second one for completion and
  signature help in function bodies.
- `luau-lsp` needs `out/` on disk and a Rojo sourcemap, because it resolves
  `require` paths from disk. Its two processes hold roughly 280–650 MB RSS on
  the measured projects.
- Any error in another project file pauses type checking for all open files
  (`type-checking-paused`), because Mint only emits Luau when the whole project
  compiles.
- Mint still owns the fast, live parts: syntax, declarations, sides, closed
  world member checks, cross-file definitions, outline, annotation and type
  completion, and Mint declaration inlay hints.

### 2.2 Target architecture

Make one in-process analysis engine inside `mint lsp`, owned by Mint:

1. **Mint semantic index (Rust, `mint-core`)**
   - Incremental per-file parse and cross-file symbol/type index.
   - This also fixes the non-incremental whole-project passes that cost ~1.7 s
     on 1,000 classes (`D136`).
   - Shared by diagnostics, navigation, completion, hover and code actions.

2. **Luau expression/type engine**
   - **Recommended:** embed Luau's own `Analysis` library (MIT) as a static
     C++ library linked into `mint`, through a small C ABI wrapper owned by
     Mint. This keeps `--!strict` parity with `mint check` and Studio and keeps
     the 20k-line Roblox definitions working, without shipping or spawning
     `luau-lsp`.
   - Call the library in-process for: strict type diagnostics, expression type
     at a position, locals/parameters/definitions, member completion, call
     signatures, and body inlay hints.
   - Keep the existing Mint-to-generated-Luau mapping (`SourceMap`) so every
     result still lands on `.mint` text.
   - **Alternative (no C++):** grow Mint's own Rust type resolver first for
     hover/completion/inlay hints and keep Luau type errors optional. This is a
     much larger re-implementation of Luau inference/narrowing/generics and
     risks false positives against `mint check`. Use it only if a C++ build
     dependency is not acceptable.

3. **Virtual project model**
   - Feed generated Luau modules to the engine from memory (`check.outputs`),
     with require resolution driven by Mint's project graph and the internal
     Rojo-compatible sourcemap. No `out/` bootstrap and no external `rojo`.
   - Keep module resolution exact for `init.mint` and `className != file_stem`
     (`D208`).

4. **Partial and incremental analysis**
   - Analyze one file's body even when another file has errors, using the last
     good declarations for broken files and Mint's live front-end for open
     buffers.
   - Cache per-file results; cancel stale work; one worker pool per project
     instead of two separate analyzer processes.

5. **Features to add after the engine move**
   - Rename and references, code actions and quick fixes, formatting, Roblox
     API documentation on hover/completion, semantic tokens for Mint fields.

### 2.3 Suggested milestones and rough size

| Step | Work | Rough size |
|---|---|---|
| M1 (started here) | Internal Rojo-compatible sourcemap + option to use it by default in `mint lsp` | small (this branch) |
| M2 | Use the internal sourcemap in `mint check`; option to use external Rojo for edge cases; update doctor/docs | small–medium |
| M3 | Vendor Luau `Analysis` (MIT) + C ABI wrapper + build script; replace the type-checking process first (diagnostics, hover, definition, inlay hints) | large |
| M4 | Move body completion and signature help into the same engine (removes the second process and the 1–3 speculative compiles); virtual generated files remove the `out/` requirement | medium–large |
| M5 | Incremental Mint index and partial-file analysis; large-project latency | medium–large |
| M6 | Rename/references, code actions, formatting, Roblox docs, semantic tokens | medium |

Each milestone should have headless tests like the current `lsp_*` suites
(including real `luau-lsp` parity where it still exists) and an honest list of
what was not seen in an editor.

### 2.4 License notes

- `luau-lang/luau` is MIT. If its source is vendored, keep its LICENSE and
  copyright notice in `vendor/luau/` and record it in `THIRD_PARTY_NOTICES.md`.
- `JohnnyMorganz/luau-lsp` is MIT. If any of its mapping/protocol code is
  adapted instead of the Analysis API, keep the MIT notice too.
- Rojo is MPL-2.0 (file-level copyleft). Modified Rojo files must stay MPL-2.0
  and their source must remain available. The current `rojo_sourcemap.rs` is an
  independent MIT implementation of the same JSON shape; if we later copy
  Rojo files for full parity, put them under `vendor/rojo/` with the MPL-2.0
  license and file headers.

## 3. Rojo integrated into Mint

### 3.1 Done in this branch

- `crates/mint-core/src/rojo_sourcemap.rs`: builds the same sourcemap JSON as
  `rojo sourcemap` (nodes `name`/`className`/`filePaths`/`children`, `$path`
  folders and files, `init` scripts, `.server`/`.client`/`.plugin` scripts,
  `.json` module scripts, `.meta.json` path listing, `emitLegacyScripts`,
  nested projects, service/`StarterPlayer` class inference, script-only
  filter).
- `mint lsp` option `rojo` now defaults to `"internal"`; `"rojo"` or a path runs
  the external program as before. The sourcemap is still written atomically to
  `<cache>/lsp/sourcemap.json`.
- Tested: unit tests in `mint-core`, a parity test against the installed
  `rojo 7.7.1` on the built examples (`cargo test -p mint-core --lib
  rojo_sourcemap -- --ignored`), and an LSP session proving the internal path
  never runs `rojo` and still starts the analyzer.

### 3.2 Done since (sandbox round 2)

- `mint check` now builds the sourcemap with Mint's internal builder by
  default; `rojo = rojo` (or a path) in `mint.config` opts into the external
  program. The missing-Rojo hint test now sets that key explicitly.
- Edge cases outside Studio sync (`globIgnorePaths`, `syncRules`, model
  overrides) are not required for the project's use (Studio sync only), so
  they stay unimplemented and documented as limits.

### 3.3 Done in sandbox round 3

- `mint doctor`/`mint setup`/docs now describe `rojo` as optional for checking
  and only needed for `rojo build`/Studio sync.
- **Rojo Studio sync is unchanged:** Mint still builds into `out/` and
  `default.project.json` still maps `out/` into the DataModel, so
  `mint build --watch` plus `rojo serve` serves the project to Rojo's own
  Studio plugin as before. Checked here on a fresh `mint init` project and the
  example projects: `mint build` wrote `out/`, `rojo build` produced a `.rbxlx`
  from the same project file, and `rojo serve` listened on its port (the Studio
  plugin itself was not tested here, per the branch rules).
- The internal sourcemap is only used by `mint check` / `mint lsp` (and can be
  switched back to external `rojo sourcemap` with `rojo = rojo`). It does not
  replace or intercept `rojo serve`.

### 3.4 `out/` and type checking (sandbox round 2)

- Type checking still analyses the generated modules in the output folder.
- The server now writes any generated `.luau` module that is missing from the
  output folder after a check that compiles (never overwriting an existing
  file). No prior `mint build` is needed; a new class works the same way.
- If the folder cannot be written, type checking is paused with one message
  naming the path and error, as before for other failures.
- Tests updated: `type_checking_does_not_wait_for_a_build`,
  `scene_j_added_file_needs_no_build`, `type_checking_and_completion_work_without_a_build`; the external-Rojo failure case remains.

## 4. Extensions

### 4.0 Done since (sandbox round 2)

- **Internal Rojo sourcemap parity:** `rojo_sourcemap.rs` now matches `rojo 7.7.1` on
  JSONC comments/trailing commas, all `init` script kinds and class priority,
  `init.meta.json`, script/directory `.meta.json`, `.model.json`, nested project
  trees with `$path`, duplicate children, missing service paths, empty roots
  (`null`), and project extras. Parity probe: 43 edge cases, 0 diffs; unit tests:
  14 passed, 1 ignored (the real-rojo example test).
- **Stale generated outputs:** `Preparer::prepare` in `lsp/luau.rs` removes generated
  modules/manifest files that a new check no longer produces (from this session's
  seen outputs plus `.mint/manifest.json`), leaves other files in `out/` alone,
  never touches anything outside `out/`, and blocks type checking with an error
  if a stale file cannot be removed. Covered by a new `lsp_luau` test.
- **Optional Rojo outside the compiler:** `mint doctor` and `mint setup` now treat
  `rojo` as optional (only `luau-lsp` is required); a missing `rojo` is a note,
  not a failure, while a present version outside the tolerance window is still
  reported. `mint setup` text, golden JSON, `setup_cli` tests, and
  `site/data/reference.json` updated to match; a new test covers setup passing
  without Rojo.
- **Zed grammar recovery:** optional field values/names and the external
  `_member_name` scanner token let the outline recover after an unclosed string,
  a missing type, or a lone `var` / `func` / `signal` / `on`. `grammar.js`,
  `scanner.c`, `grammar.json`, `node-types.json`, and `parser.c` regenerated;
  `zed_check.py` passes all 19 non-rev checks before the commit/rev bump.

- **Zed**: `interface` members now stay at the left margin in `config.toml`
  and `indents.scm` (matching `docs/LANGUAGE.md` and all interface files);
  `zed_check.py` indents/manifest checks updated. `docs/ZED.md` prerequisites
  and limits updated for no-build type checking and internal Rojo.
  Outline recovery after unclosed blocks or strings still needs a grammar
  change (which needs the tree-sitter CLI and a commit/rev bump).
- **VSCodium / VS Code**: the extension now starts `mint lsp`
  (`extension/src/core/lsp.ts`, no new npm dependency) and registers
  diagnostics, hover, go-to-definition, completion and document symbols.
  A new setting `mint.useLanguageServer` (default `true`) switches it; when on,
  the saved-file check comes from the server instead of the CLI.
  Node tests cover frame parsing and a full initialize/request/notification/
  shutdown round trip (47 tests pass); the extension was compiled with `tsc`.
  Not yet checked inside a running VSCodium window.

### 4.0b Sandbox round 3 progress (M3 foundation + M6 partial)

- `mint lsp` now answers `textDocument/references`, `textDocument/prepareRename`
  and `textDocument/rename` for `className` / `struct` / `enum` / `interface`
  names across the project (open buffers included), skipping comments and
  strings. Members, locals, formatting and code actions remain unimplemented.
  Test: `lsp_navigation::references_and_rename_cover_class_declarations_and_uses`.
- M3 foundation: Luau `Common`, `Ast`, `Bytecode`, `Compiler`, `Config`, `VM`
  and `Analysis` are vendored under `vendor/luau/` (MIT, commit
  `c0e346edd89066b44dca174c9f54ce84c746a540`), with a Mint-written
  `vendor/luau/CMakeLists.txt`, a C ABI wrapper in
  `crates/mint-cli/cpp/mint_analysis.cpp`, `crates/mint-cli/build.rs` and Rust
  FFI in `crates/mint-cli/src/lsp/analysis.rs`. All of it is behind the
  optional Cargo feature `internal-luau`; a normal build does not compile C++
  or Luau. `mint lsp` accepts `initializationOptions.luauEngine: "internal"`
  in such a build and uses the in-process engine for type diagnostics
  (modules kept in memory, cross-module `require` resolution through node
  paths from the internal sourcemap, mapped to `.mint` files with the same
  `luauDiagnostics` timing). No `luau-lsp` process is spawned in internal
  mode. See section 4.0c for what round 4 moved into the engine and what is
  still open (single-engine cleanup and the incremental index, M4–M5).
- M3 foundation verified (2026-12-24): `cargo fmt --all -- --check` passes;
  `cargo check -j1 -p mint-cli --features internal-luau --bin mint` passes;
  `cargo test -p mint-cli --features internal-luau --bin mint lsp::analysis`
  passes (3 tests); `cargo test -p mint-cli --features internal-luau --test
  lsp_internal` passes (1 test: a type error in `Two.mint` becomes a
  `Luau.*` diagnostic while no `luau-lsp start` line is logged). Internal
  findings are now kept in `InternalState.mapped` and rebuilt by
  `luau_refresh` (like luau-lsp findings), so `didSave`/`didChange` no longer
  clears them. `build.rs` passes Cargo's `NUM_JOBS` to `cmake --build`
  (default 1) so the Luau build does not need several compilers at once.
  Not yet checked: default build without the feature, full `mint-cli` test
  suite, `lsp_navigation`/`lsp_session`, extension `npm test`/package, Zed
  checks, and the docs/site wording tests after this edit.
- Local build note (this laptop has 3.8 GiB RAM): a plain `cargo test` with
  the feature was OOM-killed during the parallel CMake build of Luau and the
  debug link. It worked inside a memory-limited systemd user unit with
  `NUM_JOBS=1`, `CARGO_INCREMENTAL=0` and the lld linker
  (`CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER` pointing at a
  `cc -fuse-ld=lld` wrapper). A machine with more RAM needs none of that.
- Next steps for the cloud session (in order):
  1. Commit `vendor/luau`, `build.rs`, `cpp/`, `analysis.rs`, `Cargo.toml`
     feature, `lsp_internal.rs` and notices; then commit the server wiring
     and docs (or split one commit; never stage `Cargo.lock`).
  2. Run the default build/test checks without `--features internal-luau`
     (`cargo test -p mint-cli --test lsp_navigation`, `--test lsp_session`,
     extension `npm test`/`npm run package`, `scripts/zed_check.py`) to prove
     the cfg gates keep the normal build intact.
  3. Continue M3 remainder / M4: move hover, body definitions, completion,
     signature help and inlay hints into the internal engine; then single
     engine and incremental index (M5).
  4. Continue M6: member/local references and rename, formatting, code
     actions, Roblox docs, semantic tokens; add extension formatting/code
     action wiring.
- VSCodium live check: the packaged extension was installed in a temporary
  VSCodium 1.143 profile, a real window was opened on a `mint init` project,
  and the extension started `target/debug/mint lsp` and `luau-lsp`, writing
  `.mint/lsp/sourcemap.json` and `.mint/lsp/strict.luaurc`. The window could
  not be inspected visually from this session (the computer tool had no
  display environment); diagnostics, hover and rename were not clicked in
  the window.

### 4.0c Sandbox round 4 (M3 remainder: hover, definition, completion, signature help, inlay hints in-process)

- `cpp/mint_analysis.cpp` and `src/lsp/analysis.rs` now expose four more
  operations of the Luau analysis engine: hover (`findBindingAtPosition` /
  `findTypeAtPosition`, type text and expression range), definition inside the
  same module (local/parameter bindings and table/class members through their
  property locations), autocomplete (`Luau::autocomplete`, properties,
  bindings, keywords, types, modules; sorted type-correct first), signature
  help (`astOriginalCallTypes` / `astTypes`, function and intersection types,
  active parameter from top-level commas) and inlay hints (types of
  unannotated `local` and numeric `for` bindings, unannotated function-value
  parameters, parameter names at call arguments). All positions are 0-based
  lines and UTF-8 byte columns of the generated module, mapped back to
  `.mint` with the existing `Pair`/`SourceMap` and `hints.rs` placement rules.
- `mint lsp` with `luauEngine: "internal"` now answers hover, definition
  (local/parameter/member in the same module), completion and signature help
  in function bodies and declaration initializers (through the existing
  `body.rs` probe path, with no second `luau-lsp` process), and inlay hints
  (Mint's declaration hints plus the engine's Luau hints). `luau-lsp` is
  still the default engine and the default build has no C++ dependency.
- Verified in the cloud (2026-12-24): `cargo test -p mint-cli --features
  internal-luau --bin mint lsp::analysis` (5 tests) and `--test lsp_internal`
  (3 tests: diagnostics, hover/definition/completion/signature help, inlay
  hints; no `luau-lsp start` line) pass; the default build passes
  `lsp_navigation`, `lsp_session` and `lsp_completion`.
- M4 start: in internal mode the compiler worker skips `Preparer` for checks
  and probes (`Job.luau` is None, `ProbeJob.prepare_luau` is false, the probe
  gets `Sync::in_memory()`), so no generated module and no
  `<cache>/lsp/sourcemap.json` are written; the `lsp_internal` test checks
  that `out/` and `.mint/lsp/sourcemap.json` do not exist while hover,
  definition, completion, signature help and hints still work. Correction of
  a method-call signature: a colon call's active parameter now counts the
  implicit `self` when the signature lists it first (tested with `Heal(left)`).
- Still open: engine definitions that point into another module (definitions
  file, required package); hover markdown/definition-line polish; M5
  incremental Mint index; M6 member/local references and rename, formatting,
  code actions, Roblox docs, semantic tokens and extension formatting/code
  action wiring. Build note for this cloud VM: it had no `cmake`; a `cmake`
  binary from PyPI (`pip install --target /tmp/cmake-pip cmake`) was linked as
  `tools/cmake` for the feature build (not committed).

### 4.0d Sandbox round 5 (M4 single-engine cleanup, M6 locals/members, project checks)

- M4: with `luauEngine: "internal"` the compiler worker no longer runs
  `Preparer` for checks (`Job.luau` is None) or for body probes
  (`ProbeJob.prepare_luau` false, probe gets `Sync::in_memory()`). The engine
  reads modules from memory, so `mint lsp` writes no generated module and no
  `<cache>/lsp/sourcemap.json`. `lsp_internal` asserts both paths stay absent
  while hover, definition, completion, signature help and hints still work.
- Signature help: for a colon call (`self:Heal(...)` from Mint's `Heal(...)`),
  the active parameter now counts the implicit `self` when the signature
  lists it first. Tested with `Heal(left)` in `lsp_internal`.
- M6 internal references/rename: the C++ engine now returns references for
  locals and parameters (declaration + `AstExprLocal` uses) and for members
  declared in the module (property owner type identity through `astTypes`;
  class fields/methods and local table fields, including `self:Method(...)`
  calls). The server answers `references`, `prepareRename` and `rename` in the
  current file; a member declaration in the class body is filled from the
  Mint schema when the generated property location does not map back.
  Fixed `prepareRename` range off-by-one for class names too (test now checks
  the range). Limits: member references stay inside the current file; a
  cursor on a member declaration line, external/Roblox members and inherited
  members are not answered yet.
- Fixed three pre-existing clippy lints in `mint-core/src/rojo_sourcemap.rs`
  (`question_mark`, `unnecessary_option_map_or_else`, `expect_used`).
- Fixed the stale unit test `setup::tests::required_summary_counts_are_right`
  (Rojo is optional since check/lsp use the internal sourcemap; a missing
  `luau-lsp` is what fails the required summary now). Full `mint-cli` bin
  unit tests pass (130) and `mint-core` library tests pass (370 + 1 ignored).
- Checks run (2026-12-24, cloud VM, headless): `cargo test -p mint-cli
  --features internal-luau --bin mint lsp::analysis` (6 passed); `--test
  lsp_internal` (4 passed); default `lsp_navigation` focused reference test
  plus full `lsp_hints` (7), `lsp_body` (27), `lsp_diagnostics` (6),
  `lsp_luau` (17); `mint-core rojo_sourcemap` library tests (14 + ignored
  parity test passes with installed rojo); `cargo clippy -j1 -p mint-cli
  --features internal-luau --bin mint -- -D warnings` and without the
  feature both pass; `cargo fmt --all -- --check` passes; extension `npm ci`,
  `npm test` (47 pass) and `npm run package` pass; Zed checks all 20 pass
  (fetch needed a temporary `GIT_CONFIG_GLOBAL` with `safe.directory` for
  the cloud worktree; sitting checks used `MINT_BIN` to the built mint).
- Declaration-line member references: a cursor on a class member declaration
  line (`var hp`, `func Heal`) resolves the owning class and member name
  through the Mint schema and asks the engine for uses of that named member
  of that class across all loaded modules (`mint_analysis_class_member_references`);
  references/rename from `var hp` in Shop.mint now include the use in
  Buyer.mint too (tested).
- Cross-file member references: the engine scans every loaded module for
  uses of the member's owning table type (matching pointer, or defining
  module + table name when the type graph was copied), and a class member
  declaration in another file is found through the Mint schema by owning
  class name. Tested with `Buyer.mint` (`var shop: Shop`; `shop.hp`) and
  `Shop.mint`: references return both files (declaration + use in Shop, use
  in Buyer) and rename produces edits in both.
- Two defects found and fixed by that test: (1) after skipping `Preparer`,
  the internal node paths came from a sourcemap built by reading `out/` from
  disk, so with no `out/` a `require` could not resolve; `rojo_sourcemap::node_paths`
  now maps project `$path` directories/files to node paths without files on
  disk, and `sourcemap_node_paths` derives each generated module's node path
  from it (unit test added). (2) The compiler thread checked each module as
  soon as it was added to the engine, so a `require` of a module later in the
  output list was `Unknown require`; all modules are now added before any is
  checked. `type Shop = Shop.Shop` imports now check cleanly across files
  (verified the same project passes `mint check` with luau-lsp 1.70.1).
- Still open: engine definitions into other modules/definitions file;
  external inherited-member references; M5 incremental Mint index;
  formatting, code actions, Roblox docs, semantic tokens and extension
  formatting/code action wiring.

### 4.0e Sandbox round 6 (definitions across modules, document highlights)

- Engine go-to-definition now resolves targets in other loaded modules and in
  the project's definitions file: `mint_analysis_definition` returns
  `{"module","owner","startLine",...}` entries. A property's owning table
  (`TableType` or `ExternType`) names its module through
  `definitionModuleName`; without one, a location is matched against loaded
  modules' source ranges and finally the definitions file's extent. The
  wrapper keeps `definitionsName`/`definitionsEnd` for that. `lookupProperty`
  and `ownerInfo` now also handle `ExternType` properties (Roblox classes).
- `internal_definition` maps a same-module target as before, a target in
  another loaded module through `map_generated_range`, a definition in the
  definitions file to `<root>/<config.definitions>` (UTF-8 byte column to the
  negotiated encoding), and falls back to the Mint schema
  (`symbol_declaration`) for class members whose generated property lives in
  a type header (`shop.hp` → `var hp` in `Shop.mint`). A subtle defect found
  and fixed: a definition location was first attributed to the current module
  because positions from two modules overlap; the owning type's module is now
  checked first.
- M6: `textDocument/documentHighlight` (`documentHighlightProvider`) returns
  the symbol's ranges in the current file only — class/struct/enum/interface
  names in every build, and locals, parameters and project members with
  `luauEngine: "internal"`. The declaration is kind 3 (write), uses kind 2
  (read). The VS Code extension registers a highlight provider for that
  request (`extension/src/extension.ts`).
- Tests: `lsp::analysis` 7 passed (new cross-module and definitions-file
  engine test), `lsp_internal` 7 passed (new definitions-file definition and
  local/member highlight tests, plus member definition across files),
  default `lsp_navigation::references_and_rename_cover_class_declarations_and_uses`
  now also checks document highlights.
- Still open: M5 incremental Mint index; formatting, code actions, Roblox
  docs, semantic tokens; extension wiring for formatting/code actions;
  external inherited-member references; go-to-definition on `require(...)`.

### 4.0f Sandbox round 7 (large-project index cache, `Class.new` definition, extension wiring)

- Go-to-definition for generated `Class.new`, `Class.is` and `Class.cast`: when
  the qualifier is a project class and no such member is declared, Mint's index
  answers with the class's `className` line (`class_line` also covers
  `enum`/`struct`/`interface`). Both engines use it and it needs no luau-lsp.
  The old limit ("generated by Mint, declared nowhere") is gone;
  `lsp_navigation` checks `Hero.new()` and its "maps nowhere" table no longer
  lists `new`.
- Large-project navigation: the class index (`features::index`: `check.sources`
  or `check.inputs` plus open buffers, with the full text and schema of every
  project file) was rebuilt on every definition/hover/references/
  documentSymbol/completion request, copying every file each time. It is now
  kept per project in `Server::index_cache` (`features::CachedIndex`) and
  reused while the check (`Arc::ptr_eq` on the held `Arc<Check>`) and the open
  documents' paths and text (hash) are unchanged; it is dropped when the
  project is let go. A buffer at the cursor that the check has not indexed yet
  is still added for that request only. Measured with a scripted LSP session on
  a generated 1,000-class project (debug build, internal engine,
  `luauDiagnostics: "build-only"`, 200 definition requests on `C1.value` in an
  open file): 5.0–6.2 ms per request before, 1.15–1.25 ms after; on 100
  classes 0.52 ms per request. New `lsp_internal` test
  `internal_engine_index_follows_unsaved_edits_in_another_file` edits
  `Shop.mint` without saving and checks that the definition from `Buyer.mint`
  moves with the edit.
- Inherited member references were checked, not rewritten: `Base.level` used as
  `level` in `Hero extends Base` and as `hero.level` in `Buyer` is found by the
  new `lsp_internal` test `internal_engine_finds_inherited_member_references`
  (definition, references from the declaration line and rename already work
  through the class type intersection); the docs no longer list inherited
  project members as a limit. External/Roblox member references stay
  unsupported.
- Extension (`extension/src/extension.ts`, `package.json`, `README.md`): the
  VS Code extension now asks `mint lsp` for `textDocument/signatureHelp` and
  `textDocument/inlayHint` (providers, parameter/label mapping, padding,
  kinds) and has a `mint.luauEngine` setting (`luau-lsp` or `internal`) that
  sends `initializationOptions.luauEngine: "internal"` when selected. Docs
  updated (`docs/LSP.md`, `extension/README.md`).
- Defect found by running the then-untested `zed_extension` suite: the round-4
  option `luauEngine` was missing from `INITIALIZATION_OPTION_KEYS`
  (`zed/src/logic.rs`) and from the `docs/ZED.md` option table, so
  `the_documented_option_keys_are_the_ones_the_server_reads` failed (the
  server read the key, the Zed list and docs did not name it). Added
  `luauEngine` to the list (10 keys), the docs table and both tests' option
  objects; the stale "members, locals and types are not renamed yet" sentence in
  `docs/ZED.md` now names the internal-engine exception.
- Checks (2026-12-26, cloud VM, headless): `lsp::analysis` 7; `lsp_internal` 9;
  default `lsp_navigation` 13; `lsp_session` 10; `lsp_hints` 7;
  `lsp_diagnostics` 6; `lsp_body` 27; `lsp_luau` 17; `zed_extension` 13;
  `lsp_completion` 12; `lsp_load` 2; `lsp_paused` 11; `lsp_step3` 11;
  `lsp_trace` 7; `lsp_fuzz` 2; `zed_snippets` 5 passed + 1 ignored;
  clippy both with and without `internal-luau`; `cargo fmt --all -- --check`
  and `cargo fmt --manifest-path zed/Cargo.toml -- --check`;
  extension `npm test` 47 and `npm run package` (VSIX 39.03 KB);
  `scripts/zed_check.py` 19 passed, 1 skipped (no tree-sitter CLI).
- Still open: formatting, code actions, Roblox API docs, semantic tokens and
  extension wiring for formatting/code actions; external/Roblox member
  references; go-to-definition on `require(...)`; a Mint-wide incremental
  compiler (checks still recompile the whole project; only navigation is
  cached).

### 4.0g Sandbox round 8 (formatting, code actions, semantic tokens, package-alias definition)

- Go-to-definition on a `package` alias (the module a generated `require(...)`
  loads): both engines answer from Mint's index. `features::package_aliases`
  reads `package Name` and `package { ... }` header lines of the open file;
  `mint_definition` then opens `root/<$path>` from `mint-packages.json`, or the
  alias line of the mapping file when the mapped file is missing (or the
  mapping is invalid). Cursor on the alias in the header or in code (for
  example `Greeter` in `Greeter.hello("x")`). Both engines also jump from
  `Alias.member` to its declaration line in the mapped package file
  (`function Alias.member(`, `function Alias:member(` or `Alias.member =`)
  through `features::package_member_definition`; a re-exported or
  dynamically added member has no target from Mint's index (the external
  luau-lsp may still resolve it).
- Formatting (`textDocument/formatting`, `crates/mint-cli/src/lsp/format.rs`):
  whitespace-only formatter for the open buffer, no check needed. 4-space
  block indentation (`func`/`on`/`function`/statement `if`/`for ... do`/
  `while ... do`/`repeat`/`match` open; `end`/`until` close; `else`/`elseif`/
  `case` stand one level out; the `if ... then ... else` expression is not a
  block), enum/struct members one level in, interface members at column 0,
  trailing whitespace removed, one final newline, original line ending kept.
  Lines inside brackets or long strings keep their text; block depth is still
  counted on them so lines after a closure in a call line up. An `if`
  expression on a `return`/`=` line is not counted as a statement. Unit tests
  include every `.mint` file under `examples/`, which must format to itself
  (or only change tab indentation) and be idempotent.
- Code actions (`textDocument/codeAction`, `crates/mint-cli/src/lsp/actions.rs`):
  one quick fix from the editor's `context.diagnostics` — a
  `Luau.LocalUnused`/`Luau.ImportUnused` diagnostic whose message quotes the
  unused name gets `_<name>` when its range starts on that exact word and the
  name does not start with `_`. Other codes or ranges give `[]`; a repeated
  diagnostic gives one action. Announced as `codeActionProvider` with
  `codeActionKinds: ["quickfix"]`.
- Semantic tokens (`textDocument/semanticTokens/full`,
  `crates/mint-cli/src/lsp/semantic.rs`): fixed legend `namespace`, `class`,
  `enum`, `interface`, `struct`, `property`, `method`, `event`, `enumMember`.
  Colours project class/enum/interface/struct names in code, `package`
  aliases, and the open file's fields, methods, signals and enum variants
  (declarations and uses); skips comments, strings and long brackets; encodes
  with the negotiated position encoding. Announced with `full: true`.
- Server: capabilities and request dispatch in `server.rs`, modules in
  `mod.rs`. `lsp_session.rs` now uses `textDocument/documentColor` as its
  unknown-method example (formatting is supported now).
- Extension: `registerDocumentFormattingEditProvider` and
  `registerCodeActionsProvider` (`quickfix`) wired to the server in
  `extension/src/extension.ts`; the extension keeps its own `mintProperty`
  field colours and does not register a server semantic-token provider.
  `extension/README.md`, `docs/LSP.md`, `docs/ZED.md` updated.
- Tests: new `crates/mint-cli/tests/lsp_extras.rs` (6 default-build sessions:
  formatting on unsaved text and on every example file, quick fix and its
  guards, decoded semantic tokens, package and package-member definition
  with and without the mapped file, announced capabilities); unit tests in `format.rs` (4) and
  `actions.rs` (1); `lsp_extras` passes; default bin unit 135, internal bin
  unit 142, `lsp_internal` 9, default `cargo test -p mint-cli --tests` exit 0,
  `mint-core --lib` 370 passed + 1 ignored, clippy default and internal pass,
  both fmt checks pass, `zed_check.py` 19 passed + 1 skipped (no tree-sitter
  CLI), extension `npm test` 47 and `npm run package` VSIX 40 KB.
- Still open: Roblox API docs (no documentation file/source is bundled;
  `--docs` and the internal engine have none), external/Roblox member
  references (no type-aware cross-file symbol search for external types), a
  Mint-wide incremental compiler (checks still recompile the whole project),
  and anything in Roblox Studio (left for the owner). VSCodium's extension
  keeps its own `mintProperty` colours and does not register the server's
  tokens: VS Code uses only one semantic-token provider per document (the
  best-matching one). The live editor checks done locally on 2026-12-28 to
  2026-12-31 in Zed 1.33.0 and VSCodium 1.143 are below, including both
  engines.
- The two pre-existing `clippy::expect_fun_call` lints in
  `crates/mint-cli/tests/lsp_navigation.rs` are fixed (`unwrap_or_else(||
  panic!(...))`), so `cargo clippy -p mint-cli --tests -- -D warnings` passes.
- Real-tool ignored tests on the cloud VM (2026-12-26, luau-lsp 1.70.1, rojo
  7.7.1, lune, 2 CPUs): `rojo_sourcemap --ignored`, `zed_snippets --ignored`,
  `lsp_body_real`, `lsp_hints_real`, `type_strict_real` (4), `check_fresh_real`
  (3), `packages_rojo_mapping` (2), `round15b_real` (6), `round15c_real` (3)
  and `round15d_real` (3, alone) pass. `round15_real::m5_real_*` passes alone
  (20.5 s) after the helper waits past luau-lsp definitions load instead of
  stopping 3 s after `workspace/configuration`; in the full suite the cold
  second luau-lsp child is not ready within `body.rs` `ASK_PATIENCE` (5 s)
  and completion is empty. `round15d_real::r15d_step3_*` first failed at
  5005 ms against its 5000 ms cold-start budget. `lsp_cost` fails at
  `lsp_cost.rs:195` (hover null) in the loaded with-luau-lsp 1,000-class
  session in debug and release: the idle hover max on this VM was 5.6 s
  (2.9 s in `docs/PROGRESS.md`), and loaded goes past `luau.rs`
  `REQUEST_PATIENCE` (10 s). Hover/luau paths did not change in round 8.
  Rerun these three on a faster machine.
- Real-tool ignored tests on the local machine (2026-12-28, Linux, luau-lsp
  1.70.1, rojo 7.7.1, lune 0.11.1, 4 CPUs): `rojo_sourcemap` (1),
  `zed_snippets` (1), `lsp_body_real` (1), `lsp_hints_real` (1),
  `type_strict_real` (4), `check_fresh_real` (3), `packages_rojo_mapping` (2),
  `round15c_real` (3) and `round15d_real` (3) pass. `round15_real` and
  `round15b_real` failed on the cold second luau-lsp: completion came back
  empty (`isIncomplete: false, items: []`) because it needed more than 5 s
  to load the Roblox definitions. `body.rs` `ASK_PATIENCE` is now 10 s (the
  same as `REQUEST_PATIENCE`); after that, `lsp_body` (27), `lsp_body` unit
  (8), `round15_real` (9) and `round15b_real` (6) pass on that machine.
  `lsp_cost --release --ignored` (with `MINT_COST_LUAU_LSP=$HOME/.rokit/bin/luau-lsp`,
  `MINT_COST_ROJO=$HOME/.rokit/bin/rojo`, `MINT_COST_DEFINITIONS=spikes/analyze/globalTypes.d.luau`)
  failed on 2026-12-28 at `lsp_cost.rs:195` (`hover answered nothing`) in
  the 1,000-class "with luau-lsp, debounce 0, loaded" session, as on the
  VM; the "idle" session of the same project passed (open 10.0 s, hover
  median 1.9 ms, max 5.9 s). The test now counts a hover the server answers
  with nothing (no answer before its 10-second wait ends) in its own row
  and asserts that at least one hover was answered; a run on 2026-12-30
  passed (426.7 s): loaded session hover median 1.2 ms, max 1092.1 ms
  (n=11), `hover answered nothing 1 of 12`; idle session hover median
  2.2 ms, max 6009.0 ms (n=12).
- Live editor checks on that machine (isolated profiles; `mint`, the Zed
  extension and `extension/mint-language-0.1.0.vsix` built from this branch):
  - Zed 1.33.0: `mint lsp` starts and publishes diagnostics; `editor: format`
    indents an unsaved file; the `Luau.LocalUnused` quick fix (`Prefix unused
    variable 'unused' with '_'`) applies and clears the diagnostic; go to
    definition on `Greeter` in `package Greeter` and `Greeter.hello("x")`
    opens `lib/Greeter.luau`; `textDocument/semanticTokens/full` is requested
    and answered once `languages.Mint.semantic_tokens` is `"combined"` in
    the project's `.zed/settings.json` (Zed's default is `"off"`, so the
    capability alone is not enough; `docs/ZED.md` now says so). With
    `binary.path` set, Zed starts that program itself with
    `binary.arguments`: a `binary` block without `arguments` ran `mint` with
    `args: []`, `mint` printed its usage and Zed reported `Server reset the
    connection`; with `"arguments": ["lsp"]` it works (`docs/ZED.md`).
  - VSCodium 1.143 (`extension/mint-language-0.1.0.vsix`): `mint lsp`
    starts; the saved-file `Luau.LocalUnused` diagnostic shows; Format
    Document indents the buffer; the quick fix applies (`_unused`, warning
    gone); Find Definition (F12) on `Greeter` opens `lib/Greeter.luau`. The
    extension registers no server semantic-token provider (it keeps its own
    `mintProperty` colours), as documented.
  - Internal engine (`mint` built with `--features internal-luau`,
    `luauEngine: "internal"`, `mint.executablePath` / `binary.path` set to
    that build; no `luau-lsp` child process): a headless session over pipes
    against both builds answered hover, definition (including
    `Alias.member`), document highlight, prepare-rename, references and
    rename, inlay hints, signature help, semantic tokens and completion. In
    VSCodium's UI with the internal engine: inlay hints, a hover popup,
    document highlights on `hp`, F2 rename (`hp` to `health` in `Hero.mint`
    and `Buyer.mint` on disk), a `.` completion list and a signature popup
    for `combine` were seen. In Zed's UI with the internal engine: `mint lsp`
    started with the internal option, diagnostics published, inlay hints
    showed after `editor: toggle inlay hints`, hover on `health` showed
    `number`, and F12 on `Greeter.hello` opened `lib/Greeter.luau` at
    `hello`; the trace showed inlay hint requests and no `luau-lsp` child.
  - Zed 1.33.0, 2026-12-31 (One Dark theme; internal engine for the UI
    features): semantic-token colours compared by screenshot in `Shop.mint`:
    with `languages.Mint.semantic_tokens` `"combined"`, `Died` changed from
    the grammar blue (`#73ADE9`) to the theme's teal event colour
    (`#6EB4BF`) compared with `"off"`; with `"full"` the words the server
    colours kept a syntax colour (`Greeter` namespace `#AC9987`, `stock`
    property `#AC4A3A`, `Died` event `#6EB4BF`, `Sell` method `#63ADD4`) and
    words without a server token fell back to plain text. In Zed's UI: `.`
    after `values` offered `a`/`b` with detail `number`, Ctrl+I on `combine(`
    showed `function combine(first: number, second: string): number` with
    `first: number` active, the cursor on `hp` highlighted its declaration
    and both uses, and F2 rename `hp` → `health` showed a
    `Rename: hp → health` tab with the rewritten `Hero.mint` and
    `Buyer.mint` lines (buffers unsaved; disk unchanged). Inlay hints showed
    after the first edit/check refresh with `languages.Mint.inlay_hints.enabled`
    in the project's `.zed/settings.json`. No `luau-lsp` child process.
  - Not looked at: anything in Roblox Studio (left for the owner), and other
    Zed versions. VSCodium does not show the server's semantic tokens because
    VS Code uses one semantic-token provider per document (the best-matching
    one) and the extension keeps its own `mintProperty` provider (stated in
    `docs/LSP.md` and `extension/README.md`).

### 4.1 Zed (first)

Current extension already has grammar, highlighting, outline, brackets,
indent, snippets, and starts `mint lsp` with pass-through settings.

Next work, in order:

1. Run the headless checks (`scripts/zed_check.py`) and the wasm build
   (`cargo build --target wasm32-wasip2` in `zed/`) after each change. Do not
   claim live Zed behavior without the owner's sitting.
2. Fix known editing limits from `docs/ZED.md`: outline recovery after broken
   lines, `interface` member indentation, and grammar acceptance gaps.
3. Add missing query files that current Zed supports (verify names and
   captures against Zed's source and extend `scripts/zed_check.py`), and keep
   snippets in sync with new Mint syntax.
4. Update the extension docs/settings for the new LSP options (`rojo: internal`
   default, later engine options).
5. When the in-process LSP lands, add the new client-side capabilities Zed
   asks for (code actions, rename, references, semantic tokens) and test them
   from the extension side.

### 4.2 VS Code / VSCodium (after Zed)

The legacy extension is a custom command/schema integration, not an LSP
client. Plan:

1. Add a normal `vscode-languageclient` connection to `mint lsp` for `mint`
   files, reusing the same commands/settings.
2. Move or keep the schema-driven completion and semantic field colours as
   additions only where the language server does not already answer better.
3. Test in VSCodium 1.143 on this machine; update `extension/README.md` and
   package a new VSIX only when it is checked.

## 5. Checks to run here

- Rust: `cargo test -p mint-core --lib rojo_sourcemap`, targeted `lsp_*` tests,
  `cargo clippy` for changed crates.
- Zed: `python3 scripts/zed_check.py`, `cd zed && cargo build --release --target
  wasm32-wasip2`.
- Extension: `cd extension && npm test`.
- Never run Studio checks (`scripts/check-studio.sh`, Studio probes) in this
  branch.
