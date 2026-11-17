#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ ! -f tools/env.sh ]] || source tools/env.sh
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/mint-target}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_SYSTEM_LIFECYCLE_FIXTURES="$tmp"
cargo test -q -j1 -p mint-core system_lifecycle_project_fixture
for mode in Debug Release; do
  MINT_SYSTEM_BUILD_MODE="$mode" ./tools/lune run tests/runtime/system_bootstrap.fixture.luau
  MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_REAL_VENDOR=1 ./tools/lune run tests/runtime/system_bootstrap.fixture.luau
  MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_REAL_VENDOR=1 MINT_SYSTEM_BUILD_CONTROL=shutdown-error ./tools/lune run tests/runtime/system_bootstrap.fixture.luau
  MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_REAL_VENDOR=1 MINT_SYSTEM_BUILD_CONTROL=timeout ./tools/lune run tests/runtime/system_bootstrap.fixture.luau
  MINT_SYSTEM_BUILD_MODE="$mode" ./tools/lune run tests/runtime/system_client_bootstrap.fixture.luau
  MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_MANUAL=1 MINT_SYSTEM_REAL_VENDOR=1 ./tools/lune run tests/runtime/system_bootstrap.fixture.luau
  MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_MANUAL=1 MINT_SYSTEM_BUILD_CONTROL=manual-failure ./tools/lune run tests/runtime/system_bootstrap.fixture.luau
  MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_MANUAL=1 ./tools/lune run tests/runtime/system_client_bootstrap.fixture.luau
  if MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_MANUAL=1 MINT_SYSTEM_BUILD_CONTROL=manual-layers ./tools/lune run tests/runtime/system_bootstrap.fixture.luau >"$tmp/manual-control" 2>&1; then echo 'manual layers control passed' >&2; exit 1; fi
  grep -F 'startup ordering:' "$tmp/manual-control" >/dev/null || { cat "$tmp/manual-control" >&2; exit 1; }
  if MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_BUILD_CONTROL=cleanup ./tools/lune run tests/runtime/system_client_bootstrap.fixture.luau >"$tmp/client-control" 2>&1; then echo 'client cleanup control passed' >&2; exit 1; fi
  grep -F 'client bootstrap destruction must disconnect maid' "$tmp/client-control" >/dev/null || { cat "$tmp/client-control" >&2; exit 1; }
  cp "$tmp/manual-server-$mode.luau" "$tmp/out/server/MintLifecycle.luau"
  cp "$tmp/manual-client-$mode.luau" "$tmp/out/client/MintLifecycle.luau"
  cp "$tmp/shared-system-$mode.luau" "$tmp/out/shared/SharedSystem.luau"
  cp "$tmp/client-system-$mode.luau" "$tmp/out/client/ClientSystem.luau"
  cp "$tmp/client-bootstrap-$mode.luau" "$tmp/out/client/MintBootstrap.client.luau"
  cp "$tmp/first-$mode.luau" "$tmp/out/server/First.luau"
  cp "$tmp/last-$mode.luau" "$tmp/out/server/Last.luau"
  cp "$tmp/final-$mode.luau" "$tmp/out/server/Final.luau"
  cp "$tmp/ticker-$mode.luau" "$tmp/out/server/Ticker.luau"
  cp "$tmp/bootstrap-$mode.luau" "$tmp/out/server/MintBootstrap.server.luau"
  for solver in true false; do
    status=0
    ./tools/luau-lsp analyze --platform=roblox --defs="$PWD/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/SharedSystem.luau" "$tmp/out/server/First.luau" "$tmp/out/server/Last.luau" "$tmp/out/server/Final.luau" "$tmp/out/server/Ticker.luau" "$tmp/out/server/MintBootstrap.server.luau" "$tmp/out/client/ClientSystem.luau" "$tmp/out/client/MintBootstrap.client.luau" "$tmp/out/server/MintLifecycle.luau" "$tmp/out/client/MintLifecycle.luau" >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|/Mint/vendor/Trove.luau( .*|):489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
  for control in layers scheduler rank; do
    if MINT_SYSTEM_BUILD_MODE="$mode" MINT_SYSTEM_BUILD_CONTROL="$control" ./tools/lune run tests/runtime/system_bootstrap.fixture.luau >"$tmp/control" 2>&1; then echo "control $control passed" >&2; exit 1; fi
    if [[ "$control" == layers ]]; then grep -F 'startup ordering:' "$tmp/control" >/dev/null; else grep -F 'expression and static scheduler handlers must dispatch' "$tmp/control" >/dev/null; fi || { cat "$tmp/control" >&2; exit 1; }
  done
done
echo 'Generated System lifecycle: debug/release and negative controls pass'
