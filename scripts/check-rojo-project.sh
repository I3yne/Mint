#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/rojo-project/." "$tmp/"
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint" build "$tmp"
for expected in "$ROOT"/tests/fixtures/rojo-project/golden/*/*/*.luau; do
  rel=${expected#"$ROOT/tests/fixtures/rojo-project/golden/"}
  cmp "$expected" "$tmp/out/$rel"
done
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" --output "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/game.rbxlx" >/dev/null
cd "$tmp"
for solver in true false; do
  report="$tmp/analyze-$solver.log"
  status=0
  "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp"/out/{shared,server,client}/*/*.luau "$tmp"/out/{shared,server,client}/Classes.luau >"$report" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau .*:(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$report" >&2; exit 1; fi
done
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint" build "$tmp" --target lune
"$ROOT/tools/lune" run "$tmp/run.luau"
sed -i 's/registry = eager/registry = lazy/' "$tmp/mint.config"
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint" build "$tmp" --target lune
"$ROOT/tools/lune" run "$tmp/registry-lazy-run.luau"
python3 - "$tmp/out/server/Classes.luau" "$tmp/lazy-isolated.luau" <<'PY'
from pathlib import Path
import sys
registry = Path(sys.argv[1]).read_text()
Path(sys.argv[2]).write_text("""local calls = 0
local require = function(path) calls += 1; return { path = path } end
local function create()
""" + registry + """
end
local registry = create()
assert(calls == 0 and rawget(registry, 'ServerChild') == nil)
local first = registry.ServerChild
assert(calls == 1 and first == registry.ServerChild and calls == 1)
assert(registry.Missing == nil and calls == 1)
print('isolated lazy load-once check passed')
""")
PY
"$ROOT/tools/lune" run "$tmp/lazy-isolated.luau"
for solver in true false; do
  report="$tmp/lazy-$solver.log"
  if ! "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp"/out/{shared,server,client}/Classes.luau >"$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; exit 1; fi
done
sed -i 's/clientWaitForChild = false/clientWaitForChild = true/' "$tmp/mint.config"
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint" build "$tmp"
grep -F 'WaitForChild("SharedContent"):WaitForChild("common"):WaitForChild("ScoreCard") :: ModuleScript' "$tmp/out/client/client/ClientChecker.luau" >/dev/null
