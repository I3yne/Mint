# Architecture

## Source-to-source pipeline
1. Parse config and index all class skeletons (name, side, parent, members, dependencies).
2. Prepass body-only Mint syntax with full-moon tokens, preserving byte offsets and line numbers.
3. Wrap each body in a synthetic Luau function, parse with pinned full-moon, and resolve names using lexical scope and the project index.
4. Accumulate non-overlapping text edits; never pretty-print user code.
5. Apply edits, place generated code only on consumed lines/prologue/epilogue, and emit maps outside `out/`.
6. Build per-side output, dependency-closed runtime, registry/bootstrap, and a manifest; Rojo maps these to Roblox.
7. Run luau-lsp against generated Luau and map GNU diagnostics back to Mint.

The compiler is not a type checker. Public exported types and internal types are distinct. The runtime accesses Roblox services through a mockable Services module. See the authoritative implementation plan for binding semantics.
