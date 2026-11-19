#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
# Prove the settle test measures the policy, not the harness.
#
# `studio/settle.test.luau` asserts that session A's frames settle under the current
# rule. A test like that passes trivially if the rule is a no-op, so this script
# puts the two bugs back -- the 0.1 s threshold, and timing the minimum from script
# start -- and requires the specific assertion to fail on each.
#
# Both mutations are one-line constants in `studio/shared/ProbeSettle.luau`, which is
# the point of extracting the rule: the control can mutate it without touching a
# LocalScript that only Studio can run.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
SETTLE="$ROOT/examples/combat/studio/shared/ProbeSettle.luau"
TEST_DIR="$ROOT/examples/combat"

logdir=$(mktemp -d)
backup=$(mktemp)
trap 'cp "$backup" "$SETTLE"; rm -f "$backup"; rm -rf "$logdir"' EXIT
cp "$SETTLE" "$backup"

run_test() {
    (cd "$TEST_DIR" && lune run studio/settle.test.luau)
}

echo "[1/4] baseline: the current policy settles session A's frames"
if ! run_test > "$logdir/settle-baseline.log" 2>&1; then
    echo "FAIL: the settle harness does not pass before mutation" >&2
    cat "$logdir/settle-baseline.log" >&2
    exit 1
fi
grep -q "settle harness: 0 failed" "$logdir/settle-baseline.log" || {
    echo "FAIL: unexpected baseline output" >&2
    cat "$logdir/settle-baseline.log" >&2
    exit 1
}

echo "[2/4] control A: the 0.1 s threshold must fail the session-A scenario"
python3 - "$SETTLE" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
old = "ProbeSettle.HITCH = 0.5"
new = "ProbeSettle.HITCH = 0.1 -- NEGATIVE CONTROL: the threshold session A shipped with"
if text.count(old) != 1:
    raise SystemExit("could not find the HITCH constant")
path.write_text(text.replace(old, new, 1))
PY
if run_test > "$logdir/settle-control-a.log" 2>&1; then
    echo "FAIL: the harness passed with the 0.1 s threshold restored" >&2
    cat "$logdir/settle-control-a.log" >&2
    exit 1
fi
grep -q '^FAIL: HITCH is 0.5 s' "$logdir/settle-control-a.log" || {
    echo "FAIL: control A did not catch the threshold itself" >&2
    cat "$logdir/settle-control-a.log" >&2
    exit 1
}
grep -q '^FAIL: the current rule does reach the streak on the same frames' "$logdir/settle-control-a.log" || {
    echo "FAIL: control A failed for the wrong reason" >&2
    cat "$logdir/settle-control-a.log" >&2
    exit 1
}

echo "[3/4] control B: timing the minimum from script start must fail"
cp "$backup" "$SETTLE"
python3 - "$SETTLE" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
# The old loop measured `now - startedAt`, i.e. ignored `snapshotAt`. Reproduce that
# by pretending the snapshot happened at time zero.
old = "    local base = o.snapshotAt or o.now"
new = "    local base = 0 -- NEGATIVE CONTROL: time the minimum from script start"
if text.count(old) != 1:
    raise SystemExit("could not find the settle base")
path.write_text(text.replace(old, new, 1))
PY
if run_test > "$logdir/settle-control-b.log" 2>&1; then
    echo "FAIL: the harness passed with the minimum timed from script start" >&2
    cat "$logdir/settle-control-b.log" >&2
    exit 1
fi
grep -q '^FAIL: and the blocker is the settle minimum' "$logdir/settle-control-b.log" || {
    echo "FAIL: control B failed for the wrong reason" >&2
    cat "$logdir/settle-control-b.log" >&2
    exit 1
}

echo "[4/4] restored: the policy passes again"
cp "$backup" "$SETTLE"
if ! run_test > "$logdir/settle-restored.log" 2>&1; then
    echo "FAIL: the harness does not pass after restoring" >&2
    cat "$logdir/settle-restored.log" >&2
    exit 1
fi

echo "probe settle: controls fired (2 mutations), policy intact"
