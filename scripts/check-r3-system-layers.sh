#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
lune run tests/runtime/system_layers.test.luau
if R3_LAYERS_CONTROL=1 lune run tests/runtime/system_layers.test.luau >"$tmp/control.log" 2>&1; then
    echo 'System layer control unexpectedly passed' >&2; exit 1
fi
grep -F 'startup order:' "$tmp/control.log" >/dev/null || { cat "$tmp/control.log" >&2; exit 1; }
if R3_LAYERS_CONTROL=clock lune run tests/runtime/system_layers.test.luau >"$tmp/clock.log" 2>&1; then
    echo 'System layer clock control unexpectedly passed' >&2; exit 1
fi
grep -F 'one failure plus one bounded startup warning' "$tmp/clock.log" >/dev/null || { cat "$tmp/clock.log" >&2; exit 1; }
echo 'System startup layers: baseline passes; skipped waits and CPU clock fail'
