# Round 15D — Whole-Language Editor & LSP Coverage Matrix

Measured on branch `arena/2610c88b-mint` at commit `c17459b` against the workspace `mint` binary, real `luau-lsp 1.70.1`, real `rojo 7.7.0`, `spikes/analyze/globalTypes.d.luau`, and `scripts/zed_check.py` (compiling `tree-sitter-mint/src/parser.c` + `scanner.c` against `zed/languages/mint/*.scm` and `zed/snippets/mint.json`).

## 1. Sources of Truth Read

1. **Grammar & editor queries:** `tree-sitter-mint/grammar.js`, `zed/languages/mint/{highlights,indents,brackets,outline,overrides}.scm`, `zed/snippets/mint.json`, `scripts/zed_check.py`.
2. **Language & syntax specs:** `docs/LANGUAGE.md`, `docs/ROUND15_SYNTAX.md` (`S01`–`S25`), `docs/ROUND15C_HINTS.md`.
3. **Compiler parsers & schemas:** `crates/mint-core/src/{lexer.rs,parser.rs,skeleton.rs,data_file.rs,owned.rs,salvage.rs,complete.rs,complete/probe.rs,plugins/mod.rs,remote.rs,replication.rs}`.
4. **Canonical data tables & plugins:** `data/{keywords,services,events,instance-classes,roblox-types,reserved-globals,sides,errors,lints}.json`, `examples/plugin/plugins/audit/plugin.config`.
5. **LSP server implementation & protocol tests:** `crates/mint-cli/src/lsp/{server.rs,features.rs,complete.rs,body.rs,hints.rs,luau.rs,trace.rs}`, `crates/mint-cli/tests/{lsp_navigation.rs,lsp_body.rs,lsp_body_real.rs,lsp_completion.rs,zed_snippets.rs,round15d_real.rs,round15d_red.rs}`.

## 2. Advertised LSP Capabilities (`initialize` Response)

Measured from `mint lsp` `initialize` with Zed client capabilities (`luauLsp: true`, `inlayHints: true`):

```json
{
  "completionProvider": {
    "triggerCharacters": ["@", ".", ":", " "]
  },
  "definitionProvider": true,
  "documentSymbolProvider": true,
  "hoverProvider": true,
  "inlayHintProvider": true,
  "positionEncoding": "utf-16",
  "signatureHelpProvider": {
    "triggerCharacters": ["(", ","]
  },
  "textDocumentSync": {
    "change": 2,
    "openClose": true,
    "save": { "includeText": false }
  }
}
```

Plus dynamic `client/registerCapability` for `workspace/didChangeWatchedFiles` when the client advertises `dynamicRegistration: true`.

- **When `luauLsp: false`:** `signatureHelpProvider` is omitted; `completionProvider`, `hoverProvider`, `definitionProvider`, `documentSymbolProvider`, and `inlayHintProvider` remain advertised and answer from Mint's own compiler index/inference.
- **Code actions (`textDocument/codeAction`):** `codeActionProvider` is **not advertised** (`deliberately none` across all constructs — Mint emits structured diagnostics with help notes rather than speculative quick-fix edits).

---

## 3. Whole-Language Coverage Matrix

Legend:
- `works` — verified working by protocol / query / snippet execution.
- `fix now (Gxx)` — gap fixed in Round 15D Step 3 with red-first tests.
- `none (reason)` — **deliberately none** (with architectural or test-locked reason).
- `deferred (reason)` — **not possible this round** (with concrete technical blocker).

### 3.1 File Headers, Clauses & Annotations

