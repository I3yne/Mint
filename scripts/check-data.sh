#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/data/." "$tmp/"
python3 - "$tmp/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + __import__('shutil').which('luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY
"$mint" check "$tmp" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
for expected in "$ROOT"/tests/fixtures/data/golden/*.luau; do
  cmp "$expected" "$tmp/out/shared/$(basename "$expected")"
done
python3 - "$mint" "$tmp" <<'PY_MAP'
from pathlib import Path
import subprocess, sys
mint, root = sys.argv[1], Path(sys.argv[2])
src = (root / 'src/Runner.mint').read_text().splitlines()
out = (root / 'out/shared/Runner.luau').read_text().splitlines()
line = next(i for i, text in enumerate(src) if 'return "waiting"' in text)
column = out[line].index('return') + 1
mapped = subprocess.check_output([mint, 'map', f'{root}/out/shared/Runner.luau:{line+1}:{column}'], text=True).strip()
assert mapped == f'{root}/src/Runner.mint:{line+1}:{src[line].index("return")+1}', mapped
PY_MAP
rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
rojo build "$tmp/default.project.json" -o "$tmp/data.rbxlx" >/dev/null
for solver in true false; do
  report="$tmp/analyze"
  status=0
  (cd "$tmp"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/"{State,Hit,Runner,Snapshot,ReactiveRunner}.luau) > "$report" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau .*:(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$report" >&2; exit 1; fi
done
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && lune run run.luau)
(cd "$tmp" && lune run run-reactive.luau)
sed -i 's/mode = release/mode = debug/' "$tmp/mint.config"
"$mint" check "$tmp" > "$tmp/debug-check.log" 2>&1 || { cat "$tmp/debug-check.log" >&2; exit 1; }
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && MINT_TEST_DEBUG=1 lune run run.luau)
(cd "$tmp" && lune run run-reactive.luau)
# A type error in a generated default must map to its declaration line.
python3 - "$tmp/src/Hit.mint" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); p.write_text(p.read_text().replace('dmg: number = 5', 'dmg: number = "invalid"'))
PY
if "$mint" check "$tmp" > "$tmp/bad.log" 2>&1; then echo 'invalid default unexpectedly passed' >&2; exit 1; fi
grep -F -A1 'error[Luau.TypeError]' "$tmp/bad.log" | grep -F 'Hit.mint:4:1' >/dev/null || { cat "$tmp/bad.log" >&2; exit 1; }
