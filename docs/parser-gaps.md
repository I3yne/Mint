# full-moon parser compatibility gate

Mint parses every function body with full-moon 3.0.0 after the Mint prepass. A
failure is **MINT0301**, with a `.mint` source location and a suggestion to put
unsupported syntax in a plain `.luau` module. Mint never emits an unparsed body.

## Classification of the feasibility corpus failures

Reproduced 2026-11-03 using `Roblox/luau` commit
`e3275c20972d97fd5b230b89b742770064004256`, exact source snapshot under
`tests/conformance`, and luau-lsp 1.70.1 `analyze --platform=standard
--formatter=gnu` as the parser oracle. “Accepted” below means **no
`SyntaxError`**; analyzer type and lint diagnostics are not evidence of a
syntax rejection. The sandbox Cargo registry replacement uses the documented
Git-source full-moon 3.0.0 reconstruction (D003), not a verified crates.io
archive. The original feasibility evidence text is absent from this checkout,
so we reproduced the scan rather than inventing its eight filenames. The
reproduction produced **49/58**, nine failures rather than the historical
50/58; `iflocal.luau` is the additional failure in this environment.

| Conformance file | full-moon result | luau-lsp parser | Classification |
|---|---|---|---|
| `classes.luau` | rejects `class Point` | SyntaxError on `class` | Not a confirmed gap in this oracle/version. |
| `jit_inliner.luau` | rejects `class InlinedPoint` | SyntaxError on `class` | Not a confirmed gap in this oracle/version. |
| `whilelocal.luau` | rejects `while local x = ... do` | SyntaxError on `local` | Not a confirmed gap in this oracle/version. |
| `iflocal.luau` | rejects `if local x = ... then` | no SyntaxError | **Real syntax gap**. Minimal regression: `fixtures/parser-gaps/iflocal.luau`. |
| `integers.luau` | rejects `123i` integer suffix | no SyntaxError; type diagnostics present | **Real syntax gap**. Minimal regression: `fixtures/parser-gaps/integer.luau`. |
| `integers_regspill.luau` | rejects integer suffix | no SyntaxError; type/lint diagnostics present | Same integer-literal gap. |
| `native_integer_spills.luau` | rejects integer suffix | no SyntaxError | Same integer-literal gap. |
| `literals.luau` | source cannot be read as UTF-8 by Rust | no SyntaxError on analyzer input | Encoding/input limitation, not classified as a Rust parser syntax gap. |
| `pm.luau` | source cannot be read as UTF-8 by Rust | no SyntaxError on analyzer input | Encoding/input limitation, not classified as a Rust parser syntax gap. |

Minimal examples live in `crates/mint-core/tests/fixtures/parser-gaps/` and the
`known_gap_*` tests assert the rejection and parser gate; the analyzer is run
against these examples by `scripts/check-slice.sh`. Non-UTF-8 `.mint` files
currently fail input reading (`MINT0002`); Luau byte strings should be expressed
using escapes. The feasibility spike also found `goto` unsupported; it remains
an explicit parser limitation, not silently accepted code. Class syntax and
`while local` can be revisited when the analyzer supports them.
