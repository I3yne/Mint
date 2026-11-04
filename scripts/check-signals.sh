#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/signals/." "$tmp/"
python3 - "$tmp/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + str(root / 'tools/luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
PATH="$ROOT/tools:$PATH" "$mint" check "$tmp" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
python3 - "$mint" "$tmp" <<'PY_MAP'
from pathlib import Path
import subprocess, sys
mint, root = sys.argv[1], Path(sys.argv[2])
source = (root / 'src/Hero.mint').read_text().splitlines()
out = (root / 'out/shared/Hero.luau').read_text().splitlines()
line = next(i for i, value in enumerate(source) if 'total += value * 100' in value)
column = out[line].index('total') + 1
mapped = subprocess.check_output([mint, 'map', f'{root}/out/shared/Hero.luau:{line + 1}:{column}'], text=True).strip()
assert mapped == f'{root}/src/Hero.mint:{line + 1}:{source[line].index("total") + 1}', mapped
source = (root / 'src/ReactiveUnit.mint').read_text().splitlines()
out = (root / 'out/shared/ReactiveUnit.luau').read_text().splitlines()
line = next(i for i, value in enumerate(source) if 'health -= value' in value)
column = out[line].index('health -=') + 1
mapped = subprocess.check_output([mint, 'map', f'{root}/out/shared/ReactiveUnit.luau:{line + 1}:{column}'], text=True).strip()
assert mapped == f'{root}/src/ReactiveUnit.mint:{line + 1}:{source[line].index("health") + 1}', mapped
PY_MAP
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/signals.rbxlx" >/dev/null
for solver in true false; do
  status=0
  (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/Combatant.luau" "$tmp/out/shared/Hero.luau" "$tmp/out/shared/ReactiveUnit.luau" "$tmp/out/shared/ReactiveChild.luau") > "$tmp/analyze.log" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze.log" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/(SignalPlus.luau .*:(69|73|97|107)|Trove.luau .*:489)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze.log" >&2; exit 1; fi
done
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && "$ROOT/tools/lune" run run.luau)
sed -i 's/mode = release/mode = debug/' "$tmp/mint.config"
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && MINT_TEST_DEBUG=1 "$ROOT/tools/lune" run run.luau) > "$tmp/debug.log" 2>&1 || { cat "$tmp/debug.log" >&2; exit 1; }
grep -q 'suppressed reentrant HealthChanged' "$tmp/debug.log"
# Opt-in read modifier is supported by the new solver; the old solver rejects it.
sed -i 's/useReadModifier = false/useReadModifier = true/' "$tmp/mint.config"
"$mint" build "$tmp" >/dev/null
cat > "$tmp/out/shared/ReadProbe.luau" <<'READ_PROBE'
--!strict
local Unit = require(script.Parent.ReactiveUnit)
local unit = Unit.new()
unit.health = 2
READ_PROBE
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
(cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2=true "$tmp/out/shared/ReadProbe.luau") > "$tmp/read.log" 2>&1 || true
grep -q 'Property health.*read-only' "$tmp/read.log"
if grep -E '/ReactiveUnit.luau .*:[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/read.log"; then exit 1; fi
