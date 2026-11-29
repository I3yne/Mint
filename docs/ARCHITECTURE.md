# Architecture

Mint is a source-to-source compiler, runtime and editor integration for Roblox Luau. The compiler is not a type checker: luau-lsp checks the generated Luau. `docs/MINT_IMPLEMENTATION_PLAN.md` is the design record; `DECISIONS.md` records implementation choices and known limitations.

## Pipeline

1. Parse `mint.config`, scan source files, parse contextual skeletons and validate the side-aware class/data index, inheritance and dependencies. Plugins contribute validated declarations and templates.
2. Prepass Mint-only body syntax using full-moon tokens, preserving source byte offsets. Parse bodies in synthetic Luau wrappers with full-moon; resolve names lexically, enforce shadow and side rules, and collect non-overlapping edits.
3. Apply edits without reformatting user code. Generated prologues occupy consumed source lines and epilogues follow the original file. Source maps retain line identity and column edit mappings; epilogue diagnostics blame the class header. Public and internal types are separate.
4. Generate per-side files, registries and optional bootstraps. Resolve Roblox require paths through the Rojo project tree. Copy only the transitive runtime/plugin closure in `runtime/manifest.json`; preserve the original vendored Trove and SignalPlus and their licenses. Passthrough Luau remains ordinary Luau.
5. Record schemas, source maps, dependency fingerprints and manifests outside `out/`. Incremental builds invalidate dependencies and remove stale generated files. Watch mode rebuilds on relevant changes.
6. `mint check` runs luau-lsp against the Rojo sourcemap and maps diagnostics back to Mint; JSON is consumed by the VS Code extension. Narrow, documented upstream vendor TypeErrors (exact lines of the unmodified Trove and SignalPlus) are not diagnostics: they are counted in one `note:` line and in `known_vendor` of the JSON document (D176). CLI diagnostics and exit codes distinguish source problems from tool failures.

### Errors: one build reports every independent error

`mint build` and `mint check` do not stop at the first error. There is no flag for this; it is always on (D130). The stages live in `crates/mint-core/src/build/` and continue as follows:

| Stage | What it reports in one run | If it reports an error |
|---|---|---|
| Config, path checks | The first problem. | The build stops: nothing else can run without a valid project layout. |
| Read and index (`discover`, `project_loader::index_project`) | Every unreadable file; every file whose header or members do not parse; for each cross-file check, every class that fails it. | The stages below do not run, because they all read the index. Luau syntax errors in bodies are still reported (see below). |
| `@remote` IR, `@replicated` IR and external-write scan, tag and component validation | All three groups run; their errors are reported together. Every undeclared tag and every uninstrumented write is listed. | Code generation does not run. Body syntax errors are still reported. |
| Code generation (`emit_classes`) | Every class that fails, one error per class (the first failing function), plus body syntax errors in its other functions. | Nothing is written. |
| Project files, writing to disk | The first problem. | Only reached when there is no error at all. |

Three rules keep the list to what the author actually has to fix:

- **Root cause only.** A file that failed to load is absent from the index, so other files would report its classes as unknown. Errors that name a class declared by such a file are dropped. A class that fails a check is skipped by the later checks, together with every class that extends or composes it. For a body that does not parse, only the parser's first error is reported; the rest is its own recovery. Several errors on exactly the same text keep only the first.
- **The cost of that rule.** An independent error in a class that depends on a failed class is reported on the next run, after the first is fixed. `collect_all.rs` has a test that shows this.
- **Stable order.** Errors are ordered by file, line, column and code, with exact duplicates removed, so the output is the same on every run.

A failed build writes nothing under `out/`.

### Errors: how sure Mint is

Every diagnostic code has a certainty, recorded in `data/errors.json` with the reason for it (D124, D131):

- `definite`: Mint has established what is wrong. The diagnostic carries a fix.
- `probable`: the reported condition is real, but it has several possible causes and Mint cannot tell which (an unknown name, a body that does not parse), or the check is a heuristic that is usually right.
- `possible`: the reported condition may not be a problem at all (for example a write to a field that merely shares its name with a replicated one).

