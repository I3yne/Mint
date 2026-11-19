#!/usr/bin/env python3
"""Render the diagnostic reference from the same catalog embedded by the CLI."""
import json
import re
import sys
from pathlib import Path
root = Path(__file__).resolve().parent.parent
entries = json.loads((root / 'data/errors.json').read_text())
lines = ['# Mint diagnostic codes', '', 'Generated from `data/errors.json`. Run `mint explain MINT0311` for a specific code.', '']
for entry in entries:
    lines.extend([f"## {entry['code']} — {entry['title']}", '', entry['explanation'], '', f"**Fix:** {entry['fix']}", '', '```', entry['example'], '```', ''])
# The Rust test executes each fixture and compares the successfully asserted
# codes with the catalog. Source-text scans cannot establish fixture coverage.
lines.extend([
    '## Location fixtures',
    '',
    'The `round3_diagnostic_matrix` test runs real diagnostic fixtures and checks',
    'their code, line and column against expected values. It fails if any catalog',
    'entry is not exercised; see that test for the fixtures.',
    '',
    f'{len(entries)} catalog codes are subject to this check.',
    '',
])
expected = '\n'.join(lines)
doc = root / 'docs/ERRORS.md'
codes = [entry['code'] for entry in entries]
if len(codes) != len(set(codes)):
    raise SystemExit('duplicate diagnostic catalog codes')
used = set()
for path in list((root / 'crates/mint-core/src').rglob('*.rs')) + list((root / 'crates/mint-cli/src').rglob('*.rs')):
    used.update(re.findall(r'"(MINT[0-9]{4})"', path.read_text()))
missing = used - set(codes)
if missing:
    raise SystemExit(f'diagnostic catalog missing: {sorted(missing)}')
if '--check' in sys.argv:
    if not doc.exists() or doc.read_text() != expected:
        raise SystemExit('docs/ERRORS.md is stale; run scripts/gen-errors.py')
else:
    # newline="" keeps LF on Windows; docs/ERRORS.md is compared byte-for-byte.
    doc.write_text(expected, newline="")
