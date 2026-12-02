#!/usr/bin/env bash
# Round 9 M2: the runtime explain engine on code Mint built, in Lune.
# Debug: every fault of tests/fixtures/r9-errors is raised by generated code
# and reported with the VM's own message. Release: none of the engine exists.
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/r9-errors/." "$tmp/"
rm -rf "$tmp/out" "$tmp/.mint"
python3 - "$tmp/mint.config" "$ROOT" <<'PY_CONFIG'
from pathlib import Path
import shutil, sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + shutil.which('luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY_CONFIG
# The generated registration must pass the analyzer like the rest of the module.
"$mint" check "$tmp" >"$tmp/check" 2>&1 || { cat "$tmp/check" >&2; exit 1; }
if grep -q '^error' "$tmp/check"; then cat "$tmp/check" >&2; exit 1; fi

# Both solvers, on the Roblox build: the facts table and the engine are strict-clean.
"$mint" build "$tmp" >/dev/null 2>&1
rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
for solver in true false; do
  status=0
  (cd "$tmp"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/"{Faulty,Causes,Pooled,Bag}.luau "$tmp/out/shared/Mint/Explain.luau") >"$tmp/analyze" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
  if [[ -n "$diagnostics" || "$status" -ne 0 ]]; then cat "$tmp/analyze" >&2; exit 1; fi
done

"$mint" build "$tmp" --target lune >/dev/null 2>&1
[[ -e "$tmp/out/shared/Mint/Explain.luau" ]] || { echo "debug build has no Mint/Explain" >&2; exit 1; }
for class in Faulty Causes Pooled Bag; do
  [[ $(grep -c '^-- \[mint:explain\]$' "$tmp/out/shared/$class.luau") == 1 ]] || { echo "debug $class does not register its facts" >&2; exit 1; }
done
(cd "$tmp" && lune run run.luau)
debug_bytes=$(cat "$tmp"/out/shared/*.luau "$tmp"/out/shared/Mint/*.luau | wc -c)

# Release, built over the debug output: the engine and every registration are gone.
"$mint" build "$tmp" --target lune --mode release >/dev/null 2>&1
[[ ! -e "$tmp/out/shared/Mint/Explain.luau" ]] || { echo "release build still has Mint/Explain" >&2; exit 1; }
if grep -rlE 'Explain|mint:explain|__mintFacts|possible causes' "$tmp/out"; then echo "release output mentions the explain engine" >&2; exit 1; fi
# A release module still runs, and its errors are the VM's, untouched.
cat >"$tmp/release.luau" <<'LUNE'
local Faulty = require("./out/shared/Faulty")
local ok, message = pcall(Faulty.IndexNil, Faulty.new())
assert(not ok and type(message) == "string" and string.find(message, "attempt to index nil with 'Name'", 1, true), tostring(message))
LUNE
(cd "$tmp" && lune run release.luau)
release_bytes=$(cat "$tmp"/out/shared/*.luau "$tmp"/out/shared/Mint/*.luau | wc -c)
echo "r9-errors: debug explain reports passed; release carries no explain code (generated Luau: debug $debug_bytes bytes, release $release_bytes bytes)"
