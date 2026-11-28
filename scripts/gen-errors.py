#!/usr/bin/env python3
"""Render the diagnostic reference from the same catalog embedded by the CLI."""
import json
import re
import sys
from pathlib import Path
root = Path(__file__).resolve().parent.parent
entries = json.loads((root / 'data/errors.json').read_text())
lines = ['# Mint diagnostic codes', '', 'Generated from `data/errors.json`. Run `mint explain MINT0311` for a specific code.', '']
lines.extend([
    'Every code has a **certainty** (decision D124). `definite`: Mint has established what is wrong, and the entry gives a fix.',
    '`probable`: the reported condition is real but has several possible causes, or the check is a heuristic that is usually right.',
    '`possible`: the reported condition may not be a problem at all. A code that is not `definite` never gives a fix, only the possible causes.',
    '',
])
problems = []
lints = {lint['code']: lint for lint in json.loads((root / 'data/lints.json').read_text())['lints']}
for code in lints:
    if code not in {entry['code'] for entry in entries}:
        problems.append(f'{code}: a lint that is not in the catalog')
for entry in entries:
    certainty = entry.get('certainty')
    if certainty not in ('definite', 'probable', 'possible') or not entry.get('reason'):
        problems.append(f"{entry['code']}: needs certainty and reason")
        continue
    stage = entry.get('stage', '')
    if stage not in ('', 'runtime'):
        problems.append(f"{entry['code']}: unknown stage {stage}")
    lines.extend([f"## {entry['code']} — {entry['title']}", '', entry['explanation'], ''])
    if stage == 'runtime':
        lines.extend(['**Stage:** run time. The runtime prints this code in the output of the running game, in a debug build. The compiler never reports it.', ''])
    lines.extend([f"**Certainty:** {certainty}. {entry['reason']}", ''])
    if certainty == 'definite':
        if not entry.get('fix') or entry.get('causes'):
            problems.append(f"{entry['code']}: a definite code has a fix and no causes")
        lines.extend([f"**Fix:** {entry.get('fix', '')}", ''])
    else:
        if entry.get('fix') or len(entry.get('causes', [])) < 2:
            problems.append(f"{entry['code']}: a {certainty} code has no fix and at least two causes")
        lines.append('**Possible causes** (Mint cannot tell which applies):')
        lines.append('')
        lines.extend(f'- {cause}' for cause in entry.get('causes', []))
        lines.append('')
    lint = lints.get(entry['code'])
    if lint:
        runtime = ' A runtime lint: the level applies in debug builds, at run time.' if lint['stage'] == 'runtime' else ''
        lines.extend([f"**Lint:** `{lint['name']}` (category `{lint['category']}`, default `{lint['default']}`). Its level can be changed; see `docs/LINTS.md`.{runtime}", ''])
    lines.extend(['```', entry['example'], '```', ''])
if problems:
    raise SystemExit('diagnostic catalog:\n  ' + '\n  '.join(problems))
# The Rust test executes each fixture and compares the successfully asserted
# codes with the catalog. Source-text scans cannot establish fixture coverage.
lines.extend([
    '## Location fixtures',
    '',
    'The `round3_diagnostic_matrix` test runs real diagnostic fixtures and checks',
    'their code, line and column against expected values. It fails if any catalog',
    'entry is not exercised; see that test for the fixtures.',
    '',
    f"{sum(1 for entry in entries if entry.get('stage') != 'runtime')} catalog codes are subject to this check."
    f" The {sum(1 for entry in entries if entry.get('stage') == 'runtime')} run-time codes are tested in Lune instead"
    ' (`tests/runtime/entry_points.test.luau`, `tests/runtime/net.test.luau`, `tests/fixtures/r9-entry`).',
    '',
])
expected = '\n'.join(lines)
doc = root / 'docs/ERRORS.md'
codes = [entry['code'] for entry in entries]
if len(codes) != len(set(codes)):
    raise SystemExit('duplicate diagnostic catalog codes')
used = set()
for path in list((root / 'crates/mint-core/src').rglob('*.rs')) + list((root / 'crates/mint-cli/src').rglob('*.rs')) + list((root / 'runtime').rglob('*.luau')):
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