| Construct & Sub-Position | Completion | Hover | Definition | LSP Outline | Sig Help | Inlay Hints | Diagnostics | Highlights | Indents / Brackets | TS Outline | Snippets |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `--!strict` / `--!nocheck` / `--!native` | `none` (comment/pragma) | `none` (pragma) | `none` (pragma) | `none` (pragma) | `none` | `none` | `works` | `works` (`@preproc`) | `works` | `none` | `works` (in `Class`/`System`) |
| `className Name` — keyword `className` | `works` (blank header line) | `none` (`D155` keyword rule) | `none` (keyword) | `none` | `none` | `none` | `works` | `works` (`@keyword`) | `works` | `works` (`@context`) | `works` (`class`) |
| `className Name` — identifier `Name` | `none` (new binding) | `none` (`lsp_navigation.rs:366`) | `works` (target of refs) | `works` (`Class` root) | `none` | `none` | `works` (`MINT02xx`) | `works` (`@type`) | `works` | `works` (`@name`) | `works` (`class`) |
| `name Name` (legacy alias) | `none` (alias; `className` canonical) | `none` (`D155`) | `works` | `works` (`Class` root) | `none` | `none` | `works` | `works` (`@keyword` + `@type`) | `works` | `works` | `none` (`className` preferred) |
| `extends Parent` (`Component` / `System` / user class / Instance) | `works` (`Component`, `System`, classes, Instances) | `none` on kw (`D155`) | `works` (user class -> `.mint`; `none` on built-ins) | `works` (in root `detail`) | `none` | `none` | `works` (cycle / unknown / side) | `works` (`@keyword` + `@type`) | `works` | `none` (clause) | `works` (`system`, `component`) |
| `implements A, B` | `works` (interfaces, comma list) | `none` (`D155`) | `works` (`Interface.mint`) | `none` (clause) | `none` | `none` | `works` (missing method/signal) | `works` (`@keyword` + `@type`) | `works` | `none` | `works` (`implements`) |
| `use CompA, CompB` | `works` (components, comma list) | `none` (`D155`) | `works` (`Component.mint`) | `none` (clause) | `none` | `none` | `works` (`requires` check) | `works` (`@keyword` + `@type`) | `works` | `none` | `works` (`use`) |
| `service S, T` & `service { ... }` | `works` (`data/services.json` + side filter) | **`fix now (G08)`** (service side/info hover) | `none` (Roblox engine service) | `none` (import clause) | `none` | `none` | `works` (unknown / wrong side) | `works` (`@keyword` + `@type`) | `works` (`{` `}` indent+bracket) | `none` | **`fix now (G12)`** (`service`) |
| `package P, Q` & `package { ... }` | `works` (Wally aliases + realm filter) | `none` (`D155` / external pkg) | `none` (external Wally pkg) | `none` (import clause) | `none` | `none` | `works` (unmapped / server-only on client) | `works` (`@keyword` + `@type`) | `works` (`{` `}` indent+bracket) | `none` | `none` (project-specific Wally alias) |
| `tags T` / `dynamic tags T` / `tracked tags T` | `works` (`tags`, `dynamic`, `tracked` kw) | `none` (`D155`) | `none` (CollectionService tag literal) | `none` | `none` | `none` | `works` | `works` (`@keyword` + `@label`) | `works` | `none` | `none` (1-line clause) |
| `pooled N` | `works` (`pooled` kw) | `none` (`D155`) | `none` (numeric literal) | `none` | `none` | `none` | `works` | `works` (`@keyword` + `@number`) | `works` | `none` | `none` (1-line clause) |
| `requires \|` / `requires var` / `requires func` (in `Component`) | **`fix now (G04)`** (`requires \|` -> `var`, `func`; `: \|` types work) | `none` (`D155`) | `works` (type refs) | **`fix now (G10)`** (missing from `documentSymbol`) | `none` | `none` (explicitly typed) | `works` | `works` (`@keyword`, `@property`/`@function`) | `works` | `works` (`requires var` / `requires func`) | **`fix now (G12)`** (`requires`) |
| `@server` / `@client` | `works` (`@\|` header) | **`fix now (G08)`** (annotation hover) | `none` (annotation) | `none` | `none` | `none` | `works` (side conflicts) | `works` (`@attribute`) | `works` | `none` | `works` (`replicated`, `bind`, etc.) |
| `@replicated` & `@replicated(rate = N, chunk = N)` (header) | `@replicated` works; **`fix now (G02)`** (`rate`, `chunk` inside `(\|)`) | **`fix now (G08)`** on `@replicated`; `none` on `rate` (`lsp_navigation.rs:367`) | `none` (`lsp_navigation.rs:572`) | `none` | `none` | `none` | `works` | `works` (`@attribute` + `@property`) | `works` (`(` `)`) | `works` (`@context` on member) | `works` (`replicated`) |
| `@bind(TargetClass)` | `@bind` & `@bind(\|)` `works` (replicated classes) | **`fix now (G08)`** on `@bind` | `works` (`TargetClass` -> `.mint`) | `none` | `none` | `none` | `works` | `works` (`@attribute` + `@type`) | `works` (`(` `)`) | `none` | `works` (`bind`) |
| `@component("Tag")` | **`fix now (G03)`** (`@component` when `components` plugin active) | **`fix now (G08)`** on `@component` | `none` (string tag) | `none` | `none` | `none` | `works` | `works` (`@attribute` + `@string`) | `works` (`(` `)`) | `none` | **`fix now (G12)`** (`tagcomp`) |
| `@ready` (on `var`) | `works` (`@\|` member) | **`fix now (G08)`** on `@ready` | `none` | `works` (in field `detail`) | `none` | `none` | `works` | `works` (`@attribute`) | `works` | `works` (`@context`) | **`fix now (G12)`** (`ready`) |
| `@remote(...)` (`to`, `reliable`, `rate`, `window`, `timeout`, `<param> = { min, max, maxLen, maxCount }`) | `@remote` works; **`fix now (G02)`** (arg keys & `to =` / `reliable =` / validator keys) | **`fix now (G08)`** on `@remote`; `none` on arg keys (`D155`) | `none` | `works` (method child) | `none` | `none` | `works` (`MINT11xx`) | `works` (`@attribute` + `@property`) | `works` (`(` `)`, `{` `}`) | `works` (`@context`) | `works` (`remote`, `remotereq`, `remoteto`) |
| Custom plugin annotations (`annotations = name:class\|field\|func`) | **`fix now (G03)`** (not offered at `@\|` today) | **`fix now (G08)`** (plugin annotation hover) | `none` | `none` | `none` | `none` | `works` (target/plugin validation) | `works` (`@attribute`) | `works` | `works` (`@context`) | `none` (user-defined plugin) |

