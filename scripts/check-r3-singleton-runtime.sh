#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/runtime" "$tmp/tests/runtime" "$tmp/vendor/signalplus/source"
# `Explain` is read by the runtime-lint section of the test (R9 M4).
cp "$ROOT"/runtime/{Replication,Services,Signal,Explain}.luau "$tmp/runtime/"
cp "$ROOT/tests/runtime/replication.test.luau" "$tmp/tests/runtime/"
cp "$ROOT/vendor/signalplus/source/init.luau" "$tmp/vendor/signalplus/source/"
(cd "$tmp" && lune run tests/runtime/replication.test.luau)
for mutation in order update ready heartbeat id eager-signals snapshot-ready guard early-warning forwarding late-audit ready-api class-rate report-bytes report-timer; do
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
    'eager-signals': ('api[name] = signal', 'api[name] = nil'),
    'snapshot-ready': ('clientSnapshotDone = true\n            index += 1', 'clientSnapshotDone = false\n            index += 1'),
    'guard': ('if protect then\n                local raised = lint("MINT2106", "deny", "replicated singleton fields are read-only', 'if false then\n                local raised = lint("MINT2106", "deny", "replicated singleton fields are read-only'),
    'early-warning': ('if protect and not state.ready and not warnedEarly[key] then', 'if false then'),
    'forwarding': ('singleton.values[field] = new', 'singleton.values[field] = previous'),
    'late-audit': ('if value and not debug then\n        -- Manual setup', 'if false then\n        -- Manual setup'),
    'ready-api': ('api.isReady = function(): boolean return state.ready end', 'api.isReady = nil'),
    'class-rate': ('if not record.destroyed and due and not due[record.class.id] then', 'if false then'),
    'report-bytes': ('metric.bytes += estimate(piece[index], 0)', 'metric.bytes += 0'),
    'report-timer': ('if debug and reportInterval > 0 then', 'if false then'),
}
a, b = changes[mutation]
assert s.count(a) == 1, mutation
p.write_text(s.replace(a, b, 1))
PY
  if (cd "$tmp" && lune run tests/runtime/replication.test.luau >"$tmp/$mutation.log" 2>&1); then
    echo "singleton runtime mutation $mutation unexpectedly passed" >&2; exit 1
  fi
  echo "singleton runtime mutation $mutation detected"
done
