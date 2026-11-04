#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/lifecycle/." "$tmp/"
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
python3 - "$tmp/mint.config" "$ROOT" <<'PY_CONFIG'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + str(root / 'tools/luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY_CONFIG
PATH="$ROOT/tools:$PATH" "$mint" check "$tmp" >"$tmp/check" 2>&1 || { cat "$tmp/check" >&2; exit 1; }
"$mint" build "$tmp"
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/test.rbxlx" >/dev/null
for solver in true false; do
  status=0
  (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/Base.luau" "$tmp/out/shared/Child.luau" "$tmp/out/shared/Slow.luau" "$tmp/out/shared/Plain.luau" "$tmp/out/shared/Mint/Object.luau" "$tmp/out/shared/Mint/Maid.luau") >"$tmp/analyze" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/Trove.luau .*:489\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze" >&2; exit 1; fi
done
"$mint" build "$tmp" --target lune
(cd "$tmp" && "$ROOT/tools/lune" run run.luau)
sed -i 's/mode = release/mode = debug/' "$tmp/mint.config"
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && MINT_TEST_DEBUG=1 "$ROOT/tools/lune" run run.luau)
# Removing the last use removes the vendor closure and its license as managed outputs.
python3 - "$tmp/src/Base.mint" <<'PY_REMOVE'
from pathlib import Path
import sys
p = Path(sys.argv[1]); p.write_text(p.read_text().replace('    maid:Add(function() table.insert(order, "clean") end)\n', ''))
PY_REMOVE
"$mint" build "$tmp" --target lune >/dev/null
[[ ! -e "$tmp/out/shared/Mint/Maid.luau" && ! -e "$tmp/out/shared/Mint/vendor/Trove.luau" && ! -e "$tmp/out/shared/Mint/vendor/LICENSE-Trove.txt" ]]
# Analyze the real SignalPlus adapter even before event codegen uses it.
mkdir -p "$tmp/out/shared/Mint/vendor"
cp "$ROOT/runtime/Signal.luau" "$tmp/out/shared/Mint/Signal.luau"
cp "$ROOT/vendor/signalplus/source/init.luau" "$tmp/out/shared/Mint/vendor/SignalPlus.luau"
cat > "$tmp/out/shared/SignalProbe.luau" <<'SIGNAL_PROBE'
--!strict
local Signal = require(script.Parent.Mint.Signal)
local signal: Signal.Signal<number> = Signal.new()
signal:Connect(function(value: number) print(value) end)
signal:Fire(1)
return signal
SIGNAL_PROBE
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
for solver in true false; do
  status=0
  (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/SignalProbe.luau" "$tmp/out/shared/Mint/Signal.luau") >"$tmp/analyze-signal" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze-signal" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau .*:(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze-signal" >&2; exit 1; fi
done