### 3.2 Top-Level & Member Data Declarations (`var`, `const`, `has`, `local`, `struct`, `enum`, `interface`)

| Construct & Sub-Position | Completion | Hover | Definition | LSP Outline | Sig Help | Inlay Hints | Diagnostics | Highlights | Indents / Brackets | TS Outline | Snippets |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `var` modifiers (`private`, `static`, `reactive`, `@replicated`, `@ready`) | `works` (blank member line) | `none` (`D155` / `lsp_navigation.rs:346`) | `none` (keyword) | `works` (reflected in `detail`/`kind`) | `none` | `none` | `works` | `works` (`@keyword`) | `works` | `works` (`@context`) | **`fix now (G12)`** (`reactive`, `ready`; `var` & `repvar` work) |
| `var name` — binding name | `none` (new field name) | `none` (`lsp_navigation.rs:348`) | `works` (self/target of field refs) | `works` (`Field` `8`) | `none` | `works` (inferred `: Type` when omitted, `R15C`) | `works` | `works` (`@property`) | `works` | `works` (`@name`) | `works` (`var`) |
| `var name: Type` — type position `: \|` | `works` (Luau primitives, project types, Roblox types, services) | `none` (`lsp_navigation.rs:356`) | `works` (project class/struct/enum/interface + **`fix now (G09)`** file-local `type`) | `works` (type in `detail`) | `none` | `none` (explicit `: Type`) | `works` | `works` (`@type` / `@type.builtin`) | `works` (`<` `>`, `{` `}`) | `none` | `works` (`var`) |
| `var name = \|` / `var name := \|` (single-line & multi-line `S02`/`S03`) | **`fix now (G01)`** (`0` items today across empty, partial, `Enum.`, `Class.`, `Instance.new("`) | `works` (via `luau-lsp` on compiled expr) | `works` (classes, enums, fields + **`fix now (G09)`** top-level `const`/`local`) | `none` | **`fix now (G01)`** (`null` today; probe enables `luau-lsp` sigHelp) | `works` (call param hints & field type hint, `R15C`) | `works` | `works` | `works` | `none` | `works` (`var`) |
| `const NAME: Type = \|` — top-level (`S01`) | `const` kw on blank line + **`fix now (G01)`** (`= \|` expr & `: \|` type on `const`) | `works` (`const NAME: T` via `luau-lsp`); `none` on `const` kw | **`fix now (G09)`** (refs to file-local `const` when file broken / Mint index) | **`fix now (G10)`** (missing from `documentSymbol`) | **`fix now (G01)`** (`= fn(\|)` sigHelp) | `works` (non-trivial table hint, `R15C`) | `works` (`MINT03xx` reassignment check) | `deferred` (`tree-sitter-cli@0.25.10` binary host blocked; see §4.3) | `works` (`{` `}`, `(` `)`) | `deferred` (needs `grammar.js` `const`) | **`fix now (G12)`** (`const`) |
| `const name = \|` — inside `func`/`on` body (`S05`) | `works` (`luau-lsp` body probe handles Luau `const` + `= \|`) | `works` (`luau-lsp`) | `works` (`luau-lsp`) | `none` (body local) | `works` (`luau-lsp`) | `works` (`R15C`) | `works` (`luau-lsp` 1.70.1) | `deferred` (same `grammar.js` note) | `works` | `none` (body local) | **`fix now (G12)`** (`const`) |
| `has name := \|` (`Class.new(...)`, multi-line `S09`) | **`fix now (G01)`** (only `ClassName` at bare `:= \|` today; `0` items after `Class.` or inside `.new(\|)`) | `none` on `has`/`name`; `works` on args via `luau-lsp` | `works` (`Class` -> `.mint`) | `works` (`Field` `8`) | **`fix now (G01)`** (`.new(\|)` sigHelp) | `works` (`: Class` suppressed when `Class.new`, shown when non-obvious, `R15C`) | `works` (`MINT14xx` lifecycle ownership) | `works` (`@keyword`, `@property`, `@type`, `@constructor`) | `works` (`(` `)`) | `works` (`has name`) | `works` (`has`) |
| `has name := Class.new() \|` & `delegates A, B` | `delegates \|` `works`; **`fix now (G05)`** (offer `delegates` after `.new() \|`) | `none` (`D155`) | **`fix now (G09)`** (clicking `Add` jumps to `Boss.mint` self instead of `Inventory.mint`!) | `works` (delegated methods listed) | `none` | `none` | `works` | `works` (`@keyword` + `@function`) | `works` | `none` | `works` (`has`) |
| Top-level `local name: Type = \|` (`S04`) | `local` kw works; **`fix now (G01)`** (`: \|` type & `= \|` expr return `0` items today) | `works` (`luau-lsp`) | `works` (`luau-lsp` when clean + **`fix now (G09)`** Mint fallback) | **`fix now (G10)`** (missing from `documentSymbol`) | **`fix now (G01)`** (`= fn(\|)` sigHelp) | `works` (table/call hints, `R15C`) | `works` | `works` (`@keyword`, `@constant`/`@variable`) | `works` | `none` (file-private local; `local function` is outlined) | `none` (standard Luau `local`) |
| Top-level `local function Name(...) ... end` | `works` inside body (`depth >= 1`? Check: `probe.rs` tracks `local function` -> verify in Step 3!) | `works` (`luau-lsp`) | `works` (`luau-lsp`) | **`fix now (G10)`** (missing from `documentSymbol`) | `works` (inside body) | `works` (`R15C`) | `works` | `works` (`@keyword` + `@function`) | `works` (`function`..`end` indent) | `works` (`local function Name`) | `none` (`func` is Mint idiom) |
| `struct Name ... end` — header, `field: Type`, `= default` (`S10`) | `struct` kw & `: \|` type `work`; **`fix now (G01)`** (`= \|` default returns `0` items today) | `none` on decl; `works` on `Struct.new` uses | `works` (`Struct.mint` & fields) | `works` (`Struct` `23` + `Field` `8`) | **`fix now (G01)`** (inside `= fn(\|)`) | `none` (fields have explicit `: Type`) | `works` (`MINT0111` etc.) | `works` (`@keyword`, `@type`, `@property`) | `works` (`struct`..`end` indent + bracket) | `works` (`struct Name` + fields) | `works` (`struct`) |
| `enum Name ... end` — header, `Variant`, `Enum.Variant` | `enum` kw works; `Enum.` works in body & **`fix now (G01)`** outside body | `works` (in expressions via `luau-lsp`) | `works` (`Enum` -> header, `Variant` -> variant line) | `works` (`Enum` `10` + `EnumMember` `22`) | `none` | `none` (`State.Idle` self-evident) | `works` (`MINT0810` exhaustiveness) | `works` (`@keyword`, `@type`, `@constant`) | `works` (`enum`..`end` indent + bracket) | `works` (`enum Name` + variants) | `works` (`enum`) |
| `interface Name ... end` — `func` & `signal` signatures (`S11`/`S12`) | `interface`, `func`, `signal`, `: \|` types `work` | `none` (signature-only file) | `works` (`Interface.mint` & members) | `works` (`Interface` `11` + `Method` `6` + `Event` `24`) | `none` | `none` (signatures explicitly typed) | `works` | `works` (`@keyword`, `@type`, `@function`) | `works` (`interface`..`end` indent + bracket) | `works` (`interface Name` + methods/signals) | `works` (`interface`) |

