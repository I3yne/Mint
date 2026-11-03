#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/rojo-project/." "$tmp/"
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint" build "$tmp"
for expected in "$ROOT"/tests/fixtures/rojo-project/golden/*/*/*.luau; do
  rel=${expected#"$ROOT/tests/fixtures/rojo-project/golden/"}
  cmp "$expected" "$tmp/out/$rel"
done
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" --output "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/game.rbxlx" >/dev/null
cd "$tmp"
for solver in true false; do
  report="$tmp/analyze-$solver.log"
  if ! "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp"/out/{shared,server,client}/*/*.luau >"$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; exit 1; fi
done
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint" build "$tmp" --target lune
"$ROOT/tools/lune" run "$tmp/run.luau"
sed -i 's/clientWaitForChild = false/clientWaitForChild = true/' "$tmp/mint.config"
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint" build "$tmp"
grep -F 'WaitForChild("SharedContent"):WaitForChild("common"):WaitForChild("ScoreCard") :: ModuleScript' "$tmp/out/client/client/ClientChecker.luau" >/dev/null
