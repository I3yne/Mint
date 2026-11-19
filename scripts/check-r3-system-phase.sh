#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
lune run tests/runtime/system_phase_integration.test.luau
if R3_PHASE_CONTROL=1 lune run tests/runtime/system_phase_integration.test.luau >"$tmp/control" 2>&1; then
    echo 'System phase integration control unexpectedly passed' >&2; exit 1
fi
grep -F 'ordinary Startup must run concurrently' "$tmp/control" >/dev/null || { cat "$tmp/control" >&2; exit 1; }
echo 'System phase integration: omitted-layers control fails'
