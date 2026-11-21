#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export MINT_SYSTEM_LIFECYCLE_FIXTURES="$tmp"
cargo test -q -j1 -p mint-core system_lifecycle_project_fixture >/dev/null
cargo build -q -j1 -p mint-cli
"$CARGO_TARGET_DIR/debug/mint" build "$tmp" --target lune --verbose >"$tmp/verbose"
"$CARGO_TARGET_DIR/debug/mint" build "$tmp" --target lune >"$tmp/quiet"
if grep -q 'System startup (' "$tmp/quiet"; then echo 'quiet build unexpectedly reports layers' >&2; exit 1; fi
cat > "$tmp/check.py" <<'PY'
import json, os, pathlib
root = pathlib.Path(os.environ['MINT_SYSTEM_LIFECYCLE_FIXTURES'])
plan = json.loads((root / '.mint/manifest.json').read_text())['system_startup']
if os.environ.get('R3_REPORT_CONTROL') == '1':
    plan['server'].reverse()
assert plan == {'client': [['ClientSystem', 'SharedSystem']], 'server': [['First', 'SharedSystem'], ['Last']]}, plan
out = (root / 'verbose').read_text()
for side, layers in plan.items():
    expected = 'System startup (' + side + '):\n' + ''.join(f'  layer {i}: {", ".join(layer)}\n' for i, layer in enumerate(layers, 1))
    assert expected in out, expected
PY
python3 "$tmp/check.py"
if R3_REPORT_CONTROL=1 python3 "$tmp/check.py" >"$tmp/control" 2>&1; then echo 'reversed manifest control passed' >&2; exit 1; fi
grep -F 'AssertionError' "$tmp/control" >/dev/null
# Old version-1 manifests lacked startup metadata; migration must retain outputs.
python3 - <<'PY'
import json, os, pathlib
p = pathlib.Path(os.environ['MINT_SYSTEM_LIFECYCLE_FIXTURES']) / '.mint/manifest.json'
value = json.loads(p.read_text()); del value['system_startup']; p.write_text(json.dumps(value))
PY
"$CARGO_TARGET_DIR/debug/mint" build "$tmp" --target lune --verbose >"$tmp/verbose"
python3 "$tmp/check.py"
echo 'System report: verbose, manifest, migration and reversed-layer control pass'
