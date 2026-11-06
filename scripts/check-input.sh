#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/input/." "$tmp/"
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
python3 - "$tmp/mint.config" "$ROOT" <<'PY_CONFIG'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + str(root / 'tools/luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY_CONFIG
PATH="$ROOT/tools:$PATH" "$mint" check "$tmp" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
for expected in "$ROOT"/tests/fixtures/input/golden/*.luau; do
  cmp "$expected" "$tmp/out/client/$(basename "$expected")"
done
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/input.rbxlx" >/dev/null
for solver in true false; do
  report="$tmp/analyze.log"
  status=0
  (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/client/Controller.luau") > "$report" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau .*:(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|/Mint/vendor/Trove.luau .*:489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$report" >&2; exit 1; fi
done
for mode in release debug; do
  "$mint" build "$tmp" --target lune --mode "$mode" >/dev/null
  (cd "$tmp" && "$ROOT/tools/lune" run run.luau)
  # S21: replay the owner's Studio LocalScript and require paired events only.
  (cd "$tmp" && "$ROOT/tools/lune" run s21_sim.luau)
done
