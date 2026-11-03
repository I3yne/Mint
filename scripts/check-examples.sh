#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/examples/basic/." "$tmp/"
python3 - "$tmp/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('../../tools/luau-lsp', str(root / 'tools/luau-lsp')).replace('../../spikes/analyze/globalTypes.d.luau', str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
PATH="$ROOT/tools:$PATH" "$mint" check "$tmp"
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/example.rbxlx" >/dev/null
"$mint" build "$tmp" --target lune
"$ROOT/tools/lune" run "$tmp/run.luau"
