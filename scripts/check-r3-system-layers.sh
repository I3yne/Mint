#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
"$ROOT/tools/lune" run tests/runtime/system_layers.test.luau
if R3_LAYERS_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/system_layers.test.luau >"$tmp/control.log" 2>&1; then
    echo 'System layer control unexpectedly passed' >&2; exit 1
fi
grep -F 'system_layers.test' "$tmp/control.log" >/dev/null || { cat "$tmp/control.log" >&2; exit 1; }
echo 'System startup layers: baseline passes; skipping waits fails'
