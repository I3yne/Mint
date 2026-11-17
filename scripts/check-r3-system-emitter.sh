#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
if [[ -f tools/env.sh ]]; then source tools/env.sh; fi
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/mint-target}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_SYSTEM_EMIT_FIXTURES="$tmp"
cargo test -q -j1 -p mint-core basic_system_emit_runtime_fixtures
./tools/lune run tests/runtime/system_emitter.fixture.luau
if MINT_SYSTEM_EMIT_CONTROL=1 ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/control" 2>&1; then
    echo 'System init yield control unexpectedly passed' >&2; exit 1
fi
grep -F 'yielding _init must fail' "$tmp/control" >/dev/null || { cat "$tmp/control" >&2; exit 1; }
echo 'System emitter init: yield-guard mutation fails as expected'
if MINT_SYSTEM_EMIT_CONTROL=reactive ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/reactive" 2>&1; then
    echo 'System reactive notification control unexpectedly passed' >&2; exit 1
fi
grep -F 'reactive events must fire only on change' "$tmp/reactive" >/dev/null || { cat "$tmp/reactive" >&2; exit 1; }
echo 'System emitter reactive: omitted-notification mutation fails as expected'
if MINT_SYSTEM_EMIT_CONTROL=defaults ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/defaults" 2>&1; then
    echo 'System default expression control unexpectedly passed' >&2; exit 1
fi
grep -F 'default argument uses lexical local' "$tmp/defaults" >/dev/null || { cat "$tmp/defaults" >&2; exit 1; }
echo 'System emitter defaults: mutated default fails as expected'
if MINT_SYSTEM_EMIT_CONTROL=reentrant ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/reentrant" 2>&1; then
    echo 'System reactive reentrancy control unexpectedly passed' >&2; exit 1
fi
grep -F 'reactive handler must suppress reentrant notification' "$tmp/reentrant" >/dev/null || { cat "$tmp/reentrant" >&2; exit 1; }
echo 'System emitter handler: disabled reentrancy guard fails as expected'
if MINT_SYSTEM_EMIT_CONTROL=reset ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/reset" 2>&1; then
    echo 'System guard reset control unexpectedly passed' >&2; exit 1
fi
grep -F 'handler error must propagate' "$tmp/reset" >/dev/null || { cat "$tmp/reset" >&2; exit 1; }
echo 'System emitter handler: stuck reentrancy guard fails as expected'
if MINT_SYSTEM_EMIT_CONTROL=cross ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/cross" 2>&1; then
    echo 'System cross-write control unexpectedly passed' >&2; exit 1
fi
grep -F 'cross-System reactive write must notify' "$tmp/cross" >/dev/null || { cat "$tmp/cross" >&2; exit 1; }
echo 'System emitter cross-write: omitted-notification mutation fails as expected'
if MINT_SYSTEM_EMIT_CONTROL=cleanup ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/cleanup" 2>&1; then
    echo 'System cleanup control unexpectedly passed' >&2; exit 1
fi
grep -F 'cleanup must disconnect System handlers' "$tmp/cleanup" >/dev/null || { cat "$tmp/cleanup" >&2; exit 1; }
echo 'System emitter cleanup: omitted cleanup mutation fails as expected'

if MINT_SYSTEM_EMIT_CONTROL=ready ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/ready" 2>&1; then
    echo 'System ready control unexpectedly passed' >&2; exit 1
fi
grep -F 'private _ready must precede own Startup handler' "$tmp/ready" >/dev/null || { cat "$tmp/ready" >&2; exit 1; }
echo 'System emitter lifecycle: omitted _ready mutation fails as expected'

if MINT_SYSTEM_EMIT_CONTROL=shutdown-cleanup ./tools/lune run tests/runtime/system_emitter.fixture.luau >"$tmp/shutdown-cleanup" 2>&1; then
    echo 'System shutdown cleanup control unexpectedly passed' >&2; exit 1
fi
grep -F 'shutdown error must still clean up' "$tmp/shutdown-cleanup" >/dev/null || { cat "$tmp/shutdown-cleanup" >&2; exit 1; }
echo 'System emitter lifecycle: omitted shutdown cleanup fails as expected'
