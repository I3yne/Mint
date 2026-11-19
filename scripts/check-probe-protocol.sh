#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
# Prove the Studio probe's synchronisation is a conversation, not a sleep.
#
# The probe's own tests pass, but a test that passes proves little on its own -- it
# would also pass if the assertion were vacuous. This script mutates the protocol
# into the shape it was written to replace (a single fixed wait for clients) and
# requires the slow-client scenario to fail. If the control passes, the test is not
# measuring what it claims and the run is a failure.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
PROTOCOL="$ROOT/examples/combat/studio/shared/ProbeProtocol.luau"
TEST_DIR="$ROOT/examples/combat"
logdir=$(mktemp -d)
backup=$(mktemp); trap 'cp "$backup" "$PROTOCOL"; rm -f "$backup"; rm -rf "$logdir"' EXIT
cp "$PROTOCOL" "$backup"

echo "[1/3] the protocol passes its own scenarios"
if ! (cd "$TEST_DIR" && lune run studio/protocol.test.luau) > "$logdir/probe-baseline.log" 2>&1; then
  echo "FAIL: the protocol harness does not pass before mutation" >&2
  cat "$logdir/probe-baseline.log" >&2
  exit 1
fi
grep -q "protocol harness: 0 failed" "$logdir/probe-baseline.log" || {
  echo "FAIL: unexpected baseline output" >&2
  cat "$logdir/probe-baseline.log" >&2
  exit 1
}

echo "[2/3] a fixed wait instead of the loop must fail the slow-client scenario"
python3 - "$PROTOCOL" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
old = """        awaitClients = function(report): ()
            local announced = now()
            while #readyList() + departedExpected < expected do"""
new = """        awaitClients = function(report): ()
            -- NEGATIVE CONTROL: one fixed wait, the bug this protocol replaces.
            waitFor(2)
            if #readyList() < expected then
                return
            end
            local announced = now()
            while #readyList() + departedExpected < expected do"""
if text.count(old) != 1:
    raise SystemExit("could not find the awaitClients loop to mutate")
path.write_text(text.replace(old, new))
PY

if (cd "$TEST_DIR" && lune run studio/protocol.test.luau) > "$logdir/probe-mutated.log" 2>&1; then
  echo "FAIL: a fixed wait passed the slow-client scenario" >&2
  cat "$logdir/probe-mutated.log" >&2
  exit 1
fi
assertions=$(grep -c '^FAIL' "$logdir/probe-mutated.log" || true)
if [[ "$assertions" -lt 1 ]]; then
  echo "FAIL: the mutated run failed but no assertion fired" >&2
  cat "$logdir/probe-mutated.log" >&2
  exit 1
fi
grep -q '^FAIL: the server was still waiting at t=25s' "$logdir/probe-mutated.log" || {
  echo "FAIL: the slow-client clock assertion did not fire" >&2
  cat "$logdir/probe-mutated.log" >&2
  exit 1
}

echo "[3/3] restored; the protocol passes again"
cp "$backup" "$PROTOCOL"
if ! (cd "$TEST_DIR" && lune run studio/protocol.test.luau) > "$logdir/probe-restored.log" 2>&1; then
  echo "FAIL: the protocol does not pass after restoring" >&2
  cat "$logdir/probe-restored.log" >&2
  exit 1
fi

echo "probe protocol: control fired ($assertions assertions), protocol intact"
