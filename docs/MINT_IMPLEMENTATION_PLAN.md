# MINT: Implementation Plan (for the repo agent)

Read this whole file before starting. It is the source of truth. If anything in older notes (`MINT_CONCEPT.md`, earlier prompts) disagrees with this file, this file wins. In particular **`soa` has been removed from the project entirely.**

---

## 0. Operating rules (read first)

### 0.1 Your situation
- You run long autonomous sessions that may stop at any time (usage limit, timeout). Work so that **every stop leaves the repo in a good, resumable state.**
- On the first action of EVERY session: read `docs/PROGRESS.md`, `docs/DECISIONS.md`, run `cargo test` (if the workspace exists), then continue at the **first unchecked item** in the milestone list (section 14).
- Commit after every meaningful step (at least every ~15 minutes of work) and push if a remote exists. Never leave the tree broken at a commit; if a step is half-done, put it behind a failing-test-free state (feature flag or `#[ignore]` with a TODO in PROGRESS.md).
- Keep milestones small. Update `docs/PROGRESS.md` at the START of each milestone (plan) and END (results + exact next step).

### 0.1b Do not end your turn early
A checkpoint is NOT a stopping point. Passing tests, pushing a commit, or finishing a sub-task is a reason to **start the next task immediately**, not to write a summary. Write progress into `docs/PROGRESS.md` and commit, then keep working in the same turn. Only send a final reply when (a) every milestone through M12 is checked, or (b) the system stops you at a tool-call limit. Never end a turn to "report" or to ask whether to continue. Per turn, aim to finish several sub-tasks (a whole milestone or more); work for as long as you are allowed. Use fewer, larger tool calls (write whole files, batch edits, run the full check only at milestone boundaries).

### 0.2 Git
- The feasibility run found **no git repository** in its workspace. At the start: run `git rev-parse --show-toplevel` and `git remote -v`. If you are in the project repo, proceed. If there is no repo, run `git init` in the working directory, keep committing locally, and write at the top of `docs/PROGRESS.md`: `WARNING: no remote configured; push impossible`. Never invent a remote URL.

### 0.2b Inputs that may be missing from the repo
This plan references artifacts from the feasibility run: `spikes/fullmoon/` (Rust resolver prototype), `spikes/analyze/globalTypes.d.luau`, `spikes/roblox/API-Dump.json`, `docs/feasibility-report.md`, `docs/roblox-runservice-events.md`. Check which exist. For anything missing, regenerate instead of stopping:
- `globalTypes.d.luau`: download `https://raw.githubusercontent.com/JohnnyMorganz/luau-lsp/1.70.1/scripts/globalTypes.d.luau`
- API dump: `https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/roblox/API-Dump.json` (record the commit you used)
- resolver prototype: rewrite it in M2 from the specification in sections 5.3 and 5.6 (the 18 cases are listed in 5.3); events table: regenerate `data/events.json` from the dump
Log what you regenerated in `docs/DECISIONS.md`.

### 0.3 Never block on the owner
- Things only the owner can verify (Roblox Studio behavior, in-game performance, anything needing a human) go into `docs/STUDIO_TODO.md` as exact, paste-ready steps. **Do not stop and wait.** Make the safest default choice (stated in this plan), implement behind a config switch if the default is uncertain, log the choice in `docs/DECISIONS.md`, and continue with the next task. The owner will test everything in Studio once, then send corrections.
- If a requirement is ambiguous, pick the option consistent with the principles in section 2, log it in DECISIONS.md (one entry: question, choice, reason, how to flip), and move on.
- Third-party code is supplied by the owner (see 1.4). Never write your own substitute for it except test fakes.

### 0.4 Environment (measured; plan around it)
- Debian 13 x86_64, 2 CPUs, 1.9 GiB RAM, 21 GiB disk, Node 20.20.2 (so `@vscode/test-electron` cannot run; VS Code itself cannot run), Python 3.13.
- Use `cargo build -j2`. Avoid heavy parallel test runs. Rust is not preinstalled: install with rustup into `/tmp` as in the feasibility run (`scripts/setup-tools.sh` must automate this; see M0). Tool binaries (`luau-lsp 1.70.1`, `lune 0.11.1`, `rojo 7.7.1`) come from GitHub releases into `tools/` (gitignored; `chmod +x` after any reset).
- Pinned: `rustc/cargo 1.99.1`, `full_moon = "=3.0.0"` (feature `luau`), TypeScript 7.0.2, `@vscode/vsce 4.1.0`.
- Rebuild `target/` after resets; do not commit it.

### 0.5 Definition of "done" for this run
Milestones M0 to M12 (section 14) all checked, all tests green, examples build and analyze clean, docs written, `docs/STUDIO_TODO.md` complete. Items in the Backlog (section 16) are NOT part of this run.

---

## 1. Project summary

**Mint** is a superset of Luau for Roblox. `.mint` files are compiled by a Rust CLI into `.luau` files in `out/`; Rojo syncs `out/` into Studio. Plain `.luau` files in `src/` are copied through unchanged. Mint adds Godot-style classes: **every `.mint` file is one class**, fields are `var`, methods are `func`, and inside methods fields/methods are used **without `self.`**. The goals, in priority order:

1. **DX and debuggability**: Roblox errors must point at the right line of the `.mint` file; generated code must be readable.
2. **Less boilerplate** (OOP plumbing, require, cleanup, events, lifecycle, type definitions).
3. **Performance** of generated code (decided by the benchmark table in section 3, re-verified in Studio by the owner).

### 1.1 Non-goals (do not build)
No type checker of our own (the Luau analyzer checks the output), no lambda syntax, no `const`, no `??` / `?.`, no getters/setters, no destructuring, no Promise, no `soa`/data-oriented storage, no plugin that changes syntax, no replication plugin in this run (only reserve its annotation names), no `Component`/`System`/`Entity` base classes, no `use`/`has`/`interface` composition (all Backlog).

### 1.2 Terminology
`class file` = a `.mint` file. `side` = `server` | `client` | `shared`. `schema` = JSON description of a class (section 6.5). `edit list` = the list of text edits the compiler applies to the source (section 6.1).

### 1.3 Repo layout to create
```
Cargo.toml                    (workspace; members: crates/*)
crates/mint-core/             (lib: lexer, parser, resolver, codegen, project, diagnostics, config)
crates/mint-cli/              (bin `mint`)
runtime/                      (Luau runtime shipped into out/, see section 9)
runtime/vendor/               (OWNER-SUPPLIED: Trove.luau, SignalPlus.luau + licenses; section 1.4)
tests/golden/<case>/          (in.mint [+ other files], expected.luau, case.toml)
tests/runtime/                (Lune tests, mocks)
examples/                     (demo projects)
extension/                    (VS Code extension, TypeScript)
data/                         (events.json, sides.json, reserved-globals.json; section 6.7)
scripts/                      (setup-tools.sh, bless.sh, check-all.sh)
docs/                         (PROGRESS.md, DECISIONS.md, STUDIO_TODO.md, LANGUAGE.md, ARCHITECTURE.md, report/)
spikes/                       (KEEP the feasibility spikes; reuse spikes/fullmoon code, do not delete)
```
Move `docs/feasibility-report.md` and `docs/roblox-runservice-events.md` into `docs/report/` only if nothing links to them; otherwise leave them.

### 1.4 Owner-supplied third-party code
The owner will place these files in the repo (expected paths):
- `runtime/vendor/Trove.luau` (sleitnick Trove, MIT) and its license text file `runtime/vendor/LICENSE-Trove.txt`
- `runtime/vendor/SignalPlus.luau` (AlexanderLindholt SignalPlus, MIT) and `runtime/vendor/LICENSE-SignalPlus.txt`

