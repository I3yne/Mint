#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/tags/." "$tmp/"
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
"$mint" build "$tmp" >/dev/null
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/tags.rbxlx" >/dev/null
for solver in true false; do
  report="$tmp/analyze.log"
  if ! (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/"{Base,Child,Grandchild,Plain,Dynamic,DynamicChild}.luau) > "$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; exit 1; fi
done
"$mint" build "$tmp" --target lune >/dev/null
(cd "$tmp" && "$ROOT/tools/lune" run run.luau)
