#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/runtime" "$tmp/tests/runtime" "$tmp/vendor/signalplus/source"
cp "$ROOT"/runtime/{Replication,Services,Signal}.luau "$tmp/runtime/"
cp "$ROOT/tests/runtime/replication.test.luau" "$tmp/tests/runtime/"
cp "$ROOT/vendor/signalplus/source/init.luau" "$tmp/vendor/signalplus/source/"
(cd "$tmp" && "$ROOT/tools/lune" run tests/runtime/replication.test.luau)
for mutation in order update ready heartbeat id; do
  cp "$ROOT/runtime/Replication.luau" "$tmp/runtime/Replication.luau"
  python3 - "$tmp/runtime/Replication.luau" "$mutation" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); s = p.read_text(); mutation = sys.argv[2]
changes = {
    'order': ('if record.singleton and not record.destroyed then pending[#pending + 1] = record.id end', 'if false and record.singleton then pending[#pending + 1] = record.id end'),
    'update': ('out[#out + 1] = UPDATE\n                out[#out + 1] = id', 'out[#out + 1] = CREATE\n                out[#out + 1] = id'),
    'ready': ('if players[player] then return end', 'if false then return end'),
    'heartbeat': ('if state.syncing then sendSnapshotChunk(player, state) end', 'if false then sendSnapshotChunk(player, state) end'),
    'id': ('local SINGLETON_ID_BASE = 4294967296', 'local SINGLETON_ID_BASE = 2147483648'),
}
a, b = changes[mutation]
assert s.count(a) == 1, mutation
p.write_text(s.replace(a, b, 1))
PY
  if (cd "$tmp" && "$ROOT/tools/lune" run tests/runtime/replication.test.luau >"$tmp/$mutation.log" 2>&1); then
    echo "singleton runtime mutation $mutation unexpectedly passed" >&2; exit 1
  fi
  echo "singleton runtime mutation $mutation detected"
done