The owner may instead provide them in Wally's layout (a folder with `init.luau`/`init.lua` plus sibling modules, e.g. `runtime/vendor/Trove/init.luau`). Accept either layout: look for `runtime/vendor/<Name>.luau` first, then `runtime/vendor/<Name>/init.(luau|lua)`. Ignore Wally link shims (files whose only content is a `require(script.Parent._Index...)`) and `_Index` folders; if you find only shims, report it in DECISIONS.md and use test fakes. Mind the Roblox require semantics of a folder with `init`: it becomes a ModuleScript with children, which Rojo handles; copy the entire folder as-is.

Rules: never modify these files except the owner-approved rename described in 9.2; never delete license headers; record their source commit in the header comment if the owner provided it. If a vendor file is **missing**, write a minimal test fake at `tests/fakes/Trove.luau` / `tests/fakes/SignalPlus.luau` (first line: `-- TEST FAKE, NOT FOR SHIPPING`), make runtime tests run against the fake via a Lune require override, and make `mint build` fail with a clear error (`MINT9001 missing vendor file runtime/vendor/Trove.luau`) when a project needs the runtime and the real file is absent (the error can be downgraded by `allowFakeVendor = true` in config, only used in tests). All runtime code talks to these libraries only through two thin adapters (`runtime/Maid.luau`, `runtime/Signal.luau`) so a different API shape only changes the adapter. When the real vendor files appear, read them and adapt the adapters and tests.

---

## 2. Design principles (the tie-breakers)

1. **Readable output beats clever output**, unless a benchmark in section 3 shows a significant win.
2. **Line-preserving by construction.** Every line of user-written code in the output has the same line number as in the source. Generated code goes (a) onto lines the source "consumed" (declaration lines), (b) prepended to the first non-hot-comment line, or (c) appended after the last source line (epilogue). Never insert or delete a newline inside user code.
3. **No cost if unused.** A feature the class does not use must add no code, memory, or per-frame work to that class.
4. **Fail loudly at compile time** with an actionable message instead of guessing (type unknown, name collision, shadowing, cycles).
5. **The Luau analyzer is the type checker.** Mint never reports type errors. It only infers (level 1) the types needed to emit exported type definitions.
6. **Superset:** plain Luau anywhere in a class file body that is not a Mint construct passes through byte-for-byte except for the name-resolution edits.

---

## 3. Feasibility findings and the decisions they force

From `docs/feasibility-report.md` (all measured; Studio-only claims are NOT verified).

| Finding | Decision |
|---|---|
| `full-moon 3.0.0` (`luau` feature) parses 17/18 syntax probes, 119/127 corpus files (conformance 50/58, RbxUtil 69/69), exact spans, trivia preserved, body-only parsing with correct line mapping works, resolver prototype passes 18 cases | Use `full_moon = "=3.0.0"` for function bodies. Add a **syntax-compatibility gate** (3.1). Reuse `spikes/fullmoon` code. |
| tree-sitter-luau 1.2.0: 13/18, 109/127 | Not used. |
| `goto` unsupported by the parser | Documented limitation. |
| Analyzer: private field hidden by exported type works in `--!strict` (both solvers), NOT in `--!nonstrict` | Generated modules are analyzed in strict mode (3.2). |
| `read` property modifier works only in strict + `LuauSolverV2=true`; old solver says "read keyword is illegal here" | Config `useReadModifier = false` by default. Never emit `read` unless enabled (3.3). |
| `Player.is(x): boolean` does NOT narrow; `cast(x): Player?` + nil check does | Provide both; implement the narrowing rewrite (7.6). |
| Analyzer on 50 files: ~1.0 s | Running `luau-lsp analyze` on every save is realistic. |
| Only `--formatter gnu` is machine-friendly (no json) | Parse GNU format (`file:line:col-col: message`). |
| Benchmarks (Lune, ns/op, JIT on): literal+setmetatable 161 vs empty+assign 198; flattened inheritance 28 vs `__index` chain 61; private local function 4.6 vs method 28.5; method copied onto instance 19 vs `__index` 27; memory equal (18.3 MiB/100k objects); interpreter mode shows field-caching in a local is 2.4x faster than 8 repeated `self.x` reads, JIT mode no difference | Constructors emit a table literal; single inheritance is **flattened** at class definition; **private funcs compile to local functions**; do NOT copy methods onto instances; do NOT auto-cache fields (Backlog). All numbers must be re-measured in Studio (STUDIO_TODO). |
| RunService has 10 events; all `ThreadSafety: Unsafe`; side facts only partly documented | Data-driven `data/events.json` (6.7); `Misprediction`/`Rollback` are gated (not exposed) until Studio confirms. |
| Roblox Rojo: `.json` files become ModuleScripts | **Never emit source maps as `.json` inside `out/`.** Put them in `.mint/maps/*.mintmap` (outside `out/`). |
| Rojo builds from the mapped layout in ~13 ms | Fine. |
| Node 20 only | Extension logic lives in pure TS modules unit-tested with plain Node; VS Code API usage is a thin shell. |

### 3.1 Syntax-compatibility gate
When `full-moon` fails to parse a function body, emit `MINT0301` pointing at the `.mint` line/column with the parser message plus: "Mint's parser (full-moon 3.0.0) does not support this syntax. Move this code into a plain `.luau` module and call it." Never silently pass unparsed bodies through. In M2, take the 8 corpus failures and classify each using `luau-lsp analyze` as the oracle (accepted by analyzer but rejected by full-moon = real gap). Write the list to `docs/parser-gaps.md` and add each real gap as a regression test marked `known_gap`.

### 3.2 Strict mode
- Mint-generated and passthrough files are analyzed in strict. `mint init` writes `out/.luaurc` containing `{"languageMode":"strict"}` and the template `.mint` files start with a `--!strict` hot comment on line 1. The compiler passes hot comments through untouched and **prepends the prologue after them** (rule 2.2b).
- Verify with `rojo build` that `.luaurc` in `out/` does not break the build or appear as an Instance. If it does, drop the file and rely on the hot comment.

### 3.3 `read` modifier
Reactive fields and other "read-only from outside" members are exposed in the exported type as plain properties by default. With `useReadModifier = true` emit `read name: T`. Add to STUDIO_TODO: "does Studio accept/enforce `read`".

---

## 4. Fixed decisions (do not re-open)

