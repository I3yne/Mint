#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_NARROW_FIXTURES="$tmp"
cargo test -q -p mint-core --test narrowing_build
rojo sourcemap "$tmp/default.project.json" --absolute -o "$tmp/sourcemap.json" >/dev/null
for mode in Debug Release; do
 lower=$(printf '%s' "$mode" | tr '[:upper:]' '[:lower:]')
 diff -u "$ROOT/tests/fixtures/r7-narrowing-golden/$lower/Example.luau" "$tmp/$mode/Example.luau"
 cp "$tmp/$mode/"*.luau "$tmp/out/shared/"
 for solver in true false; do
  status=0
  (cd "$tmp" && luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=sourcemap.json --formatter=gnu --flag:LuauSolverV2="$solver" out/shared/{Example,Enemy,Damageable,Observer,Watcher}.luau) >"$tmp/analyze" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|/Mint/vendor/Trove.luau( .*|):489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|out/shared/Example.luau:(4|6)\.[0-9]+(-[0-9]+\.[0-9]+)?: LocalShadow:|out/shared/(Observer|Watcher).luau:5\.[0-9]+(-[0-9]+\.[0-9]+)?: LocalShadow:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
 done
done
# Mutation: remove the inserted shadows; the union includes nil, so member access
# must become a type error. This guards against merely checking emitted text.
python3 - "$tmp/out/shared/Example.luau" <<'PYCONTROL'
from pathlib import Path
import sys
p = Path(sys.argv[1]); s = p.read_text()
s = s.replace(" local x = x :: Enemy;", "").replace(" local x = x :: Damageable;", "")
p.write_text(s)
PYCONTROL
(cd "$tmp" && luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=sourcemap.json --formatter=gnu --flag:LuauSolverV2=true out/shared/Example.luau) >"$tmp/control" 2>&1 || true
if ! grep -E 'Example.luau.*TypeError:' "$tmp/control" >/dev/null; then cat "$tmp/control" >&2; echo 'narrowing analyzer mutation escaped' >&2; exit 1; fi
printf 'Narrowing debug/release passes both Roblox analyzers; mutation detected\n' 
