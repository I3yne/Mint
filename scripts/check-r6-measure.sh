#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/project"
cp -R examples/replication-measure/src examples/replication-measure/studio examples/replication-measure/studio.project.json examples/replication-measure/mint.config "$tmp/project/"
cargo build -q -p mint-cli
BIN="$mint"
for mode in debug release; do
  cp examples/replication-measure/mint.config "$tmp/project/mint.config"
  printf '\nmode = %s\n' "$mode" >> "$tmp/project/mint.config"
  "$BIN" build "$tmp/project" > /dev/null
  rojo sourcemap "$tmp/project/studio.project.json" --absolute -o "$tmp/sourcemap.json" > /dev/null
  for solver in true false; do
    (cd "$tmp/project" && luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap="$tmp/sourcemap.json" --formatter=gnu --flag:LuauSolverV2="$solver" studio/Measurement.server.luau studio/Measurement.client.luau > "$tmp/analyze" 2>&1 || true)
    if grep -E 'Measurement\.(server|client)\.luau.*(TypeError|SyntaxError):' "$tmp/analyze"; then cat "$tmp/analyze" >&2; exit 1; fi
  done
  grep -q '"MeasureObject", { "a", "b", "c" }, 20)' "$tmp/project/out/server/MeasureObject.luau"
done
cargo test -q -p mint-core --test replication_build r3_default_and_override_rates
printf 'S49 debug/release build and both Roblox analyzers passed\n'
