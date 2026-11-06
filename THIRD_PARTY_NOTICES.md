# Third-party notices

Mint itself is MIT-licensed (see [LICENSE](LICENSE)). It contains or tests against the
following third-party works. Each keeps its own license, and the copies in this
repository are **unmodified** — they are never edited to silence a diagnostic.

## Vendored source

| Work | Version | Location | License |
|---|---|---|---|
| [Trove](https://github.com/Sleitnick/RbxTrove) | 1.8.0 | `vendor/trove/` | MIT — © 2025 Stephen Leitnick ([LICENSE](vendor/trove/LICENSE.md)) |
| [SignalPlus](https://github.com/alindholt/SignalPlus) | 3.7.2 | `vendor/signalplus/` | MIT — © 2025 Alexander Lindholt ([LICENSE](vendor/signalplus/LICENSE)) |

Both are bundled so that generated code can be built and analyzed without a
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

## Build- and test-time tools

These are downloaded by `scripts/setup-tools.sh` into the git-ignored `tools/`
directory; none of their code is committed here.

| Tool | Version | License |
|---|---|---|
| [Rust / cargo](https://www.rust-lang.org) | 1.99.1 | MIT OR Apache-2.0 |
| [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp) | 1.70.1 | MIT |
| [Lune](https://github.com/lune-org/lune) | 0.11.1 | MPL-2.0 |
| [Rojo](https://github.com/rojo-rbx/rojo) | 7.7.1 | MPL-2.0 |

## Rust dependencies

`Cargo.lock` is committed and pins every crate. License texts are available per
crate from crates.io; run `cargo install --path crates/mint-cli --locked` to build
exactly that set. The implementation plan's dependency list is in
[docs/MINT_IMPLEMENTATION_PLAN.md](docs/MINT_IMPLEMENTATION_PLAN.md).

## npm dependencies

The VS Code extension pins its runtime and development dependencies in
`extension/package-lock.json`. `npm ci` reproduces that set exactly. The only
non-dev dependencies bundled into the VSIX are the extension's own compiled
sources.
