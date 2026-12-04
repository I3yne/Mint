#!/usr/bin/env python3
"""Quality checks of the docs site: the Markdown sources and the built HTML.

    python3 scripts/site_check.py --sources              # the pages as written
    python3 scripts/site_check.py --built                # site/.vitepress/dist as built
    python3 scripts/site_check.py --sources --built      # both (the gate)
    python3 scripts/site_check.py --built --dist <dir> --pages <dir>   # another tree (the self-test)

Sources (`site/pages`, both locales):
  S1 no root-absolute internal link in a page (D171: links are relative);
  S2 no `TODO`, `TBD`, `FIXME`, `XXX`, "coming soon" or "lorem ipsum" in prose;
  S3 no overclaim ("production-ready", "fully tested", "battle-tested",
     "bug-free", "guaranteed" and similar) unless the same line negates it;
  S4 every link of `site/nav.json` is a page, in both locales.
  S5 the README carries the AI-authorship notice (Round 11, M4).

Built HTML (`site/.vitepress/dist`):
  B1 `<html lang>` is `en` for the root locale and `th` under `th/`;
  B2 every page has the viewport meta tag (mobile layout) and the built CSS has
     the dark theme's tokens (dark mode); nothing visual is claimed beyond that;
  B3 no page loads anything from another host: no `http` URL in a `src`, in a
     stylesheet, preload, icon or script `href`, or in a CSS `url()`/`@import`;
  B4 every internal link leads to a built page;
  B5 every `#anchor` of an internal link exists in its target page;
  B6 every English page has a Thai counterpart, and every Thai page shows one of
     the generated banners or is a reviewed translation;
  B7 sizes: page count per locale, the largest page, the total size are
     reported; a page above the limit fails;
  B8 a Thai page has the same heading anchors, in the same order, as its
     English page (`site_i18n.py --write` adds them to a translated page).
  B9 every built page carries the AI-authorship notice in its locale
     (Round 11, M4); it comes from the layout slot in site/.vitepress/theme,
     so a page without it means the layout was not applied. The not-found
     page is exempt: it is not a content page. (Round 14 M6 strengthened
     this from the two home pages to every page.)
"""
from __future__ import annotations

import argparse
import html
import os
import re
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))
from site_lib import PAGES, ROOT, SITE, load_json, parse_blocks  # noqa: E402

BASE = "/Mint/"
MAX_PAGE_BYTES = 1_500_000
MARKERS = re.compile(r"\b(TODO|TBD|FIXME|XXX)\b|coming soon|lorem ipsum", re.I)
OVERCLAIMS = [
    "production-ready", "production ready", "fully tested", "fully verified", "battle-tested", "battle tested",
    "bug-free", "bug free", "guaranteed", "rock-solid", "enterprise-grade", "blazing", "100% ",
    "พร้อมใช้งานจริง", "ทดสอบครบถ้วน", "ไร้บั๊ก", "รับประกัน",
]
NEGATIONS = re.compile(r"\b(not|no|never|nor|without|isn't|cannot|neither)\b|ไม่|ยังไม่|ไม่ได้|ไม่มี", re.I)
MD_LINK = re.compile(r"\]\((/[^)\s]*)\)")
HREF = re.compile(r"<a\s[^>]*?href=\"([^\"]*)\"", re.I)
ID = re.compile(r"\sid=\"([^\"]+)\"")


def prose_lines(text: str) -> list[tuple[int, str]]:
    """(line number, line) for every line outside fenced code, without inline code."""
    lines = text.split("\n")
    inside = set()
    for block in parse_blocks(lines):
        inside.update(range(block.start, block.end + 1))
    start = 0
    if lines and lines[0] == "---":
        for index in range(1, len(lines)):
            if lines[index] == "---":
                start = index + 1
                break
    out = []
    for index, line in enumerate(lines):
        if index in inside:
            continue
        cleaned = re.sub(r"`[^`\n]*`", " ", line)
        if index < start:
            # front matter: links and markers count, so keep the line
            cleaned = line
        out.append((index + 1, cleaned))
    return out


