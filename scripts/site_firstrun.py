#!/usr/bin/env python3
"""The first-run test of the docs site: the "Your first project" guide is
executed. A temporary project is made from the guide's own commands and files,
with the real compiler, and what the guide says you will see is compared with
what is there. A guide that no longer works fails the gate.

    python3 scripts/site_firstrun.py
    python3 scripts/site_firstrun.py --keep       # leave the temporary project
    python3 scripts/site_firstrun.py --page <file.md>

The script reads these code blocks of the page, in page order:

  ```sh firstrun                 every line is a command, run in the guide's
                                 working directory (`cd` is followed). `mint`
                                 is the compiler under test.
  ```sh firstrun needs=rojo,luau-lsp
                                 as above, but skipped (and reported) when one
                                 of the named programs is not on PATH.
  ```mint ... firstrun=src/A.mint
                                 the block is written to that path: a file the
                                 reader is told to create.
  ```mint ... firstrun-same=src/Hello.mint
                                 the file must already exist with exactly this
                                 content: a file the guide says a command made.
  ```text firstrun-tree=out      the block must equal the sorted list of files
                                 under that directory at this point.
  ```text firstrun-output        the block must equal what the last `firstrun`
                                 command printed (paths made relative). Not
                                 compared when that command's block was skipped.
  ```text firstrun-tail          the block must equal the last line the last
                                 `firstrun` command printed. Not compared when
                                 that command's block was skipped.

Every command must exit with 0. Other blocks are ignored.
"""
from __future__ import annotations

import argparse
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from site_lib import PAGES, ROOT, find_mint, parse_blocks, parse_info  # noqa: E402

DEFAULT_PAGE = PAGES / "start" / "first-project.md"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--page", default=str(DEFAULT_PAGE))
    parser.add_argument("--keep", action="store_true")
    args = parser.parse_args()
    page = Path(args.page).resolve()
    name = os.path.relpath(page, ROOT)
    lines = page.read_text(encoding="utf-8").split("\n")
    mint = find_mint()
    work = Path(tempfile.mkdtemp(prefix="mint-site-firstrun-"))
    cwd = work
    problems: list[str] = []
    skipped: list[str] = []
    ran = wrote = compared = 0
    last_output = ""
    last_skipped = False

    def fail(block, text: str) -> None:  # noqa: E306
        problems.append(f"{name}:{block.start + 1}: {text}")

    try:
        for block in parse_blocks(lines):
            lang, flags, meta = parse_info(block.info)
            body = "\n".join(block.body)
            if lang == "sh" and "firstrun" in flags:
                missing = [tool for tool in meta.get("needs", "").split(",") if tool and not shutil.which(tool)]
                last_skipped = bool(missing)
                if missing:
                    skipped.append(f"{name}:{block.start + 1}: `{block.body[0] if block.body else ''}` ... (not on PATH: {', '.join(missing)})")
                    continue
                for line in block.body:
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    words = shlex.split(line)
                    if words[0] == "cd":
                        cwd = (cwd / words[1]).resolve()
                        if not cwd.is_dir() or work not in [cwd, *cwd.parents]:
                            fail(block, f"`{line}`: no such directory inside the temporary project")
                            cwd = work
                        continue
                    if words[0] == "mint":
                        words[0] = mint
                    done = subprocess.run(words, cwd=cwd, capture_output=True, text=True)
                    ran += 1
                    last_output = (done.stdout + done.stderr).replace(str(cwd) + os.sep, "").replace(str(work) + os.sep, "")
                    if done.returncode != 0:
                        fail(block, f"`{line}` exited with {done.returncode}:\n{last_output[-800:]}")
            elif lang == "mint" and "firstrun" in meta:
                target = cwd / meta["firstrun"]
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(body + "\n", encoding="utf-8")
                wrote += 1
            elif lang == "mint" and "firstrun-same" in meta:
                target = cwd / meta["firstrun-same"]
                compared += 1
                if not target.is_file():
                    fail(block, f"the guide shows `{meta['firstrun-same']}`, and no such file exists at this point")
                elif target.read_text(encoding="utf-8").rstrip("\n") != body.rstrip("\n"):
                    fail(block, f"the guide's `{meta['firstrun-same']}` differs from the file the commands made")
            elif lang == "text" and "firstrun-tree" in meta:
                base = cwd / meta["firstrun-tree"]
                found = sorted(path.relative_to(cwd).as_posix() for path in base.rglob("*") if path.is_file())
                compared += 1
                if found != [line.strip() for line in block.body if line.strip()]:
                    fail(block, f"the file list of `{meta['firstrun-tree']}/` differs. It is now:\n" + "\n".join(found))
            elif lang == "text" and "firstrun-output" in flags and not last_skipped:
                compared += 1
                if last_output.strip() != body.strip():
                    fail(block, "the output shown differs from what the command printed:\n" + last_output.strip())
            elif lang == "text" and "firstrun-tail" in flags and not last_skipped:
                compared += 1
                tail = [line for line in last_output.strip().split("\n") if line.strip()][-1:] or [""]
                if tail[0].strip() != body.strip():
                    fail(block, f"the last line shown differs from what the command printed: `{tail[0].strip()}`")
        if ran == 0:
            problems.append(f"{name}: no `sh firstrun` block; the guide is not being tested")
    finally:
        if args.keep:
            print(f"site firstrun: project kept in {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)
    for text in skipped:
        print(f"site firstrun: skipped {text}")
    for text in problems:
        print(f"site firstrun: {text}", file=sys.stderr)
    if problems:
        print(f"site firstrun: {len(problems)} problem(s)", file=sys.stderr)
        return 1
    print(f"site firstrun: {name}: {ran} commands ran, {wrote} files written from the guide, {compared} comparisons, {len(skipped)} block(s) skipped")
    return 0


if __name__ == "__main__":
    sys.exit(main())
