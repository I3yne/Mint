#!/usr/bin/env python3
"""Snippet harness of the docs site: every code block of an English page is
either checked by the real compiler, taken from a real file, produced by the
real compiler, or says why it is not checked.

    python3 scripts/site_snippets.py --check     # the gate: fail on any problem
    python3 scripts/site_snippets.py --write     # refresh generated blocks and excerpts
    python3 scripts/site_snippets.py --check site/pages/guide/classes.md

Fence meta (the words after the language on the opening fence):

  ```mint check                 a complete .mint file; `mint build` must succeed without warnings
  ```mint fragment              class members; wrapped as `--!strict` + `className Snippet` + the code
  ```mint fragment=body         statements; additionally wrapped in `func _snippet() ... end`
  ```mint error=MINT0102        must fail to build with exactly this error code
  ```mint no-check reason="..." not compiled; the reason is required
  ```mint file=examples/basic/src/common/Score.mint lines=1-9
                                an excerpt; must equal those lines of the real file
  ```luau generated=<id>        the Luau the compiler wrote for snippet <id> (never typed by hand)
  ```luau generated-file=examples/combat:shared/Enemy.luau lines=1-20
                                a file of the built example project
  ```luau file=runtime/Pool.luau lines=1-10
                                an excerpt of a real file
  ```luau hand                  hand-written Luau for comparison; not produced by Mint
  ```luau run                    run under Lune, from the repository root; exit 0 required
  ```text diagnostic=<id>       what `mint build` printed for snippet <id>
  ```text file=plugins/component/register.luau.template lines=1-2
                                an excerpt of a real file (also for `ini` fences)
  ```ini plugin-parse name=component from=plugins/component
                                the block is a `plugin.config`: with from=<dir> the directory is
                                copied to `plugins/<name>/` first (and when it holds a plugin.config
                                the block must equal it), then the block becomes the plugin's
                                descriptor; a project that enables the plugin must build

Options: `id=` names a snippet; `name=` sets the file stem (default: the
`className` line, else `Snippet`); `project=` puts several snippets of one page
into one project; `plugins=a,b`; `config="key=value;key=value"`; `side=server`;
`header="extends System;service Players"` and `members="var Hp: number = 1"`
add lines to a fragment's wrapper; `warn=MINT0331` expects that warning;
`mode=debug` on a generated block (default `release`); `out=server/Classes.luau`
picks another output file; `lines=a-b` cuts.

A `mint` or `luau` block without one of these modes fails the check.

Pages the generator writes (`generatedBy:` in the front matter) are proved by
`site_gen.py --check`, so their code blocks carry no mode. A block in such a
page that *does* carry a mode opts into this harness: the runtime-API examples
are `mint check` / `luau run` blocks in generated pages, and this is what
compiles them.

Besides the English pages, the same rules hold for the files of `EXTRA`
(`README.md` at the repository root): its first example is a `mint check` block.
"""
from __future__ import annotations

import argparse
import concurrent.futures
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from site_lib import PAGES, ROOT, Block, english_pages, find_mint, parse_blocks, rel, replace_block_body, run, split_front_matter  # noqa: E402

MINT_MODES = ("check", "fragment", "error", "no-check", "file")
LUAU_MODES = ("generated", "generated-file", "file", "hand", "run")
CODE = re.compile(r"^(error|warning)\[(MINT\d{4}|Luau\.[A-Za-z]+)\]", re.M)
CLASS_NAME = re.compile(r"^(?:className|name|interface|enum|struct)\s+([A-Za-z_][A-Za-z0-9_]*)", re.M)


# Files outside site/pages whose code blocks obey the same rules.
EXTRA = ("README.md",)


class Problem(Exception):
    pass


def mode_of(block: Block) -> str | None:
    if block.lang == "mint":
        modes = MINT_MODES
    elif block.lang == "ini":
        modes = ("plugin-parse", "file")
    elif block.lang == "text":
        modes = ("file",)
    else:
        modes = LUAU_MODES
    found = [mode for mode in modes if mode in block.flags or mode in block.meta]
    if len(found) > 1 and not (set(found) == {"error", "fragment"}):
        raise Problem(f"more than one mode: {', '.join(found)}")
    if not found:
        return None
    return "error" if "error" in found else found[0]


def cut(lines: list[str], spec: str | None) -> list[str]:
    if not spec:
        return lines
    match = re.fullmatch(r"(\d+)-(\d+)", spec)
    if not match:
        raise Problem(f"lines={spec}: expected a-b")
    first, last = int(match[1]), int(match[2])
    if first < 1 or last < first or last > len(lines):
        raise Problem(f"lines={spec}: the file has {len(lines)} lines")
    return lines[first - 1:last]