class Checker:
    def __init__(self) -> None:
        self.problems: list[str] = []
        self.notes: list[str] = []

    def fail(self, message: str) -> None:
        self.problems.append(message)

    # ---- sources ---------------------------------------------------------
    def sources(self, pages: Path, nav_file: Path | None) -> None:
        files = sorted(path for path in pages.rglob("*.md") if "node_modules" not in path.parts)
        for path in files:
            name = path.relative_to(pages).as_posix()
            text = path.read_text(encoding="utf-8")
            for number, line in prose_lines(text):
                for link in MD_LINK.findall(line):
                    self.fail(f"S1 {name}:{number}: root-absolute link `{link}`; write a relative link (D171)")
                marker = MARKERS.search(line)
                if marker:
                    self.fail(f"S2 {name}:{number}: `{marker[0]}` left in a published page")
                lowered = line.lower()
                for phrase in OVERCLAIMS:
                    at = lowered.find(phrase)
                    if at >= 0 and not NEGATIONS.search(lowered[:at]):
                        self.fail(f"S3 {name}:{number}: overclaim `{phrase.strip()}`; say what was tested instead")
        readme = ROOT / "README.md"
        if readme.is_file() and "written by AI coding agents, working under the direction of the owner (I3nyx)" not in readme.read_text(encoding="utf-8"):
            self.fail("S5 README.md: the AI-authorship notice is missing or its wording changed")
        if nav_file and nav_file.exists():
            nav = load_json(nav_file)

            def walk(entries: list) -> None:
                for entry in entries:
                    link = entry.get("link")
                    if link:
                        for prefix in ("", "th/"):
                            target = link.strip("/")
                            candidates = [pages / f"{prefix}{target}.md", pages / prefix / target / "index.md"]
                            if not link.startswith("/") or not any(candidate.is_file() for candidate in candidates):
                                self.fail(f"S4 site/nav.json: `{link}` is not a page in `{prefix or 'the root locale'}`")
                    walk(entry.get("items", []))

            walk(nav["nav"])
            walk(nav["sidebar"])
        self.notes.append(f"sources: {len(files)} Markdown files")

    # ---- built -----------------------------------------------------------
    def target_of(self, dist: Path, page: Path, href: str) -> tuple[Path | None, str]:
        """The built file an internal href leads to, and its fragment."""
        parts = urlsplit(href)
        path = unquote(parts.path)
        fragment = unquote(parts.fragment)
        if not path:
            return page, fragment
        if path.startswith("/"):
            if not path.startswith(BASE):
                return None, fragment
            base = dist / path[len(BASE):]
        else:
            base = (page.parent / path)
        # Normalised, so that `guide/../reference/errors.html` is the key the id table has.
        base = Path(os.path.normpath(str(base)))
        candidates = [base, Path(str(base) + ".html"), base / "index.html"]
        for candidate in candidates:
            if candidate.is_file():
                return candidate, fragment
        return None, fragment

    def built(self, dist: Path) -> None:
        if not dist.is_dir():
            self.fail(f"{dist}: no built site; run `npm run build` in site/")
            return
        files = sorted(dist.rglob("*.html"))
        ids: dict[Path, set] = {}
        texts: dict[Path, str] = {}
        for path in files:
            texts[path] = path.read_text(encoding="utf-8")
            ids[path] = {html.unescape(value) for value in ID.findall(texts[path])}
        english = [path for path in files if path.relative_to(dist).parts[0] != "th" and path.name != "404.html"]
        thai = [path for path in files if path.relative_to(dist).parts[0] == "th"]
        links = anchors = 0
        for path in files:
            name = path.relative_to(dist).as_posix()
            text = texts[path]
            lang = re.search(r"<html[^>]*\slang=\"([^\"]*)\"", text)
            wanted = "th" if name.startswith("th/") else "en"
            if name != "404.html" and (not lang or lang[1] != wanted):
                self.fail(f"B1 {name}: <html lang> is {lang[1] if lang else 'missing'}, expected {wanted}")
            if not re.search(r"<meta name=\"viewport\" content=\"[^\"]*width=device-width", text):
                self.fail(f"B2 {name}: no viewport meta tag")
            for attribute in re.findall(r"\s(?:src|srcset|poster)=\"(https?:)?//[^\"]*\"", text):
                self.fail(f"B3 {name}: loads a resource from another host")
                break
            for tag in re.findall(r"<(?:link|script)\s[^>]*>", text):
                if re.search(r"(?:href|src)=\"(?:https?:)?//", tag) and not re.search(r"rel=\"(?:canonical|alternate|me)\"", tag):
                    self.fail(f"B3 {name}: `{tag[:80]}` loads from another host")
            for href in HREF.findall(text):
                href = html.unescape(href)
                if re.match(r"^[a-z][a-z0-9+.-]*:", href) or href.startswith("//"):
                    continue
                target, fragment = self.target_of(dist, path, href)
                links += 1
                if target is None:
                    self.fail(f"B4 {name}: link `{href}` leads to no built page")
                    continue
                if fragment and target.suffix == ".html":
                    anchors += 1
                    if fragment not in ids.get(target, set()):
                        self.fail(f"B5 {name}: `{href}`: no element with id `{fragment}` in {target.relative_to(dist).as_posix()}")
        for sheet in dist.rglob("*.css"):
            css = sheet.read_text(encoding="utf-8")
            if re.search(r"url\(\s*[\"']?(?:https?:)?//", css) or re.search(r"@import\s+[\"'](?:https?:)?//", css):
                self.fail(f"B3 {sheet.relative_to(dist).as_posix()}: the stylesheet loads from another host")
        styles = "".join(sheet.read_text(encoding="utf-8") for sheet in dist.rglob("*.css"))
        if not re.search(r"\.dark\s*\{[^}]*--vp-c-bg", styles):
            self.fail("B2 the built CSS has no `.dark` block with the theme's colour tokens")
        for path in english:
            name = path.relative_to(dist).as_posix()
            if not (dist / "th" / name).is_file():
                self.fail(f"B6 {name}: no Thai counterpart th/{name}")
        for path in thai:
            name = path.relative_to(dist).as_posix()
            banners = set(re.findall(r"data-banner=\"([a-z-]+)\"", texts[path]))
            if "missing-source" in banners:
                self.fail(f"B6 {name}: a Thai page without `translationOf`")
            # A reviewed, current translation shows no banner; the locale check knows which pages those are.
            if not banners and not self.reviewed(name):
                self.fail(f"B6 {name}: no translation banner, and the page is not a reviewed translation")
        # B8: a Thai page has the heading anchors of its English page, in the same
        # order, so `page#anchor` means the same place in both languages.
        heading = re.compile(r"<h([2-6])\s[^>]*\bid=\"([^\"]*)\"")
        compared = 0
        for path in thai:
            name = path.relative_to(dist).as_posix()
            source = dist / name[len("th/"):]
            if not source.is_file():
                continue
            compared += 1
            wanted = heading.findall(texts[source])
            have = heading.findall(texts[path])
            if wanted != have:
                at = next((index for index, pair in enumerate(zip(wanted, have)) if pair[0] != pair[1]), min(len(wanted), len(have)))
                left = wanted[at][1] if at < len(wanted) else "(none)"
                right = have[at][1] if at < len(have) else "(none)"
                self.fail(f"B8 {name}: heading {at + 1} has the anchor `{html.unescape(right)}`, the English page has `{html.unescape(left)}`; run `python3 scripts/site_i18n.py --write`")
        self.notes.append(f"built: heading anchors of {compared} Thai pages equal those of their English pages")
        for path in files:
            name = path.relative_to(dist).as_posix()
            if name == "404.html":
                continue
            needle = "โค้ดทั้งหมดในโปรเจกต์นี้เขียนโดย AI coding agents" if name.startswith("th/") else "All of the code in this project was written by AI coding agents"
            if needle not in texts[path]:
                self.fail(f"B9 {name}: the AI-authorship notice is missing")
        sizes = sorted(((path.stat().st_size, path.relative_to(dist).as_posix()) for path in files), reverse=True)
        for size, name in sizes:
            if size > MAX_PAGE_BYTES:
                self.fail(f"B7 {name}: {size} bytes, above the limit of {MAX_PAGE_BYTES}")
        total = sum(path.stat().st_size for path in dist.rglob("*") if path.is_file())
        self.notes.append(f"built: {len(english)} English pages, {len(thai)} Thai pages, {links} internal links, {anchors} anchors checked")
        if sizes:
            self.notes.append(f"built: largest page {sizes[0][1]} ({sizes[0][0] // 1024} KB), whole site {total // 1024} KB")

    def reviewed(self, built_name: str) -> bool:
        stem = built_name[len("th/"):-len(".html")]
        for candidate in (self.pages / "th" / f"{stem}.md",):
            if candidate.is_file():
                return bool(re.search(r"^reviewed:\s*true\s*$", candidate.read_text(encoding="utf-8"), re.M))
        return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--sources", action="store_true")
    parser.add_argument("--built", action="store_true")
    parser.add_argument("--pages", default=str(PAGES))
    parser.add_argument("--dist", default=str(SITE / ".vitepress" / "dist"))
    parser.add_argument("--nav", default=str(SITE / "nav.json"))
    args = parser.parse_args()
    if not (args.sources or args.built):
        parser.error("say --sources, --built or both")
    checker = Checker()
    checker.pages = Path(args.pages)
    if args.sources:
        checker.sources(Path(args.pages), Path(args.nav))
    if args.built:
        checker.built(Path(args.dist))
    for note in checker.notes:
        print(f"site check: {note}")
    for problem in checker.problems:
        print(problem, file=sys.stderr)
    if checker.problems:
        print(f"site check: {len(checker.problems)} problem(s)", file=sys.stderr)
        return 1
    print("site check: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
