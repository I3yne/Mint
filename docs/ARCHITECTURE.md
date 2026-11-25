# Architecture

Mint is a source-to-source compiler, runtime and editor integration for Roblox Luau. The compiler is not a type checker: luau-lsp checks the generated Luau. `docs/MINT_IMPLEMENTATION_PLAN.md` is the design record; `DECISIONS.md` records implementation choices and known limitations.

## Pipeline

1. Parse `mint.config`, scan source files, parse contextual skeletons and validate the side-aware class/data index, inheritance and dependencies. Plugins contribute validated declarations and templates.
2. Prepass Mint-only body syntax using full-moon tokens, preserving source byte offsets. Parse bodies in synthetic Luau wrappers with full-moon; resolve names lexically, enforce shadow and side rules, and collect non-overlapping edits.
3. Apply edits without reformatting user code. Generated prologues occupy consumed source lines and epilogues follow the original file. Source maps retain line identity and column edit mappings; epilogue diagnostics blame the class header. Public and internal types are separate.
4. Generate per-side files, registries and optional bootstraps. Resolve Roblox require paths through the Rojo project tree. Copy only the transitive runtime/plugin closure in `runtime/manifest.json`; preserve the original vendored Trove and SignalPlus and their licenses. Passthrough Luau remains ordinary Luau.
5. Record schemas, source maps, dependency fingerprints and manifests outside `out/`. Incremental builds invalidate dependencies and remove stale generated files. Watch mode rebuilds on relevant changes.
6. `mint check` runs luau-lsp against the Rojo sourcemap and maps diagnostics back to Mint; JSON is consumed by the VS Code extension. Narrow, documented upstream vendor TypeErrors remain warnings. CLI diagnostics and exit codes distinguish source problems from tool failures.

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

`crates/mint-core` holds parsing, codegen, project graph, schema, maps and plugin loading; `crates/mint-cli` handles builds, diagnostics, watch, mapping and commands. `data/` holds generated API/keyword/diagnostic data. `extension/` uses saved schemas for editor features and a Rojo sourcemap for Roblox trace paths. `tests/`, `scripts/check-*.sh`, `examples/` and `bench/` exercise compiler, runtime, integrations and cost. Studio-specific behavior and the exact pinned environment are explicitly queued in `STUDIO_TODO.md` rather than claimed as tested here.
