#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"; tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/arena" "$tmp/combat/studio"
cp examples/arena/{mint.config,default.project.json,studio.project.json} "$tmp/arena/"
cp -R examples/arena/{src,studio} "$tmp/arena/"
cp -R examples/combat/studio/shared "$tmp/combat/studio/"
cargo build -q -p mint-cli
for mode in debug release; do
 "$mint" build "$tmp/arena" --mode "$mode" >/dev/null
 "$mint" map "$tmp/arena/out/server/ProbeMixin.luau:14:5" >"$tmp/map-result"
 grep -F '/src/ProbeMixin.mint:14:5' "$tmp/map-result" >/dev/null || { cat "$tmp/map-result" >&2; exit 1; }
 rojo build "$tmp/arena/studio.project.json" -o "$tmp/studio.rbxlx" >/dev/null
 rojo sourcemap "$tmp/arena/studio.project.json" --absolute -o "$tmp/arena/map.json" >/dev/null
 for solver in true false; do
  status=0
  (cd "$tmp/arena"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=map.json --formatter=gnu --flag:LuauSolverV2="$solver" studio/ArenaProbe.server.luau studio/ArenaProbe.client.luau) >"$tmp/analysis" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analysis" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/(Trove|SignalPlus)\.luau .*: [A-Za-z]+:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analysis" >&2; exit 1; fi
 done
 # The shadow itself is a documented generated LocalShadow; other diagnostics fail.
 for solver in true false; do
  status=0
  (cd "$tmp/arena"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=map.json --formatter=gnu --flag:LuauSolverV2="$solver" out/server/ProbeNarrow.luau) >"$tmp/narrow" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/narrow" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/(Trove|SignalPlus)\.luau .*: [A-Za-z]+:|out/server/ProbeNarrow.luau:5\.[0-9]+(-[0-9]+\.[0-9]+)?: LocalShadow:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/narrow" >&2; exit 1; fi
 done
 cp "$tmp/arena/out/server/ProbeNarrow.luau" "$tmp/narrow-original"
 python3 - "$tmp/arena/out/server/ProbeNarrow.luau" <<'PYCONTROL'
