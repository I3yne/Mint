#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp -R tests/fixtures/slice/. "$tmp/"
cargo build -q -j2 -p mint-cli
"${CARGO_TARGET_DIR:-target}/debug/mint" build "$tmp"
cmp tests/fixtures/slice/Warrior.golden.luau "$tmp/out/shared/Warrior.luau"
tools/rojo sourcemap "$tmp/default.project.json" -o "$tmp/map.json" >/dev/null
cat >"$tmp/private-check.luau" <<'EOF'
--!strict
local Warrior = require('./out/shared/Warrior')
local warrior = Warrior.new(90)
print(warrior.secret)
print(Warrior.hidden)
warrior:BonusHeal()
EOF
for solver in true false; do
  report="$tmp/analyze-$solver.log"
  if ! (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" --sourcemap "$tmp/map.json" "$tmp/out/shared/Warrior.luau") >"$report" 2>&1; then cat "$report" >&2; exit 1; fi
  cat "$report"
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then echo 'Analyzer reported diagnostics.' >&2; exit 1; fi
  if (cd "$tmp"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" --sourcemap "$tmp/map.json" "$tmp/private-check.luau") >"$tmp/private.log" 2>&1; then echo 'Private access unexpectedly typechecked.' >&2; exit 1; fi
  grep -q "Key 'secret' not found" "$tmp/private.log"
  grep -q "Key 'BonusHeal' not found" "$tmp/private.log"
  grep -q "Key 'hidden' not found" "$tmp/private.log"
done
for gap in crates/mint-core/tests/fixtures/parser-gaps/*.luau; do
  set +e
  tools/luau-lsp analyze --platform=standard --formatter=gnu "$gap" >"$tmp/gap.log" 2>&1
  status=$?
  set -e
  if (( status > 1 )); then cat "$tmp/gap.log" >&2; exit "$status"; fi
  if grep -q 'SyntaxError:' "$tmp/gap.log"; then cat "$tmp/gap.log" >&2; echo "Analyzer rejected known-gap fixture: $gap" >&2; exit 1; fi
done
"${CARGO_TARGET_DIR:-target}/debug/mint" build "$tmp" --target lune >/dev/null
tools/lune run "$tmp/run.luau"
cp -R tests/fixtures/inheritance "$tmp/inheritance"
"${CARGO_TARGET_DIR:-target}/debug/mint" build "$tmp/inheritance" --target lune
for name in Base Child; do
  cmp "tests/fixtures/inheritance/$name.golden.luau" "$tmp/inheritance/out/shared/$name.luau"
done
for solver in true false; do
  report="$tmp/inheritance-$solver.log"
  if ! tools/luau-lsp analyze --platform=standard --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/inheritance/out/shared/Base.luau" "$tmp/inheritance/out/shared/Child.luau" >"$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; echo 'Inheritance analyzer diagnostics.' >&2; exit 1; fi
done
tools/lune run "$tmp/inheritance/run.luau"
cp -R tests/fixtures/inference "$tmp/inference"
"${CARGO_TARGET_DIR:-target}/debug/mint" build "$tmp/inference"
cmp tests/fixtures/inference/Shapes.golden.luau "$tmp/inference/out/shared/Shapes.luau"
tools/rojo sourcemap "$tmp/inference/default.project.json" -o "$tmp/inference/map.json" >/dev/null
for solver in true false; do
  report="$tmp/inference-$solver.log"
  if ! (cd "$tmp/inference"; "$ROOT/tools/luau-lsp" analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --formatter=gnu --flag:LuauSolverV2="$solver" --sourcemap "$tmp/inference/map.json" "$tmp/inference/out/shared/Shapes.luau") >"$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; echo 'Inference analyzer diagnostics.' >&2; exit 1; fi
done
cp -R tests/fixtures/shapes "$tmp/shapes"
"${CARGO_TARGET_DIR:-target}/debug/mint" build "$tmp/shapes" --target lune
for expected in tests/fixtures/shapes/golden/*.luau; do
  cmp "$expected" "$tmp/shapes/out/shared/$(basename "$expected")"
done
for solver in true false; do
  report="$tmp/shapes-$solver.log"
  if ! tools/luau-lsp analyze --platform=standard --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/shapes/out/shared/"*.luau >"$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; echo 'Class shape analyzer diagnostics.' >&2; exit 1; fi
done
tools/lune run "$tmp/shapes/run.luau"
cp -R tests/fixtures/class-inference "$tmp/class-inference"
"${CARGO_TARGET_DIR:-target}/debug/mint" build "$tmp/class-inference" --target lune
for expected in tests/fixtures/class-inference/golden/*.luau; do
  cmp "$expected" "$tmp/class-inference/out/shared/$(basename "$expected")"
done
for solver in true false; do
  report="$tmp/class-inference-$solver.log"
  if ! tools/luau-lsp analyze --platform=standard --formatter=gnu --flag:LuauSolverV2="$solver" "$tmp/class-inference/out/shared/"*.luau >"$report" 2>&1; then cat "$report" >&2; exit 1; fi
  if grep -Eq ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$report"; then cat "$report" >&2; echo 'Class inference analyzer diagnostics.' >&2; exit 1; fi
done
tools/lune run "$tmp/class-inference/run.luau"
tools/lune run "$tmp/class-inference/registry-run.luau"
python3 - "$tmp" <<'PY'
from pathlib import Path
import sys
root = Path(sys.argv[1])
for case in [root, root / 'inheritance', root / 'inference', root / 'shapes', root / 'class-inference']:
    for source in sorted((case / 'src').glob('*.mint')):
        generated = case / 'out' / 'shared' / (source.stem + '.luau')
        original_lines = source.read_text().splitlines()
        output_lines = generated.read_text().splitlines()
        assert len(output_lines) >= len(original_lines), source
        assert output_lines[len(original_lines)].startswith('-- [mint] generated'), source
PY
