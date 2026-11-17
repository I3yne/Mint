#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
[[ ! -f tools/env.sh ]] || source tools/env.sh
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/mint-target} CARGO_BUILD_JOBS=1
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R tests/fixtures/r3-singleton/. "$tmp/"
cargo build -q -j1 -p mint-cli
for mode in debug release; do
  "$CARGO_TARGET_DIR/debug/mint" build "$tmp" --target lune --mode "$mode" >/dev/null
  while IFS= read -r -d '' expected; do
    rel=${expected#"$tmp/golden/$mode/"}
    cmp "$expected" "$tmp/out/$rel"
  done < <(find "$tmp/golden/$mode" -type f -name '*.luau' -print0)
  python3 - "$tmp" "$CARGO_TARGET_DIR/debug/mint" <<'PY_MAP'
from pathlib import Path
import subprocess, sys
root, mint = Path(sys.argv[1]), sys.argv[2]
for name, line, column, text in [('World', 8, 5, 'World.score += 1'), ('Worker', 5, 11, 'World.score += 2'), ('Helper', 6, 11, 'World.score += 3')]:
    output = (root / f'out/server/{name}.luau').read_text().splitlines()
    i = next(i for i, value in enumerate(output) if text in value)
    at = output[i].index(text) + len('World.') + 1
    result = subprocess.check_output([mint, 'map', f'{root}/out/server/{name}.luau:{i+1}:{at}'], text=True).strip()
    assert result == f'{root}/src/{name}.mint:{line}:{column}', (name, result)
PY_MAP
  # Mutation proves checked-in emitted goldens detect lost instrumentation.
  cp "$tmp/out/server/Worker.luau" "$tmp/worker.original"
  python3 - "$tmp/out/server/Worker.luau" <<'PY_GOLDEN'
from pathlib import Path
import sys
p=Path(sys.argv[1]); s=p.read_text(); assert '__mint_repmark' in s
p.write_text(s.replace('__mint_repmark', '__mint_repignore', 1))
PY_GOLDEN
  if cmp -s "$tmp/golden/$mode/server/Worker.luau" "$tmp/out/server/Worker.luau"; then echo 'golden mutation unexpectedly passed' >&2; exit 1; fi
  cp "$tmp/worker.original" "$tmp/out/server/Worker.luau"
  MINT_SINGLETON_PROJECT="$tmp" MINT_SINGLETON_MODE="$mode" MINT_SINGLETON_E2E=1 tools/lune run tests/runtime/replication.test.luau
  for mutation in cross duplicate-changed; do
    if MINT_SINGLETON_PROJECT="$tmp" MINT_SINGLETON_MODE="$mode" MINT_SINGLETON_E2E=1 MINT_SINGLETON_E2E_MUTATION="$mutation" tools/lune run tests/runtime/replication.test.luau >"$tmp/control.log" 2>&1; then
      echo "$mode e2e $mutation mutation unexpectedly passed" >&2; exit 1
    fi
    if [[ "$mutation" == cross ]]; then grep -q 'e2e generated cross-class write reaches first client' "$tmp/control.log"; else grep -q 'e2e snapshot then unchanged flush emits only readiness' "$tmp/control.log"; fi || { cat "$tmp/control.log"; exit 1; }
  done
  for mutation in own cross explicit system facade-spec facade-default facade-protection; do
    if MINT_SINGLETON_PROJECT="$tmp" MINT_SINGLETON_MODE="$mode" MINT_SINGLETON_MUTATION="$mutation" tools/lune run tests/runtime/replication.test.luau >"$tmp/control.log" 2>&1; then
      echo "$mode $mutation marker mutation unexpectedly passed" >&2; exit 1
    fi
    if [[ "$mutation" == facade-spec ]]; then
      grep -q 'singleton class must be described' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    elif [[ "$mutation" == facade-default ]]; then
      grep -q 'Startup sees literal default' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    elif [[ "$mutation" == facade-protection ]]; then
      grep -q 'generated facade debug/write policy' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    elif [[ "$mutation" == system ]]; then
      grep -q 'cross-System write sends update' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    elif [[ "$mutation" == explicit ]]; then
      grep -q 'explicit replicate marks aliased table write' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    else
      grep -q 'scalar and table fields both marked' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
    fi
  done
  if [[ "$mode" == debug ]]; then
    if MINT_SINGLETON_PROJECT="$tmp" MINT_SINGLETON_MODE="$mode" MINT_SINGLETON_MUTATION=server-debug tools/lune run tests/runtime/replication.test.luau >"$tmp/control.log" 2>&1; then
      echo 'debug server initialization mutation unexpectedly passed' >&2; exit 1
    fi
    grep -q 'generated server configures debug before registration' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
  fi
  echo "$mode singleton own/cross/explicit/System mark mutations detected"
  sed -i 's/bootstrap = false/bootstrap = true/' "$tmp/mint.config"
  "$CARGO_TARGET_DIR/debug/mint" build "$tmp" --target lune --mode "$mode" >/dev/null
  MINT_SINGLETON_PROJECT="$tmp" MINT_SINGLETON_MODE="$mode" MINT_SINGLETON_BOOTSTRAP=1 tools/lune run tests/runtime/replication.test.luau >"$tmp/bootstrap.log" 2>&1 || { cat "$tmp/bootstrap.log"; exit 1; }
  if MINT_SINGLETON_PROJECT="$tmp" MINT_SINGLETON_MODE="$mode" MINT_SINGLETON_BOOTSTRAP=1 MINT_SINGLETON_MUTATION=bootstrap-order tools/lune run tests/runtime/replication.test.luau >"$tmp/control.log" 2>&1; then
    echo "$mode bootstrap order mutation unexpectedly passed" >&2; exit 1
  fi
  grep -q 'generated bootstrap ran replication before Startup' "$tmp/control.log" || { cat "$tmp/control.log"; exit 1; }
  echo "$mode real bootstrap Startup ordering and mutation control pass"
  sed -i 's/bootstrap = true/bootstrap = false/' "$tmp/mint.config"
  # Analyze the real Roblox-target output with its Rojo sourcemap.
  "$CARGO_TARGET_DIR/debug/mint" build "$tmp" --mode "$mode" >/dev/null
  tools/rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
  for solver in true false; do
    status=0
    (cd "$tmp" && "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/out/server/World.luau" "$tmp/out/server/Worker.luau" "$tmp/out/server/Helper.luau" "$tmp/out/client/Hud.luau" "$tmp/out/shared/WorldReplica.luau") >"$tmp/analyze.log" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze.log" || true)
    unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau( .*|):(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
    if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then cat "$tmp/analyze.log" >&2; exit 1; fi
  done
done
