#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/startup/." "$tmp/"
python3 - "$tmp/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + str(root / 'tools/luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
PATH="$ROOT/tools:$PATH" "$mint" check "$tmp" > "$tmp/check" 2>&1 || { cat "$tmp/check" >&2; exit 1; }
python3 - "$mint" "$tmp" <<'PY_MAP'
from pathlib import Path
import subprocess, sys
mint, root = sys.argv[1], Path(sys.argv[2])
source = (root / 'src/Alpha.mint').read_text().splitlines()
out = (root / 'out/shared/Alpha.luau').read_text().splitlines()
line = next(i for i, text in enumerate(source) if 'Recorder.Record("alpha-startup")' in text)
col = out[line].index('Recorder') + 1
mapped = subprocess.check_output([mint, 'map', f'{root}/out/shared/Alpha.luau:{line+1}:{col}'], text=True).strip()
assert mapped == f'{root}/src/Alpha.mint:{line+1}:{source[line].index("Recorder")+1}', mapped
PY_MAP
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/startup.rbxlx" >/dev/null
for solver in true false; do
  status=0
  (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/"*.luau "$tmp/out/shared/Mint/"*.luau "$tmp/out/server/MintBootstrap.server.luau" "$tmp/out/client/MintBootstrap.client.luau") > "$tmp/analyze" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/(SignalPlus.luau .*:(69|73|97|107)|Trove.luau .*:489)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
done
# Debug traces every phase/handler; release is silent but must keep the order.
for mode in debug release; do
  for registry in eager lazy; do
    sed -i -E "s/registry = (eager|lazy)/registry = $registry/" "$tmp/mint.config"
    "$mint" build "$tmp" --target lune --mode "$mode" >/dev/null
    (cd "$tmp" && MINT_STARTUP_TRACE="${mode}" "$ROOT/tools/lune" run run.luau)
  done
done
# The client bootstrap must proceed when its root exists and warn (not hang)
# when it is missing; it is analyzer-checked elsewhere but never executed.
"$mint" build "$tmp" --target lune --mode debug >/dev/null
(cd "$tmp" && "$ROOT/tools/lune" run "$ROOT/tests/fixtures/startup/client_boot.luau")
sed -i 's/bootstrap = true/bootstrap = false/' "$tmp/mint.config"
"$mint" build "$tmp" --target lune --mode debug >/dev/null
(cd "$tmp" && MINT_MANUAL_STARTUP=1 "$ROOT/tools/lune" run run.luau)
