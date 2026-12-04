#!/usr/bin/env python3
"""Keyword completeness of the docs site: every keyword in the shared list has
a section on the keywords page, and the page documents nothing else.

    python3 scripts/site_keywords_check.py

Exits 1 with one line per problem. Prints the coverage line, for the gate log.

The list of words is `data/keywords.json` — the same file the compiler, the
grammars and the highlighter share, so this check cannot drift from them.
The page is `site/pages/reference/keywords.md` (English); the Thai page
includes it, so its anchors are the same by construction.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFS = json.loads((ROOT / "data/keywords.json").read_text(encoding="utf-8"))
PAGE = ROOT / "site/pages/reference/keywords.md"
HEADING = re.compile(r"^###\s+`(@?[A-Za-z][A-Za-z0-9]*)`\s*\{#([^}\s]+)\}\s*$")
ANNOTATIONS = {"server", "client", "ready", "remote", "replicated", "component", "bind"}


def words() -> list[str]:
    names = [name for name, value in DEFS.items() if isinstance(value, list)]
    return [word for name in names for word in DEFS[name]]


def problems(page: str) -> list[str]:
    if not PAGE.is_file():
        return [f"site/pages/reference/keywords.md is missing"]
    documented: list[tuple[str, str]] = []  # (word, anchor)
    for raw in page.splitlines():
        match = HEADING.match(raw.strip())
        if match:
            word, anchor = match.groups()
            documented.append((word.lstrip("@"), anchor))
    found = [word for word, _ in documented]
    required = words()
    out = []
    for word in required:
        if word not in found:
            out.append(f"no section for `{word}` (data/keywords.json lists it)")
    for word, anchor in documented:
        if word not in required:
            out.append(f"documents `{word}` (#{anchor}), which data/keywords.json does not list")
    seen: dict[str, int] = {}
    for word, _ in documented:
        seen[word] = seen.get(word, 0) + 1
    for word, count in sorted(seen.items()):
        if count > 1:
            out.append(f"section for `{word}` appears {count} times")
    return out


def main() -> int:
    if not PAGE.is_file():
        print(f"site keywords check: site/pages/reference/keywords.md is missing", file=sys.stderr)
        return 1
    page = PAGE.read_text(encoding="utf-8")
    fail = problems(page)
    required = len(words())
    if fail:
        for line in fail:
            print(f"site keywords check: {line}", file=sys.stderr)
        return 1
    print(f"site keywords check: {required} of {required} keywords documented")
    print("site keywords check: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
