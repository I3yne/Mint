#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R tests/fixtures/r3-system-cycle/. "$tmp/"
cargo build -q -j1 -p mint-cli
if "$mint" build "$tmp" --target lune --verbose >"$tmp/error" 2>&1; then echo 'cycle build unexpectedly passed' >&2; exit 1; fi
grep -F 'error[MINT0601]: cyclic class imports: Alpha -> Beta -> Alpha' "$tmp/error" >/dev/null
grep -F '/src/Beta.mint:2:11' "$tmp/error" >/dev/null
grep -F 'split shared state into a third System or module, or communicate by signal' "$tmp/error" >/dev/null
[[ ! -d "$tmp/out" || -z "$(find "$tmp/out" -type f -print -quit)" ]] || { echo 'cycle wrote output' >&2; exit 1; }
# Remove one edge: this must compile, proving the diagnostic is tied to the cycle.
python3 - "$tmp/src/Beta.mint" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); s = p.read_text(); assert '    Alpha.Ping()' in s
p.write_text(s.replace('    Alpha.Ping()', '    print("edge removed")'))
PY
"$mint" build "$tmp" --target lune --verbose >"$tmp/acyclic"
grep -F '  layer 1: Beta' "$tmp/acyclic" >/dev/null
grep -F '  layer 2: Alpha' "$tmp/acyclic" >/dev/null
echo 'System cycle: MINT0601 path/location/fix and removed-edge control pass'
