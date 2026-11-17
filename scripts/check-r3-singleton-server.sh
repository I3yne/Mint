#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
[[ ! -f tools/env.sh ]] || source tools/env.sh
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/mint-target} CARGO_BUILD_JOBS=1
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R tests/fixtures/r3-singleton/. "$tmp/"
cargo build -q -j1 -p mint-cli
for mode in debug release; do
  "$CARGO_TARGET_DIR/debug/mint" build "$tmp" --target lune --mode "$mode" >/dev/null
  MINT_SINGLETON_PROJECT="$tmp" MINT_SINGLETON_MODE="$mode" tools/lune run tests/runtime/replication.test.luau
  for mutation in own cross explicit system; do
    if MINT_SINGLETON_PROJECT="$tmp" MINT_SINGLETON_MODE="$mode" MINT_SINGLETON_MUTATION="$mutation" tools/lune run tests/runtime/replication.test.luau >"$tmp/control.log" 2>&1; then
      echo "$mode $mutation marker mutation unexpectedly passed" >&2; exit 1
    fi
    if [[ "$mutation" == system ]]; then
      grep -q 'cross-System write sends update' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    elif [[ "$mutation" == explicit ]]; then
      grep -q 'explicit replicate marks aliased table write' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    else
      grep -q 'scalar and table fields both marked' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    fi
  done
  echo "$mode singleton own/cross/explicit/System mark mutations detected"
  # Analyze the real Roblox-target output with its Rojo sourcemap.
  "$CARGO_TARGET_DIR/debug/mint" build "$tmp" --mode "$mode" >/dev/null
  tools/rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
  for solver in true false; do
    status=0
    (cd "$tmp" && "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/server/World.luau" "$tmp/out/server/Worker.luau" "$tmp/out/server/Helper.luau") >"$tmp/analyze.log" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze.log" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze.log" >&2; exit 1; fi
  done
done
