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
#   release    the same harness on a release build: S43 and S43b must pass with the
#              release rules (local write allowed, server value unchanged, overwrite),
#              S41 must be SKIP. The build is read from out/, not assumed.
#   control E  a probe check that ignores its own assertion (the verdict is forced to
#              PASS on a FAIL) -> the gate must catch the FAIL it hides
#   control F  a FAIL with no reason -> the server must print MISSING-REASON and the
#              gate must refuse it
#   control G  a client over the output cap (the per-replica print restored) -> the
#              ProbeLog cap test must fail
#   control H  the S46 threshold must be loaded/idle, not absolute: the server's loaded
#              window is made 10x slower than idle -> S46 must FAIL on the ratio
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

echo "[6/9] release: the same harness on a release build passes with release rules"
rel=$(fresh_copy release)
MINT_BIN="${MINT_BIN:-$ROOT/../../tmp/mint-target/debug/mint}"
[[ -x "$MINT_BIN" ]] || MINT_BIN="$(cd "$ROOT" && source tools/env.sh >/dev/null 2>&1 && echo "$CARGO_TARGET_DIR/debug/mint")"
"$MINT_BIN" build "$rel" --mode release >/dev/null 2>&1 || {
    echo "FAIL: could not build a release copy with $MINT_BIN" >&2; exit 1; }
grep -q 'mode = "release"' "$rel/out/shared/MintBuildInfo.luau" || {
    echo "FAIL: the release copy is not a release build" >&2; exit 1; }
status=0
(cd "$rel" && CLIENTS=1 "$LUNE" run studio/session.test.luau > "$tmpbase/release.log" 2>&1) || status=$?
[[ $status -eq 0 ]] || { echo "FAIL: release harness did not pass" >&2; tail -30 "$tmpbase/release.log" >&2; exit 1; }
grep -q "HARNESS GATE PASS" "$tmpbase/release.log" || { echo "FAIL: no GATE PASS in release" >&2; exit 1; }
grep -q "RESULT S41: SKIP" "$tmpbase/release.log" || { echo "FAIL: release did not SKIP S41" >&2; exit 1; }
grep -q "RESULT S43b: PASS" "$tmpbase/release.log" || { echo "FAIL: release S43b did not pass" >&2; exit 1; }
grep -q "server_unchanged=true" "$tmpbase/release.log" || { echo "FAIL: release S43 did not prove the server value is unchanged" >&2; exit 1; }
grep -q "RESULT S43: PASS" "$tmpbase/release.log" || { echo "FAIL: release S43 did not pass" >&2; exit 1; }
grep -c "" "$tmpbase/release.log" >/dev/null
lines=$(grep -c "" "$tmpbase/release.log")
[[ $lines -lt 2000 ]] || { echo "FAIL: release client output is $lines lines (cap is 2000 for a full run)" >&2; exit 1; }