def strip_trailing_blank(lines: list[str]) -> list[str]:
    while lines and not lines[-1].strip():
        lines = lines[:-1]
    return lines


def snippet_source(block: Block) -> tuple[str, str]:
    """(file stem, file text) of a compiled snippet."""
    fragment = "fragment" in block.flags or "fragment" in block.meta
    if not fragment:
        name = block.meta.get("name")
        if not name:
            found = CLASS_NAME.search(block.text)
            name = found[1] if found else "Snippet"
        return name, block.text + "\n"
    name = block.meta.get("name", "Snippet")
    lines = ["--!strict"]
    if "side" in block.meta:
        lines.append("@" + block.meta["side"])
    lines.append(f"className {name}")
    lines += [part.strip() for part in block.meta.get("header", "").split(";") if part.strip()]
    lines += [part.strip() for part in block.meta.get("members", "").split(";") if part.strip()]
    if block.meta.get("fragment") == "body":
        lines.append("func _snippet()")
        lines += ["    " + line if line else line for line in block.body]
        lines.append("end")
    else:
        lines += block.body
    return name, "\n".join(lines) + "\n"


class Project:
    def __init__(self, key: str):
        self.key = key
        self.blocks: list[Block] = []
        self.results: dict = {}  # mode -> (returncode, stderr, out dir)
        self.dir: Path | None = None

    def plugins(self) -> list[str]:
        names: list[str] = []
        for block in self.blocks:
            for name in block.meta.get("plugins", "").split(","):
                if name.strip() and name.strip() not in names:
                    names.append(name.strip())
        return names

    def settings(self) -> dict:
        wanted: dict = {}
        if self.plugins():
            wanted["plugins"] = ", ".join(self.plugins())
        for block in self.blocks:
            for item in block.meta.get("config", "").split(";"):
                if "=" in item:
                    name, value = item.split("=", 1)
                    wanted[name.strip()] = value.strip()
        return wanted

    def create(self, mint: str, base: Path) -> None:
        """A project as `mint init` writes it, with this snippet's files and settings."""
        self.dir = Path(tempfile.mkdtemp(prefix="p", dir=base)) / "project"
        done = run([mint, "init", str(self.dir)])
        if done.returncode != 0:
            raise Problem(f"`mint init` failed\n{done.stderr}")
        for sample in (self.dir / "src").glob("*.mint"):
            sample.unlink()
        shutil.rmtree(self.dir / "out", ignore_errors=True)
        wanted = self.settings()
        lines = []
        config = self.dir / "mint.config"
        for line in config.read_text(encoding="utf-8").split("\n"):
            name = line.split("=", 1)[0].strip() if "=" in line and not line.startswith("--") else None
            if name in wanted:
                line = f"{name} = {wanted.pop(name)}"
            lines.append(line)
        lines += [f"{name} = {value}" for name, value in wanted.items()]
        config.write_text("\n".join(lines).rstrip("\n") + "\n", encoding="utf-8")
        seen: dict = {}
        for block in self.blocks:
            name, text = snippet_source(block)
            if name in seen:
                raise Problem(f"two snippets of project `{self.key}` are both named {name}; add name=")
            seen[name] = True
            (self.dir / "src" / f"{name}.mint").write_text(text, encoding="utf-8")

    def build(self, mint: str, mode: str, base: Path) -> tuple[int, str, Path]:
        if mode in self.results:
            return self.results[mode]
        if self.dir is None:
            self.create(mint, base)
        shutil.rmtree(self.dir / "out", ignore_errors=True)
        done = run([mint, "build", str(self.dir), "--mode", mode])
        out = self.dir / f"out-{mode}"
        shutil.rmtree(out, ignore_errors=True)
        if (self.dir / "out").exists():
            shutil.move(str(self.dir / "out"), str(out))
        stderr = done.stderr.replace(str(self.dir) + os.sep, "").replace(str(self.dir), ".")
        self.results[mode] = (done.returncode, stderr, out)
        return self.results[mode]


