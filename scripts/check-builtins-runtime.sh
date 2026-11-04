#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/lifecycle/." "$tmp/"
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint" build "$tmp" >/dev/null
cp "$ROOT/runtime/"{Timer,Spring,TweenHelper,Services}.luau "$tmp/out/shared/Mint/"
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
for solver in true false; do
  report="$tmp/analyze"
  if ! (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/Mint/"{Timer,Spring,TweenHelper}.luau) > "$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; exit 1; fi
done
(cd "$ROOT" && tools/lune run tests/runtime/builtins.luau)