| Topic | Decision |
|---|---|
| File = class | `extends` optional, default `Object`. Class name = file name unless `className`/`name` given. |
| Inheritance | One user-class level: `Object <- Parent <- Child`. `Child extends Parent` where `Parent` itself extends a user class is `MINT0201`. |
| `className` (alias `name`) | Optional. Absent: class is reachable only via its file. Present: project-wide unique name, auto-import by name, listed in registry. Duplicate in the same side set = error. Same name on `server` vs `client` allowed; never equal to a `shared` name. Must not collide with Luau/Roblox globals (`data/reserved-globals.json`). |
| Header | One statement per line (see grammar 5.2). |
| Fields | `var`. `local` at top level = file-level (shared by all instances) Luau variable. |
| No `self.` | Fields, methods, statics resolve by name. Parameters/locals that shadow a field/method name are compile errors. Explicit `self` is allowed (needed for passing the instance on). |
| Method kinds | `func` public, `private func` (local function, no override), `static func`, `override func`. |
| Inference | Level 1 only (5.5). Unknown = `MINT0401` asking for an explicit type. |
| `@ready var` | `var` only. Initialized at start of `_ready` phase. Type is non-nil in the exported type. Touching it in `_init` (directly) is `MINT0501`. `@ready local` is `MINT0502`. |
| Hooks | `_init`, `_ready`, `_destroy`. Other names starting with `__` are reserved. |
| Events | `signal`, `on`, `reactive var`. Pure-Luau signal (SignalPlus), no BindableEvent. |
| RunService events | Each event is its own event (no aliases): Heartbeat, Stepped, RenderStepped, PreRender, PreAnimation, PreSimulation, PostSimulation. |
| Startup phases | `PreStartup`, `Startup`, `PostStartup`: project-level; `on <Phase>` inside a class compiles to a **static** handler. |
| Ordering | `before A, B` / `after A` (class names) plus optional `priority N`; compiler topologically sorts per event per side; cycles = error. |
| Tags | Class-level `tags A, B` (static table, zero per-object cost). Per-object runtime tags only if `dynamic tags` is declared. Query-by-tag registry only for `tracked tags A`. Tag names are collected from usage; `tagsStrict = true` in config makes undeclared tags an error (declared in `mint.config` `tags = ...`). |
| Class cycles | A cycle in the import graph between class files is `MINT0601` listing the cycle. (Luau cannot require cyclically.) |
| Sides | `@server` / `@client` annotation in the file, else shared with content check. `src/` layout is free; `out/` is split per side. |
| `maid` | A protected built-in field on `Object` (Trove under the name `maid`). Created per class **only if the class body uses `maid` or contains an `on`/`reactive`/`signal`-driven connection needing cleanup**; inherited if a parent has it. |
| Config | `mint.config`, `key = value`, `--` comments, lists comma-separated, quotes only if a value has spaces. |
| Debug vs release | `mode = debug | release` (section 11). |
| `Misprediction`, `Rollback`, `RobloxGuiFocusedChanged` | Not exposed. |
| Trove rename | Field/API name is `maid`; file stays `Trove.luau`; method names (`Add`, `Connect`, `Clean`, ...) unchanged. |

---

## 5. Language specification

### 5.1 File kinds
Determined by the first header keyword after leading comments:
- class file: default (header may be empty, or start with `extends` etc.)
- `enum` file: first non-comment token is `enum`
- `struct` file: first non-comment token is `struct`

### 5.2 Grammar (informal)
```
classFile   := trivia* header* member*
header      := 'extends' Name
             | ('className' | 'name') Name
             | 'tags' NameList
             | 'dynamic' 'tags'
             | 'tracked' 'tags' NameList
             | 'pooled' [Number]                      -- M9
             | ('@server' | '@client')
             | 'service' NameList
member      := field | func | signal | on | luauTopLevel
field       := annotation* ['private'] ['static'] ['reactive'] 'var' Name [':' Type] [(':=' | '=') Expr]
func        := annotation* ['private' | 'static' | 'override']* 'func' Name '(' params ')' [':' Type] Block 'end'
params      := (Name [':' Type] ['=' Expr]) (',' ...)*
signal      := 'signal' Name '(' typedParams ')'
on          := 'on' Target '(' params ')' orderClause* Block 'end'
Target      := EventName | Name | Path           -- own signal | RunService event/phase | expr.Event
orderClause := 'before' NameList | 'after' NameList | 'priority' Number
luauTopLevel:= 'local' ... | 'local function' ... | 'type' ... | 'export type' ... | comments
```
Rules:
- Header keywords are recognized only **before the first member** and only as the first token of a line followed by a bare identifier (or list). `name = 5` is not a header.
- Declaration keywords (`var func private static override signal on reactive service enum struct tags`) are contextual: recognized only at the start of a top-level line. Inside function bodies they are ordinary identifiers, except the body constructs in 5.6.
- Modifier order is fixed: annotations, `private`, `static`, `reactive`, then `var`/`func`. Anything else is `MINT0101` with the correct order in the message.
- `:=` means "infer type from the initializer"; `=` assigns with an explicit or absent type annotation.
- Top-level statements other than `local`, `local function`, `type`, `export type`, `require`-assignments and comments are `MINT0102` ("code outside func").
- `local function` at top level is plain Luau: it must **not** reference fields/methods (`MINT0310`, message suggests `private func`).

