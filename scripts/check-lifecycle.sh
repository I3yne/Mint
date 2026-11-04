#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/lifecycle/." "$tmp/"
mint="${CARGO_TARGET_DIR:-$ROOT/target}/debug/mint"
"$mint" build "$tmp"
"$ROOT/tools/rojo" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
"$ROOT/tools/rojo" build "$tmp/default.project.json" -o "$tmp/test.rbxlx" >/dev/null
for solver in true false; do
  (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/Base.luau" "$tmp/out/shared/Child.luau" "$tmp/out/shared/Slow.luau" "$tmp/out/shared/Mint/Object.luau") >"$tmp/analyze" 2>&1 || { cat "$tmp/analyze" >&2; exit 1; }
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze"; then cat "$tmp/analyze" >&2; exit 1; fi
done
"$mint" build "$tmp" --target lune
(cd "$tmp" && "$ROOT/tools/lune" run run.luau)
