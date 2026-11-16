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
# Which codes have a fixture asserting where the diagnostic points. A test counts
# when it names a code and also asserts a span position in the same test body.
def test_bodies():
    paths = (list((root / 'crates/mint-core/src').rglob('*.rs'))
             + list((root / 'crates/mint-core/tests').rglob('*.rs'))
             + list((root / 'crates/mint-cli/tests').rglob('*.rs')))
    for path in paths:
        text = path.read_text()
        # Split on function boundaries: a helper that asserts a span and a test
        # that names a code must be in the same function to count.
        for block in re.split(r'\n\s*(?:pub\s+)?fn\s', text):
            yield block

covered = sorted({
    code
    for block in test_bodies()
    if re.search(r'span\.(line|column)', block)
    for code in re.findall(r'"(MINT[0-9]{4})"', block)
})
uncovered = [entry['code'] for entry in entries if entry['code'] not in covered]
lines.extend([
    '## Location fixtures',
    '',
    'Coverage of location assertions: whether a test checks *which line* a',
    'diagnostic points at, not merely which code it reports. `scripts/gen-errors.py`',
    'rebuilds both lists from the test sources, so they cannot drift.',
    '',
    f'{len(covered)} of {len(entries)} codes have a location fixture:',
    '',
    '```',
    ' '.join(covered),
    '```',
    '',
])
if uncovered:
    lines.extend([
        f'The remaining {len(uncovered)} codes have no location assertion yet. Many',
        'still report a real source span; they simply lack a test pinning it:',
        '',
        '```',
        ' '.join(uncovered),
        '```',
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
