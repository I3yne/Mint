#!/usr/bin/env bash
# Round 9 M3: errors raised in handlers that Mint runs, on code Mint built, in
# Lune. Debug: the runtime modules the build wrote report through Mint/Explain.
# Release: the same modules print what they printed before Round 9.
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/r9-entry/." "$tmp/"
rm -rf "$tmp/out" "$tmp/.mint"
python3 - "$tmp/mint.config" "$ROOT" <<'PY_CONFIG'
from pathlib import Path
import shutil, sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + shutil.which('luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY_CONFIG

# The Roblox build in both modes: the runtime modules with the hook line, in
# its debug form and in its release form, pass both solvers.
for mode in debug release; do
  "$mint" build "$tmp" --mode "$mode" >/dev/null 2>&1
  rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
  # The two classes are left out: their faults are deliberate and the old
  # solver reports them (`Value of type 'Ticker?' could be nil`).
  files=("$tmp/out/shared/Mint/Scheduler.luau" "$tmp/out/shared/Mint/Mint.luau")
  if [[ $mode == debug ]]; then
    files+=("$tmp/out/shared/Mint/Explain.luau")
    grep -qF 'local caught = require(script.Parent.Explain).caught -- [mint:explain-hook]' "$tmp/out/shared/Mint/Scheduler.luau" || { echo "debug Scheduler is not wired to Mint/Explain" >&2; exit 1; }
    grep -qF 'local caught = require(script.Parent.Explain).caught -- [mint:explain-hook]' "$tmp/out/shared/Mint/Mint.luau" || { echo "debug Mint is not wired to Mint/Explain" >&2; exit 1; }
  else
    [[ ! -e "$tmp/out/shared/Mint/Explain.luau" ]] || { echo "release build has Mint/Explain" >&2; exit 1; }
    if grep -rlE 'Parent\.Explain|/Explain"|__mintFacts|possible causes|\[mint:explain\]' "$tmp/out"; then echo "release output requires or mentions the explain engine" >&2; exit 1; fi
  fi
  for solver in true false; do
    status=0
    (cd "$tmp"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "${files[@]}") >"$tmp/analyze" 2>&1 || status=$?
    # The vendored SignalPlus has findings of its own under the new solver;
    # they are upstream's and are not what this check is about.
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" | grep -v '/Mint/vendor/' || true)
    if [[ -n "$diagnostics" || ( "$status" -ne 0 && -z $(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true) ) ]]; then echo "analyze, $mode, new solver $solver:" >&2; cat "$tmp/analyze" >&2; exit 1; fi
  done
done

"$mint" build "$tmp" --target lune --mode debug >/dev/null 2>&1
(cd "$tmp" && MINT_TEST_MODE=debug lune run run.luau)
"$mint" build "$tmp" --target lune --mode release >/dev/null 2>&1
(cd "$tmp" && MINT_TEST_MODE=release lune run run.luau)
