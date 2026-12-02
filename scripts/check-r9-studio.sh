#!/usr/bin/env bash
# Round 9 M5: the Studio probe place `examples/explain` (S65 to S72).
# Builds it in both modes, builds the place file the owner opens (no live
# sync), analyzes the probe script with both solvers, and runs the probe in
# Lune against a stand-in DataModel (tests/runtime/explain_studio_harness.luau)
# with three controls. None of this is a Studio run.
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"; tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/explain"
cp examples/explain/{mint.config,default.project.json,studio.project.json} "$tmp/explain/"
cp -R examples/explain/{src,studio} "$tmp/explain/"
cargo build -q -p mint-cli
probe="$tmp/explain/studio/ExplainProbe.server.luau"
harness="$ROOT/tests/runtime/explain_studio_harness.luau"
fail() { echo "check-r9-studio: $*" >&2; exit 1; }

# The two lines the probe expects to raise are the ones in the source.
nil_line=$(sed -n 's/^local NIL_LINE = \([0-9]*\)$/\1/p' "$probe")
custom_line=$(sed -n 's/^local CUSTOM_LINE = \([0-9]*\)$/\1/p' "$probe")
[[ -n "$nil_line" && -n "$custom_line" ]] || fail "the probe does not state its lines"
sed -n "${nil_line}p" "$tmp/explain/src/ProbeTicker.mint" | grep -F 'ticks = target.ticks + 1' >/dev/null || fail "NIL_LINE=$nil_line is not the nil read"
sed -n "${custom_line}p" "$tmp/explain/src/ProbeTicker.mint" | grep -F 'error("probe failure 4711, raised on purpose")' >/dev/null || fail "CUSTOM_LINE=$custom_line is not the error call"
# Rojo 7.7 cannot set Script attributes: the probe must not read one.
! grep -n 'GetAttribute' "$probe" >/dev/null || fail "the probe reads an attribute"

summary() { awk '/^=+ PROBE SUMMARY =+$/,/^=+ END PROBE SUMMARY =+$/' "$1"; }
want() { summary "$1" | grep -F -- "$2" >/dev/null || { cat "$1" >&2; fail "$3: expected '$2'"; }; }
run() { # run <log> [VAR=1]: the harness in $tmp/explain; its exit code is returned
  local log=$1; shift
  (cd "$tmp/explain"; env "$@" lune run "$harness") >"$log" 2>&1
}

# `mint check` with the real analyzer reports exactly one error: the nil read
# the probe raises on purpose. (`mint build` does not run the analyzer.)
cp -R "$tmp/explain" "$tmp/checked"
python3 - "$tmp/checked/mint.config" "$ROOT" <<'PY'
from pathlib import Path
import shutil, sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
p.write_text(p.read_text().replace('../../tools/luau-lsp', shutil.which('luau-lsp')).replace('../../spikes/analyze/globalTypes.d.luau', str(root / 'spikes/analyze/globalTypes.d.luau')))
PY
if "$mint" check "$tmp/checked" >"$tmp/check" 2>&1; then cat "$tmp/check" >&2; fail "mint check passed; it must report the nil read"; fi
grep -F "error[Luau.TypeError]: Value of type 'ProbeTicker?' could be nil" "$tmp/check" >/dev/null || { cat "$tmp/check" >&2; fail "mint check did not report the nil read"; }
grep -F "src/ProbeTicker.mint:$nil_line:17" "$tmp/check" >/dev/null || { cat "$tmp/check" >&2; fail "mint check reported another place"; }
[[ $(grep -c '^error\[' "$tmp/check") -eq 1 ]] || { cat "$tmp/check" >&2; fail "mint check reported more than the nil read"; }
# The known findings of the vendored SignalPlus are one `note:` line, not warnings (D176).
! grep -E '^warning\[' "$tmp/check" >/dev/null || { cat "$tmp/check" >&2; fail "mint check reported a warning of the project"; }