class Page:
    def __init__(self, path: Path):
        self.path = path
        self.lines = path.read_text(encoding="utf-8").split("\n")
        self.blocks = parse_blocks(self.lines)
        self.projects: dict[str, Project] = {}
        self.by_id: dict[str, tuple[Block, Project]] = {}
        self.problems: list[str] = []
        self.counts: dict[str, int] = {}
        self.generated = False

    def where(self, block: Block) -> str:
        return f"{Path(os.path.relpath(self.path, ROOT)).as_posix()}:{block.start + 1}"

    def fail(self, block: Block, message: str) -> None:
        self.problems.append(f"{self.where(block)}: {message}")

    def count(self, what: str) -> None:
        self.counts[what] = self.counts.get(what, 0) + 1

    def collect(self) -> None:
        auto = 0
        for block in self.blocks:
            if block.lang != "mint":
                continue
            try:
                mode = mode_of(block)
            except Problem as problem:
                self.fail(block, str(problem))
                continue
            if mode in ("check", "fragment", "error"):
                auto += 1
                ident = block.meta.get("id", f"#{auto}")
                key = block.meta.get("project", f"snippet:{ident}")
                project = self.projects.setdefault(key, Project(key))
                project.blocks.append(block)
                if ident in self.by_id:
                    self.fail(block, f"id={ident} is used twice on this page")
                self.by_id[ident] = (block, project)

    def expected(self, project: Project) -> tuple[set, set]:
        errors = {block.meta["error"] for block in project.blocks if "error" in block.meta}
        warnings = {block.meta["warn"] for block in project.blocks if "warn" in block.meta}
        return errors, warnings

    def check_projects(self, mint: str, base: Path) -> None:
        for project in self.projects.values():
            first = project.blocks[0]
            try:
                code, stderr, _ = project.build(mint, "release", base)
            except Problem as problem:
                self.fail(first, str(problem))
                continue
            errors, warnings = self.expected(project)
            seen_errors = {match[2] for match in CODE.finditer(stderr) if match[1] == "error"}
            seen_warnings = {match[2] for match in CODE.finditer(stderr) if match[1] == "warning"}
            if errors:
                if code == 0:
                    self.fail(first, f"expected {', '.join(sorted(errors))} but the snippet builds")
                elif seen_errors != errors:
                    self.fail(first, f"expected {', '.join(sorted(errors))}, the compiler reported {', '.join(sorted(seen_errors)) or 'no code'}\n{stderr}")
                for _ in project.blocks:
                    self.count("error")
            else:
                if code != 0:
                    self.fail(first, f"does not build (exit {code})\n{stderr}")
                for block in project.blocks:
                    self.count("fragment" if ("fragment" in block.flags or "fragment" in block.meta) else "check")
            if code == 0 or not errors:
                if seen_warnings != warnings and code == 0:
                    self.fail(first, f"warnings: expected {sorted(warnings) or 'none'}, the compiler reported {sorted(seen_warnings) or 'none'}\n{stderr}")

    def lune_run(self, block: Block) -> None:
        """Run a Luau example under Lune, from the repository root.

        The block may `require("./runtime/<Module>")`; it is written to a
        temporary file in the root (Lune resolves relative requires against the
        file, not the working directory) and deleted afterwards.
        """
        lune = shutil.which("lune")
        if lune is None:
            raise Problem("lune is not on PATH; run scripts/setup-tools.sh first")
        fd, name = tempfile.mkstemp(prefix=".mint-example-", suffix=".luau", dir=ROOT)
        try:
            with os.fdopen(fd, "w", encoding="utf-8") as handle:
                handle.write(block.text)
            done = run([lune, "run", os.path.basename(name)], cwd=ROOT, timeout=120)
        finally:
            try:
                os.unlink(name)
            except OSError:
                pass
        if done.returncode != 0:
            detail = (done.stderr.strip() or done.stdout.strip()) or "no output"
            raise Problem(f"the example does not run under lune\n{detail[-2000:]}")

    def real_file(self, block: Block, name: str) -> list[str]:
        path = (ROOT / name).resolve()
        if ROOT not in path.parents or not path.is_file():
            raise Problem(f"{name}: no such file in the repository")
        return path.read_text(encoding="utf-8").split("\n")

    def plugin_parse(self, block: Block, mint: str, base: Path) -> None:
        """The block is a plugin.config; a project that enables the plugin must build.

        With `from=<dir>` the directory is copied to `plugins/<name>/` first. When the
        directory holds a `plugin.config`, the block must equal it (an excerpt in effect),
        so a descriptor shown in the docs cannot drift from the one the gate parses.
        """
        name = block.meta.get("name", "").strip()
        if not re.fullmatch(r"[a-z][a-z0-9]*", name or ""):
            raise Problem('plugin-parse needs name="<plugin>" (lowercase; the directory the block would live in)')
        source = block.meta.get("from", "").strip()
        source_dir = None
        if source:
            source_dir = (ROOT / source).resolve()
            if ROOT not in source_dir.parents or not source_dir.is_dir():
                raise Problem(f"from={source}: not a directory in the repository")
        target = Path(tempfile.mkdtemp(prefix="pp", dir=base)) / "project"
        done = run([mint, "init", str(target)])
        if done.returncode != 0:
            raise Problem(f"`mint init` failed\n{done.stderr}")
        for sample in (target / "src").glob("*.mint"):
            sample.unlink()
        (target / "src" / "Probe.mint").write_text("--!strict\nclassName Probe\nfunc _init()\nend\n", encoding="utf-8")
        plugin_dir = target / "plugins" / name
        if source_dir is not None:
            plugin_dir.parent.mkdir(parents=True, exist_ok=True)
            shutil.copytree(source_dir, plugin_dir)
        else:
            plugin_dir.mkdir(parents=True)
        (plugin_dir / "plugin.config").write_text("\n".join(block.body).rstrip("\n") + "\n", encoding="utf-8")
        config = target / "mint.config"
        text_of = config.read_text(encoding="utf-8")
        replaced = re.sub(r"(?m)^plugins\s*=.*$", f"plugins = {name}", text_of)
        if replaced == text_of:
            replaced = text_of.rstrip("\n") + f"\nplugins = {name}\n"
        config.write_text(replaced, encoding="utf-8")
        done = run([mint, "build", str(target), "--mode", "release"])
        if done.returncode != 0:
            raise Problem(f"the plugin.config block does not build as plugin '{name}'\n{done.stderr}")
        if source_dir is not None:
            reference = source_dir / "plugin.config"
            if reference.is_file():
                wanted = strip_trailing_blank(reference.read_text(encoding="utf-8").split("\n"))
                if strip_trailing_blank(block.body) != wanted:
                    raise Problem(f"the block differs from {source}/plugin.config")

    def wanted_body(self, block: Block, mint: str, base: Path, examples: dict) -> list[str] | None:
        """The body a derived block must have, or None for a block that is its own source."""
        if block.lang not in ("mint", "luau", "text", "ini"):
            return None
        if block.lang == "text" and "diagnostic" in block.meta:
            ident = block.meta["diagnostic"]
            if ident not in self.by_id:
                raise Problem(f"diagnostic={ident}: no snippet with that id on this page")
            _, stderr, _ = self.by_id[ident][1].build(mint, block.meta.get("mode", "release"), base)
            self.count("diagnostic")
            return cut(strip_trailing_blank([line.rstrip() for line in stderr.split("\n")]), block.meta.get("lines"))
        if block.lang == "text" and "file" not in block.meta:
            return None
        mode = mode_of(block)
        if mode is None:
            if self.generated:
                return None
            if block.lang in ("mint", "luau"):
                raise Problem(f"a `{block.lang}` block needs a mode ({', '.join(MINT_MODES if block.lang == 'mint' else LUAU_MODES)})")
            return None
        if mode == "plugin-parse":
            if block.lang != "ini":
                raise Problem("plugin-parse is a mode of `ini` blocks")
            self.count("plugin-parse")
            self.plugin_parse(block, mint, base)
            return None
        if mode == "no-check":
            if not block.meta.get("reason", "").strip():
                raise Problem('no-check needs reason="..."')
            self.count("no-check")
            return None
        if mode == "hand":
            self.count("hand")
            return None
        if mode == "run":
            if block.lang != "luau":
                raise Problem("run is a mode of `luau` blocks")
            self.count("run")
            self.lune_run(block)
            return None
        if mode == "file":
            self.count("excerpt")
            return cut(strip_trailing_blank(self.real_file(block, block.meta["file"])), block.meta.get("lines"))
        if mode == "generated":
            ident = block.meta["generated"]
            if ident not in self.by_id:
                raise Problem(f"generated={ident}: no snippet with that id on this page")
            source, project = self.by_id[ident]
            code, stderr, out = project.build(mint, block.meta.get("mode", "release"), base)
            if code != 0:
                raise Problem(f"generated={ident}: the snippet does not build\n{stderr}")
            if "out" in block.meta:
                target = out / block.meta["out"]
            else:
                stem = snippet_source(source)[0]
                matches = sorted(path for path in out.rglob(f"{stem}.luau") if "Mint" not in path.relative_to(out).parts)
                if len(matches) != 1:
                    raise Problem(f"generated={ident}: {len(matches)} output files named {stem}.luau; add out=")
                target = matches[0]
            if not target.is_file():
                raise Problem(f"generated={ident}: no output file {block.meta.get('out')}")
            self.count("generated")
            return cut(strip_trailing_blank(target.read_text(encoding="utf-8").split("\n")), block.meta.get("lines"))
        if mode == "generated-file":
            spec = block.meta["generated-file"]
            if ":" not in spec:
                raise Problem("generated-file=<example directory>:<path under out/>")
            example, inner = spec.split(":", 1)
            build_mode = block.meta.get("mode", "release")
            out = build_example(examples, mint, base, example, build_mode)
            target = out / inner
            if not target.is_file():
                raise Problem(f"generated-file={spec}: the build of {example} wrote no such file")
            self.count("generated")
            return cut(strip_trailing_blank(target.read_text(encoding="utf-8").split("\n")), block.meta.get("lines"))
        return None

    def derived(self, mint: str, base: Path, examples: dict, write: bool) -> bool:
        changed = False
        for block in sorted(self.blocks, key=lambda item: -item.start):
            if block.lang not in ("mint", "luau", "text", "ini"):
                continue
            try:
                wanted = self.wanted_body(block, mint, base, examples)
            except Problem as problem:
                self.fail(block, str(problem))
                continue
            if wanted is None or wanted == block.body:
                continue
            if write:
                self.lines = replace_block_body(self.lines, block, wanted)
                changed = True
            else:
                self.fail(block, "the block differs from its source; run `python3 scripts/site_snippets.py --write`")
        if changed:
            self.path.write_text("\n".join(self.lines), encoding="utf-8")
        return changed


