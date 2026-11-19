#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_OWNED_FIXTURES="$tmp"
cargo test -q -p mint-core --test owned_build
for mode in Debug Release; do
  golden=$(printf '%s' "$mode" | tr '[:upper:]' '[:lower:]')
  for name in Inventory Hero Knight Marker Pooled; do diff -u "$ROOT/tests/fixtures/r4-owned-golden/$golden/$name.luau" "$tmp/$mode/$name.luau"; done
done
echo 'generated owned debug/release goldens match'
lune run tests/runtime/owned_generated.fixture.luau
if R4_OWNED_CONTROL=1 lune run tests/runtime/owned_generated.fixture.luau >"$tmp/control" 2>&1; then echo 'owned cleanup mutation escaped' >&2; exit 1; fi
grep -F 'owned destroy ordering' "$tmp/control" >/dev/null || { cat "$tmp/control" >&2; exit 1; }
echo 'owned cleanup mutation detected'
rojo sourcemap "$tmp/default.project.json" --absolute -o "$tmp/sourcemap.json" >/dev/null
for mode in Debug Release; do
  cp "$tmp/Roblox$mode/"*.luau "$tmp/out/shared/"
  for solver in true false; do
    status=0
    (cd "$tmp" && luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=sourcemap.json --formatter=gnu --flag:LuauSolverV2="$solver" out/shared/{Inventory,Hero,Knight,Marker,Pooled}.luau) >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|/Mint/vendor/Trove.luau( .*|):489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
done
echo 'generated owned hosts pass both analyzers'