### 5.3 Scope and name resolution (inside `func`, `on` bodies)
Resolution order for an identifier reference in a body, innermost first: local/parameter/for-variable, then (if not found) instance field, own method, static field/method, parent field/method (public only), file-level `local`, known global/service, auto-imported class, else `MINT0320 unknown name`.
- A local/parameter/for-variable with the same name as a field, method or static of the class (or visible parent members) is `MINT0311` with line/col of the declaration. Does not apply to names starting with `_`? **It applies to all names** (no exceptions).
- Bare field read/write: `x` -> `self.x`. Compound assignment `x += 1` -> `self.x += 1`.
- Bare call of an instance method `Move(dt)` -> `self:Move(dt)`; of a private func `Calc(a)` -> `Calc(self, a)`; of a static `Helper()` -> `ClassName.Helper()`.
- Non-call use of a method name (as a value) is `MINT0312` (message: wrap it in an explicit closure).
- Static vars: `count` -> `ClassName.count`. Inside static funcs and static handlers, referencing instance members is `MINT0313`.
- `super.Method(args)` -> `Parent.Method(self, args)`; `super._init(args)` likewise. `super:Method()` (colon) is `MINT0314`. No parent user class: `super` resolves to `Object`.
- Table constructor keys (`{ x = 1 }`), member names after `.` or `:`, and type annotations (except inside `typeof(...)` expressions' value part, see prototype behavior) are **not** references. Interpolation `{x}` inside backtick strings IS a reference. Behavior must match the 18 spike tests.

### 5.4 Class-file semantics
- `Class.new(args)` is generated; its parameters are those of `_init` (own, else inherited). A class cannot define a member called `new`.
- Object construction (per class, section 7.1): table literal containing every field including inherited ones with defaults, then `setmetatable`, then `_init`.
- A non-optional field declared without default is `nil` until `_init` assigns it. Emit compile **warning** `MINT0410` if `_init` does not assign it (simple syntactic check). The constructor builds the table via `:: any` casts so strict analysis passes.
- Default expressions: simple constants (number/string/boolean/nil, `Vector3.zero`, `Vector2.zero`, `CFrame.identity`, `Color3.new(...)`/`Vector3.new(...)` with literal args) are inlined into the constructor. **Any other default expression is emitted on its own `var` line as a `local function __def_<name>() return <expr> end`** (keeps line numbers for runtime errors) and called in the constructor.
- `@ready var` initializer runs at the start of the ready phase (7.8).

### 5.5 Type inference level 1 (`:=` and defaults)
Only from syntax: literals (number, string, boolean), `Vector3.new/zero/one`, `Vector2.new/zero`, `CFrame.new/identity`, `Color3.new/fromRGB`, `UDim2.new`, `Instance.new("X")` (known class table from `data/events.json` neighbor file `data/instance-classes.json`, generated from the API dump), `ClassName.new(...)` of a Mint class, `{}` only with explicit type. Everything else: `MINT0401 cannot infer type, write 'var x: T = ...'`.

### 5.6 Body-level Mint syntax (handled before full-moon sees the body)
These are not valid Luau, so a **token-level prepass** (using full-moon's tokenizer) rewrites them to valid Luau, preserving line counts, recording the edits:
- `A is Name` where `A` is an identifier or dotted path (`a.b.c`); otherwise write `(expr) is Name`. Rewrite to `Name.is(A)`. If the operand spans lines: `MINT0330`.
- `match <expr> ... end` (7.12). The prepass tracks nesting with a block-opener counter (`function if for while do repeat match` vs `end until`).
Everything else (`super`, bare names, default params, `reactive` writes) is handled by the AST resolver.

### 5.7 Annotations
Built-in: `@server`, `@client`, `@ready`. Reserved for plugins: `@remote`, `@replicated`, `@component`. An unknown annotation is `MINT0120`; a reserved plugin annotation with the plugin disabled is `MINT0121 plugin 'X' is not enabled in mint.config`.

### 5.8 Keyword safety
Mint keywords are active only in `.mint` files and only in the contextual positions above; they remain legal as identifiers in member positions (`obj.match`, `s:match(p)`, `local on = 1` in a body). The tokenizer, the extension grammar and the formatter must read the same table: generate it from one file `data/keywords.json`.

---

## 6. Compiler architecture

### 6.1 Edit-list pipeline (the central idea)
The compiler never pretty-prints an AST. For each class file it:
1. Tokenizes and parses the Mint skeleton (header, members, signals, ons, enum/struct) with a hand-written parser.
2. For each function/handler body: runs the prepass (5.6), wraps the body for full-moon (`local function __mint_body(...) <body> end`, padded so line numbers match), parses, runs the resolver, and produces **text edits** (insert `self.`, replace a token range, etc.) over the original source with byte offsets.
3. Produces skeleton edits (declaration lines turned into Luau function headers, consumed lines blanked, etc.).
4. Applies all edits to the source text -> output text, then appends the epilogue.
5. Emits a source map from the edit list (6.4).
Invariants checked by tests on every golden case: output line count >= source line count; lines `1..N` of the output correspond one-to-one with source lines; no edit contains `\n` unless it replaces a span that itself contained the same number of `\n`.

### 6.2 Crates and modules (`mint-core`)
`config`, `lexer` (Mint skeleton tokens + reuse full-moon tokens in bodies), `parser` (skeleton), `body` (prepass, wrap, resolver), `project` (index, import graph, sides, out layout, Rojo mapping), `codegen` (prologue/epilogue/types/constructor), `schedule`, `diagnostics` (codes, rendering, JSON), `sourcemap`, `analyze` (luau-lsp runner + GNU output mapper), `plugins` (M10), `schema`.
Diagnostics: use `miette` or `ariadne` (pick one, log in DECISIONS). Every diagnostic has a stable code `MINTnnnn`, a primary span, and a "how to fix" line. Keep a table in `docs/ERRORS.md` (generated from code).

### 6.3 Generated output invariants
1. Strict-clean under `luau-lsp analyze` with `--flag:LuauSolverV2=true` AND `=false` (when `useReadModifier=false`). Every golden output is analyzed in both modes; `expect_errors` cases excepted.
2. Function names are stable and readable in tracebacks: `function Player.Move(...)`, private `Calc`, handlers `Player.__on_Heartbeat`, defaults `__def_hp`, never anonymous for user code.
3. Generated code is grouped and commented: `-- [mint] generated`.
4. Output for the exported type hides private members; the internal type (for `self`) shows everything including parent public members and `maid`.
5. `return` the class table typed as the public class type.
6. No `getfenv`, no global writes, no `_G`.
7. Debug mode adds `-- [mint:debug]` regions only in the epilogue.

### 6.4 Source map
File `.mint/maps/<relative path>.mintmap` (JSON, outside `out/`):
```
{ "source": "src/combat/Enemy.mint", "version": 1,
  "lineCount": N,                       // source lines; output lines > N are generated
  "edits": [[line, outCol, delta], ...],// column shifts per line, ascending
  "generated": [{"start": 120, "end": 168, "ref": "Enemy.new", "mapTo": 12}] // epilogue ranges -> source line to blame
}
```
Used by: `mint check` (map analyzer errors back), the extension (map Roblox stack traces `ServerScriptService.combat.Enemy:34` back to `.mint`), and debugging tools. Provide `mint map <outPath>:<line>[:<col>]` CLI that prints the source location.

### 6.5 Schema (JSON) per class
Emitted by `mint schema <file>` and kept in the project index: `{ name, file, side, parent, className, tags, dynamicTags, trackedTags, fields[{name,type,private,static,reactive,ready,annotations,line}], methods[{name,kind,params,returns,line}], signals[{name,params,line}], ons[{target,params,order,line}], usesMaid }`. Single source for the extension and plugins. Version it (`"schemaVersion": 1`).

### 6.6 Project index and incremental build
Index all `.mint` files first (skeleton parse only): class names, sides, parents, signals, statics, import graph. Then compile files. `mint build` is incremental (hash of source + hash of dependency schemas); `mint build --watch` uses a file watcher crate (`notify`). Maintain `.mint/manifest.json` (outputs written) to delete stale outputs; never delete files not in the manifest. `out/` is compiler-owned.

### 6.7 Data files (`data/`)
- `events.json`: for each event: `name`, `kind` (`runservice`|`phase`), `sides` (list), `params` (name/type), `signature_note`. Seed from `docs/roblox-runservice-events.md` and `spikes/roblox/API-Dump.json`. Exposed events: Heartbeat, Stepped, RenderStepped, PreRender, PreAnimation, PreSimulation, PostSimulation (RenderStepped, PreRender client-only; others both, **marked `unverified` until Studio**). Phases: PreStartup, Startup, PostStartup.
- `sides.json`: service -> side. Initial: server-only `ServerStorage`, `ServerScriptService`, `DataStoreService`, `MemoryStoreService`, `MessagingService`; client-only `UserInputService`, `ContextActionService`, `GuiService`, `StarterGui`; everything else shared. Mark as "initial, revisit".
- `services.json`: list of Roblox services for auto-injection (from the API dump: classes tagged `Service`).
- `reserved-globals.json`: Luau stdlib globals + Roblox global datatypes/classes (from `spikes/analyze/globalTypes.d.luau`).
- `keywords.json`: 5.8.
Write a small Python/Rust script `scripts/gen-data.*` that regenerates the API-derived files from `spikes/roblox/API-Dump.json`; commit both script and outputs.

---

## 7. Feature specifications

Each feature: syntax, output rule, errors, tests. Example outputs are **illustrative shapes**: the invariants in 6.3 are binding, exact text is yours to choose and must be validated with the analyzer.

### 7.1 Class basics: illustrative example

Source `src/Player.mint` (line numbers shown):
```
1  --!strict
2  extends Object
3  className Player
4  @server
5
6  service Players
7  local MAX_HP = 100
8
9  var hp := 100
10 private var combo := 0
11 signal Died(reason: string)
12
13 func _init(startHp: number)
14     hp = startHp
15 end
16
17 func Damage(amount: number)
18     hp -= amount
19     Bump()
20     if hp <= 0 then Died:Fire("hp") end
21 end
22
23 private func Bump()
24     combo += 1
25 end
```
Illustrative output (same line numbers 1..25, then epilogue):
```lua
1  --!strict
2  local Mint = require(...); local Maid ... ; local Player = Mint.class("Player", nil); local Bump  -- prologue
3  
4  
5
6  local Players = game:GetService("Players")
7  local MAX_HP = 100
8
9
10
11
12
13 function Player._init(self: PlayerInternal, startHp: number)
14     self.hp = startHp
15 end
16
17 function Player.Damage(self: PlayerInternal, amount: number)
18     self.hp -= amount
19     Bump(self)
20     if self.hp <= 0 then self.Died:Fire("hp") end
21 end
22
23 function Bump(self: PlayerInternal)
24     self.combo += 1
25 end
26 -- [mint] generated ----------------------------------------------
27 export type Player = { hp: number, Died: Signal<string>, Damage: (self: Player, amount: number) -> () }
28 type PlayerInternal = Player & { combo: number }
29 function Player.new(startHp: number): Player
30     local self = setmetatable({ hp = 100, combo = 0, Died = Signal.new() } :: any, Player) :: PlayerInternal
31     self:_init(startHp)
32     return self
33 end
34 ...  -- is/cast, Destroy hook, scheduler registration if any
35 return Player :: PlayerClass
```
Required behaviors: private `Bump` is a forward-declared local function (forward declaration `local Bump` in the prologue; definition uses `function Bump(...)`, which assigns the local). Public methods are plain functions on the class table. `Player.Damage` appears in tracebacks. The exported `Player` type has no `combo`.

### 7.2 Inheritance
- `extends Parent` (Parent = a class reachable by className or relative path string `extends "Parent"`; prefer className).
- Flattened at definition: `Mint.class("Child", Parent)` copies the parent's **method table** (`Parent.__methods`, public and statics-functions) into the child before the child's own definitions (so overrides win), sets `Child.__parent = Parent`, copies tag sets.
- Constructor: `Child.new` obtains parent fields via `Parent.__fields()` (a generated function in the parent module returning a table literal with the parent's field defaults evaluated in the parent's scope), then assigns child fields, then `setmetatable`, then `_init`. (Benchmark says literal is faster, but correctness across module scopes wins; document this.)
- `override func X` required when X exists in the parent (else `MINT0210 missing 'override'`); `override` without a parent member is `MINT0211` with a did-you-mean (edit distance <= 2).
- Private members of the parent are not visible in the child (`MINT0212` if used).
- Depth rule `MINT0201`.

### 7.3 Static members
`static var count := 0` -> stored on the class table (`Player.count`); `static func Create(...)` -> `function Player.Create(...)` (no self). Statics are not copied to children (static vars) but static functions are inherited through the method table. Referencing in bodies: 5.3.

### 7.4 Default parameters
`func Spawn(pos: Vector3, speed: number = 10)` -> parameter `speed: number?` in the signature and, **on the same line as the function header**, `if speed == nil then speed = 10 end` (never `or`, `false` must work). The exported type shows `speed: number?`. Default expression may reference constants/fields only if it is a simple expression; evaluating it twice is not allowed (compile it inline once).

### 7.5 `is` and `cast`
Every class gets `Class.is(obj): boolean` (checks `type(obj)=="table"`, metatable == Class or `mt.__parent == Class`; for `Object` checks the `__mint` marker) and `Class.cast(obj): Class?`.

### 7.6 Narrowing rewrite (stretch inside M3; skip if blocked)
`if x is Enemy then` where `x` is a simple identifier (local/param) -> `if Enemy.is(x) then local x = x :: Enemy` on the same line after `then`. Applies also to `elseif`. Record shadowing in the source map. If assignments to `x` inside the branch are detected, skip the rewrite and warn `MINT0331`.

### 7.7 Auto-import and registry
- Any identifier that resolves to a project class (by className, or by file name for classes without className used by relative `extends`/import statements) is auto-required. The prologue adds `local Enemy = require(<path>)` and `type Enemy = Enemy.Enemy` (type and value namespaces are separate; verify with the analyzer). Only classes actually referenced are required.
- Paths: derived from `default.project.json` (config `project = default.project.json`). Same-root: `script.Parent...`; cross-root: `game:GetService("ReplicatedStorage").combat.Stats`, etc. Client-to-shared uses `:WaitForChild` chains when `clientWaitForChild = true` (cast `:: ModuleScript`). **Test with the analyzer whether luau-lsp still resolves the module type through WaitForChild chains**; if not, default `clientWaitForChild = false` and log in DECISIONS + STUDIO_TODO.
- Registry module per side: `out/<side>/Classes.luau` (name configurable). Eager: `return { Enemy = require(...) , ... } :: { Enemy: EnemyClass, ... }`. Lazy: `setmetatable({}, {__index = function(t, k) ... require ... rawset end})` with a typed facade; in lazy mode types may degrade (documented). Server sees server+shared; client sees client+shared; the shared registry only shared. Classes never require the registry.
- `mint build` generates `out/<side>/MintBootstrap.<server|client>.luau` (a Script/LocalScript) when `bootstrap = true` (7.11).

### 7.8 Lifecycle
- `Class.new(...)`: construct, call `_init`, then (if the class has `@ready var`, `on` connections, or `_ready`) run the ready phase through `task.spawn(function() ... end)` (so a non-yielding `_ready` completes synchronously and a yielding one does not block `new`). Ready phase order: initialize `@ready var`s in declaration order, establish `on` connections (non-RunService targets and own signals), register scheduler handlers, call `_ready()`.
- `_init` must not yield; the compiler warns (`MINT0420`) on direct `task.wait`/`:Wait()` calls in `_init`.
- `Destroy()` (provided by `Object`; classes may define `_destroy`): order = `_destroy()` hook, unregister scheduler/tag registries, disconnect/destroy owned signals, `maid:Destroy()` (Trove Clean), mark destroyed. In debug mode the destroyed object gets a metatable that errors on any access ("use after Destroy" with the creation traceback if captured).
- Parent hooks: `_destroy` of the parent runs after the child's (child first).

### 7.9 Signals
`signal Died(reason: string)` -> per-instance eager signal object created in the constructor (`Signal.new()` from the adapter), field typed `Signal<(reason: string)>`-equivalent in the exported type. Fire: `Died:Fire(x)`. Connect from outside: `enemy.Died:Connect(fn)`.
Provide the **snippet metadata** for the extension: signals in the schema carry param names/types so the extension can generate `private func _onDied(reason: string)` (X4).
SignalPlus requirements to confirm when reading the vendor file: thread reuse on `Fire`, safe disconnect during fire, `Once`, `Wait`, `DisconnectAll`/`Destroy`. Record the actual API in `docs/DECISIONS.md` and adapt `runtime/Signal.luau`.

### 7.10 `on`
Forms:
1. `on Died(reason)` own signal -> handler method `__on_Died`, connected in the ready phase.
2. `on Heartbeat(dt)` (any exposed RunService event) -> registered with the scheduler (7.11); class-level order clauses.
3. `on Startup()` etc. -> **static** handler (no instance), registered with the bootstrap phase runner.
4. `on <expr>.<Event>(params)` where `expr` is any Luau expression path (e.g. `workspace.ChildAdded`, `inventory.Changed`, `Input.Jump`) -> in the ready phase `maid:Connect(expr.Event, function(...) self:__on_X(...) end)` (or the direct method-bound form if cheaper); no type knowledge required. If param annotations are omitted the generated handler parameters are untyped and the analyzer infers them; for known sources (RunService events, own signals) fill types from data.
Order clauses apply only to forms 2 and 3. Body semantics: class scope (fields resolve). Event names in `data/events.json` are matched only as the first segment without a dot.
Errors: `on PreRender` in a non-client file (`MINT0710` with the side explanation), handler yields via direct `task.wait` in a per-frame event (`MINT0711` warning), `signal Heartbeat` name collision (`MINT0712`).

### 7.11 Scheduler, ordering, startup, bootstrap
- Runtime `Scheduler`: connects to each RunService event **once, lazily, only if some class registered**. Per event, an array of per-class instance lists in rank order; per-instance swap-remove with the index stored on the instance (`__sidx_<event>`); no allocation per frame.
- Ranks come from a generated `MintSchedule.luau` per side (topological sort of `before/after`, ties by `priority` then className). Class modules request their rank via `Scheduler.register(event, rank, Class, "__on_Heartbeat")` at module load; instances join on ready, leave on destroy.
- Error isolation: **debug** = `pcall` per instance call, error reported with traceback mapped by the class method name; **release** = one `pcall` per class batch, error warns and continues with the next class. Add a benchmark (Lune) comparing both and write the result in DECISIONS.
- Startup phases: bootstrap script waits `game:IsLoaded()`, requires the registry (loads all classes), then runs `PreStartup`, `Startup`, `PostStartup` static handlers in schedule order; each handler runs in its own thread; the runner waits for completion and warns after `startupWarnSeconds`. Then sets `Mint.started = true` and fires `Mint.Started`. The runtime exposes `Mint.onStarted(fn)`.
- Instances created before `Mint.started` still run their ready phase normally.

### 7.12 `match` and `enum`/`struct` files
`enum` file (`src/State.mint`):
```
enum State
    Idle
    Run
    Jump
end
```
-> `export type State = "Idle" | "Run" | "Jump"`; `local State = table.freeze({ Idle = "Idle" :: "Idle", ... })`; returned and auto-importable like a class (`className` rules apply, name = enum name).
`struct` file:
```
struct Hit
    pos: Vector3
    dmg: number = 0
end
```
-> `export type Hit = { pos: Vector3, dmg: number }`; `Hit.new(pos, dmg?)` table literal; `Hit.clone(h)`.
`match`:
```
match state
case State.Idle
    ...
case State.Run, State.Jump
    ...
else
    ...
end
```
-> `local __m = <expr>` then `if __m == "Idle" then ... elseif __m == "Run" or __m == "Jump" then ... else ... end`, all `if/elseif/else` keywords on the original line numbers (the `case` lines become `elseif` lines; the `match` line carries `local __m = ...; if false then` is NOT allowed, use the first `case` line for the first `if`). If all arms are members of one enum and there is no `else`, check exhaustiveness (`MINT0810` lists the missing members) and emit an `else error("unreachable match")` line only in debug mode on the closing `end` line. `case` values must be qualified enum members (`MINT0811` otherwise).

### 7.13 `service`
Header `service Players, RunService` -> `local Players = game:GetService("Players")` (one statement on the consumed header line). Auto-injection of unresolved names in `services.json` (same output). Side table check (6.7).

### 7.14 Reactive fields
`reactive var health: number = 100` creates field + auto signal `HealthChanged(new, old)` (name = capitalized field + `Changed`). Every assignment statement to the field **inside the class body** is rewritten inline (same line): `health -= 10` -> `local __o = self.health; self.health = __o - 10; if self.health ~= __o then self.HealthChanged:Fire(self.health, __o) end`. Multiple assignment involving a reactive field is `MINT0720`. Allowed field types in this run: number, string, boolean, Vector2, Vector3, and enum types (`MINT0721` otherwise). Writes from outside the class are not detected (documented); with `useReadModifier=true` the exported type uses `read`. Handlers inside a `HealthChanged` handler that write the same field do not re-fire (reentrancy guard flag per field) and a debug warning is printed.

### 7.15 Tags
- Class-level: `tags Enemy, Flying` -> `Class.__tags = { Enemy = true, Flying = true }` merged with the parent's at definition. Runtime API on every Mint object: `obj:HasTag("Enemy")` (checks instance set if `dynamic tags` else class set). The exported type lists `HasTag`.
- `dynamic tags`: adds per-object lazily created set and `AddTag/RemoveTag`; without it these methods are `MINT0730` at compile time (the compiler tracks method calls named `AddTag` only on `self`/typed class references; it cannot detect all uses; document).
- `tracked tags Enemy`: the class registers instances in a per-tag registry; runtime `Mint.getTagged("Enemy"): {Object}` (returns a snapshot array) and signals `Mint.TagAdded/TagRemoved(tag, obj)` only for tracked tags. Instances unregister in `Destroy`.
- Tag strings are plain strings; with `tagsStrict` the compiler checks them against `tags = ...` in `mint.config`.

### 7.16 Pool (M9)
Header `pooled` or `pooled 64`: `Class.new` takes a recycled instance from the class free-list when available, re-runs field initialization in place (reset to defaults), runs `_init`; `Destroy` pushes the instance back (after `_destroy`, unregistering, maid cleanup). `pooled 64` prewarms. Pooled classes must call `Destroy()` explicitly; stale references are NOT detected (document, debug mode only warns on double-destroy). Not combinable with `tracked tags` removal races: tracked instances unregister before pooling.

### 7.17 Side checking
Algorithm per file: determine declared side (`@server`/`@client`) or `shared`. Compute the set of sides *required* by what the file references: client-only services/events, server-only services, referenced classes (by their sides), `Players.LocalPlayer` is NOT detected. Errors: `MINT0901` file needs server but is shared/client, `MINT0902` needs client, `MINT0903` shared file references a non-shared class, `MINT0904` `@server`/`@client` combined. `defaultSide = none` requires an annotation on every class file (`MINT0905`). Passthrough `.luau` files: side from a first-line comment `--@server` / `--@client` / `--@shared`, or from Rojo suffixes `.server.luau` (-> server Script) / `.client.luau`; compiler does not inspect their content (document).

### 7.18 Output layout
`src/<path>/File.mint` -> `out/<side>/<path>/File.luau`; passthrough likewise; names preserved (so Studio error paths are predictable: `ServerScriptService.combat.Enemy` from `out/server/combat/Enemy.luau`). Runtime files copied to `out/shared/Mint/` (and per-side `out/<side>/Mint/Scheduler` only for what is referenced); copy only runtime modules that are referenced by generated code (dependency closure; list in `runtime/manifest.json`).

---

## 8. Config (`mint.config`)

```
-- paths
src = src
out = out
project = default.project.json
cache = .mint
-- behavior
mode = debug                -- debug | release
defaultSide = shared        -- shared | none
registry = eager            -- eager | lazy
registryName = Classes
bootstrap = true
clientWaitForChild = true
useReadModifier = false
tagsStrict = false
tags =
startupWarnSeconds = 10
-- tooling
analyzer = tools/luau-lsp
definitions = spikes/analyze/globalTypes.d.luau
plugins =
allowFakeVendor = false
```
Rules: one `key = value` per line; unknown key = `MINT0001` with did-you-mean; booleans `true/false`; lists comma-separated; `--` comments; keys case-sensitive. `mint init` writes a commented default file.

---

## 9. Runtime library (`runtime/`)

All modules `--!strict`, no globals, services only through `Services.get(name)` so Lune tests can mock them.

### 9.1 Modules
`Mint.luau` (class helpers: `class(name, parent)`, method-table flatten, `__mint` marker, `started`, `Started`, `onStarted`, registries for tags, debug utilities), `Object.luau`, `Services.luau`, `Scheduler.luau`, `Maid.luau` (adapter over `vendor/Trove.luau`), `Signal.luau` (adapter over `vendor/SignalPlus.luau`), `Pool.luau` (M9), `Timer.luau`, `Spring.luau`, `TweenHelper.luau` (M9), `TableUtil.luau` (`clone`, `merge`, `freeze`, `deepFreeze`, `deepClone`; written from scratch, tiny).

### 9.2 Maid (Trove rename)
`Maid.luau` re-exports Trove with the type renamed `Maid`; the field is named `maid`. Keep method names. Keep the original header comment and license; add `-- based on Trove by sleitnick (MIT), API renamed`. Create the maid in constructors only per 4 (class-level lazy). `Destroy` calls `Clean`.

### 9.3 Timer, Spring, Tween helper (written from scratch, small)
- `Timer.after(seconds, fn): Handle`, `Timer.every(seconds, fn): Handle`, `Handle:Cancel()`, integrates with maid (`maid:Add(handle)` works via a `Destroy` method). Use one scheduler connection, not one thread per timer.
- `Spring.new(initial: number | Vector2 | Vector3, stiffness, damping)`, `:Step(dt)`, `.Position`, `.Target`, critically-damped option.
- `TweenHelper.play(instance, info, goals, maid?)`: wraps `TweenService:Create`, cancels with the maid.

### 9.4 Tests
`tests/runtime/` Lune tests with mocks of `RunService`/`TweenService`/`CollectionService` through `Services`. A tiny test runner `tests/runtime/run.luau` that runs every `*.test.luau` and exits non-zero on failure. Cover: Scheduler (ordering, swap-remove, no per-frame allocation proxy via counting), Maid, Signal adapter, Timer, Spring, destroy order, pool.

---

## 10. CLI (`mint`)

```
mint init [path]            # scaffold project (mint.config, default.project.json, src/, out/.luaurc, .gitignore)
mint build [--watch] [--mode debug|release] [--target roblox|lune]
mint check [--message-format human|json]   # build + luau-lsp analyze + map errors back to .mint
mint schema <file.mint>     # JSON schema
mint map <out-file>:<line>[:<col>]
mint doctor                 # checks tools (luau-lsp, rojo), versions, config
mint explain MINT0311       # prints the long explanation of an error code
```
Exit codes: 0 ok, 1 diagnostics with errors, 2 internal/usage error. Warnings do not fail unless `--deny-warnings`.
`--target lune` (hidden but supported and tested): emits string-path relative requires (`require("./Stats")`) and ignores Rojo; used only for end-to-end runtime tests.

---

## 11. Debug vs release

| Behavior | debug | release |
|---|---|---|
| Scheduler pcall | per instance, mapped traceback | per class batch |
| Use-after-Destroy detection | yes | no |
| Leak report (`Mint.leakReport()`) with creation tracebacks of live scheduler-registered objects | yes | no |
| Non-exhaustive `match` fallthrough error | yes | no |
| Reactive reentrancy warnings | yes | no |
| Extra assertions in runtime | yes | no |
Both must pass the same golden tests (separate expected files where output differs; mark in `case.toml`).

---

## 12. Diagnostics requirements
- Every error shows: code, message, file:line:col, the source line with a caret span, a "fix:" line, and (when relevant) the related location.
- Error codes ranges: 0001 config, 01xx syntax/headers/annotations, 02xx inheritance, 03xx bodies/resolution/parser gate, 04xx types/inference/lifecycle, 05xx ready, 06xx project graph, 07xx events/reactive/tags, 08xx match/enum, 09xx sides, 9001 vendor/environment.
- `mint check` maps analyzer diagnostics: for lines `<= lineCount` map line identity and adjust the column with the edit list; for epilogue lines blame the class header line (`mapTo`) with note "generated code".
- Provide `docs/ERRORS.md` listing all codes with examples (generate from tests where possible).

---

## 13. Testing strategy

1. **Unit tests** per module (Rust).
2. **Golden tests** `tests/golden/<case>/{in.mint, expected.luau, case.toml}` (multi-file cases allowed). `scripts/bless.sh` regenerates expected files when `MINT_BLESS=1`; blessed diffs must be reviewed in the commit. Each case checks: line-preservation invariant, analyzer clean (both solver modes) unless `expect_errors`, and that the output equals expected.
3. **Error cases** `tests/errors/<code>_<name>/` with the expected diagnostic (code + line + col) for every code.
4. **Runtime end-to-end** (Lune): compile `tests/e2e/*` with `--target lune`, run them: classes, inheritance, signals, `on`, reactive, tags, destroy, scheduler order, startup phases, pooling.
5. **Parser regression corpus**: keep `tests/corpus/` list (paths, not copies) of the Luau/RbxUtil files that must parse; `known_gap` list from `docs/parser-gaps.md`.
6. **Analyzer timing**: a test that builds a synthetic 100-file project and records `mint check` time into `docs/PROGRESS.md`.
7. **Benchmarks** `bench/` (Lune): class creation, inheritance lookup, scheduler overhead per instance for 1k/10k/50k instances, pcall strategies, reactive write overhead, tags `HasTag`. Also **write the Studio versions** of the same benchmark scripts into `spikes/studio/` (or `bench/studio/`) and list them in STUDIO_TODO.
8. `scripts/check-all.sh`: `cargo fmt --check`, `cargo clippy -j2 -- -D warnings` (allow targeted `#[allow]` with reasons), `cargo test -j2`, golden/error tests, Lune runtime tests, extension unit tests, analyzer on examples.

---

## 14. Milestones (do in order; each has acceptance criteria; tick boxes in `docs/PROGRESS.md`)

### M0: Scaffolding and tools
- [ ] Workspace, crates, CI-less scripts, `scripts/setup-tools.sh` (idempotent: installs rustup toolchain into /tmp, downloads luau-lsp/lune/rojo into `tools/`, prints versions), `scripts/check-all.sh`
- [ ] `docs/PROGRESS.md`, `DECISIONS.md`, `STUDIO_TODO.md` (seeded with section 15), `ARCHITECTURE.md` (summarize section 6)
- [ ] Reuse spike code: move working parts of `spikes/fullmoon` into `crates/mint-core/body` (keep the spike dir)
- [ ] `data/` generator script and generated data files (6.7)
**Accept:** `scripts/setup-tools.sh && scripts/check-all.sh` pass on a clean checkout.

### M1: Front end
- [ ] Config parser (`mint.config`) with diagnostics
- [ ] Skeleton lexer/parser: header, `var`, `func`, `signal`, `on`, top-level Luau statements, annotations, enum/struct files
- [ ] Diagnostics infrastructure + codes 0001, 01xx
- [ ] Project index (classes, sides, import graph)
- [ ] Golden/error test harness
**Accept:** parse all example files; errors for malformed headers/modifier order with good messages.

### M2: Body engine
- [ ] Prepass (`is`, `match` token handling, nesting counter) with edit list
- [ ] Body wrapper with correct position mapping
- [ ] Resolver: fields, methods (bare calls), statics, `super`, `self`, shadow errors, helper-function errors, interpolation, table keys vs values, member names (all 18 spike cases + new cases for methods/statics/super)
- [ ] Parser gate `MINT0301`, `docs/parser-gaps.md`
**Accept:** resolver tests green; output re-parses with full-moon; analyzer clean on the rewritten bodies in a typed wrapper.

### M3: Class codegen
- [ ] Prologue/epilogue, internal/exported types, constructor (7.1, 5.4), private funcs as locals, default params (7.4), `:=` level 1 (5.5)
- [ ] Inheritance (7.2), statics (7.3), `is`/`cast` (7.5)
- [ ] Source map generation + `mint map`
- [ ] Line-preservation invariant test on all goldens
- [ ] Narrowing rewrite (7.6) if time permits
**Accept:** goldens for 10+ class shapes analyzer-clean in both solver modes; invariants hold.

### M4: Project build
- [ ] Auto-import (7.7) from Rojo mapping, side checking (7.17), output layout (7.18), passthrough `.luau`, cycle detection `MINT0601`, name collisions
- [ ] Registry (eager/lazy), manifest/stale cleanup, incremental build, `--watch`, `--target lune`
- [ ] `mint init`, `mint doctor`
**Accept:** `examples/basic` builds; `rojo build` of the project works; `mint check` clean.

### M5: Runtime core
- [ ] `Services`, `Mint`, `Object`, `Maid`, `Signal` adapters (vendor files or fakes per 1.4), `TableUtil`
- [ ] Lifecycle (7.8): `_init`, `_ready`, `@ready var`, `_destroy`, `Destroy`
- [ ] Runtime copying with dependency closure
- [ ] Lune e2e tests for classes/inheritance/lifecycle
**Accept:** e2e suite green under Lune.

### M6: Events
- [ ] `signal`, `on` (all forms), `reactive var`, tags (class-level, dynamic, tracked)
- [ ] Scheduler, schedule generation with ordering, startup phases, bootstrap scripts, debug/release modes, leak report
- [ ] Benchmarks for pcall strategy and scheduler overhead
**Accept:** e2e tests for ordering, destroy cleanup, startup phases; DECISIONS updated with benchmark results.

### M7: Data and syntax sugar
- [ ] `enum`, `struct` files, `match` (+ exhaustiveness), `service` + auto-service
**Accept:** goldens + e2e.

### M8: Diagnostics and analyzer integration
- [ ] `mint check` (run luau-lsp, parse GNU output, map back), JSON message format, `mint explain`, `docs/ERRORS.md`
**Accept:** mapped analyzer errors point to correct `.mint` lines/cols in tests, including inside `self.`-shifted lines.

### M9: Built-ins
- [ ] `Pool` + `pooled`, `Timer`, `Spring`, `TweenHelper`
**Accept:** runtime tests + goldens.

### M10: Plugin system (levels 1 and 2) + first plugins
Specification:
- Plugin = directory with `plugin.config` (Mint `key = value` format) and template files. Keys: `name`, `annotations = replicated, remote` (annotation names it owns, targets `field|func|class`), `provides` (runtime modules to copy, with side), `adds.field`, `hook.init`, `hook.ready`, `hook.destroy`, `hook.epilogue`, `templates`, `requires` (other plugins).
- Templates use a mini-template engine (`minijinja` crate allowed) with the **schema** as context (`class.fields`, `class.methods`, `field.annotations`, ...). Level 1 = static templates; level 2 = loops over schema.
- Rules: plugin-added fields enter the schema before name resolution (usable bare) and the exported type; name collisions are errors; `init` hooks run in config order and `destroy` hooks in reverse; generated code goes to the epilogue; errors point at the `.mint` source; unknown annotations without a plugin error `MINT0120/0121`.
- Plugins are enabled via `plugins = a, b` in `mint.config`; builtin plugins live in `plugins/<name>/` in the repo.
First plugins:
- [ ] **Input** (client): runtime module `Input` with action maps (keyboard, mouse, gamepad), rebinding API, signals per action (`Input.Jump`) so `on Input.Jump()` works through the generic `on <expr>.<Event>` form; auto-import `Input`; side client. Built on `UserInputService`/`ContextActionService` via `Services`.
- [ ] **Component** (`@component("TagName")` on a class): runtime `ComponentService` binding a CollectionService tag to class instances (constructor receives the Instance via `_init(instance: Instance)`; instance destroyed on tag removal / Instance destroying; maid cleanup); epilogue registers the class; startup phase starts watchers.
- [ ] Reserve (do not implement) `replication` plugin name and `@remote`, `@replicated`.
**Accept:** plugin examples compile and pass analyzer; Lune tests with mocks.

### M11: VS Code extension (`extension/`)
Pure-TS core in `extension/src/core/` (unit-tested with plain Node), VS Code glue in `extension/src/extension.ts`.
- [ ] X1: language id `mint`, `.mint` association, TextMate grammar (keywords from `data/keywords.json`, Luau body highlighting by including `source.luau` if available else a bundled minimal Luau grammar), language configuration (comments `--`, brackets, indentation rules on `func|on|match|enum|struct ... end`)
- [ ] X2: commands `Mint: Build`, `Mint: Watch`, `Mint: Check`; problem matcher/diagnostics from `mint check --message-format json`; run on save
- [ ] X3: static snippets (class skeleton, func, signal, on, enum, struct, match)
- [ ] X4: schema-driven features: completion for `<Signal>:Connect` that inserts `private func _onX(params)` with blank lines (per owner request), semantic tokens making fields distinct from locals, go-to-definition for class names, map Roblox stack-trace paths to `.mint` locations (command `Mint: Map Roblox error`)
- [ ] `vsce package` produces a VSIX (report size). Tests: Node tests for core. List manual checks in STUDIO_TODO (VS Code isn't available).
**Accept:** `npm test` passes, VSIX packages.

### M12: Examples, docs, final report
- [ ] `examples/basic`, `examples/combat` (server/client/shared by feature folders, signals, scheduler, tags, enum, struct, match, pool, Input plugin)
- [ ] `docs/LANGUAGE.md` (user-facing reference with every syntax form, in simple English), `docs/GETTING_STARTED.md`, `docs/ERRORS.md`, updated `ARCHITECTURE.md`
- [ ] Final `docs/PROGRESS.md` summary, DECISIONS audit, STUDIO_TODO completed and ordered
- [ ] `scripts/check-all.sh` green
**Accept:** fresh clone -> `scripts/setup-tools.sh` -> `mint build` in examples -> analyzer clean -> `rojo build` OK.

---

## 15. `docs/STUDIO_TODO.md` seed (owner tests these; do not wait for them)

Write each as: goal, exact files/steps, what to report back. Seed list:
1. `read` modifier: accepted and enforced by Studio's analyzer? (decides `useReadModifier`)
2. Strict analysis of generated modules in Studio (private fields hidden in exported types)
3. RunService event sides and parameter signatures (all 7 exposed events on server and client; also try `Misprediction`/`Rollback` to decide whether to expose)
4. Scheduler: ordering, per-frame cost for 1k/10k/50k instances; debug vs release pcall strategy numbers (Script Profiler `<native>` check)
5. Benchmarks: constructor styles, inheritance flatten vs chain, private local functions (re-run the Lune benchmark scripts in Studio, interpreter and `--!native`)
6. Client `require` of shared modules: direct indexing vs `WaitForChild` (does it race at startup?) -> decides `clientWaitForChild`
7. Bootstrap scripts: startup phases, `game:IsLoaded()` waiting, `ReplicatedFirst` implications
8. `task.spawn`-based ready phase behavior with yielding `_ready`
9. `.luaurc` in `out/` and Rojo: no stray Instances
10. `Input` plugin on desktop/mobile/gamepad; `Component` plugin with tagged Instances (add/remove at runtime, destroy)
11. Trove/SignalPlus behavior in Studio once vendor files are in
12. Stack traces: confirm Studio error lines match `.mint` lines for a deliberately failing method in each side; test `mint map` on a real traceback
13. Unverified side-table entries in `data/sides.json`
14. VS Code extension manual checklist (install VSIX, highlighting, diagnostics, snippets, semantic tokens)

---

## 16. Backlog (not in this run; keep hooks, write nothing)
`Component`/`System`/`Entity` base classes, `use`/`has`/`interface` composition, nested enum/struct in class files, `lazy` import to break class cycles, field auto-caching optimization, replication plugin (`@remote`, `@replicated`; Blink/Zap style), Promise plugin, `self:Pause(event)`, property getters/setters (opt-in), formatter (`mint fmt`), semantic type-aware inference level 2 (ask the analyzer), `goto` support, a `Ready` signal/await, ProfileStore plugin.

---

## 17. Risk register and fallbacks
| Risk | Fallback |
|---|---|
| full-moon rejects valid code | Gate error + `.luau` workaround; classify gaps; (long term) evaluate vendoring a newer parser |
| `type X = X.X` import trick not accepted by the analyzer | Use `local EnemyModule = require(...)` plus `type Enemy = EnemyModule.Enemy`; log |
| Prologue on one line becomes very long | Allowed; if > 400 chars consider spreading across consumed header lines |
| Type aliases used before declaration (types in the epilogue, used in function signatures above) not accepted | Move type declarations to the prologue/consumed header lines; if impossible log a blocker and use `any` for `self` in strict-safe fashion |
| Analyzer disagrees between solver modes | Prefer code that passes both; otherwise pick new solver and record |
| Time/limits | Follow 0.1: small commits, PROGRESS.md always current; prioritize M0 to M6 |

---

## 18. Final checklist before you stop for good
1. `scripts/check-all.sh` green. 2. `docs/PROGRESS.md` has: what is done, what is not, how to resume, known issues. 3. `docs/STUDIO_TODO.md` complete and ordered. 4. `docs/DECISIONS.md` contains every decision you made that this plan did not dictate, each with how to flip it. 5. Everything committed (and pushed if a remote exists). 6. Reply with a short summary: milestones completed, failures, and the first three things the owner should test in Studio.