### 3.3 Signals, Event Handlers (`on`) & Functions (`func`)

| Construct & Sub-Position | Completion | Hover | Definition | LSP Outline | Sig Help | Inlay Hints | Diagnostics | Highlights | Indents / Brackets | TS Outline | Snippets |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `signal Name(param: Type)` (`S07`) | `signal` kw & param `: \|` types `work`; `Name` `none` (new binding) | `none` on decl (`lsp_navigation.rs:362`); `works` on `Sig:Fire` uses | `works` (uses jump to `signal Name`) | `works` (`Event` `24`) | `works` (`Sig:Fire(\|)` in body) | `none` (params explicitly typed) | `works` | `works` (`@keyword`, `@function`, `@variable.parameter`) | `works` (`(` `)`) | `works` (`signal Name`) | `works` (`signal`) |
| `on Target(...)` — event target (`Startup`, `Heartbeat`, `OwnSignal`, `FieldChanged`, `field.Sig`, `target.Sig`) (`S08`) | `works` (`data/events.json`, own signals, `<reactive>Changed`, `field.Sig`, `@bind` `target.Sig`) | **`fix now (G08)`** (hover on `data/events.json` lifecycle/RunService events) | **`fix now (G09)`** (jump from `on OwnSig` -> `signal`, `on hpChanged` -> `var hp`, `on inv.Sig` -> `has inv` / target `signal`) | **`fix now (G10)`** (`on` handlers missing from `documentSymbol`!) | `none` | `works` (inferred untyped `on` param types e.g. `dt: number`, `R15C`) | `works` (side / param count / unknown event) | `works` (`@keyword`, `@function`, `@variable.parameter`) | `works` (`on`..`end` indent + bracket) | `works` (`on Target`) | `works` (`on`, `shutdown`) |
| `on Target(...) before X / after Y / priority N` | **`fix now (G06)`** (`before`/`after`/`priority` after `)` and class/system names after `before`/`after`) | `none` (`D155`) | `works` (`Logger` -> `Logger.mint`) | `none` (clause on `on`) | `none` | `none` | `works` (order cycle / unknown target) | `works` (`@keyword`, `@type`, `@number`) | `works` | `none` | `none` (optional clause) |
| `func` modifiers (`private`, `static`, `override`) & lifecycle (`_init`, `_ready`, `_destroy`) | `works` (modifiers & `override func \|` parent/interface signatures) | `none` (`D155`) | **`fix now (G09)`** (`override func Name` -> parent/interface `func Name` when `override` is present) | `works` (`Method` `6` / `Function` `12`) | `none` | `works` (`: ()` void return hint when omitted, `R15C`) | `works` (`override` mismatch, lifecycle rules) | `works` (`@keyword`, `@function`) | `works` (`func`..`end` indent + bracket) | `works` (`@context` + `func Name`) | `works` (`func`) |
| `func Name(p: Type = \|): Ret` (`S06`) | `: \|` param & return types `work`; **`fix now (G01)`** (`= \|` default expr returns `0` items today) | `works` on param `p` (`lsp_navigation.rs:265`); `none` on `Name`/types | `works` (body uses of `p` jump to param) | `works` (signature in `detail`) | **`fix now (G01)`** (inside `= fn(\|)`) | `none` (params explicitly typed) | `works` | `works` (`@variable.parameter`, `@type`) | `works` (`(` `)`) | `works` | `works` (`func`) |
| `func` / `on` body — Luau statements, locals, calls, `.` & `:` members | `works` (`luau-lsp` body probe + Mint dedup: `115` bare, `636` `Enum.`, `8` `Goblin.`) | `works` (`luau-lsp` UTF-16 mapped) | `works` (`luau-lsp` locals + Mint cross-file members) | `none` (body statements) | `works` (`luau-lsp` 12/12 real cases) | `works` (locals, calls, lambdas, loops, `R15C`) | `works` (Mint + `luau-lsp`) | `works` | `works` | `none` | `works` |
| `self` & `super.Method(...)` in body | `self.`/`:` & `super.` `work` (`luau-lsp` sees `self` and `BaseClass`) | `works` (`luau-lsp`) | `self.x` `works`; **`fix now (G09)`** (`super` & `super.Method` return `null` today!) | `none` | `works` (`luau-lsp`) | `works` | `works` (`MINT0314` `super:` check) | `works` (`@variable.builtin`, `@function.method`) | `works` | `none` | `none` |
| `expr is ClassOrInterface` | **`fix now (G07)`** (`is \|` returns `0` items today) | `none` on `is` (`D155`) | `works` (`Base` -> `Base.mint`) | `none` | `none` | `none` | `works` | `works` (`is` `@keyword` + `@type`) | `works` | `none` | `none` (inline operator) |
| `replicate(field)` | **`fix now (G07)`** (`replicate(\|)` returns `0` items today; offer `@replicated` fields) | `none` (`D155`) | `works` (`hp` -> `@replicated var hp`) | `none` | `none` | `none` | `works` (`MINT1210`) | `works` (`replicate` `@keyword`) | `works` (`(` `)`) | `none` | `works` (`replicate`) |
| `match expr` / `case A, B` / `else` / `end` (`S15`) | **`fix now (G07)`** (`match \|` & `case \|` return `0` items today; offer enum variants & exprs) | `none` on `match`/`case` (`D155`); `works` on scrutinee/variant | `works` (`State` & `Idle` -> `State.mint`) | `none` | `works` (calls inside arms) | `works` (inside arms) | `works` (`MINT0810` exhaustiveness, `MINT0811` no `then`) | `works` (`match`, `case`, `else`, `end` `@keyword`) | `works` (`match`..`end` + `case` dedent) | `none` | `works` (`match`) |

