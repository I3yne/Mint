#!/usr/bin/env python3
"""Panic allowlist for non-test compiler code (Round 5 M2.3).

`clippy::unwrap_used` and `clippy::expect_used` are denied outside tests, so the
only deliberate panics left are `.invariant("...")` sites and a handful of
`assert!`/`unreachable!` lines. This script is what keeps them documented:

  * every site found in the source must be covered by `data/panic-allowlist.json`
    (the invariant's message -> the category that explains why it holds);
  * every allowlist entry must still be used;
  * `docs/PANIC_ALLOWLIST.md` (the readable list of every kept site) must match.

Run without arguments to regenerate the document; `--check` is what the gate
runs.
"""
import json
import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
allow = json.loads((root / 'data/panic-allowlist.json').read_text())
categories = allow['categories']
messages = allow['invariants']
assertions = allow['assertions']

INVARIANT = re.compile(r'\.invariant\(\s*"((?:[^"\\]|\\.)*)"')
MACRO = re.compile(r'\b(panic!|unreachable!|todo!|unimplemented!|assert!|assert_eq!|assert_ne!|debug_assert!|debug_assert_eq!|debug_assert_ne!)')
FN = re.compile(r'^\s*(?:pub(?:\([a-z]+\))?\s+)?(?:const\s+)?(?:async\s+)?fn\s+([A-Za-z_0-9]+)', re.M)


def skip_literal(text: str, i: int) -> int:
    """If a comment, string or char literal starts at `i`, return the index just
    past it; otherwise return `i`."""
    if text.startswith('//', i):
        end = text.find('\n', i)
        return len(text) if end < 0 else end
    if text.startswith('/*', i):
        depth, i = 1, i + 2
        while i < len(text) and depth:
            if text.startswith('/*', i):
                depth, i = depth + 1, i + 2
            elif text.startswith('*/', i):
                depth, i = depth - 1, i + 2
            else:
                i += 1
        return i
    raw = re.match(r'b?r(#*)"', text[i:i + 40])
    if raw and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == '_')):
        closing = '"' + raw.group(1)
        end = text.find(closing, i + raw.end())
        return len(text) if end < 0 else end + len(closing)
    if text[i] == '"':
        i += 1
        while i < len(text) and text[i] != '"':
            i += 2 if text[i] == '\\' else 1
        return i + 1
    if text[i] == "'":
        char = re.match(r"'(\\.[^']*|[^'\\])'", text[i:i + 12])
        if char:
            return i + char.end()
    return i


def item_end(text: str, i: int) -> int:
    """Index just past the item starting at `i`: its matching `}` or its `;`."""
    depth = 0
    while i < len(text):
        skipped = skip_literal(text, i)
        if skipped != i:
            i = skipped
            continue
        if text[i] == '{':
            depth += 1
        elif text[i] == '}':
            depth -= 1
            if depth == 0:
                return i + 1
        elif text[i] == ';' and depth == 0:
            return i + 1
        i += 1
    return len(text)


def non_test(text: str) -> str:
    """The file with every `#[cfg(test)]` item blanked (line count preserved).
    Comments and literals elsewhere are blanked too, so a `.unwrap()` in a doc
    comment or a string is not mistaken for code."""
    out = []
    i = 0
    while i < len(text):
        if text.startswith('#[cfg(test)]', i):
            end = item_end(text, i + len('#[cfg(test)]'))
            out.append(re.sub(r'[^\n]', ' ', text[i:end]))
            i = end
            continue
        skipped = skip_literal(text, i)
        if skipped != i:
            literal = text[i:skipped]
            # Keep string literals (invariant messages live in them); blank comments.
            out.append(re.sub(r'[^\n]', ' ', literal) if literal.startswith('/') else literal)
            i = skipped
            continue
        out.append(text[i])
        i += 1
    return ''.join(out)


def enclosing(text: str, offset: int) -> str:
    name = '(module)'
    for match in FN.finditer(text):
        if match.start() > offset:
            break
        name = match.group(1)
    return name