for mode in debug release; do
  "$mint" build "$tmp/explain" --mode "$mode" >"$tmp/build" 2>&1 || { cat "$tmp/build" >&2; fail "$mode build failed"; }
  ! grep -E '^(warning|error)' "$tmp/build" >/dev/null || { cat "$tmp/build" >&2; fail "$mode build reported a diagnostic"; }
  # The place file the owner copies to the Studio machine.
  rojo build "$tmp/explain/studio.project.json" -o "$tmp/explain-$mode.rbxlx" >/dev/null
  grep -F 'ExplainProbe' "$tmp/explain-$mode.rbxlx" >/dev/null || fail "$mode place has no probe script"
  grep -F 'RESULT %s: %s %s build=%s' "$tmp/explain-$mode.rbxlx" >/dev/null || fail "$mode place does not contain the probe source"
  if [[ "$mode" == debug ]]; then
    grep -F '<string name="Name">Explain</string>' "$tmp/explain-$mode.rbxlx" >/dev/null || fail "debug place has no Mint/Explain"
    grep -F -- '-- [mint:explain]' "$tmp/explain-$mode.rbxlx" >/dev/null || fail "debug place has no facts"
  else
    # (The probe script itself names the report's parts, so only the module
    # and the marker of a facts line are looked for.)
    ! grep -F -e '<string name="Name">Explain</string>' -e '-- [mint:explain]' "$tmp/explain-$mode.rbxlx" >/dev/null || fail "release place contains the explain engine"
  fi
  # The probe script, both solvers; only the vendored modules may report.
  rojo sourcemap "$tmp/explain/studio.project.json" --absolute -o "$tmp/explain/map.json" >/dev/null
  for solver in true false; do
    status=0
    (cd "$tmp/explain"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=map.json --formatter=gnu --flag:LuauSolverV2="$solver" studio/ExplainProbe.server.luau) >"$tmp/analysis" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analysis" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/(Trove|SignalPlus)\.luau .*: [A-Za-z]+:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analysis" >&2; fail "$mode probe analysis, solver v2=$solver"; fi
  done

  # 1. The probe as it is: eight PASS.
  run "$tmp/plain" NONE=1 || { cat "$tmp/plain" >&2; fail "$mode harness run failed"; }
  want "$tmp/plain" "build=$mode " "$mode"
  for id in S65 S66 S67 S68 S69 S70 S71 S72; do want "$tmp/plain" "RESULT $id: PASS" "$mode"; done
  want "$tmp/plain" 'TOTALS: PASS=8' "$mode"
  [[ $(grep -c '^RESULT S' "$tmp/plain") -eq 16 ]] || { cat "$tmp/plain" >&2; fail "$mode: each RESULT line is printed once and once in the summary"; }
  if [[ "$mode" == debug ]]; then
    grep -F "where: src/ProbeTicker.mint:$nil_line, in ProbeTicker.Heartbeat" "$tmp/plain" >/dev/null || fail "debug output has no .mint place"
    grep -F '[MINT2102] use after Destroy' "$tmp/plain" >/dev/null || fail "debug output has no lint line"
  else
    grep -E "^Mint scheduler: ServerScriptService\.ServerCode\.ProbeTicker:$nil_line: attempt to index nil with 'ticks'\$" "$tmp/plain" >/dev/null || { cat "$tmp/plain" >&2; fail "release output is not the plain line"; }
    ! grep -E 'MINT2[0-9]{3}|possible causes|where:' "$tmp/plain" >/dev/null || fail "release output mentions the explain engine"
  fi

  # 2. Control: the Output cannot be read. S65 says so and nothing that
  # needs the Output passes.
  run "$tmp/nolog" EXPLAIN_HARNESS_NO_LOG=1 || { cat "$tmp/nolog" >&2; fail "$mode no-log run failed"; }
  want "$tmp/nolog" 'RESULT S65: FAIL reason=no-MessageOut-within-3s' "$mode no-log"
  for id in S67 S68 S69 S71; do want "$tmp/nolog" "RESULT $id: SKIP reason=output-not-readable" "$mode no-log"; done
  want "$tmp/nolog" 'RESULT S70: PASS' "$mode no-log"

  # 3. Control: the Output loses the report. S67 to S69 fail.
  run "$tmp/swallow" EXPLAIN_HARNESS_SWALLOW=1 || { cat "$tmp/swallow" >&2; fail "$mode swallow run failed"; }
  want "$tmp/swallow" 'RESULT S67: FAIL reason=missing-' "$mode swallow"
  want "$tmp/swallow" 'RESULT S68: FAIL reason=missing-' "$mode swallow"
  want "$tmp/swallow" 'RESULT S69: FAIL reason=nil-error-swallowed,custom-error-swallowed' "$mode swallow"

  # 4. Control: every module has its own _G. A debug build cannot find its
  # facts and the probe says which parts of the report are missing; a release
  # build does not use _G and still passes.
  run "$tmp/private" EXPLAIN_HARNESS_PRIVATE_G=1 || { cat "$tmp/private" >&2; fail "$mode private-_G run failed"; }
  if [[ "$mode" == debug ]]; then
    want "$tmp/private" 'RESULT S66: FAIL reason=no-shared-_G' "debug private-_G"
    want "$tmp/private" 'RESULT S67: FAIL reason=missing-where,missing-causes,missing-cause-target,unexpected-no-hints' "debug private-_G"
    want "$tmp/private" 'RESULT S69: PASS' "debug private-_G"
  else
    want "$tmp/private" 'TOTALS: PASS=8' "release private-_G"
  fi
  echo "check-r9-studio ($mode): $(summary "$tmp/plain" | grep -F 'RESULT S70')"
done
echo "check-r9-studio: probe S65-S72 passes in Lune in both modes; 3 controls behave; place files build"
