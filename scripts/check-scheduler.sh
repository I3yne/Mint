#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/tests/fixtures/lifecycle/." "$tmp/"
"$mint" build "$tmp" >/dev/null
cp "$ROOT/runtime/"{Scheduler,Services}.luau "$tmp/out/shared/Mint/"
rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
for solver in true false; do
  (cd "$tmp"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/shared/Mint/Scheduler.luau") > "$tmp/analyze" 2>&1 || { cat "$tmp/analyze" >&2; exit 1; }
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze"; then cat "$tmp/analyze" >&2; exit 1; fi
done
(cd "$ROOT" && lune run tests/runtime/scheduler.luau)