def build_example(cache: dict, mint: str, base: Path, example: str, mode: str) -> Path:
    key = (example, mode)
    if key in cache:
        return cache[key]
    source = (ROOT / example).resolve()
    if ROOT not in source.parents or not (source / "mint.config").is_file():
        raise Problem(f"{example}: not a Mint project in the repository")
    target = Path(tempfile.mkdtemp(prefix="e", dir=base)) / source.name
    shutil.copytree(source, target, ignore=shutil.ignore_patterns("out", ".mint", "*.rbxlx"))
    done = run([mint, "build", str(target), "--mode", mode])
    if done.returncode != 0:
        raise Problem(f"{example} does not build in {mode}\n{done.stderr}")
    cache[key] = target / "out"
    return cache[key]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--check", action="store_true")
    group.add_argument("--write", action="store_true")
    parser.add_argument("pages", nargs="*", help="pages to look at (default: every English page)")
    parser.add_argument("--root", help="look at the Markdown files under this directory instead of site/pages")
    args = parser.parse_args()

    if args.pages:
        paths = [Path(page).resolve() for page in args.pages]
    elif args.root:
        paths = sorted(Path(args.root).resolve().rglob("*.md"))
    else:
        # Generated pages are proved by `site_gen.py --check` (they equal what the
        # sources say); a block that carries a mode is checked here like any other.
        paths = list(english_pages()) + [ROOT / name for name in EXTRA if (ROOT / name).exists()]
    mint = find_mint()
    base = Path(tempfile.mkdtemp(prefix="mint-site-snippets-"))
    pages = []
    try:
        for path in paths:
            try:
                page = Page(path)
            except ValueError as error:
                print(f"{path}: {error}", file=sys.stderr)
                return 1
            if not args.root and "generatedBy" in split_front_matter("\n".join(page.lines))[0]:
                page.generated = True
            page.collect()
            pages.append(page)
        with concurrent.futures.ThreadPoolExecutor(max_workers=os.cpu_count() or 2) as pool:
            list(pool.map(lambda page: page.check_projects(mint, base), pages))
        examples: dict = {}
        rewritten = 0
        for page in pages:
            if page.derived(mint, base, examples, args.write):
                rewritten += 1
    finally:
        shutil.rmtree(base, ignore_errors=True)

    problems = [problem for page in pages for problem in page.problems]
    totals: dict[str, int] = {}
    for page in pages:
        for name, number in page.counts.items():
            totals[name] = totals.get(name, 0) + number
    order = ["check", "fragment", "error", "excerpt", "generated", "diagnostic", "hand", "no-check", "plugin-parse", "run"]
    summary = ", ".join(f"{totals.get(name, 0)} {name}" for name in order)
    for problem in problems:
        print(problem, file=sys.stderr)
    where = Path(os.path.relpath(Path(args.root).resolve(), ROOT)).as_posix() if args.root else "site/pages"
    extra = sum(1 for page in pages if not args.root and not args.pages and page.path.parent == ROOT)
    files = f"{len(pages) - extra} pages in {where}" + (f" and {', '.join(EXTRA)}" if extra else "")
    print(f"site snippets: {files}; {summary}; compiler {os.path.relpath(mint, ROOT)}")
    if args.write and rewritten:
        print(f"site snippets: rewrote blocks in {rewritten} page(s)")
    if problems:
        print(f"site snippets: {len(problems)} problem(s)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
