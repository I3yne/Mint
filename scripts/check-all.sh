#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
if [[ -f tools/env.sh ]]; then source tools/env.sh; fi
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/mint-target}
export CARGO_BUILD_JOBS=2
command -v cargo >/dev/null || { echo 'Run scripts/setup-tools.sh first.' >&2; exit 2; }
printf '\n== Toolchain ==\n'; rustc --version; cargo --version
if [[ -f tools/.fallback.json || -f tools/.binary-fallback.json ]]; then
  echo 'NOTICE: restricted-egress tool fallback active; this is not a fully pinned verification.' >&2
  if [[ "${MINT_REQUIRE_PINNED_TOOLS:-0}" == 1 ]]; then exit 1; fi
fi
cargo fmt --all -- --check
cargo clippy -j2 --workspace --all-targets -- -D warnings
# The offline Rust distribution intentionally omits rustdoc. There are no doctests.
cargo test -j2 --workspace --lib --bins --tests
python3 scripts/gen-data.py
git diff --exit-code -- data
if [[ -f tests/runtime/run.luau ]]; then tools/lune run tests/runtime/run.luau; fi
if [[ -f extension/package.json ]]; then (cd extension && npm ci --ignore-scripts && npm test); fi
if [[ -f scripts/check-examples.sh ]]; then bash scripts/check-examples.sh; fi
echo 'All enabled checks passed.'
