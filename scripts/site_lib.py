#!/usr/bin/env python3
"""Shared helpers of the docs-site scripts (`site_gen.py`, `site_snippets.py`,
`site_i18n.py`, `site_check.py`).

Nothing here knows about VitePress: the scripts read and write the Markdown
sources under `site/pages`, and `site_check.py` reads the built HTML.
"""
from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
PAGES = SITE / "pages"
THAI = PAGES / "th"
LOCALE = "th"

FENCE = re.compile(r"^(?P<indent>[ \t]*)(?P<fence>`{3,}|~{3,})(?P<info>.*)$")


@dataclass
class Block:
    """One fenced code block of a Markdown page."""

    start: int  # index of the opening fence line
    end: int  # index of the closing fence line
    indent: str
    fence: str
    info: str
    lang: str
    flags: set = field(default_factory=set)
    meta: dict = field(default_factory=dict)
    body: list = field(default_factory=list)

    @property
    def text(self) -> str:
        return "\n".join(self.body)

    def key(self) -> tuple:
        """What the locale check compares: the info string and the code."""
        return (self.info.strip(), self.text)


def parse_info(info: str) -> tuple[str, set, dict]:
    """`mint check id=a [Title]` -> ("mint", {"check"}, {"id": "a"})."""
    cleaned = re.sub(r"\[[^\]]*\]", " ", info)
    cleaned = re.sub(r"\{[^}]*\}", " ", cleaned).strip()
    tokens = re.findall(r'[^\s"=]+="[^"]*"|\S+', cleaned)
    if not tokens:
        return "", set(), {}
    lang = tokens[0].split(":")[0]
    flags: set = set()
    meta: dict = {}
    for token in tokens[1:]:
        if "=" in token:
            name, value = token.split("=", 1)
            meta[name] = value.strip('"')
        else:
            flags.add(token)
    return lang, flags, meta


def parse_blocks(lines: list[str]) -> list[Block]:
    blocks: list[Block] = []
    index = 0
    while index < len(lines):
        match = FENCE.match(lines[index])
        if not match:
            index += 1
            continue
        indent, fence, info = match["indent"], match["fence"], match["info"]
        close = None
        for cursor in range(index + 1, len(lines)):
            stripped = lines[cursor].strip()
            if stripped.startswith(fence[0] * len(fence)) and set(stripped) == {fence[0]}:
                close = cursor
                break
        if close is None:
            raise ValueError(f"unclosed code fence at line {index + 1}")
        body = [line[len(indent):] if line.startswith(indent) else line.lstrip() for line in lines[index + 1:close]]
        lang, flags, meta = parse_info(info)
        blocks.append(Block(index, close, indent, fence, info, lang, flags, meta, body))
        index = close + 1
    return blocks


def replace_block_body(lines: list[str], block: Block, body: list[str]) -> list[str]:
    new = [block.indent + line if line else line for line in body]
    return lines[: block.start + 1] + new + lines[block.end:]


def split_front_matter(text: str) -> tuple[dict, str]:
    """A small front matter reader: `key: value` lines only (all the site uses)."""
    if not text.startswith("---\n"):
        return {}, text
    end = text.find("\n---\n", 4)
    if end < 0:
        return {}, text
    data: dict = {}
    for line in text[4:end].split("\n"):
        if not line.strip() or line.startswith(" ") or line.startswith("#"):
            continue
        if ":" in line:
            name, value = line.split(":", 1)
            value = value.strip()
            if value in ("true", "false"):
                data[name.strip()] = value == "true"
            else:
                data[name.strip()] = value.strip('"').strip("'")
    return data, text[end + 5:]


def source_hash(text: str) -> str:
    """The hash a Thai page stores of the English text it was translated from.

    The same function is in `site/.vitepress/config.mts` (`sourceHash`); a
    test in `site_check.py` keeps the two in step.
    """
    normal = text.replace("\r\n", "\n")
    return hashlib.sha256(normal.encode("utf-8")).hexdigest()[:16]


def english_pages() -> list[Path]:
    return sorted(
        path
        for path in PAGES.rglob("*.md")
        if THAI not in path.parents and "_generated" not in path.parts and "node_modules" not in path.parts
    )


def thai_pages() -> list[Path]:
    return sorted(THAI.rglob("*.md")) if THAI.exists() else []


def rel(path: Path) -> str:
    return path.relative_to(PAGES).as_posix()


def find_mint() -> str:
    """The compiler under test: `MINT`, the build directory, or PATH."""
    candidates = []
    if os.environ.get("MINT"):
        candidates.append(os.environ["MINT"])
    target = os.environ.get("CARGO_TARGET_DIR")
    exe = "mint.exe" if os.name == "nt" else "mint"
    if target:
        candidates.append(str(Path(target) / "debug" / exe))
    candidates.append(str(ROOT / "target" / "debug" / exe))
    for candidate in candidates:
        if Path(candidate).is_file():
            return candidate
    found = shutil.which("mint")
    if found:
        return found
    raise SystemExit("site: cannot find `mint`. Run `cargo build -p mint-cli`, or set MINT=<path>.")


def run(cmd: list[str], cwd: Path | None = None, env: dict | None = None, timeout: int = 300) -> subprocess.CompletedProcess:
    full_env = dict(os.environ)
    full_env["NO_COLOR"] = "1"
    full_env.pop("CLICOLOR_FORCE", None)
    if env:
        full_env.update(env)
    return subprocess.run(cmd, cwd=cwd, env=full_env, capture_output=True, text=True, timeout=timeout)


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_or_check(path: Path, content: str, check: bool, stale: list[str]) -> None:
    """Write a generated file, or in check mode record that it differs."""
    current = path.read_text(encoding="utf-8") if path.exists() else None
    if current == content:
        return
    if check:
        stale.append(path.relative_to(ROOT).as_posix())
    else:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