A diagnostic that is not `definite` never carries a fix. It lists the possible causes instead, in the terminal, in `mint explain <code>`, in `docs/ERRORS.md`, and in the editor. Tests enforce this for the catalog, for every diagnostic the fuzzer produces, and for the JSON output.

`mint check --message-format json` prints one document, schema version 2:

```json
{"schema_version": 2, "diagnostics": [{
  "code": "MINT0320", "severity": "error", "message": "unknown name 'heath'",
  "file": "/game/src/Enemy.mint", "line": 12, "column": 9, "generated": false, "related": [],
  "end_column": 14, "certainty": "probable", "applicability": "none",
  "causes": ["the name is misspelled", "the local, member or class has not been declared"]
}]}
```

`end_column` is the column just past the marked text on `line` (equal to `column` when only a position is known). A lint also carries `lint` (`name`, `category`) and `notes` (which setting decided its level). `fix` is present only for `definite` diagnostics; `applicability` is `maybe_incorrect` when there is a fix (written for a person) and `none` otherwise. `machine_applicable` is reserved: no diagnostic carries an exact edit yet. Version 1 was the bare array without the three new fields; the VS Code extension reads both. When luau-lsp reported known type errors in an unmodified vendored library, the document has a third key, `known_vendor`: a list of `{library, file, count, decisions}` (D176). The key is absent otherwise, and the schema version stays 2 because nothing that reads `diagnostics` changes.

### Errors: how they are drawn

`mint_core::render` draws every diagnostic the same way, for `mint build`, `mint check` (including luau-lsp findings mapped back to `.mint` lines) and `mint schema`:

```text
error[MINT0314]: super:Method() is not supported; use super.Method()
 --> src/Child.mint:4:5
  |
4 |     super:Up()
  |     ^^^^^
  |
  = help: use super.Method(...) with a dot

warning[MINT0410]: field 'owner' has no default or assignment in _init
 --> src/Pet.mint:2:1
  |
2 | var owner: string
  | ^^^^^^^^^^^^^^^^^
  |
  = possible causes (Mint cannot tell which applies; check each):
    - the field is read before anything assigns it
    - the field is assigned by a helper function or a parent class, which Mint does not follow
    - the field is deliberately filled in later and its type should be optional
  = note: lint `type::uninitialized-field` is `warn` (the default)

error: 1 error and 1 warning reported
```

A `help` line appears only for a `definite` diagnostic. Colour is used when stderr is a terminal; `NO_COLOR` switches it off and `CLICOLOR_FORCE=1` forces it on. The complete output of seven small projects is pinned in `crates/mint-cli/tests/golden/` (D133).

### Lints: checks whose level the project chooses

A lint is a diagnostic with a level: `allow`, `warn`, `deny` or `forbid`. Everything else Mint reports is a hard error with no level. The registry is `data/lints.json` (code, name, category, stage, default level, rationale); `docs/LINTS.md` and `mint lints` are generated from it. Round 5 added no new checks: the eight lints are the warnings Mint already had.