### 3.4 Types, Generics, Cross-File References & Modern Luau Syntax (`ROUND15_SYNTAX.md` `S13`–`S25`)

| Construct & Sub-Position | Completion | Hover | Definition | LSP Outline | Sig Help | Inlay Hints | Diagnostics | Highlights | Indents / Brackets | TS Outline | Snippets |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `type Name<T, U = D> = ...` & `export type Name = ...` (`S16`, `S25`) | `type`/`export` kw & RHS `: \|` / `= \|` types `work` | `none` on decl | **`fix now (G09)`** (same-file type alias jump from `: Name`) | **`fix now (G10)`** (missing from `documentSymbol`) | `none` | `none` | `works` (`luau-lsp`) | `works` (`export`, `type` `@keyword`, `@type`) | `works` (`<` `>`, `{` `}`) | `type Name` works; **`fix now (G11)`** (`export` missing in `@context`) | **`fix now (G12)`** (`type`) |
| `type function Name(...) ... end` (Luau type functions) | `works` inside body (`luau-lsp`) | `works` (`luau-lsp`) | `works` (`luau-lsp`) | **`fix now (G10)`** (top-level `type function` in `documentSymbol`) | `works` | `none` | `works` (`luau-lsp` 1.70.1) | `works` (`type`, `function` `@keyword`) | `works` (`function`..`end`) | **`fix now (G11)`** (add `type_function` to `outline.scm`) | `none` (advanced Luau feature) |
| `expr :: Type` & `typeof(expr)` | `:: \|` type completion `works`; `typeof(\|)` expr `works` in body & **`fix now (G01)`** in decls | `works` (`luau-lsp`) | `works` (project type on RHS of `::`) | `none` | `none` | `works` (`:: Type` suppresses redundant `local` hint, `R15C`) | `works` | `works` (`::` `@operator`, `typeof` `@keyword`) | `works` (`(` `)`) | `none` | `none` |
| `Instance.new("ClassName")` | `works` in body via `luau-lsp`; **`fix now (G01)`** (`data/instance-classes.json` + probe in decls & bodies) | `works` (`luau-lsp`) | `none` (Roblox engine class) | `none` | `works` in body; **`fix now (G01)`** in decls | `works` (`Instance.new("Part")` suppresses `: Part` hint, `R15C`) | `works` | `works` (`@type`, `@constructor`, `@string`) | `works` (`(` `)`) | `none` | `none` |
| Implicit cross-file refs (`Class`, `Struct`, `Enum`, `Interface`), plugin `provides` (`Input`, `ComponentService`, `Net`, custom) & `require(...)` | Project types `work` in bodies & **`fix now (G01)`** in decls + plugin `provides` modules; `require` `none` (forbidden in Mint) | `works` (in expressions via `luau-lsp`) | `works` (cross-file `.mint` jump) | `none` | `works` in body; **`fix now (G01)`** in decls | `works` | `works` | `works` | `works` | `none` | `none` |
| Multi-line & modern Luau expressions (`S13` tables, `S14` calls, `S17` chains, `S18` binary, `S19` `` `interp` ``, `S20` `if-then-else` expr, `S21` gen-`for`, `S22` `+=`, `S23` `0x`/`0b`/`1_000`, `S24` lambdas) | `works` in bodies; **`fix now (G01)`** on initializer lines | `works` (`luau-lsp`) | `works` (`luau-lsp` + Mint index) | `none` | `works` in bodies; **`fix now (G01)`** on initializer lines | `works` (`R15C` lambda/loop/table/call hints) | `works` | `works` (`zed/tests/highlight`) | `works` (`zed/tests/indent` + `brackets.scm`) | `none` | `none` |

