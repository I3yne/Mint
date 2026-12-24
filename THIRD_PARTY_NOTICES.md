# Third-party notices

Mint itself is MIT-licensed (see [LICENSE](LICENSE)). It contains or tests against the
following third-party works. Each keeps its own license, and the copies in this
repository are **unmodified** — they are never edited to silence a diagnostic.

## Vendored source

| Work | Version | Location | License |
|---|---|---|---|
| [Trove](https://github.com/Sleitnick/RbxTrove) | 1.8.0 | `vendor/trove/` | MIT — © 2025 Stephen Leitnick ([LICENSE](vendor/trove/LICENSE.md)) |
| [SignalPlus](https://github.com/alindholt/SignalPlus) | 3.7.2 | `vendor/signalplus/` | MIT — © 2025 Alexander Lindholt ([LICENSE](vendor/signalplus/LICENSE)) |
| [Luau](https://github.com/luau-lang/luau) | commit `c0e346edd89066b44dca174c9f54ce84c746a540` | `vendor/luau/` | MIT — © 2019–2025 Roblox Corporation; © 1994–2019 Lua.org, PUC-Rio ([LICENSE](vendor/luau/LICENSE.txt)) |

The Luau sources are the `Common`, `Ast`, `Bytecode`, `Compiler`, `Config`,
`VM` and `Analysis` libraries, vendored so that the optional in-process analysis
engine (Cargo feature `internal-luau`) can link Luau's own `Analysis` library
without downloading it. The vendored files are unmodified; `vendor/luau/CMakeLists.txt`
is a Mint-written build file that only selects those libraries. The normal
build does not compile them.

Trove and SignalPlus are bundled so that generated code can be built and analyzed without a
package-manager round trip. `mint check` reports their upstream analyzer warnings
narrowly and identically to an untouched copy; see D008, D021 and D022 in
[docs/DECISIONS.md](docs/DECISIONS.md). If you replace them with your own copies,
keep the licenses.

## Test fixtures

| Work | Version | Location | License |
|---|---|---|---|
| [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp) Luau TextMate grammar (`Luau.tmLanguage.json`) | 1.70.1 | `extension/src/test/fixtures/` | MIT — © Johnny Morganz |
| [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp) Roblox definitions (`globalTypes.d.luau`) | 1.70.1 | `spikes/analyze/`, copied by `mint init` | MIT — © Johnny Morganz |

The grammar fixture exists so `extension/src/test/grammar.test.ts` can tokenize
real `.mint` files with the **actual** Luau grammar that a user with the Luau
extension installed has, rather than a stand-in. It is test-only: Mint never loads
it at runtime. The extension declares that grammar as a *recommendation*, not a
dependency, and falls back to its own bundled rules when it is absent.

## Tree-sitter grammar for Mint

`tree-sitter-mint/grammar.js` is written for this repository. Its Lua and Luau
statement, expression, number and name rules, and their node names, derive from
two MIT-licensed grammars. The copies are adapted, not unmodified; both
copyright notices are kept in [tree-sitter-mint/LICENSE](tree-sitter-mint/LICENSE).
See D141 in [docs/DECISIONS.md](docs/DECISIONS.md).

| Work | Version | License |
|---|---|---|
| [tree-sitter-luau](https://github.com/tree-sitter-grammars/tree-sitter-luau) | 1.2.0 (commit `a8914d6c`) | MIT — © 2023 Amaan Qureshi |
| [tree-sitter-lua](https://github.com/MunifTanjim/tree-sitter-lua) | 0.0.19 | MIT — © 2021 Munif Tanjim |
| [tree-sitter](https://github.com/tree-sitter/tree-sitter) generated parser and headers (`tree-sitter-mint/src/parser.c`, `src/tree_sitter/*.h`) | 0.25.10 | MIT — © 2018-2024 Max Brunsfeld |

## Rojo sourcemap compatibility

`crates/mint-core/src/rojo_sourcemap.rs` builds a sourcemap in the JSON shape
that [Rojo](https://github.com/rojo-rbx/rojo) (MPL-2.0) writes for
`rojo sourcemap`, so `luau-lsp` can resolve `require` paths without a `rojo`
program. It is an independent implementation written for Mint after observing
Rojo 7.7.1's output; no Rojo source code is copied. Rojo itself remains
MPL-2.0 and is not bundled.

## Build- and test-time tools

These are downloaded by `scripts/setup-tools.sh` into the git-ignored `tools/`
directory; none of their code is committed here.

| Tool | Version | License |
|---|---|---|
| [Rust / cargo](https://www.rust-lang.org) | 1.99.1 | MIT OR Apache-2.0 |
| [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp) | 1.70.1 | MIT |
| [Lune](https://github.com/lune-org/lune) | 0.11.1 | MPL-2.0 |
| [Rojo](https://github.com/rojo-rbx/rojo) | 7.7.1 | MPL-2.0 |
| [tree-sitter](https://github.com/tree-sitter/tree-sitter) generator and its Python binding (`scripts/setup-zed-tools.sh`) | 0.25.10, binding 0.27.0 | MIT |

## Rust dependencies

`Cargo.lock` is committed and pins every crate. License texts are available per
crate from crates.io; run `cargo install --path crates/mint-cli --locked` to build
exactly that set. The implementation plan's dependency list is in
[docs/MINT_IMPLEMENTATION_PLAN.md](docs/MINT_IMPLEMENTATION_PLAN.md).

The Zed extension (`zed/`) is a separate Cargo package with no committed lock
file. Its one direct dependency is `zed_extension_api` 0.7.0 (Apache-2.0).

## npm dependencies

The VS Code extension pins its runtime and development dependencies in
`extension/package-lock.json`. `npm ci` reproduces that set exactly. The only
non-dev dependencies bundled into the VSIX are the extension's own compiled
sources.

The documentation site (`site/`) has one direct dependency,
[VitePress](https://github.com/vuejs/vitepress) 1.6.4 (MIT), pinned exactly in
`site/package.json`; `site/package-lock.json` pins the 173 packages it brings
(by the `license` field of the lock file: 167 MIT, 2 ISC, 2 BSD-3-Clause,
1 BSD-2-Clause, 1 CC0-1.0). None of their code is committed. The built site
contains VitePress's client code and its bundled copy of Vue; it loads no
external font, script or analytics (D169).
