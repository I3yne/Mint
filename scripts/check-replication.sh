#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
# The replication example, checked the way a user would use it: build it, analyze
# the generated Luau under both solvers, then run the end-to-end Lune harness.
#
# `examples/shop` is the only place where generated facades, the generated
# loaders and the runtime meet a real build, so it is checked from a copy: the
# build writes into `out/`, and a test must not dirty the working tree.
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R "$ROOT/examples/shop/." "$tmp/"
rm -rf "$tmp/out" "$tmp/.mint"

# The example ships with paths relative to its own location so `mint check`
# works in the repo. The copy lives elsewhere, so point it at the toolchain.
python3 - "$tmp/mint.config" "$ROOT" <<'PY_CONFIG'
from pathlib import Path
import sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text()
s = s.replace('analyzer = ../../tools/luau-lsp', 'analyzer = ' + __import__('shutil').which('luau-lsp'))
s = s.replace('definitions = ../../spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s)
PY_CONFIG

"$mint" check "$tmp" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log" >&2; exit 1; }
"$mint" build "$tmp" >/dev/null

# Every generated module must analyze clean under both solvers. The only
# tolerated findings are the known vendor ones, filtered by exact file and line,
# so a new diagnostic anywhere else fails the check.
rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
generated=()
while IFS= read -r file; do generated+=("$file"); done < <(find "$tmp/out" -name '*.luau' | sort)
for solver in true false; do
  report="$tmp/analyze-$solver.log"
  status=0
  (cd "$tmp"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "${generated[@]}") > "$report" 2>&1 || status=$?
  diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report" || true)
  unexpected=$(printf '%s\n' "$diagnostics" | grep -vE '/Mint/vendor/SignalPlus.luau .*:(69|73|97|107)\.[0-9]+(-[0-9]+\.[0-9]+)?: TypeError:' || true)
  if [[ -n "$unexpected" || ( "$status" -ne 0 && -z "$diagnostics" ) ]]; then
    echo "analyzer findings with LuauSolverV2=$solver:" >&2
    cat "$report" >&2
    exit 1
  fi
done

# The e2e harness drives both halves of the runtime against the generated code.
(cd "$tmp" && lune run run.luau)

# `bootstrap = false` removes the generated bootstrap, so each side has to call
# `MintRemotes.load()` itself. The harness already does exactly that, which makes
# it the proof that manual loading is complete: in particular that the server
# still declares its server-to-client remotes, since the loader is what requires
# those facades.
sed -i 's/^bootstrap = true/bootstrap = false/' "$tmp/mint.config"
"$mint" build "$tmp" >/dev/null
if compgen -G "$tmp/out/*/MintBootstrap.*" > /dev/null; then
  echo 'bootstrap = false still emitted a bootstrap' >&2
  exit 1
fi
(cd "$tmp" && lune run run.luau)
echo 'replication example passed'
