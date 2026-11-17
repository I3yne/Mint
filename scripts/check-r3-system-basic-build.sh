#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
if [[ -f tools/env.sh ]]; then source tools/env.sh; fi
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/mint-target}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_SYSTEM_BUILD_FIXTURES="$tmp"
cargo test -q -j1 -p mint-core system_build_basic_project
for mode in Debug Release; do
  MINT_SYSTEM_BUILD_MODE="$mode" ./tools/lune run tests/runtime/system_build_basic.test.luau
  if MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_BUILD_CONTROL=1 ./tools/lune run tests/runtime/system_build_basic.test.luau >"$tmp/control-$mode" 2>&1; then
    echo "System cross-write control unexpectedly passed ($mode)" >&2; exit 1
  fi
  grep -F 'real project System writes must notify' "$tmp/control-$mode" >/dev/null || { cat "$tmp/control-$mode" >&2; exit 1; }
done
echo 'Basic System project: debug and release pass; cross-write controls fail'