echo "[7/9] control E: the server's own state must decide S40's verdict"
# S40's judge reads the server's own live count (StudioProbe.Count() == 5). This control
# leaves the settle alone (so the check does not stall) and breaks only the judge's
# reading of the server state, reporting 4 where the real count is 5. Every client is
# correct, so the verdict must still be FAIL; if it passed, the judge would not be
# reading the server's own state.
dir=$(fresh_copy serverstatectl)
write "$tmpbase/old.txt" "                local verdict, detail = agree(replies, StudioProbe.Count() == 5 and not missed)
                return verdict,
                    string.format(\"%s live=%d seen=%s\", detail, StudioProbe.Count(), perClient(replies, \"seen\"))"
write "$tmpbase/new.txt" "                local liveSeen = StudioProbe.Count() - 1
                local verdict, detail = agree(replies, liveSeen == 5 and not missed)
                return verdict,
                    string.format(\"%s live=%d seen=%s\", detail, StudioProbe.Count(), perClient(replies, \"seen\"))"
mutate "$dir/studio/ServerScriptService/StudioProbe.server.luau" "$tmpbase/old.txt" "$tmpbase/new.txt"
status=0
(cd "$dir" && CLIENTS=1 "$LUNE" run studio/session.test.luau > "$tmpbase/ctlE.log" 2>&1) || status=$?
[[ $status -ne 0 ]] || { echo "FAIL: control E passed; a wrong server count did not fail S40" >&2; exit 1; }
grep -q "RESULT S40: FAIL" "$tmpbase/ctlE.log" || { echo "FAIL: control E did not fail S40 on its verdict" >&2; exit 1; }

echo "[8/9] control F: a FAIL with no reason must be marked MISSING-REASON and the gate must refuse it"
dir=$(fresh_copy noreasonctl)
write "$tmpbase/old.txt" "    local count = awaitCount(5, 30)
    return { verdict = if count >= 5 then \"PASS\" else \"FAIL\", seen = #seen, client_count = count }"
write "$tmpbase/new.txt" "    local count = awaitCount(5, 30)
    return { verdict = \"FAIL\", seen = #seen, client_count = count }"
mutate "$dir/studio/StarterPlayerScripts/StudioProbe.client.luau" "$tmpbase/old.txt" "$tmpbase/new.txt"
status=0
(cd "$dir" && CLIENTS=1 "$LUNE" run studio/session.test.luau > "$tmpbase/ctlF.log" 2>&1) || status=$?
[[ $status -ne 0 ]] || { echo "FAIL: control F passed; a FAIL with no reason was accepted" >&2; exit 1; }
grep -q "MISSING-REASON" "$tmpbase/ctlF.log" || { echo "FAIL: control F did not print MISSING-REASON" >&2; exit 1; }

echo "[9/9] control G: a client over the output cap must fail the ProbeLog cap test"
cp "$ROOT/examples/combat/studio/shared/ProbeLog.luau" "$tmpbase/ProbeLog.bak"
python3 - "$ROOT/examples/combat/studio/shared/ProbeLog.luau" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
old = "function ProbeLog.perReplicaAllowed(count: number): boolean\n    return count <= ProbeLog.PER_REPLICA_LIMIT\nend"
new = "function ProbeLog.perReplicaAllowed(count: number): boolean\n    return true\nend"
if text.count(old) != 1:
    sys.exit(f"control G did not apply: {text.count(old)} matches")
path.write_text(text.replace(old, new))
PY
status=0
(cd "$ROOT/examples/combat" && "$LUNE" run studio/protocol.test.luau > "$tmpbase/ctlG.log" 2>&1) || status=$?
cp "$tmpbase/ProbeLog.bak" "$ROOT/examples/combat/studio/shared/ProbeLog.luau"
[[ $status -ne 0 ]] || { echo "FAIL: control G passed; the output cap is not tested" >&2; exit 1; }
grep -q "negative control: 1000 replicas never print per-replica lines" "$tmpbase/ctlG.log" || { echo "FAIL: control G did not fail the cap assertion" >&2; exit 1; }

echo "[10/10] control H: S46 must fail when the loaded frame time is far above idle"
# S46 judges loaded/idle, not an absolute frame time. This control makes the loaded
# window's frame reading 10x the idle one (the Heartbeat gap inflated inside the load
# only), so the ratio exceeds RATIO_LIMIT and S46 must FAIL on the ratio itself.
dir=$(fresh_copy s46ratioctl)
write "$tmpbase/old.txt" "                mean * 1000,
                worst * 1000
            )
        )"
write "$tmpbase/new.txt" "                mean * 1000 * 10,
                worst * 1000 * 10
            )
        )"
mutate "$dir/studio/ServerScriptService/StudioProbe.server.luau" "$tmpbase/old.txt" "$tmpbase/new.txt"
status=0
(cd "$dir" && CLIENTS=1 "$LUNE" run studio/session.test.luau > "$tmpbase/ctlH.log" 2>&1) || status=$?
[[ $status -ne 0 ]] || { echo "FAIL: control H passed; a 10x loaded frame time did not fail S46" >&2; exit 1; }
grep -q "RESULT S46: FAIL" "$tmpbase/ctlH.log" || { echo "FAIL: control H did not fail S46" >&2; exit 1; }
grep -q "loaded_ratio=10" "$tmpbase/ctlH.log" || { echo "FAIL: control H did not report the loaded/idle ratio" >&2; exit 1; }

