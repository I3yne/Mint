#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
# Prove the R3 component replication safety spike is discriminating.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
source=tests/runtime/replication.test.luau
lune run "$source" > "$tmp/baseline.log"
python3 - "$source" "$tmp/control.luau" <<'PY'
from pathlib import Path
import sys
text = Path(sys.argv[1]).read_text()
old = 'mark(object, 1) -- host knows hp is bit 1, not bit 0'
assert text.count(old) == 1, 'spike control no longer applies'
Path(sys.argv[2]).write_text(text.replace(old, '-- negative control: omit the host mark'))
PY
if lune run "$tmp/control.luau" > "$tmp/control.log" 2>&1; then
    echo 'R3 spike control unexpectedly passed' >&2; exit 1
fi
for mode in false true; do
    grep -F "FAIL: host function sends an update in debug=$mode" "$tmp/control.log" >/dev/null || {
        cat "$tmp/control.log" >&2; exit 1;
    }
done
echo 'R3 component replication spike: baseline passes and omitted-mark control fails in both modes'