from pathlib import Path
import sys
p=Path(sys.argv[1]); text=p.read_text(); old=' local value = value :: ProbeHost;'
assert text.count(old)==1
p.write_text(text.replace(old,''))
PYCONTROL
 for solver in true false; do
  (cd "$tmp/arena"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap=map.json --formatter=gnu --flag:LuauSolverV2="$solver" out/server/ProbeNarrow.luau) >"$tmp/narrow-control" 2>&1 || true
  grep -E 'ProbeNarrow.luau.*TypeError:' "$tmp/narrow-control" >/dev/null || { cat "$tmp/narrow-control" >&2; echo 'narrowing mutation escaped' >&2; exit 1; }
 done
 cp "$tmp/narrow-original" "$tmp/arena/out/server/ProbeNarrow.luau"
 for scenario in normal slow leave; do
  slow=0; leave=0; [[ "$scenario" != slow ]] || slow=1; [[ "$scenario" != leave ]] || leave=1
  (cd "$tmp/arena"; ARENA_PROBE_SLOW=$slow ARENA_PROBE_LEAVE=$leave lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/$scenario" 2>&1 || { cat "$tmp/$scenario" >&2; exit 1; }
  grep -F 'HARNESS GATE PASS' "$tmp/$scenario" >/dev/null
  grep -F 'RESULT S52: PASS' "$tmp/$scenario" >/dev/null
  grep -F 'RESULT S54: PASS' "$tmp/$scenario" >/dev/null
  grep -F 'RESULT S55: PASS' "$tmp/$scenario" >/dev/null
  grep -F 'RESULT S56: PASS' "$tmp/$scenario" >/dev/null
  grep -F 'RESULT S57: PASS' "$tmp/$scenario" >/dev/null
  grep -F 'RESULT S58I: PASS' "$tmp/$scenario" >/dev/null
  grep -F 'S58 client comparison idle_ms=' "$tmp/$scenario" >/dev/null
  grep -F 'RESULT S58: PASS' "$tmp/$scenario" >/dev/null
  grep -F 'RESULT S54-SHUTDOWN: PASS' "$tmp/$scenario" >/dev/null
  if [[ "$scenario" == leave ]]; then grep -F 'RESULT S51: PARTIAL' "$tmp/$scenario" >/dev/null; else grep -F 'RESULT S51: PASS' "$tmp/$scenario" >/dev/null; fi
 done
 (cd "$tmp/arena"; CLIENTS=1 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/one-client" 2>&1 || { cat "$tmp/one-client" >&2; exit 1; }
 grep -F 'RESULT S56: PASS clients=1' "$tmp/one-client" >/dev/null
 for selected in P L M S51 S52 S55 S56 S57 S58 S61 S62 S63 S64; do
  (cd "$tmp/arena"; ONLY="$selected" lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/selected" 2>&1 || { cat "$tmp/selected" >&2; exit 1; }
  if [[ "$selected" == P ]]; then
   grep -F 'RESULT S51: PASS' "$tmp/selected" >/dev/null
   grep -F 'RESULT S52: PASS' "$tmp/selected" >/dev/null
  elif [[ "$selected" == L ]]; then
   grep -F 'RESULT S54: PASS' "$tmp/selected" >/dev/null
   grep -F 'RESULT S54-SHUTDOWN: PASS dependent,base' "$tmp/selected" >/dev/null
  elif [[ "$selected" == M ]]; then
   grep -F 'RESULT S58I: PASS' "$tmp/selected" >/dev/null
   grep -F 'RESULT S58: PASS' "$tmp/selected" >/dev/null
  elif [[ "$selected" == S61 ]]; then
   grep -F 'RESULT S61: PASS' "$tmp/selected" >/dev/null
  elif [[ "$selected" == S62 ]]; then
   grep -F 'RESULT S62: PASS' "$tmp/selected" >/dev/null
  elif [[ "$selected" == S63 ]]; then
   grep -F 'RESULT S63: PASS' "$tmp/selected" >/dev/null
  elif [[ "$selected" == S64 ]]; then
   grep -F 'RESULT S64: PASS' "$tmp/selected" >/dev/null
  else
   grep -F "RESULT $selected: PASS" "$tmp/selected" >/dev/null
  fi
 done
 if (cd "$tmp/arena"; ONLY=S51 ARENA_PROBE_CONTROL=all-views LIMIT=100 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/all-views-control" 2>&1; then echo 'all-binding-views control escaped S51 per-class assertion' >&2; exit 1; fi
 grep -F 'RESULT S51: FAIL' "$tmp/all-views-control" >/dev/null || { cat "$tmp/all-views-control" >&2; exit 1; }
 (cd "$tmp/arena"; ONLY=S59 S59_WINDOW=600 LIMIT=750 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/churn" 2>&1 || { cat "$tmp/churn" >&2; exit 1; }
 grep -F 'RESULT S59: PASS' "$tmp/churn" >/dev/null
 grep -F 'RESULT S60: PASS' "$tmp/churn" >/dev/null
 grep -F 'REGISTRY S59 final t=600s' "$tmp/churn" >/dev/null
 grep -F 'REGISTRY S59 post-cleanup client replicas=0 views=0' "$tmp/churn" >/dev/null
 awk '/\[server\] REGISTRY S59 final t=600s/ && !final {final=NR} /\[Player1\] REGISTRY S59 final t=600s/ && !client {client=NR} /\[server\] REGISTRY S59 cleanup/ && !cleanup {cleanup=NR} END {exit !(final && client > final && cleanup > client)}' "$tmp/churn" || { echo 'S59 final sample/cleanup order violated' >&2; exit 1; }
 (cd "$tmp/arena"; ONLY=S59 S59_WINDOW=3 ARENA_PROBE_SLOW=1 LIMIT=100 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/churn-slow" 2>&1 || { cat "$tmp/churn-slow" >&2; exit 1; }
 (cd "$tmp/arena"; ONLY=S59 S59_WINDOW=3 ARENA_PROBE_LEAVE=1 LIMIT=100 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/churn-leave" 2>&1 || { cat "$tmp/churn-leave" >&2; exit 1; }
 grep -F 'RESULT S59: PARTIAL' "$tmp/churn-leave" >/dev/null
 (cd "$tmp/arena"; ONLY=S59 S59_WINDOW=6 S59_SLOW_STEP=1 LIMIT=100 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/churn-101ms" 2>&1 || { cat "$tmp/churn-101ms" >&2; exit 1; }
 grep -F 'RESULT S59: PASS' "$tmp/churn-101ms" >/dev/null
 if (cd "$tmp/arena"; ONLY=S59 S59_WINDOW=6 S59_SLOW_STEP=1 ARENA_PROBE_CONTROL=strict-churn LIMIT=100 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/churn-strict" 2>&1; then echo 'strict churn slow-step control escaped' >&2; exit 1; fi
 grep -F 'RESULT S59: FAIL stable=true' "$tmp/churn-strict" >/dev/null || { cat "$tmp/churn-strict" >&2; exit 1; }
 for control in no-churn no-cleanup no-final; do
  if (cd "$tmp/arena"; ONLY=S59 S59_WINDOW=3 ARENA_PROBE_CONTROL="$control" LIMIT=100 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/churn-control" 2>&1; then echo "churn control $control escaped" >&2; exit 1; fi
  failed=S59; [[ "$control" != no-cleanup ]] || failed=S60
  grep -F "RESULT $failed: FAIL" "$tmp/churn-control" >/dev/null || { cat "$tmp/churn-control" >&2; exit 1; }
 done
 (cd "$tmp/arena"; ONLY=S54 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/lifecycle" 2>&1 || { cat "$tmp/lifecycle" >&2; exit 1; }
 grep -F 'RESULT S54-SHUTDOWN: PASS dependent,base' "$tmp/lifecycle" >/dev/null
 (cd "$tmp/arena"; ONLY=S53 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/late" 2>&1 || { cat "$tmp/late" >&2; exit 1; }
 grep -F 'RESULT S53: PASS clients=2' "$tmp/late" >/dev/null
 if (cd "$tmp/arena"; ONLY=S53 ARENA_PROBE_EARLY=1 LIMIT=80 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/early-control" 2>&1; then echo 'S53 early-join control escaped' >&2; exit 1; fi
 grep -F 'expected exactly one client before mutation' "$tmp/early-control" >/dev/null || { cat "$tmp/early-control" >&2; exit 1; }
 if (cd "$tmp/arena"; ONLY=S53 ARENA_PROBE_CONTROL=no-score LIMIT=80 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/late-control" 2>&1; then echo 'S53 score mutation escaped' >&2; exit 1; fi
 grep -F 'RESULT S53: FAIL' "$tmp/late-control" >/dev/null || { cat "$tmp/late-control" >&2; exit 1; }
 for control in no-score no-once no-remove no-ready shutdown-order no-owned no-trace no-rate no-narrow no-population no-idle; do
  if (cd "$tmp/arena"; ARENA_PROBE_CONTROL="$control" LIMIT=80 lune run "$ROOT/tests/runtime/arena_studio_harness.luau") >"$tmp/control" 2>&1; then echo "probe mutation $control escaped" >&2; exit 1; fi
  failed=S51; [[ "$control" != no-remove ]] || failed=S52
  [[ "$control" != no-ready ]] || failed=S54
  [[ "$control" != shutdown-order ]] || failed=S54-SHUTDOWN
  [[ "$control" != no-owned ]] || failed=S55
  [[ "$control" != no-trace ]] || failed=S55
  [[ "$control" != no-rate ]] || failed=S56
  [[ "$control" != no-narrow ]] || failed=S57
  [[ "$control" != no-population ]] || failed=S58
  [[ "$control" != no-idle ]] || failed=S58
  grep -F "RESULT $failed: FAIL" "$tmp/control" >/dev/null || { cat "$tmp/control" >&2; exit 1; }
 done
done
echo 'S51–S64 debug/release real probe scripts: normal, slow and leaver; mutations detected; Rojo and both solvers passed'
