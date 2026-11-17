#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_INTERFACE_FIXTURES="$tmp"
cargo test -q -p mint-core --test interface_build
for mode in Debug Release; do
  golden=$(printf '%s' "$mode" | tr '[:upper:]' '[:lower:]')
  for name in Damageable Hero Knight Living Layer Composite Elite; do diff -u "$ROOT/tests/fixtures/r4-interface-golden/$golden/$name.luau" "$tmp/$mode/$name.luau"; done
done
echo 'generated interface debug/release goldens match'
"$ROOT/tools/lune" run tests/runtime/interface_generated.fixture.luau
if R4_INTERFACE_MARKER_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/interface_generated.fixture.luau >"$tmp/control" 2>&1; then echo 'interface marker mutation escaped' >&2; exit 1; fi
grep -F 'interface recognizes host' "$tmp/control" >/dev/null || { cat "$tmp/control" >&2; exit 1; }
echo 'interface marker mutation detected'
if R4_COMPONENT_INTERFACE_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/interface_generated.fixture.luau >"$tmp/component-control" 2>&1; then echo 'component interface marker mutation escaped' >&2; exit 1; fi
grep -F 'component interface recognizes host' "$tmp/component-control" >/dev/null || { cat "$tmp/component-control" >&2; exit 1; }
echo 'component interface marker mutation detected'
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" --absolute -o "$tmp/sourcemap.json" >/dev/null
for mode in Debug Release; do
  cp "$tmp/Roblox$mode/"*.luau "$tmp/out/shared/"
  for solver in true false; do
    status=0
    (cd "$tmp" && "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=sourcemap.json --formatter=gnu --flag:LuauSolverV2="$solver" out/shared/{Damageable,Hero,Knight,Living,Layer,Composite,Elite}.luau) >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
done
echo 'generated interface hosts pass both analyzers'
