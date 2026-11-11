#!/usr/bin/env bash
# R0 spike: prove the facade design holds under BOTH luau-lsp solvers.
# The spike is throwaway; it is kept because docs/REPLICATION.md cites it.
set -uo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT"
SPIKE=spikes/replication
LSP=${LSP:-$ROOT/tools/luau-lsp}
ROJO=${ROJO:-$ROOT/tools/rojo}
DEFS=${DEFS:-$ROOT/spikes/analyze/globalTypes.d.luau}

# Requires only resolve against a Rojo sourcemap, and the real build always
# supplies one, so the spike builds a real project and uses rojo for the map.
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/out"
cp -r "$SPIKE/facade" "$SPIKE/negative" "$tmp/out/"

# Facades live in shared, so a facade is a *sibling of nothing*: the whole
# out/ tree is mirrored into ReplicatedStorage by one $path, and each side's
# folder is separate — exactly how Mint maps generated output.
cat > "$tmp/default.project.json" <<'JSON'
{
  "name": "ReplicationSpike",
  "tree": {
    "$className": "DataModel",
    "ReplicatedStorage": { "SpikeShared": { "$path": "out" } },
    "ServerScriptService": { "SpikeServer": { "$path": "out/server" } },
    "StarterPlayer": { "StarterPlayerScripts": { "SpikeClient": { "$path": "out/client" } } }
  }
}
JSON
mkdir -p "$tmp/out/server" "$tmp/out/client"
# Server-only and client-only stand-ins, to prove a facade import is not itself
# side-restricted, while a real class module stays unavailable to the wrong side.
cp "$SPIKE/facade/ShopRemotes.luau" "$SPIKE/facade/Net.luau" "$SPIKE/facade/Services.luau" "$tmp/out/"
cp "$SPIKE/facade/ClientCaller.luau" "$tmp/out/client/"
cp "$SPIKE/facade/SharedUser.luau" "$tmp/out/"
cp "$SPIKE/negative/Neg.luau" "$tmp/out/client/"

"$ROJO" sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null 2>&1 ||
  { echo "rojo sourcemap failed" >&2; exit 1; }

analyze() {
  local solver=$1 file=$2
  (cd "$tmp" && "$LSP" analyze --platform=roblox "--defs=$DEFS" --sourcemap "$tmp/map.json" \
      --formatter=gnu "--flag:LuauSolverV2=$solver" "$file") 2>&1 |
    grep -vE '^\[(INFO|WARN)\]' || true
}

echo "===== POSITIVE (a): client calls the facade ====="
for solver in true false; do
  echo "--- LuauSolverV2=$solver ---"
  analyze "$solver" "out/client/ClientCaller.luau"
done

echo
echo "===== POSITIVE (c): a shared module imports the facade ====="
for solver in true false; do
  echo "--- LuauSolverV2=$solver ---"
  analyze "$solver" "out/SharedUser.luau"
done

echo
echo "===== NEGATIVE (b): non-remote access and class-as-type ====="
for solver in true false; do
  echo "--- LuauSolverV2=$solver ---"
  analyze "$solver" "out/client/Neg.luau"
done
