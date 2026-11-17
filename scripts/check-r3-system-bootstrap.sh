#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ ! -f tools/env.sh ]] || source tools/env.sh
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/mint-target}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_SYSTEM_LIFECYCLE_FIXTURES="$tmp"
cargo test -q -j1 -p mint-core system_lifecycle_project_fixture
for mode in Debug Release; do
  MINT_SYSTEM_BUILD_MODE="$mode" ./tools/lune run tests/runtime/system_bootstrap.test.luau
  cp "$tmp/first-$mode.luau" "$tmp/out/server/First.luau"
  cp "$tmp/last-$mode.luau" "$tmp/out/server/Last.luau"
  cp "$tmp/bootstrap-$mode.luau" "$tmp/out/server/MintBootstrap.server.luau"
  for solver in true false; do
    status=0
    ./tools/luau-lsp analyze --platform=roblox --defs="$PWD/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/server/First.luau" "$tmp/out/server/Last.luau" "$tmp/out/server/MintBootstrap.server.luau" >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|/Mint/vendor/Trove.luau( .*|):489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
  for control in layers scheduler; do
    if MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_BUILD_CONTROL="$control" ./tools/lune run tests/runtime/system_bootstrap.test.luau >"$tmp/control" 2>&1; then echo "control $control passed" >&2; exit 1; fi
    if [[ "$control" == layers ]]; then grep -F 'startup ordering:' "$tmp/control" >/dev/null; else grep -F 'static scheduler must dispatch' "$tmp/control" >/dev/null; fi || { cat "$tmp/control" >&2; exit 1; }
  done
done
echo 'Generated System lifecycle: debug/release and negative controls pass'
