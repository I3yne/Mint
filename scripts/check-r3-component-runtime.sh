#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
lune run tests/runtime/component_composition.fixture.luau
if R3_COMPONENT_CONTROL=1 lune run tests/runtime/component_composition.fixture.luau >"$tmp/control.log" 2>&1; then
  echo 'component reverse destroy control unexpectedly passed' >&2; exit 1
fi
grep -F 'assertion failed' "$tmp/control.log" >/dev/null || { cat "$tmp/control.log" >&2; exit 1; }
echo 'component runtime: reverse-destroy mutation detected'
if R3_COMPONENT_SCHEDULE_CONTROL=1 lune run tests/runtime/component_composition.fixture.luau >"$tmp/schedule-control.log" 2>&1; then
  echo 'component scheduler ordering control unexpectedly passed' >&2; exit 1
fi
grep -F 'assertion failed' "$tmp/schedule-control.log" >/dev/null || { cat "$tmp/schedule-control.log" >&2; exit 1; }
echo 'component scheduler-order mutation detected'
if R4_INTERFACE_CONTROL=1 lune run tests/runtime/component_composition.fixture.luau >"$tmp/interface-control.log" 2>&1; then
  echo 'interface marker isolation control unexpectedly passed' >&2; exit 1
fi
grep -F 'subclass markers must not mutate parent' "$tmp/interface-control.log" >/dev/null || { cat "$tmp/interface-control.log" >&2; exit 1; }
echo 'interface marker isolation mutation detected'
