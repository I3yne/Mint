#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
if [[ -f tools/env.sh ]]; then source tools/env.sh; fi
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/mint-target}
export CARGO_BUILD_JOBS=2
command -v cargo >/dev/null || { echo 'Run scripts/setup-tools.sh first.' >&2; exit 2; }
printf '\n== Toolchain ==\n'; rustc --version; cargo --version
pinned=1
[[ $(rustc --version) == "rustc 1.99.1 "* ]] || pinned=0
[[ $(cargo --version) == "cargo 1.99.1 "* ]] || pinned=0
for spec in "luau-lsp:1.70.1" "lune:0.11.1" "rojo:7.7.1"; do
  tool=${spec%:*}; expected=${spec#*:}
  [[ -x tools/$tool ]] && [[ $("tools/$tool" --version) == *"$expected"* ]] || pinned=0
done
# A Git-archive replacement does not verify against registry crate archives.
[[ ! -f .cargo/config.toml ]] || pinned=0
if [[ $pinned == 0 ]]; then
  echo 'NOTICE: missing or unpinned tools / Git-source replacement; this is not a fully pinned verification.' >&2
  if [[ "${MINT_REQUIRE_PINNED_TOOLS:-0}" == 1 ]]; then exit 1; fi
fi
cargo fmt --all -- --check
cargo clippy -j2 --workspace --all-targets -- -D warnings
# The offline Rust distribution intentionally omits rustdoc. There are no doctests.
cargo test -j2 --workspace --lib --bins --tests
before=$(find data -type f -name '*.json' -print0 | sort -z | xargs -0 sha256sum)
python3 scripts/gen-data.py
after=$(find data -type f -name '*.json' -print0 | sort -z | xargs -0 sha256sum)
[[ "$before" == "$after" ]] || { echo 'Generated data was stale; regenerate and review it.' >&2; exit 1; }
if [[ -f tests/runtime/run.luau ]]; then tools/lune run tests/runtime/run.luau; fi
if [[ -f extension/package.json ]]; then (cd extension && npm ci --ignore-scripts && npm test); fi
if [[ -f scripts/check-examples.sh ]]; then bash scripts/check-examples.sh; fi
echo 'All enabled checks passed.'
