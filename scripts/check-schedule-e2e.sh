#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/schedule/." "$tmp/"
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
python3 - "$tmp/mint.config" "$ROOT" <<'PY_CONFIG'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + str(root / 'tools/luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY_CONFIG
PATH="$ROOT/tools:$PATH" "$mint" check "$tmp" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
python3 - "$mint" "$tmp" <<'PY_MAP'
from pathlib import Path
import subprocess, sys
mint, root = sys.argv[1], Path(sys.argv[2])
src = (root / 'src/Alpha.mint').read_text().splitlines()
out = (root / 'out/shared/Alpha.luau').read_text().splitlines()
line = next(i for i, value in enumerate(src) if 'table.insert(log' in value)
col = out[line].index('log') + 1
mapped = subprocess.check_output([mint, 'map', f'{root}/out/shared/Alpha.luau:{line + 1}:{col}'], text=True).strip()
assert mapped == f'{root}/src/Alpha.mint:{line + 1}:{src[line].index("log") + 1}', mapped
PY_MAP
grep -F 'Heartbeat = { Beta = 1, Alpha = 2, Gamma = 3,' "$tmp/out/server/MintSchedule.luau" >/dev/null
grep -F 'Heartbeat = { ClientOnly = 1, Beta = 2, Alpha = 3, Gamma = 4,' "$tmp/out/client/MintSchedule.luau" >/dev/null
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/schedule.rbxlx" >/dev/null
for solver in true false; do
  status=0
  (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/"*.luau "$tmp/out/client/ClientOnly.luau" "$tmp/out/shared/Mint/"*.luau) > "$tmp/analyze" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau .*:(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
done
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && "$ROOT/tools/lune" run run.luau)
(cd "$tmp" && MINT_SIDE=client "$ROOT/tools/lune" run run.luau)
sed -i 's/mode = release/mode = debug/' "$tmp/mint.config"
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && MINT_TEST_DEBUG=1 "$ROOT/tools/lune" run run.luau)
(cd "$tmp" && MINT_TEST_DEBUG=1 MINT_SIDE=client "$ROOT/tools/lune" run run.luau)
