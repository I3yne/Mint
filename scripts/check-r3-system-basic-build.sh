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
  MINT_SYSTEM_BUILD_MODE="$mode" ./tools/lune run tests/runtime/system_build_basic.fixture.luau
  if MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_BUILD_CONTROL=1 ./tools/lune run tests/runtime/system_build_basic.fixture.luau >"$tmp/control-$mode" 2>&1; then
    echo "System cross-write control unexpectedly passed ($mode)" >&2; exit 1
  fi
  grep -F 'real project System writes must notify' "$tmp/control-$mode" >/dev/null || { cat "$tmp/control-$mode" >&2; exit 1; }
  cp "$tmp/system-$mode.luau" "$tmp/out/shared/Internal.luau"
  cp "$tmp/hero-$mode.luau" "$tmp/out/shared/Hero.luau"
  cat >"$tmp/privacy.luau" <<'LUA'
--!strict
local Score = require('./out/shared/Internal')
print(Score.secret)
Score.new()
LUA
  for solver in true false; do
    status=0
    ./tools/luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/Internal.luau" "$tmp/out/shared/Hero.luau" >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
    ./tools/luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/privacy.luau" >"$tmp/privacy-log" 2>&1 || true
    grep -q "Key 'secret' not found" "$tmp/privacy-log" || { cat "$tmp/privacy-log" >&2; exit 1; }
    grep -q "Key 'new' not found" "$tmp/privacy-log" || { cat "$tmp/privacy-log" >&2; exit 1; }
  done
done
echo 'Basic System project: debug and release pass in Lune and both analyzers; mutation/privacy controls fail'
