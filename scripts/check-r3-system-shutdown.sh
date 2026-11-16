#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
"$ROOT/tools/lune" run tests/runtime/system_shutdown.test.luau
if R3_SHUTDOWN_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/system_shutdown.test.luau >"$tmp/control.log" 2>&1; then
  echo 'System shutdown ordering control unexpectedly passed' >&2; exit 1
fi
grep -F 'system_shutdown.test' "$tmp/control.log" >/dev/null || { cat "$tmp/control.log" >&2; exit 1; }
echo 'System shutdown: baseline passes; forward ordering fails'
