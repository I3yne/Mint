#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
tmpbase=$(mktemp -d); trap 'rm -rf "$tmpbase"' EXIT
for example in basic combat; do
  tmp="$tmpbase/$example"; mkdir -p "$tmp"
  cp -R "$ROOT/examples/$example/." "$tmp/"
  python3 - "$tmp/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
p.write_text(p.read_text().replace('../../tools/luau-lsp', str(root / 'tools/luau-lsp')).replace('../../spikes/analyze/globalTypes.d.luau', str(root / 'spikes/analyze/globalTypes.d.luau')))
PY
  PATH="$ROOT/tools:$PATH" "$mint" check "$tmp" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
  for mode in debug release; do
    "$mint" build "$tmp" --mode "$mode" >/dev/null
    "$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
    "$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/example.rbxlx" >/dev/null
    mapfile -d '' generated < <(find "$tmp/out" -type f -name '*.luau' ! -path '*/Mint/*' -print0)
    for solver in true false; do
      status=0
      (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "${generated[@]}") > "$tmp/analyze.log" 2>&1 || status=$?
      diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze.log" || true)
      unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/Trove.luau .*:489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|/Mint/vendor/SignalPlus.luau .*:(69|73|97|107|174|185|191|206|223|237|242|244|245|254|270|284|288|306|309|323|326|335)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
      if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze.log" >&2; exit 1; fi
    done
    # The Studio probe, driven headlessly, must run before the lune-target build:
    # `--target lune` flattens `out/` (no `out/shared`), and the probe's requires are
    # the Rojo-shaped ones the owner's Studio actually gets. Running it after would
    # test a directory layout no Studio client ever sees.
    if [[ -f "$tmp/studio/probe.test.luau" ]]; then
      (cd "$tmp" && "$ROOT/tools/lune" run studio/probe.test.luau) >/dev/null
    fi
    "$mint" build "$tmp" --target lune --mode "$mode" >/dev/null
    (cd "$tmp" && "$ROOT/tools/lune" run run.luau)
  done
done