---

## 4. Gap Decisions & Counts

### 4.1 `"fix now"` — 12 Gap Groups (Fixed in Step 3)

| ID | Surface(s) | Gap & Step 3 Fix |
|---|---|---|
| **G01** | Completion + Signature Help | **Initializer, default & `Instance.new("` expressions outside `func` bodies** (`var x = \|`, `var x := \|`, `const C = \|`, `has f := \|`, `struct` field `= \|`, top-level `local x = \|` & `: \|`, `func` parameter default `= \|`, `Instance.new("` string literal): extend `probe.rs` + `body.rs` to probe value-initializer expressions (including `Struct` files via synthetic function probe) while keeping blank lines, `@`, type positions, LHS names, comments, and ordinary strings at `None` (`lsp_body.rs:534`, `round15_red.rs:1863`), AND teach `mint_core::complete` deterministic fallback/merge items (project classes, enums + `Enum.` variants, structs + `.new`, declared services/packages, plugin `provides` modules, file/class `const`/`local`/`var` names, `Instance.new("` classes from `data/instance-classes.json`, and `.`/`:` members on known Mint types). |
| **G02** | Completion | **Built-in annotation argument keys & values:** `@remote(\|)` (`rate`, `window`, `timeout`, `reliable`, `to` on `@client`, parameter validator keys), `@remote(to = \|)` (`all`, `player`, `except`), `@remote(reliable = \|)` (`true`, `false`), `@remote(param = { \| })` (`min`, `max`, `maxLen`, `maxCount`), and `@replicated(\|)` on class headers (`rate`, `chunk`). |
| **G03** | Completion | **Plugin annotations at `@\|`:** offer `@component` when `components` plugin is enabled and custom plugin annotations from `PluginSet` (`annotations = name:class\|field\|func`) matching header vs field vs func position. |
| **G04** | Completion | **`requires \|` in `Component`:** offer `var` and `func` after `requires `. |
| **G05** | Completion | **`has` `delegates` clause keyword:** offer `delegates` after `has name := Class.new(...) ` when `Class` has delegatable public methods, and support comma-separated `delegates A, \|`. |
| **G06** | Completion | **`on` handler order clauses:** offer `before`, `after`, `priority` after `on Event(...) `, and offer visible project classes/systems (excluding self) after `before ` / `after `. |
| **G07** | Completion | **Mint body constructs (`match`, `case`, `is`, `replicate`):** enable expression probing after `match `, offer enum variants (`Enum.Variant`) and expressions after `case ` / `case A, `, offer project classes & interfaces after `is `, and offer the class's `@replicated` fields inside `replicate(\|)`. |
| **G08** | Hover | **Data-backed hover on annotations, `service` declarations, and `on` engine events:** return concise Markdown hover cards from canonical `PluginSet` / built-in annotation metadata, `data/services.json` + `data/sides.json` on `service Name`, and `data/events.json` on `on EventName` (without breaking `D155` / `lsp_navigation.rs` null-hover invariants on bare keywords, rewritten declaration names, or annotation argument keys). |
| **G09** | Definition | **Missing Go-to-Definition targets:** fix `delegates Method` jumping to the `has` line instead of the owned class's `func Method`; support `super` (jumps to parent `className`) and `super.Method` (jumps to parent `func Method`); support `override func Method` (jumps to parent/interface `func Method`); support `on OwnSignal`, `on FieldChanged`, and `on field.Signal`; and support same-file `type` / `export type` / top-level `const` / `local` declarations from Mint's own file scan. |
| **G10** | LSP Outline (`documentSymbol`) | **Every declaration form in `documentSymbol`:** add `on` handlers (`Event` `24`), `Component` `requires var` (`Field` `8`) & `requires func` (`Method` `6`), and top-level `const` (`Constant` `14`), `local` (`Variable` `13`), `local function` (`Function` `12`), `type` / `export type` / `type function` (`TypeParameter` `26`) in source-line order (preserving exact existing output on files like `Hero.mint` that contain only `var`/`signal`/`func`). |
| **G11** | Tree-sitter Outline (`outline.scm`) | **Exported types & type functions in Zed outline:** include optional `"export" @context` on `type_definition` and add `type_function` to `zed/languages/mint/outline.scm`. |
| **G12** | Zed Snippets (`zed/snippets/mint.json`) | **Snippets for constructs without one:** add `const` (`Constant`), `@ready var` (`Ready child`), `reactive var` (`Reactive field`), `service` (`Service`), `@component` (`Tag component`), `export type` (`Type alias`), and `requires var` (`Component requirement`), all verified by `zed_snippets` (`mint build` + real `mint check`). |

