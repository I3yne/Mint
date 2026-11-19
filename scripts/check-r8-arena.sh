#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
source tools/env.sh
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/arena"
cp examples/arena/{mint.config,default.project.json} "$tmp/arena/"
cp -R examples/arena/src "$tmp/arena/"
python3 - "$tmp/arena/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import sys
p=Path(sys.argv[1]); root=Path(sys.argv[2])
p.write_text(p.read_text().replace('../../tools/luau-lsp',str(root/'tools/luau-lsp')).replace('../../spikes/analyze/globalTypes.d.luau',str(root/'spikes/analyze/globalTypes.d.luau')))
PY
cargo build -q -p mint-cli
mint="$CARGO_TARGET_DIR/debug/mint"
for mode in debug release; do
  sed -i '/^mode = /d' "$tmp/arena/mint.config"
  printf '\nmode = %s\n' "$mode" >> "$tmp/arena/mint.config"
  "$mint" check "$tmp/arena" >"$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
  "$ROOT/tools/rojo" sourcemap "$tmp/arena/default.project.json" --absolute -o "$tmp/arena/map.json" >/dev/null
  "$ROOT/tools/rojo" build "$tmp/arena/default.project.json" -o "$tmp/arena.rbxlx" >/dev/null
  mapfile -d '' generated < <(find "$tmp/arena/out" -type f -name '*.luau' ! -path '*/Mint/*' -print0)
  for solver in true false; do
    status=0
    (cd "$tmp/arena"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=map.json --formatter=gnu --flag:LuauSolverV2="$solver" "${generated[@]}") >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/(Trove|SignalPlus)\.luau .*: [A-Za-z]+:|out/server/ProbeNarrow.luau:5\.[0-9]+(-[0-9]+\.[0-9]+)?: LocalShadow:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
  "$mint" build "$tmp/arena" --target lune --mode "$mode" >/dev/null
  MINT_ARENA_ROOT="$tmp/arena" "$ROOT/tools/lune" run tests/runtime/arena_e2e.fixture.luau
  if MINT_ARENA_ROOT="$tmp/arena" MINT_ARENA_CONTROL=score "$ROOT/tools/lune" run tests/runtime/arena_e2e.fixture.luau >"$tmp/control" 2>&1; then echo 'arena scoring mutation escaped' >&2; exit 1; fi
  grep -F 'damage and score reach clients' "$tmp/control" >/dev/null || { cat "$tmp/control" >&2; exit 1; }
done
echo 'arena debug/release e2e, Rojo and both analyzers passed; scoring mutation detected'
