#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_BINDING_FIXTURES="$tmp"
cargo test -q -p mint-core --test binding_build
for mode in Debug Release; do
  lower=$(printf '%s' "$mode" | tr '[:upper:]' '[:lower:]')
  for name in View MintRemotes EnemyReplica; do diff -u "$ROOT/tests/fixtures/r5-binding-golden/$lower/$name.luau" "$tmp/Lune$mode/$name.luau"; done
done
echo 'generated binding goldens match'
"$ROOT/tools/lune" run tests/runtime/binding.test.luau
"$ROOT/tools/lune" run tests/runtime/binding_generated.fixture.luau
for control in debug-changed ready cleanup; do
  if MINT_BINDING_CONTROL="$control" "$ROOT/tools/lune" run tests/runtime/binding_generated.fixture.luau >"$tmp/control" 2>&1; then echo "binding $control mutation escaped" >&2; exit 1; fi
  echo "binding $control mutation detected"
done
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" --absolute -o "$tmp/sourcemap.json" >/dev/null
for mode in Debug Release; do
  cp "$tmp/Roblox$mode/View.luau" "$tmp/out/client/View.luau"
  cp "$tmp/Roblox$mode/MintRemotes.luau" "$tmp/out/client/MintRemotes.luau"
  cp "$tmp/Roblox$mode/EnemyReplica.luau" "$tmp/out/shared/EnemyReplica.luau"
  for solver in true false; do
    status=0
    (cd "$tmp" && "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=sourcemap.json --formatter=gnu --flag:LuauSolverV2="$solver" out/client/View.luau out/client/MintRemotes.luau out/shared/EnemyReplica.luau out/shared/Mint/Binding.luau) >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|/Mint/vendor/Trove.luau( .*|):489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
done
echo 'generated binding files pass both Roblox analyzers in debug and release'