sites = []        # (file, function, message)
asserts = []      # (file, function, macro)
problems = []
for path in sorted(root.glob('crates/*/src/**/*.rs')):
    relative = path.relative_to(root).as_posix()
    if relative.endswith('mint-core/src/invariant.rs'):
        continue  # the helper itself: the one sanctioned `panic!`
    text = non_test(path.read_text())
    for match in INVARIANT.finditer(text):
        sites.append((relative, enclosing(text, match.start()), match.group(1)))
    for match in MACRO.finditer(text):
        line_start = text.rfind('\n', 0, match.start()) + 1
        if text[line_start:match.start()].lstrip().startswith('//'):
            continue
        asserts.append((relative, enclosing(text, match.start()), match.group(1)))
    code_only = re.sub(r'"(?:[^"\\]|\\.)*"', lambda m: re.sub(r'[^\n]', ' ', m.group(0)), text)
    for match in re.finditer(r'\.(unwrap\(\)|expect\()', code_only):
        line = text.count('\n', 0, match.start()) + 1
        problems.append(f'{relative}:{line}: raw .{match.group(1)} in non-test code; use a Diagnostic or .invariant("...")')

for file, function, message in sites:
    if message not in messages:
        problems.append(f'{file}: {function}: invariant "{message}" is not in data/panic-allowlist.json')
    elif messages[message] not in categories:
        problems.append(f'allowlist: "{message}" names unknown category {messages[message]}')
used = {message for _, _, message in sites}
for message in messages:
    if message not in used:
        problems.append(f'allowlist: "{message}" is no longer used in the source; remove it')
assert_keys = {f'{file}::{function}::{macro}' for file, function, macro in asserts}
for key in sorted(assert_keys):
    if key not in assertions:
        problems.append(f'assertion {key} is not in data/panic-allowlist.json')
for key in assertions:
    if key not in assert_keys:
        problems.append(f'allowlist: assertion {key} is no longer in the source; remove it')

lines = [
    '# Kept panic sites',
    '',
    'Generated by `scripts/check-panic-allowlist.py` from the source and `data/panic-allowlist.json`. Do not edit by hand.',
    '',
    '`clippy::unwrap_used` and `clippy::expect_used` are denied for non-test code in both crates.',
    'A site that cannot fail says so with `.invariant("...")` (`crates/mint-core/src/invariant.rs`),',
    'and is listed here with the reason the invariant holds. Anything that depends on user input is a',
    'diagnostic instead. If one of these ever fires, the CLI reports an internal compiler error (exit 3).',
    '',
    f'{len(sites)} `.invariant` sites, {len(used)} distinct invariants, {len(asserts)} assertions.',
    '',
    '## Why each category holds',
    '',
]
for name, why in categories.items():
    count = sum(1 for _, _, message in sites if messages.get(message) == name)
    lines += [f'### {name} ({count} sites)', '', why, '']
lines += ['## Sites', '', '| File | Function | Invariant | Category |', '|---|---|---|---|']
for file, function, message in sorted(sites):
    lines.append(f'| `{file}` | `{function}` | {message} | {messages.get(message, "?")} |')
lines += ['', '## Assertions', '', '| File | Function | Macro | Why it holds |', '|---|---|---|---|']
for file, function, macro in sorted(asserts):
    lines.append(f'| `{file}` | `{function}` | `{macro}` | {assertions.get(f"{file}::{function}::{macro}", "?")} |')
lines += [
    '',
    '## Indexing and slicing',
    '',
    allow['indexing'],
    '',
]
expected = '\n'.join(lines)
doc = root / 'docs/PANIC_ALLOWLIST.md'
if problems:
    raise SystemExit('panic allowlist:\n  ' + '\n  '.join(problems))
if '--check' in sys.argv:
    if not doc.exists() or doc.read_text() != expected:
        raise SystemExit('docs/PANIC_ALLOWLIST.md is stale; run scripts/check-panic-allowlist.py')
else:
    doc.write_text(expected, newline='')
print(f'panic allowlist OK: {len(sites)} invariant sites, {len(asserts)} assertions')
