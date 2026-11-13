#!/usr/bin/env bash
# Session A reproduction, as a gate. Runs `examples/combat/studio/session.test.luau`
# (real probes, real generated `out/`, two mock clients on a virtual clock) and then
# proves each claim it makes can fail:
#
#   baseline   the harness passes on the fixed code (exit 0, "HARNESS GATE PASS")
#   control A  the destroy window opened at Collect (session A's S40b/S42b) -> S40b and
#              S42b must FAIL and the gate must exit non-zero
#   control B  the read-only write bypassed with rawset -> S43 must FAIL NOT-REFUSED
#   control C  the replica Destroyed lookup back to rawget on the debug proxy (the
#              runtime bug behind destroyed=none) -> tests/runtime P4d must FAIL
#   control D  the splitter's UPDATE mask read from the id slot again -> tests/runtime
#              P5b must FAIL on op-boundary alignment
#
# Each mutation is asserted to apply (a no-op replacement would otherwise pass) and the
# runtime file is restored by a trap.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
LUNE="$ROOT/tools/lune"
EXAMPLE="$ROOT/examples/combat"
REPL="$ROOT/runtime/Replication.luau"
tmpbase=$(mktemp -d)
backup=$(mktemp)
cp "$REPL" "$backup"
trap 'cp "$backup" "$REPL"; rm -f "$backup"; rm -rf "$tmpbase"' EXIT

[[ -f "$EXAMPLE/out/shared/Mint/Replication.luau" ]] || {
    echo "FAIL: examples/combat/out is missing; build it with mint build --mode debug first" >&2
    exit 1
}

# A fresh copy of the example per run, so one control cannot leak into the next.
fresh_copy() {
    local dest="$tmpbase/$1"
    mkdir -p "$dest"
    cp -R "$EXAMPLE/." "$dest/"
    echo "$dest"
}

# Replace exactly one occurrence, or fail. Used for every mutation below.
mutate() {
    python3 - "$1" "$2" "$3" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
old = pathlib.Path(sys.argv[2]).read_text()
new = pathlib.Path(sys.argv[3]).read_text()
text = path.read_text()
count = text.count(old)
if count != 1:
    sys.exit(f"mutation did not apply: {count} matches in {path}")
path.write_text(text.replace(old, new))
PY
}

write() { printf '%s' "$2" > "$1"; }

echo "[1/5] baseline: the session harness passes on the fixed code"
dir=$(fresh_copy base)
if ! (cd "$dir" && "$LUNE" run studio/session.test.luau > "$tmpbase/base.log" 2>&1); then
    echo "FAIL: baseline session harness did not pass" >&2
    tail -30 "$tmpbase/base.log" >&2
    exit 1
fi
grep -q "HARNESS GATE PASS" "$tmpbase/base.log" || { echo "FAIL: no GATE PASS line" >&2; exit 1; }

echo "[2/5] control A: the destroy window at Collect must fail S40b and S42b"
dir=$(fresh_copy windowctl)
write "$tmpbase/old.txt" "    local removedIds = since(removed, armedMarks.removed)
    local destroyedIds = since(destroyedLog, armedMarks.destroyed)"
write "$tmpbase/new.txt" "    local removedIds = since(removed, #removed)
    local destroyedIds = since(destroyedLog, #destroyedLog)"
mutate "$dir/studio/StarterPlayerScripts/StudioProbe.client.luau" "$tmpbase/old.txt" "$tmpbase/new.txt"
status=0
(cd "$dir" && "$LUNE" run studio/session.test.luau > "$tmpbase/ctlA.log" 2>&1) || status=$?
[[ $status -ne 0 ]] || { echo "FAIL: control A passed; the window is not what the gate measures" >&2; exit 1; }
grep -q "S40b is FAIL" "$tmpbase/ctlA.log" || { echo "FAIL: control A did not fail S40b" >&2; exit 1; }
grep -q "S42b is FAIL" "$tmpbase/ctlA.log" || { echo "FAIL: control A did not fail S42b" >&2; exit 1; }

echo "[3/5] control B: a rawset write must fail S43 as NOT-REFUSED"
dir=$(fresh_copy rawsetctl)
write "$tmpbase/old.txt" "
        first.hp = 999
    end, function(err)"
write "$tmpbase/new.txt" "
        rawset(first, \"hp\", 999)
    end, function(err)"
mutate "$dir/studio/StarterPlayerScripts/StudioProbe.client.luau" "$tmpbase/old.txt" "$tmpbase/new.txt"
status=0
(cd "$dir" && "$LUNE" run studio/session.test.luau > "$tmpbase/ctlB.log" 2>&1) || status=$?
[[ $status -ne 0 ]] || { echo "FAIL: control B passed; S43 does not test the guard" >&2; exit 1; }
grep -q "S43 is FAIL" "$tmpbase/ctlB.log" || { echo "FAIL: control B did not fail S43" >&2; exit 1; }
grep -q "NOT-REFUSED" "$tmpbase/ctlB.log" || { echo "FAIL: control B did not report NOT-REFUSED" >&2; exit 1; }

echo "[4/5] control C: rawget on the debug proxy must fail P4d"
python3 - "$REPL" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
old = "                    local ownHandlers = destroyHandlers[replica]\n"
new = "                    local own: any = rawget(replica, \"Destroyed\")\n                    local ownHandlers = own and own._handlers\n"
if text.count(old) != 1:
    sys.exit(f"mutation C did not apply: {text.count(old)} matches")
path.write_text(text.replace(old, new))
PY
status=0
(cd "$ROOT" && "$LUNE" run tests/runtime/replication.test.luau > "$tmpbase/ctlC.log" 2>&1) || status=$?
[[ $status -ne 0 ]] || { echo "FAIL: control C passed; P4d does not test the debug proxy" >&2; exit 1; }
grep -q "debug: Destroyed fired once" "$tmpbase/ctlC.log" || { echo "FAIL: control C did not fail P4d" >&2; exit 1; }
cp "$backup" "$REPL"

echo "[5/5] control D: the splitter reading the UPDATE mask from the id slot must fail P5b"
# Anchored on the splitter's own comment: the same expression also appears in the
# encoder, which is correct and must not change.
python3 - "$REPL" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
old = ("            -- not the second (that is the id): reading the id here sized every split\n"
       "            -- UPDATE wrong and the receiver walked off the end of its batch.\n"
       "            local mask, nilMask = ops[index + 2], ops[index + 3]\n")
new = ("            -- not the second (that is the id): reading the id here sized every split\n"
       "            -- UPDATE wrong and the receiver walked off the end of its batch.\n"
       "            local mask, nilMask = ops[index + 1], ops[index + 2]\n")
if text.count(old) != 1:
    sys.exit(f"mutation D did not apply: {text.count(old)} matches")
path.write_text(text.replace(old, new))
PY
status=0
(cd "$ROOT" && "$LUNE" run tests/runtime/replication.test.luau > "$tmpbase/ctlD.log" 2>&1) || status=$?
[[ $status -ne 0 ]] || { echo "FAIL: control D passed; P5b does not test the splitter" >&2; exit 1; }
grep -q "ends on an op boundary" "$tmpbase/ctlD.log" || { echo "FAIL: control D did not fail P5b alignment" >&2; exit 1; }
cp "$backup" "$REPL"
cmp -s "$REPL" "$backup" || { echo "FAIL: runtime file not restored" >&2; exit 1; }

echo "session gate: baseline passes; controls A-D each fail on the specific assertion"
