#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/arena"
cp examples/arena/{mint.config,default.project.json} "$tmp/arena/"
cp -R examples/arena/src "$tmp/arena/"
cargo build -q -p mint-cli
for mode in debug release; do
  "$mint" build "$tmp/arena" --target lune --mode "$mode" >"$tmp/build.log"
  grep -F '__rmark(self, 0)' "$tmp/arena/out/server/Enemy.luau" >/dev/null
  grep -F 'self:SetHp(math.max(0, self.hp - amount))' "$tmp/arena/out/server/Health.luau" >/dev/null
  if grep -F '__rmark' "$tmp/arena/out/server/Health.luau" >/dev/null; then echo 'component must not mark host field' >&2; exit 1; fi
  MINT_ARENA_ROOT="$tmp/arena" lune run tests/runtime/component_arena.fixture.luau
  if MINT_ARENA_ROOT="$tmp/arena" R3_ARENA_CONTROL=1 lune run tests/runtime/component_arena.fixture.luau >"$tmp/mark-control" 2>&1; then echo 'arena mark mutation escaped' >&2; exit 1; fi
  grep -F 'component damage must trigger host replication mark' "$tmp/mark-control" >/dev/null || { cat "$tmp/mark-control" >&2; exit 1; }
done
sed -i 's/SetHp(math.max(0, hp - amount))/hp = math.max(0, hp - amount)/' "$tmp/arena/src/Health.mint"
if "$mint" build "$tmp/arena" --target lune >"$tmp/control" 2>&1; then echo 'replicated component write unexpectedly accepted' >&2; exit 1; fi
grep -F 'MINT1309' "$tmp/control" >/dev/null || { cat "$tmp/control" >&2; exit 1; }
echo 'arena host replication and component write rejection passed'
