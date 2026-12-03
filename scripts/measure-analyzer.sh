#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cp "$ROOT/examples/basic/"{mint.config,default.project.json,.luaurc} "$tmp/"
mkdir "$tmp/src"
python3 - "$tmp" "$ROOT" <<'PY'
from pathlib import Path
import sys
p, root = map(Path, sys.argv[1:])
config = p / 'mint.config'
config.write_text(config.read_text().replace('../../tools/luau-lsp', __import__('shutil').which('luau-lsp')).replace('../../spikes/analyze/globalTypes.d.luau', str(root / 'spikes/analyze/globalTypes.d.luau')).replace('bootstrap = true', 'bootstrap = false'))
for i in range(100):
    (p / 'src' / f'Class{i:03}.mint').write_text(f'--!strict\nclassName Class{i:03}\nvar Value: number = {i}\nfunc Get(): number\n    return Value\nend\n')
PY
python3 - "$mint" "$tmp" <<'PY'
import subprocess, sys, time
start = time.perf_counter()
p = subprocess.run([sys.argv[1], 'check', sys.argv[2]], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
print(f'100-file cold mint check: {time.perf_counter() - start:.3f} seconds (exit {p.returncode})')
if p.returncode:
    print(p.stdout)
    raise SystemExit(p.returncode)
PY