- Settings, from least to most specific: the lint's default, the preset (`lints = relaxed | default | strict`), the category (`lint.network = deny`), the lint (`lint.yield-in-init = allow`, by name or code), then an inline `-- mint:allow(<lint>, "reason")` for one line or one function.
- `forbid` is `deny` that nothing more specific may lower. An override in `mint.config` and an inline `allow` for a forbidden lint are errors (`MINT0007`).
- Unknown lint, category, level or preset: `MINT0005`, with the nearest known name. Inline directive without a quoted reason: `MINT0006`.
- Presets follow certainty. `strict` makes a lint an error only when Mint is sure (`definite`); `relaxed` switches off the lints that may be false alarms (`possible`).
- Levels are applied in `build::run_stages` after code generation and before anything is written (`lints::apply`). A lint at `deny` stops the build like any error and is reported together with the other errors of that run. Levels are not part of the cache key: changing a level recompiles nothing and changes no generated byte.
- The `type` category holds Mint-only lints. Mint does not type-check Luau: `mint check` runs luau-lsp on the generated code and maps its findings back to `.mint` lines as `Luau.*` diagnostics. `analyzerFlags = LuauSolverV2=true` in `mint.config` forwards Luau flags to luau-lsp unchanged. `typeStrict = true` forwards strict mode the same way, as a base `.luaurc` (D161), and makes a build write `<out>/.luaurc` when it is missing (D177; `storage::ensure_strict_luaurc`, called by the `persist` stage, outside the manifest). The one `type` lint that looks at more than a declaration is `MINT1216`: `validate::replicated_writes` scans client and shared bodies for reads of a replicated System field that is `nil` before readiness (`body::spike::facade_field_reads`), using the same test of the initializer that `emit_project` uses to fill the client facade.

## Round 3 composition and replication

Systems are singleton modules with ordered startup and reverse shutdown; the
bootstrap/manual lifecycle loader owns their registration and cleanup. Components
compile to descriptors, and hosts combine their fields, methods, tags, interfaces
and lifecycle in declared order. `has` creates per-host owned values and forwards
validated public methods. Interfaces produce typed contracts plus runtime markers.
The client binding loader attaches view objects to replicas before Startup/Ready;
view `target` is read-only and cleanup follows replica destruction. The index and
schema graph validate these features before emission; source maps retain the
origin of generated component modules and same-line narrowing shadows.

Replication is server-authoritative reliable table transport, **not a security
boundary**: clients can observe every replicated field, and remote inputs still
need server validation. Heartbeat class-rate accumulators batch due operations;
explicit flush is immediate. The same stats surface holds wall-window per-class
traffic estimates and encoding/apply costs. Estimates are not Roblox wire-byte
measurements; the interest/buffer/unreliable decisions remain measurement-driven
(see [REPLICATION_NEXT.md](REPLICATION_NEXT.md)).

## Runtime and tooling

`Object` manages lifecycle; `Maid` and `Signal` adapt genuine upstream libraries. `Services` is the test seam for Roblox services. The scheduler batches objects by class/event, makes one connection per event, respects dependency order and uses different debug/release error isolation. Startup phases, reactive field instrumentation, tracked tags, pooling and plugin lifecycle hooks are feature-triggered. Pool generations prevent stale scheduled ready work, not stale references retained by callers.

In a debug build every class module records facts about itself (`crates/mint-core/src/explain_facts.rs`: methods with their line ranges and the places in each that can produce nil), and `runtime/Explain.luau` turns an error message from the VM into a report with the `.mint` place and the possible causes among those facts (D162). A release build has neither. `Scheduler`, `Mint`, `Net` and `Binding` reach the engine through one line each (`-- [mint:explain-hook]`) that a debug build rewrites into a require; the run-time codes are `MINT2001` to `MINT2006` (D163). The fourteen runtime lints (`MINT2101` to `MINT2114`, stage `runtime` in `data/lints.json`) use the same device: `Object`, `Replication`, `Mint` and `Net` have one line marked `-- [mint:lint-hook]` that a debug build binds to `Explain.lint`, the build writes the levels from `mint.config` into `Mint/Explain`, and `lints::apply_generated_levels` gives the two reports that generated code makes their level (D164). A release build ignores the levels.

`crates/mint-core` holds parsing, codegen, project graph, schema, maps and plugin loading; `crates/mint-cli` handles builds, diagnostics, watch, mapping and commands. `data/` holds generated API/keyword/diagnostic data. `extension/` uses saved schemas for editor features and a Rojo sourcemap for Roblox trace paths. `tests/`, `scripts/check-*.sh`, `examples/` and `bench/` exercise compiler, runtime, integrations and cost. Studio-specific behavior and the exact pinned environment are explicitly queued in `STUDIO_TODO.md` rather than claimed as tested here.
