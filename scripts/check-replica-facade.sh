#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
# Prove the facade test measures the generator, not the harness.
#
# `tests/runtime/replication_facade.test.luau` loads the *generated* replica
# facade, so it can only pass if `mint build` emits the `describe(...)` call and
# the class signals. That is a claim about the generator, and a test that passes
# proves nothing on its own: it would also pass if it silently loaded nothing.
#
# This script rebuilds the example with each line the Studio session-A bug was
# missing, requires the test to fail on the specific assertion, and then restores
# and re-passes. A control that fails to fail is itself a gate failure.
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
GENERATOR="$ROOT/crates/mint-core/src/replication.rs"
# `check-all.sh` exports CARGO_TARGET_DIR, so the binary the rest of the gate uses
# is not necessarily $ROOT/target. Mutating the generator only means anything if the
# rebuild reaches the binary this script then runs.
if [[ "${mint_source:-tree}" == "override" ]]; then
  echo 'check-replica-facade: MINT_BIN/MINT is set to an explicit binary, but this test mutates the generator and rebuilds the tree-built `mint` between controls. Unset the override.' >&2
  exit 2
fi
MINT="$mint"
CONTROL="$ROOT/scripts/control_replica_facade.py"



logdir=$(mktemp -d)
backup=$(mktemp)
# Restore the generator *and* rebuild, so a later check never runs against an
# `out/` that still carries the control's mutation. This bit the gate once: the
# trap restored the source but left the mutated `out/` on disk.
trap 'cp "$backup" "$GENERATOR"; (cd "$ROOT" && cargo build -q && "$MINT" build examples/combat >/dev/null) || true; rm -f "$backup"; rm -rf "$logdir"' EXIT
cp "$GENERATOR" "$backup"

python3 "$CONTROL" "$GENERATOR" check || {
    echo "FAIL: the generator does not contain both emissions" >&2
    exit 1
}

run_test() {
    (cd "$ROOT" && lune run tests/runtime/replication_facade.test.luau)
}

rebuild() {
    # `cargo build` exiting non-zero leaves the previous binary in place, and a stale
    # binary is exactly how this control passed once: the mutation never reached the
    # `mint` the test then ran. Fail instead of continuing.
    if ! (cd "$ROOT" && cargo build -q); then
        echo "FAIL: the mutated generator does not compile" >&2
        return 1
    fi
    (cd "$ROOT" && "$MINT" build examples/combat >/dev/null)
}

echo "[1/4] baseline: the generated facade passes the harness"
rebuild
if ! run_test > "$logdir/facade-baseline.log" 2>&1; then
    echo "FAIL: the facade harness does not pass before mutation" >&2
    cat "$logdir/facade-baseline.log" >&2
    exit 1
fi
grep -q "facade harness: 0 failed" "$logdir/facade-baseline.log" || {
    echo "FAIL: unexpected baseline output" >&2
    cat "$logdir/facade-baseline.log" >&2
    exit 1
}

echo "[2/4] control A: without describe(...) every class key is unknown"
cp "$backup" "$GENERATOR"
python3 "$CONTROL" "$GENERATOR" no-describe
rebuild
if run_test > "$logdir/facade-control-a.log" 2>&1; then
    echo "FAIL: the harness passed with no describe(...) in the facade" >&2
    cat "$logdir/facade-control-a.log" >&2
    exit 1
fi
grep -q '^FAIL: a Create for Enemy resolves after its facade is required' "$logdir/facade-control-a.log" || {
    echo "FAIL: control A failed for the wrong reason" >&2
    cat "$logdir/facade-control-a.log" >&2
    exit 1
}

echo "[3/4] control B: without the class signals a Startup handler gets nil"
cp "$backup" "$GENERATOR"
python3 "$CONTROL" "$GENERATOR" no-signals
rebuild
if run_test > "$logdir/facade-control-b.log" 2>&1; then
    echo "FAIL: the harness passed with no signals at load time" >&2
    cat "$logdir/facade-control-b.log" >&2
    exit 1
fi
grep -q '^FAIL: Enemy.Added exists before start' "$logdir/facade-control-b.log" || {
    echo "FAIL: control B failed for the wrong reason" >&2
    cat "$logdir/facade-control-b.log" >&2
    exit 1
}
# ...and the same mutation must break the *generated* EnemyView Startup handler,
# which is the Studio symptom (`EnemyView:37`), not just the synthetic probe above.
grep -q '^FAIL: the Startup handler runs before Replication.start' "$logdir/facade-control-b.log" || {
    echo "FAIL: control B did not reproduce the EnemyView Startup failure" >&2
    cat "$logdir/facade-control-b.log" >&2
    exit 1
}

echo "[4/4] restored: the build and the harness pass again"
cp "$backup" "$GENERATOR"
rebuild
if ! run_test > "$logdir/facade-restored.log" 2>&1; then
    echo "FAIL: the harness does not pass after restoring" >&2
    cat "$logdir/facade-restored.log" >&2
    exit 1
fi

echo "facade registration: controls fired (2 mutations), generator intact"
