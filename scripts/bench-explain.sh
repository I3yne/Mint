#!/usr/bin/env bash
# Round 9: sizes and timings of the runtime explain engine (bench/explain.luau).
# Not part of the gate: the numbers vary with the machine.
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
bytes() { find "$1" -name '*.luau' -print0 | xargs -0 cat | wc -c; }
for name in loaded idle release; do
  mkdir "$tmp/$name"; cp -R "$ROOT/tests/fixtures/r9-errors/." "$tmp/$name/"; rm -rf "$tmp/$name/out" "$tmp/$name/.mint"
done
"$mint" build "$tmp/loaded" --target lune >/dev/null 2>&1
"$mint" build "$tmp/idle" --target lune >/dev/null 2>&1
"$mint" build "$tmp/release" --target lune --mode release >/dev/null 2>&1
# "idle": the same debug modules without the registration (two lines each).
for file in "$tmp"/idle/out/shared/*.luau; do sed -i '/^-- \[mint:explain\]$/,+1d' "$file"; done
facts=$(( $(bytes "$tmp/loaded/out") - $(bytes "$tmp/idle/out") ))
engine=$(wc -c <"$tmp/loaded/out/shared/Mint/Explain.luau")
classes=$(grep -lc '^-- \[mint:explain\]$' "$tmp"/loaded/out/shared/*.luau | wc -l)
echo "r9-errors, generated Luau: release $(bytes "$tmp/release/out") bytes, debug $(bytes "$tmp/loaded/out") bytes"
echo "of the debug build: Mint/Explain.luau $engine bytes (once per project), registrations $facts bytes over $classes classes"
# The registration is the only difference between the two debug builds.
for file in "$tmp"/loaded/out/shared/*.luau; do
  diff <(sed '/^-- \[mint:explain\]$/,+1d' "$file") "$tmp/idle/out/shared/$(basename "$file")" >/dev/null || { echo "unexpected difference in $file" >&2; exit 1; }
done
cp "$ROOT/bench/explain.luau" "$tmp/explain.luau"
# The scheduler as it is and as it was on the base branch (R9 M3 changed how a
# debug batch calls a handler).
cp "$ROOT/runtime/Scheduler.luau" "$tmp/scheduler-after.luau"
git -C "$ROOT" show "${MINT_BENCH_BASE:-origin/main}:runtime/Scheduler.luau" >"$tmp/scheduler-before.luau" 2>/dev/null || rm -f "$tmp/scheduler-before.luau"
(cd "$tmp" && lune run explain.luau)
# The same sizes for a project with replication, systems and components.
if [[ "${1:-}" == "--arena" ]]; then
  for mode in debug release; do
    mkdir "$tmp/arena-$mode"; cp -R "$ROOT/examples/arena/." "$tmp/arena-$mode/"; rm -rf "$tmp/arena-$mode/out" "$tmp/arena-$mode/.mint"
    sed -i "s#\.\./\.\./tools/luau-lsp#$(command -v luau-lsp)#; s#\.\./\.\./spikes#$ROOT/spikes#" "$tmp/arena-$mode/mint.config"
    "$mint" build "$tmp/arena-$mode" --mode "$mode" >/dev/null 2>&1
  done
  total=$(bytes "$tmp/arena-debug/out")
  engine=$(wc -c <"$tmp/arena-debug/out/shared/Mint/Explain.luau")
  facts=$(grep -rh -A1 '^-- \[mint:explain\]$' "$tmp/arena-debug/out" | wc -c)
  classes=$(grep -rl '^-- \[mint:explain\]$' "$tmp/arena-debug/out" | wc -l)
  echo "arena, generated Luau: release $(bytes "$tmp/arena-release/out") bytes, debug $total bytes"
  echo "of the debug build: Mint/Explain.luau $engine bytes, registrations $facts bytes over $classes classes"
fi