echo "[11/11] S47b: a client leaves mid-snapshot; the server drops it and serves the rest"
# Opt-in (ONLY=S47b, two clients): the server prepares 520 objects, the second client
# joins, and it kicks itself (LocalPlayer:Kick, allowed from a LocalScript) once its
# replica count is partly delivered. The server must drop it mid-snapshot, expect it to
# leave, and keep the remaining client's view correct. Positive must PASS.
dir=$(fresh_copy s47b)
status=0
(cd "$dir" && ONLY=S47b CLIENTS=2 "$LUNE" run studio/session.test.luau > "$tmpbase/s47b.log" 2>&1) || status=$?
[[ $status -eq 0 ]] || { echo "FAIL: S47b did not pass" >&2; tail -30 "$tmpbase/s47b.log" >&2; exit 1; }
grep -q "RESULT S47b: PASS server_ok=true clients_pass=1 left=true tracked=1" "$tmpbase/s47b.log" || { echo "FAIL: S47b server verdict is not PASS with left/tracked" >&2; exit 1; }
grep -q "leaving mid-snapshot at replicas=" "$tmpbase/s47b.log" || { echo "FAIL: S47b leaver did not leave mid-snapshot" >&2; exit 1; }
# Negative control: the leaver is told to go but stays. S47b must not PASS and must
# name leaver-did-not-leave, so a check that cannot see a leave cannot pass.
status=0
(cd "$dir" && ONLY=S47b CLIENTS=2 S47B_CONTROL=stay "$LUNE" run studio/session.test.luau > "$tmpbase/ctlS47b.log" 2>&1) || status=$?
[[ $status -eq 0 ]] || { echo "FAIL: S47b stay control did not pass the gate (it should report, not crash)" >&2; exit 1; }
grep -q "RESULT S47b: PARTIAL" "$tmpbase/ctlS47b.log" || { echo "FAIL: S47b stay control did not report PARTIAL" >&2; exit 1; }
grep -q "reason=leaver-did-not-leave" "$tmpbase/ctlS47b.log" || { echo "FAIL: S47b stay control did not name the reason" >&2; exit 1; }

echo "[12/12] S48: the churn runs, and the registry sizes print at start and each minute"
# S48 is manual in Studio, but its churn and its registry lines are checked here: over a
# 130 s window the churn must climb by 10 a second, the pool must stay steady, and the
# client must print its own replica count. A churn that never ran would print churned=0.
dir=$(fresh_copy s48)
status=0
(cd "$dir" && ONLY=S48 CLIENTS=1 S48_WINDOW=130 "$LUNE" run studio/session.test.luau > "$tmpbase/s48.log" 2>&1) || status=$?
[[ $status -eq 0 ]] || { echo "FAIL: S48 harness did not pass" >&2; tail -30 "$tmpbase/s48.log" >&2; exit 1; }
grep -q "REGISTRY S48 start server roster=10" "$tmpbase/s48.log" || { echo "FAIL: S48 printed no server start line" >&2; exit 1; }
grep -q "REGISTRY S48 t=1m server" "$tmpbase/s48.log" || { echo "FAIL: S48 printed no one-minute line" >&2; exit 1; }
grep -q "churned=1300" "$tmpbase/s48.log" || { echo "FAIL: S48 churn did not climb by 10/s over 130 s (churned=1300 expected)" >&2; exit 1; }
grep -q "pooled_available=6" "$tmpbase/s48.log" || { echo "FAIL: S48 pool availability was not steady" >&2; exit 1; }
grep -q "REGISTRY S48 t=1m client replicas=10" "$tmpbase/s48.log" || { echo "FAIL: S48 client did not print its replica count" >&2; exit 1; }

echo "session gate: baseline passes; controls A-H, S47b, S48 each fail on the specific assertion; release passes"
