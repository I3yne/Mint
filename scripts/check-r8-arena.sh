#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/arena"
cp examples/arena/{mint.config,default.project.json} "$tmp/arena/"
cp -R examples/arena/src "$tmp/arena/"
python3 - "$tmp/arena/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import sys
p=Path(sys.argv[1]); root=Path(sys.argv[2])
p.write_text(p.read_text().replace('../../tools/luau-lsp',__import__('shutil').which('luau-lsp')).replace('../../spikes/analyze/globalTypes.d.luau',str(root/'spikes/analyze/globalTypes.d.luau')))
PY
cargo build -q -p mint-cli
for mode in debug release; do
  sed -i '/^mode = /d' "$tmp/arena/mint.config"
  printf '\nmode = %s\n' "$mode" >> "$tmp/arena/mint.config"
  "$mint" check "$tmp/arena" >"$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
  rojo sourcemap "$tmp/arena/default.project.json" --absolute -o "$tmp/arena/map.json" >/dev/null
  rojo build "$tmp/arena/default.project.json" -o "$tmp/arena.rbxlx" >/dev/null
  mapfile -d '' generated < <(find "$tmp/arena/out" -type f -name '*.luau' ! -path '*/Mint/*' -print0)
  for solver in true false; do
    status=0
    (cd "$tmp/arena"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=map.json --formatter=gnu --flag:LuauSolverV2="$solver" "${generated[@]}") >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/(Trove|SignalPlus)\.luau .*: [A-Za-z]+:|out/server/ProbeNarrow.luau:5\.[0-9]+(-[0-9]+\.[0-9]+)?: LocalShadow:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
  "$mint" build "$tmp/arena" --target lune --mode "$mode" >/dev/null
  MINT_ARENA_ROOT="$tmp/arena" lune run tests/runtime/arena_e2e.fixture.luau
  for control in score unit dead range nan origin spam restart-open restart-reset restart-stale no-loss; do
    if MINT_ARENA_ROOT="$tmp/arena" MINT_ARENA_CONTROL="$control" lune run tests/runtime/arena_e2e.fixture.luau >"$tmp/control.log" 2>&1; then echo "arena $control mutation escaped" >&2; exit 1; fi
    case "$control" in
      score) expected='wave clear starts next wave';;
      unit) expected='non-unit direction rejected';;
      dead) expected='dead enemy';;
      range) expected='out-of-range shot rejected';;
      nan) expected='NaN direction is rejected';;
      origin) expected='origin is not an accepted client field';;
      spam) expected='shot rate limit blocks excess';;
      restart-open) expected='Restart is rejected while Playing';;
      restart-reset) expected='restart resets per-player match stats';;
      restart-stale) expected='restart survives its first tick without stale-loss state';;
      no-loss) expected='no-shot match eventually loses';;
    esac
    grep -F "$expected" "$tmp/control.log" >/dev/null || { cat "$tmp/control.log" >&2; exit 1; }
  done
done
echo 'arena debug/release e2e, both analyzers and seven negative-control mutations passed'
