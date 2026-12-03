#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
cd "$(dirname "$0")/.."
ROOT=$PWD
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R tests/fixtures/r3-system-golden/. "$tmp/"
cargo build -q -j1 -p mint-cli
for mode in debug release; do
  "$mint" build "$tmp" --target lune --mode "$mode" >/dev/null
  while IFS= read -r -d '' expected; do
    rel=${expected#"$tmp/golden/$mode/"}
    cmp "$expected" "$tmp/out/$rel"
  done < <(find "$tmp/golden/$mode" -type f -name '*.luau' -print0)
  for solver in true false; do
    status=0
    luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/server/"{First,Last,Ticker,Final}.luau "$tmp/out/client/ClientSystem.luau" "$tmp/out/shared/"{SharedSystem,State}.luau >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:|/Mint/vendor/Trove.luau( .*|):489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
  python3 - "$mint" "$tmp" <<'PY'
from pathlib import Path
import subprocess, sys
mint, root = sys.argv[1], Path(sys.argv[2])
src = (root / 'src/First.mint').read_text().splitlines()
out = (root / 'out/server/First.luau').read_text().splitlines()
for needle in ['score += value', 'return "waiting"', 'trace ..= "ready-end,"']:
    line = next(i for i, text in enumerate(src) if needle in text)
    token = 'return' if needle.startswith('return') else ('score' if needle.startswith('score') else 'trace')
    # Reactive insertion can add instrumentation before the original assignment.
    column = out[line].find('First.' + token) if token != 'return' else out[line].find(token)
    assert column >= 0, (needle, out[line])
    column += len('First.') if token != 'return' else 0
    mapped = subprocess.check_output([mint, 'map', f'{root}/out/server/First.luau:{line+1}:{column+1}'], text=True).strip()
    expected = f'{root}/src/First.mint:{line+1}:{src[line].index(token)+1}'
    assert mapped == expected, (needle, mapped, expected)
PY
done
# Mutating a generated static assignment must invalidate its checked-in golden.
python3 - "$tmp/out/server/First.luau" <<'PY_MUTATE'
from pathlib import Path
import sys
p = Path(sys.argv[1]); s = p.read_text(); assert 'First.score += value' in s
p.write_text(s.replace('First.score += value', 'First.score -= value', 1))
PY_MUTATE
if cmp -s "$tmp/golden/release/server/First.luau" "$tmp/out/server/First.luau"; then echo 'golden mutation unexpectedly passed' >&2; exit 1; fi
echo 'System goldens: debug/release, both solvers, source maps and mutation control pass'
