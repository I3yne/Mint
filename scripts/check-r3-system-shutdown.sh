#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
"$ROOT/tools/lune" run tests/runtime/system_shutdown.test.luau
if R3_SHUTDOWN_CONTROL=order "$ROOT/tools/lune" run tests/runtime/system_shutdown.test.luau >"$tmp/control.log" 2>&1; then
  echo 'System shutdown ordering control unexpectedly passed' >&2; exit 1
fi
grep -F 'base,dep-start,broken,dep-end' "$tmp/control.log" >/dev/null || { cat "$tmp/control.log" >&2; exit 1; }
if R3_SHUTDOWN_CONTROL=timeout "$ROOT/tools/lune" run tests/runtime/system_shutdown.test.luau >"$tmp/timeout.log" 2>&1; then
  echo 'System shutdown timeout control unexpectedly passed' >&2; exit 1
fi
grep -F 'timeout negative control: guard missing' "$tmp/timeout.log" >/dev/null || { cat "$tmp/timeout.log" >&2; exit 1; }
echo 'System shutdown: baseline passes; forward ordering and missing timeout fail'