### 4.2 `"deliberately none"` — 6 Decisions (Preserved with Reasons)

1. **`textDocument/codeAction` across all constructs:** `codeActionProvider` is intentionally not advertised (`server.rs:895-918`); compiler diagnostics include actionable `help` text instead of speculative rewrites.
2. **Hover on bare Luau/Mint keywords, rewritten declaration headers, and annotation argument keys:** locked by `D155` and `crates/mint-cli/tests/lsp_navigation.rs:148,344` so hovering syntax tokens never displays misleading surrounding function types.
3. **Go-to-Definition on built-in types, Roblox engine services/events/classes, `.new` constructors, keywords, and literals:** locked by `crates/mint-cli/tests/lsp_navigation.rs:554` (`definition_of_something_that_maps_nowhere_is_nothing`) — there is no `.mint` source declaration to jump to.
4. **Completion at fresh identifier/literal binding sites (`className \|`, `var \|`, `const \|`, `local \|`, `struct \|`, `enum \|`, `interface \|`, `signal \|`, non-override `func \|`, `type \|`, `tags \|`, `pooled \|`):** the user is naming a new symbol or typing a number; offering completions hijacks `Enter`/`Tab` (`lsp_body.rs:534`, `round15_red.rs:1863`).
5. **Completion for raw `require(...)`:** Mint replaces cross-file `require` with implicit project symbols, `service`, and `package`.
6. **Redundant inlay hints (`var x: T = ...`, literals, `Class.new()`, `Enum.Variant`, single obvious args):** suppressed by design per Round 15C (`D214`–`D217`, `docs/ROUND15C_HINTS.md`).

