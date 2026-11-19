#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
# Verify the analyzer constraint behind D010 against a real Rojo sourcemap.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/out"/{shared,client,server}
cp "$ROOT/tests/fixtures/class-inference/golden/ScoreCard.luau" "$tmp/out/shared/ScoreCard.luau"
mkdir -p "$tmp/out/shared/Mint"
cp "$ROOT/runtime/Object.luau" "$tmp/out/shared/Mint/Object.luau"
cat > "$tmp/default.project.json" <<'JSON'
{"name":"MintProbe","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Server":{"$path":"out/server"}},"StarterPlayer":{"StarterPlayerScripts":{"Client":{"$path":"out/client"}}}}}
JSON
cat > "$tmp/out/client/Probe.luau" <<'LUA'
--!strict
local ScoreCard = require(game:GetService("ReplicatedStorage").Shared.ScoreCard)
type ScoreCard = ScoreCard.ScoreCard
local function check(value: ScoreCard): number return value.score end
return check
LUA
rojo sourcemap "$tmp/default.project.json" --output "$tmp/map.json" >/dev/null
cd "$tmp"
for solver in true false; do
  luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/client/Probe.luau" > "$tmp/direct.log" 2>&1 || { cat "$tmp/direct.log" >&2; exit 1; }
  if grep -q 'TypeError:' "$tmp/direct.log"; then cat "$tmp/direct.log" >&2; exit 1; fi
done
python3 - "$tmp/out/client/Probe.luau" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]); text = p.read_text()
p.write_text(text.replace('game:GetService("ReplicatedStorage").Shared.ScoreCard', 'game:GetService("ReplicatedStorage"):WaitForChild("Shared"):WaitForChild("ScoreCard") :: ModuleScript'))
PY
for solver in true false; do
  if luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/client/Probe.luau" > "$tmp/wait.log" 2>&1; then echo 'WaitForChild unexpectedly resolved; revisit D010' >&2; exit 1; fi
  grep -q 'Unknown require: unsupported path' "$tmp/wait.log"
  grep -q "Unknown type 'ScoreCard.ScoreCard'" "$tmp/wait.log"
done
