#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_COMPONENT_BUILD_FIXTURES="$tmp" CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-1}
cargo test -q -p mint-core --test component_build
for mode in Debug Release; do
  golden=$(printf '%s' "$mode" | tr '[:upper:]' '[:lower:]')
  for name in Inner Outer Hero Knight Pooled; do
    diff -u "$ROOT/tests/fixtures/r3-component-golden/$golden/$name.luau" "$tmp/$mode/$name.luau"
  done
done
echo 'component debug/release goldens match'
"$ROOT/tools/lune" run tests/runtime/component_generated.fixture.luau
if R3_COMPONENT_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/component_generated.fixture.luau >"$tmp/control.log" 2>&1; then
  echo 'generated reactive mutation unexpectedly passed' >&2; exit 1
fi
grep -F 'Ignore' "$tmp/control.log" >/dev/null || { cat "$tmp/control.log" >&2; exit 1; }
echo 'generated reactive mutation detected'
if R3_HOST_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/component_generated.fixture.luau >"$tmp/host-control.log" 2>&1; then
  echo 'generated host lifecycle mutation unexpectedly passed' >&2; exit 1
fi
grep -F 'assertion failed' "$tmp/host-control.log" >/dev/null || { cat "$tmp/host-control.log" >&2; exit 1; }
echo 'generated host lifecycle mutation detected'
if R3_INHERIT_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/component_generated.fixture.luau >"$tmp/inherit-control.log" 2>&1; then
  echo 'inherited component cleanup mutation unexpectedly passed' >&2; exit 1
fi
grep -F 'assertion failed' "$tmp/inherit-control.log" >/dev/null || { cat "$tmp/inherit-control.log" >&2; exit 1; }
echo 'inherited component cleanup mutation detected'
if R3_SCHEDULER_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/component_generated.fixture.luau >"$tmp/scheduler-control.log" 2>&1; then
  echo 'generated scheduler join mutation unexpectedly passed' >&2; exit 1
fi
grep -E 'assertion failed|attempt to' "$tmp/scheduler-control.log" >/dev/null || { cat "$tmp/scheduler-control.log" >&2; exit 1; }
echo 'generated scheduler join mutation detected'
if R3_TAG_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/component_generated.fixture.luau >"$tmp/tag-control.log" 2>&1; then
  echo 'generated component tag mutation unexpectedly passed' >&2; exit 1
fi
grep -F 'nested component tag is merged' "$tmp/tag-control.log" >/dev/null || { cat "$tmp/tag-control.log" >&2; exit 1; }
echo 'generated tag mutation detected'
if R3_PHASE_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/component_generated.fixture.luau >"$tmp/phase-control.log" 2>&1; then
  echo 'generated phase registration mutation unexpectedly passed' >&2; exit 1
fi
grep -E 'assertion failed|attempt to|generated component phase registered' "$tmp/phase-control.log" >/dev/null || { cat "$tmp/phase-control.log" >&2; exit 1; }
echo 'generated phase registration mutation detected'
"$ROOT/tools/lune" run tests/runtime/component_shutdown.fixture.luau
if R3_SHUTDOWN_CONTROL=1 "$ROOT/tools/lune" run tests/runtime/component_shutdown.fixture.luau >"$tmp/shutdown-control.log" 2>&1; then
  echo 'generated shutdown mutation unexpectedly passed' >&2; exit 1
fi
grep -F 'generated shutdown ordering' "$tmp/shutdown-control.log" >/dev/null || { cat "$tmp/shutdown-control.log" >&2; exit 1; }
echo 'generated shutdown mutation detected'
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" --absolute -o "$tmp/sourcemap.json" >/dev/null
for mode in Debug Release; do
  cp "$tmp/Roblox$mode/"*.luau "$tmp/out/shared/"
  for solver in true false; do
    status=0
    (cd "$tmp" && "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=sourcemap.json --formatter=gnu --flag:LuauSolverV2="$solver" out/shared/{Inner,Outer,Hero,Armor,Knight,Pooled}.luau) >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
  done
done
echo 'generated Roblox component hosts pass both analyzers in debug/release'
