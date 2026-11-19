#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
lune run tests/runtime/scheduler_static.test.luau
if R3_STATIC_CONTROL=1 lune run tests/runtime/scheduler_static.test.luau >"$tmp/control.log" 2>&1; then
  echo 'static error isolation control unexpectedly passed' >&2; exit 1
fi
grep -F 'static failure' "$tmp/control.log" >/dev/null || { cat "$tmp/control.log" >&2; exit 1; }
echo 'static scheduler: baseline passes; removing pcall fails'
