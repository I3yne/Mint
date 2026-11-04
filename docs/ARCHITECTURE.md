# Architecture

Mint is a source-to-source compiler, runtime and editor integration for Roblox Luau. The compiler is not a type checker: luau-lsp checks the generated Luau. `docs/MINT_IMPLEMENTATION_PLAN.md` is the design record; `DECISIONS.md` records implementation choices and known limitations.

## Pipeline

1. Parse `mint.config`, scan source files, parse contextual skeletons and validate the side-aware class/data index, inheritance and dependencies. Plugins contribute validated declarations and templates.
2. Prepass Mint-only body syntax using full-moon tokens, preserving source byte offsets. Parse bodies in synthetic Luau wrappers with full-moon; resolve names lexically, enforce shadow and side rules, and collect non-overlapping edits.
3. Apply edits without reformatting user code. Generated prologues occupy consumed source lines and epilogues follow the original file. Source maps retain line identity and column edit mappings; epilogue diagnostics blame the class header. Public and internal types are separate.
4. Generate per-side files, registries and optional bootstraps. Resolve Roblox require paths through the Rojo project tree. Copy only the transitive runtime/plugin closure in `runtime/manifest.json`; preserve the original vendored Trove and SignalPlus and their licenses. Passthrough Luau remains ordinary Luau.
5. Record schemas, source maps, dependency fingerprints and manifests outside `out/`. Incremental builds invalidate dependencies and remove stale generated files. Watch mode rebuilds on relevant changes.
6. `mint check` runs luau-lsp against the Rojo sourcemap and maps diagnostics back to Mint; JSON is consumed by the VS Code extension. Narrow, documented upstream vendor TypeErrors remain warnings. CLI diagnostics and exit codes distinguish source problems from tool failures.

## Runtime and tooling

`Object` manages lifecycle; `Maid` and `Signal` adapt genuine upstream libraries. `Services` is the test seam for Roblox services. The scheduler batches objects by class/event, makes one connection per event, respects dependency order and uses different debug/release error isolation. Startup phases, reactive field instrumentation, tracked tags, pooling and plugin lifecycle hooks are feature-triggered. Pool generations prevent stale scheduled ready work, not stale references retained by callers.

`crates/mint-core` holds parsing, codegen, project graph, schema, maps and plugin loading; `crates/mint-cli` handles builds, diagnostics, watch, mapping and commands. `data/` holds generated API/keyword/diagnostic data. `extension/` uses saved schemas for editor features and a Rojo sourcemap for Roblox trace paths. `tests/`, `scripts/check-*.sh`, `examples/` and `bench/` exercise compiler, runtime, integrations and cost. Studio-specific behavior and the exact pinned environment are explicitly queued in `STUDIO_TODO.md` rather than claimed as tested here.