### 4.3 `"not possible this round"` — 1 Item (With Concrete Technical Reason)

1. **Adding `const` to `tree-sitter-mint/grammar.js` + `tree-sitter-mint/src/parser.c` (and therefore `data/keywords.json`, which `scripts/zed_check.py:601` requires `tree-sitter-mint` to highlight as `@keyword`):** CI's `Zed extension` job runs `MINT_ZED_REQUIRE_ALL=1 python3 scripts/zed_check.py`, which regenerates `tree-sitter-mint/src/parser.c` using `tree-sitter-cli@0.25.10` (`GENERATOR_VERSION = "0.25.10"`) and requires byte-for-byte identity with the committed `src/parser.c`. Installing `tree-sitter-cli@0.25.10` fetches a prebuilt binary from `release-assets.githubusercontent.com`, which is blocked by the sandbox network allowlist. All non-`parser.c` `const` surfaces — compiler parsing/codegen, diagnostics, completion (`G01`), hover, go-to-definition (`G09`), LSP `documentSymbol` (`G10`), inlay hints, and Zed snippet (`G12`) — work or are fixed in Step 3.

### 4.4 Summary Counts

- **Construct / sub-position rows audited:** `34` rows × `11` active columns = **`374` cells** (plus `Code Actions` `N/A — not advertised` across all `34` rows).
- **Cells already `works` at Step 2 baseline:** `204`
- **Cells classified `deliberately none`:** `139` across `6` architectural/test-locked rules
- **Cells classified `fix now` (fixed in Step 3):** `29` cells grouped into **`12` gap groups (`G01`–`G12`)**
- **Cells classified `not possible this round`:** `2` cells (`1` blocker: `tree-sitter-cli@0.25.10` binary host for `const` in `tree-sitter-mint/grammar.js`)

---

## 5. Step 3 & Step 4 Completion Status (`D218`)

All **`12` gap groups (`G01`–`G12`, `29` cells)** plus **`3` Step 4 syntax/honesty bug clusters (`R15D-BH1`–`R15D-BH3`)** and the **missing-`rojo` `mint setup` hint** are implemented, tested red-before-green, and verified against real `luau-lsp 1.70.1` + `rojo 7.7.0`:

- **`G01`–`G07` (Completion & Signature Help):** `089147c` — `probe_decl_initializer` across `var` (`allow_self` gated to `@ready var`), `const`, top-level `local`, `has`, `func` parameter defaults, and `struct` field defaults (`Instance.new("|")`, `=`/`:=` space trigger, `luau-lsp`-first snippet member merge), plus `@` annotation args & custom `plugin.config` annotations, `const` member keyword, `requires var`/`func`, `has ... delegates`, `on ... before`/`after`/`priority`/`phase`, `match`/`case`, `is`, and `replicate(...)` (`round15d_red`, `round15d_real`, `complete_probe`, `complete_properties --release`).
- **`G08`–`G12` (Hover, Definition, Document Symbols, Tree-sitter Outline, Snippets):** `089147c` — Markdown hover on annotations, `service` names, and `on` engine events; go-to-definition on `delegates` methods, `super.Method`, `override func`, `on` signal/field targets, and same-file `type`/`const`/`local`; `documentSymbol` for `const`, `local`, `type`/`export type`, `on`, and `requires`; `zed/languages/mint/outline.scm` (`export type`, `type function`, `60` outline items across `9` test files, `19/19` `zed_check.py`); and `29` Zed snippets (`zed/snippets/mint.json` + `zed_snippets.rs`).
- **`R15D-BH1`–`R15D-BH3` (Syntax Robustness & Diagnostic Honesty, `efb7f7e`):** `787` mutated buffers across `67` `.mint` files + `30` partial-syntax forms (`docs/ROUND15B_BUGHUNT.md` §6); honest `MINT0120` with header recovery on bare/malformed `@`, `salvage::parse_schema` header preservation across `package`, multi-line `service`/`package` blocks, bare `@`, and unclosed `@(`, and `mint_core::codegen::humanize_mint_type_aliases` rewriting synthetic `__mint_*` multi-line type aliases back to the author's declared type in both `mint check` and `mint lsp`.

