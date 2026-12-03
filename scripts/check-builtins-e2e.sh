#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/builtins/." "$tmp/"
python3 - "$tmp/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + __import__('shutil').which('luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY
"$mint" check "$tmp" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
for expected in "$ROOT"/tests/fixtures/builtins/golden/*.luau; do
  cmp "$expected" "$tmp/out/shared/$(basename "$expected")"
done
rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
rojo build "$tmp/default.project.json" -o "$tmp/builtins.rbxlx" >/dev/null
for solver in true false; do
  report="$tmp/analyze"
  if ! (cd "$tmp"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/Helpers.luau") > "$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; exit 1; fi
done
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && lune run run.luau)
