# full-moon parser compatibility gate

Mint parses every function body with full-moon 3.0.0 after the Mint prepass. A
failure is **MINT0301**, with a `.mint` source location and a suggestion to put
unsupported syntax in a plain `.luau` module. Mint never emits an unparsed body.

## Parser builds differ; counts below are snapshots, not constants

Mint links `full_moon = "=3.0.0"` from crates.io. The crates.io 3.0.0 archive
was published from `Kampfkarren/full-moon` commit
`83b6f2957ed63132abcb270dd6f75e685273c02b` ("3.0.0 CHANGELOG", 2026-10-01),
which already contains the "If local const" commit. The sandbox's historical
Git-source reconstruction of "3.0.0" (D003) pinned commit `60f02d5`, which had
only bumped the version string to 3.0.0 and predated that change, so it
rejected `if local` — conformance pass counts measured there do not transfer to the
published crate. The published 3.0.0 accepts more than older same-versioned
revisions, and future parsers may accept more still; conformance pass counts
are a property of one parser build in one environment, never a repo constant.
`scripts/bootstrap-offline.py` now reconstructs full-moon from the publish
commit, and its vendor override is opt-in (`MINT_SANDBOX_OFFLINE=1`), so the
sandbox approximation matches the real crate again.

## Classification of the feasibility corpus failures

Reproduced 2026-11-03 in the sandbox (reconstructed full-moon at `60f02d5`)
using `Roblox/luau` commit `e3275c20972d97fd5b230b89b742770064004256` and
luau-lsp 1.70.1 `analyze --platform=standard --formatter=gnu` as the parser
oracle. “Accepted” means **no `SyntaxError`**; analyzer type and lint
diagnostics are not evidence of a syntax rejection. The sandbox scan produced
49/58; the original feasibility scan reported 50/58 (see
`docs/feasibility-report.md`). The one-file difference is `iflocal.luau`,
which only the sandbox reconstruction rejected. With the published crates.io
3.0.0, `iflocal.luau` parses, so the same scan is expected to score one file
higher on a normal machine.

| Conformance file | reconstructed 3.0.0 (sandbox) | published crates.io 3.0.0 | luau-lsp parser | Classification |
|---|---|---|---|---|
| `classes.luau` | rejects `class Point` | rejects (same tokenizer/parser for this syntax) | SyntaxError on `class` | Not a confirmed gap in this oracle/version. |
| `jit_inliner.luau` | rejects `class InlinedPoint` | rejects | SyntaxError on `class` | Not a confirmed gap in this oracle/version. |
| `whilelocal.luau` | rejects `while local x = ... do` | rejects | SyntaxError on `local` | Not a confirmed gap in this oracle/version. |
| `iflocal.luau` | rejected `if local x = ... then` | **accepts** | no SyntaxError | **Gap closed in the published crate.** Mint resolves `if local`/`if const` (and `elseif`/if-expression forms) bindings as locals scoped to their branch; see `body::tests::if_condition_bindings_behave_like_branch_locals`. Minimal fixture kept: `fixtures/parser-gaps/iflocal.luau`. |
| `integers.luau` | rejects `123i` integer suffix | rejects (verified) | no SyntaxError; type diagnostics present | **Real syntax gap** (both 3.0.0 trees). Minimal regression: `fixtures/parser-gaps/integer.luau`. |
| `integers_regspill.luau` | rejects integer suffix | rejects | no SyntaxError; type/lint diagnostics present | Same integer-literal gap. |
| `native_integer_spills.luau` | rejects integer suffix | rejects | no SyntaxError | Same integer-literal gap. |
| `literals.luau` | source cannot be read as UTF-8 by Rust | same | no SyntaxError on analyzer input | Encoding/input limitation, not classified as a Rust parser syntax gap. |
| `pm.luau` | source cannot be read as UTF-8 by Rust | same | no SyntaxError on analyzer input | Encoding/input limitation, not classified as a Rust parser syntax gap. |

Minimal examples live in `crates/mint-core/tests/fixtures/parser-gaps/`. The
`known_gap_*` tests are deliberately tolerant of which parser build is
linked: while a parser rejects a fixture they assert Mint's MINT0301 gate;
once a parser accepts it they print “gap closed on this parser” and pass —
run them with `cargo test -- --nocapture` to see which branch your parser
takes. The analyzer is run against these examples by
`scripts/check-slice.sh`. Non-UTF-8 `.mint` files currently fail input
reading (`MINT0002`); Luau byte strings should be expressed using escapes.
The feasibility spike also found `goto` unsupported; it remains an explicit
parser limitation (Luau itself has no `goto`), not silently accepted code.
Class syntax and `while local` can be revisited when the analyzer supports
them.
