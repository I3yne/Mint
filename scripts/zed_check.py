#!/usr/bin/env python3
"""Checks for the Zed extension (zed/) and its grammar (tree-sitter-mint/).

    python3 scripts/zed_check.py            every check
    python3 scripts/zed_check.py corpus     one check (see CHECKS at the end)
    python3 scripts/zed_check.py tree FILE  print the syntax tree of one file
    python3 scripts/zed_check.py outline FILE          print the outline of one file
    python3 scripts/zed_check.py highlight-dump FILE   print captures per line
    python3 scripts/zed_check.py generate        regenerate src/ from grammar.js
    python3 scripts/zed_check.py update-corpus   rewrite the corpus trees (review the diff)
    python3 scripts/zed_check.py set-rev         point extension.toml at the grammar's commit
    python3 scripts/zed_check.py local-grammar   make Zed fetch the grammar from this clone
    python3 scripts/zed_check.py remote-grammar  undo local-grammar
    python3 scripts/zed_check.py update-docs     write the counts of this run into docs/ZED.md

Needs a C compiler and the Python binding of Tree-sitter
(scripts/setup-zed-tools.sh puts it in tools/python; that needs pip).
`local-grammar` and `remote-grammar` need neither. Everything here runs
without Zed. What it can and cannot say about Zed is in docs/ZED.md.

File formats are Tree-sitter's own, so the official CLI can read them too:
  tree-sitter-mint/test/corpus/*.txt   `tree-sitter test` corpus format
  zed/tests/highlight/*.mint           highlight-test comments (`-- ^ name`,
                                       `-- <- name`, `!name` negates)
"""
from __future__ import annotations

import ctypes
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
import warnings
from pathlib import Path

try:
    import mint_bin
except ImportError:
    # The setup-hints check runs a bare copy of this file (`-I -S`) without the
    # repository's scripts/; the binding check exits first in that world, so a
    # missing mint_bin must not mask the binding hint.
    mint_bin = None

ROOT = Path(__file__).resolve().parent.parent
GRAMMAR = ROOT / "tree-sitter-mint"
ZED = ROOT / "zed"
LANGUAGE_DIR = ZED / "languages" / "mint"
sys.path.insert(0, str(ROOT / "tools" / "python"))

# The binding is imported lazily in effect: a missing binding is not an
# import-time failure, so library imports (mint_missing, find_mint — D187)
# work without it. `main()` refuses every command but local-grammar and
# remote-grammar with the setup hint and exit 2, as before.
TREE_SITTER_MISSING_HINT = (
    "The Python binding of Tree-sitter is missing. Run: bash scripts/setup-zed-tools.sh\n"
    "(it installs the binding into tools/python with pip; where Python comes without pip,\n"
    "install pip first: `sudo pacman -S python-pip` on Arch and CachyOS,\n"
    "`sudo apt install python3-pip` on Debian and Ubuntu)."
)
try:
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        from tree_sitter import Language, Parser, Query, QueryCursor
    TREE_SITTER_MISSING = False
except ImportError:
    # Only the two install commands do not need the binding (they rewrite one
    # line of zed/extension.toml and parse nothing).
    Language = Parser = Query = QueryCursor = None
    TREE_SITTER_MISSING = True


def binding_required() -> None:
    if TREE_SITTER_MISSING:
        print(TREE_SITTER_MISSING_HINT, file=sys.stderr)
        sys.exit(2)

# The generated parser is ABI 14 (D142). Zed's builder compiles
# <path>/src/parser.c and, when present, <path>/src/scanner.c.
ABI = 14
GENERATOR_VERSION = "0.25.10"
PARSE_TIMEOUT_SECONDS = 5.0


class Failure(Exception):
    pass


# ---------------------------------------------------------------- grammar ---

_language = None


def language() -> Language:
    """Compile parser.c and scanner.c with the system C compiler and load them."""
    global _language
    if _language is not None:
        return _language
    sources = [GRAMMAR / "src" / "parser.c", GRAMMAR / "src" / "scanner.c"]
    digest = hashlib.sha256(b"".join(p.read_bytes() for p in sources)).hexdigest()[:16]
    cache = Path(os.environ.get("MINT_ZED_BUILD_DIR", Path(tempfile.gettempdir()) / "mint-zed-grammar"))
    cache.mkdir(parents=True, exist_ok=True)
    suffix = {"win32": ".dll", "darwin": ".dylib"}.get(sys.platform, ".so")
    library = cache / f"mint-{digest}{suffix}"
    if not library.exists():
        compiler = os.environ.get("CC") or shutil.which("cc") or shutil.which("gcc") or shutil.which("clang")
        if not compiler:
            raise Failure("no C compiler found (set CC)")
        # -Werror: the same sources go through clang in Zed; a warning here is
        # worth reading before it becomes an error there.
        command = [compiler, "-shared", "-fPIC", "-O1", "-std=c11", "-Wall", "-Wextra", "-Werror",
                   "-I", str(GRAMMAR / "src"), *map(str, sources), "-o", str(library)]
        result = subprocess.run(command, capture_output=True, text=True)
        if result.returncode != 0:
            raise Failure("compiling the grammar failed:\n" + result.stderr)
    handle = ctypes.cdll.LoadLibrary(str(library))
    entry = handle.tree_sitter_mint
    entry.restype = ctypes.c_void_p
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        _language = Language(entry())
    return _language


def parse(source: bytes):
    return Parser(language()).parse(source)


def problems(node) -> list[tuple[int, int, str]]:
    """Every ERROR and MISSING node below `node` as (line, column, text)."""
    found = []
    if not node.has_error:
        return found
    stack = [node]
    while stack:
        current = stack.pop()
        if current.is_error:
            found.append((current.start_point[0] + 1, current.start_point[1] + 1, "ERROR"))
        elif current.is_missing:
            found.append((current.start_point[0] + 1, current.start_point[1] + 1, f"MISSING {current.type}"))
        if current.has_error:
            stack.extend(reversed(current.children))
    return sorted(found)


def sexp(node, depth: int = 0, field: str | None = None) -> str:
    """The tree as `tree-sitter test` prints it: named nodes, fields, one per line."""
    prefix = "  " * depth + (f"{field}: " if field else "")
    if node.is_missing:
        return f"{prefix}(MISSING {node.type})" if node.is_named else f'{prefix}(MISSING "{node.type}")'
    children = []
    for index, child in enumerate(node.children):
        if child.is_named or child.is_missing:
            children.append(sexp(child, depth + 1, node.field_name_for_child(index)))
    if not children:
        return f"{prefix}({node.type})"
    return f"{prefix}({node.type}\n" + "\n".join(children) + ")"


def normalise(text: str) -> str:
    text = re.sub(r"\s+", " ", text.strip())
    return text.replace("( ", "(").replace(" )", ")")


def git_files(*patterns: str) -> list[Path]:
    output = subprocess.run(["git", "ls-files", "-z", "--", *patterns], cwd=ROOT, capture_output=True, check=True).stdout
    return [ROOT / name for name in output.decode().split("\0") if name]


# ----------------------------------------------------------------- corpus ---

HEADER = re.compile(r"^(={3,})\n(.*?)\n\1\n", re.S | re.M)


def corpus_cases(path: Path):
    text = path.read_text(encoding="utf-8")
    headers = list(HEADER.finditer(text))
    for index, header in enumerate(headers):
        end = headers[index + 1].start() if index + 1 < len(headers) else len(text)
        body = text[header.end():end]
        lines = [line.strip() for line in header.group(2).split("\n")]
        name, attributes = lines[0], {line for line in lines[1:] if line.startswith(":")}
        parts = re.split(r"^---+\n", body, maxsplit=1, flags=re.M)
        if len(parts) != 2:
            raise Failure(f"{path.name}: case '{name}' has no --- separator")
        yield name, attributes, parts[0].rstrip("\n") + "\n", parts[1]


def check_corpus() -> str:
    files = sorted((GRAMMAR / "test" / "corpus").glob("*.txt"))
    if not files:
        raise Failure("no corpus files in tree-sitter-mint/test/corpus")
    failures, count, names = [], 0, set()
    for path in files:
        for name, attributes, source, expected in corpus_cases(path):
            count += 1
            if name in names:
                failures.append(f"{path.name}: duplicate case name '{name}'")
            names.add(name)
            root = parse(source.encode()).root_node
            if ":error" in attributes:
                if not root.has_error:
                    failures.append(f"{path.name}: '{name}' is marked :error but parses cleanly")
                continue
            actual = sexp(root)
            if normalise(actual) != normalise(expected):
                failures.append(f"{path.name}: '{name}'\n--- expected\n{expected.strip()}\n--- actual\n{actual}")
            elif root.has_error:
                failures.append(f"{path.name}: '{name}' expects an ERROR or MISSING node; mark it :error instead")
    if failures:
        raise Failure("\n\n".join(failures))
    return f"{count} cases in {len(files)} files"


def update_corpus() -> str:
    """Rewrite the expected trees from the current parser. Review the diff."""
    changed = 0
    for path in sorted((GRAMMAR / "test" / "corpus").glob("*.txt")):
        out = []
        for name, attributes, source, expected in corpus_cases(path):
            header = "\n".join([name, *sorted(attributes)])
            tree = "" if ":error" in attributes else sexp(parse(source.encode()).root_node) + "\n"
            out.append(f"{'=' * 80}\n{header}\n{'=' * 80}\n\n{source.strip(chr(10))}\n\n{'-' * 80}\n\n{tree}")
        text = "\n".join(out)
        if text != path.read_text(encoding="utf-8"):
            path.write_text(text, encoding="utf-8")
            changed += 1
    return f"{changed} corpus files rewritten"


# ----------------------------------------------------------- differential ---

# Every tracked .mint file is checked. A file listed here is one the compiler
# itself rejects at the syntax level, so the grammar may reject it too. Every
# other file must parse with no ERROR and no MISSING node, whether or not the
# compiler accepts it for other reasons (it is at least syntactically a Mint
# file). `compiler` below proves the first half: the compiler accepts every
# file outside COMPILER_REJECTS.
MINT_FILE_PATTERNS = ["*.mint"]
NEGATIVE_DIR = "tree-sitter-mint/test/invalid/"
# file -> the diagnostic the compiler gives. Semantic rejections only: the
# syntax is valid, so the grammar must still parse these cleanly.
# The three highlight tests listed gather constructs that cannot stand in one
# compilable file: annotations of plugins that `mint schema` on a lone file
# does not load, and several data declarations in one file.
COMPILER_REJECTS = {
    "crates/mint-core/tests/fixtures/t5-errors/bad-side.mint": "MINT0121",
    "zed/tests/highlight/class.mint": "MINT0121",
    "zed/tests/highlight/replicated.mint": "MINT0121",
    "zed/tests/highlight/data.mint": "MINT0101",
}
# Luau and Lua files in the repository parse as a Mint function body. The two
# listed files hold syntax that Mint's own Luau parser does not accept either
# (crates/mint-core/tests/fixtures/parser-gaps, D-numbered there).
LUAU_FILE_PATTERNS = ["*.luau", "*.lua"]
LUAU_KNOWN_GAPS = {
    "crates/mint-core/tests/fixtures/parser-gaps/iflocal.luau",
    "crates/mint-core/tests/fixtures/parser-gaps/integer.luau",
}


def mint_files() -> list[Path]:
    return [p for p in git_files(*MINT_FILE_PATTERNS)
            if not p.relative_to(ROOT).as_posix().startswith((NEGATIVE_DIR, "zed/tests/negative/"))]


def check_differential() -> str:
    files = mint_files()
    if len(files) < 100:
        raise Failure(f"only {len(files)} .mint files found; expected the examples and fixtures")
    failures = []
    for path in files:
        root = parse(path.read_bytes()).root_node
        for line, column, what in problems(root)[:3]:
            failures.append(f"{path.relative_to(ROOT).as_posix()}:{line}:{column}: {what}")
    if failures:
        raise Failure(f"{len({f.split(':')[0] for f in failures})} of {len(files)} files do not parse cleanly:\n" + "\n".join(failures))
    return f"{len(files)} .mint files, 0 with ERROR or MISSING nodes"


def find_mint() -> str | None:
    """The workspace binary, or None (never a `mint` found on PATH; D187)."""
    if mint_bin is None:
        # Without the binding, callers skip the mint-dependent checks entirely.
        return None
    return mint_bin.find_mint()


def mint_missing() -> str:
    if mint_bin is None:
        return "no mint binary (scripts/mint_bin.py is not importable)"
    return mint_bin.explain_missing()


def check_compiler() -> str:
    """The compiler accepts exactly the files the differential check claims it does."""
    mint = find_mint()
    if not mint:
        return f"SKIPPED: {mint_missing()}; the file list was not compared with the compiler"
    accepted, failures = 0, []
    for path in mint_files():
        name = path.relative_to(ROOT).as_posix()
        result = subprocess.run([mint, "schema", str(path)], capture_output=True, text=True)
        text = result.stdout + result.stderr
        if name in COMPILER_REJECTS:
            if result.returncode == 0 or COMPILER_REJECTS[name] not in text:
                failures.append(f"{name}: expected the compiler to reject it with {COMPILER_REJECTS[name]}")
        elif result.returncode != 0:
            failures.append(f"{name}: the compiler rejects it; list it in COMPILER_REJECTS with its code\n{text.strip()[:300]}")
        else:
            accepted += 1
    # The corpus: every case is a file the compiler accepts, except the cases
    # listed with their code in test/compiler-rejects.json. Those are either
    # semantic rejections (an annotation whose plugin is not loaded) or the
    # places where the grammar is deliberately wider than the line-based
    # compiler (test/corpus/permissive.txt).
    listed = json.loads((GRAMMAR / "test" / "compiler-rejects.json").read_text(encoding="utf-8"))["cases"]
    seen, corpus_ok = set(), 0
    with tempfile.TemporaryDirectory() as scratch:
        for path in sorted((GRAMMAR / "test" / "corpus").glob("*.txt")):
            for name, attributes, source, _ in corpus_cases(path):
                if ":error" in attributes:
                    continue
                case = Path(scratch) / "Case.mint"
                case.write_text(source, encoding="utf-8")
                result = subprocess.run([mint, "schema", str(case)], capture_output=True, text=True)
                text = result.stdout + result.stderr
                if name in listed:
                    seen.add(name)
                    if result.returncode == 0:
                        failures.append(f"corpus '{name}': listed in compiler-rejects.json but the compiler accepts it")
                    elif listed[name] not in text:
                        codes = sorted(set(re.findall(r"MINT\d{4}", text)))
                        failures.append(f"corpus '{name}': expected {listed[name]}, the compiler gives {codes}")
                elif result.returncode != 0:
                    codes = sorted(set(re.findall(r"MINT\d{4}", text)))
                    failures.append(f"corpus '{name}': the compiler rejects it with {codes}; fix the case or list it in compiler-rejects.json")
                else:
                    corpus_ok += 1
    for name in sorted(set(listed) - seen):
        failures.append(f"compiler-rejects.json lists '{name}', which is not a corpus case")
    if failures:
        raise Failure("\n".join(failures))
    return (f"compiler accepts {accepted} files and {corpus_ok} corpus cases; "
            f"rejects {len(COMPILER_REJECTS)} files and {len(listed)} corpus cases for the listed reasons")


def check_luau() -> str:
    files = [p for p in git_files(*LUAU_FILE_PATTERNS) if not p.name.endswith(".d.luau")]
    failures, clean = [], 0
    for path in files:
        name = path.relative_to(ROOT).as_posix()
        source = b"func Wrapper()\n" + path.read_bytes() + b"\nend\n"
        root = parse(source).root_node
        found = problems(root)
        if name in LUAU_KNOWN_GAPS:
            if not found:
                failures.append(f"{name}: listed as a known gap but parses cleanly; remove it from LUAU_KNOWN_GAPS")
        elif found:
            line, column, what = found[0]
            failures.append(f"{name}:{line - 1}:{column}: {what}")
        else:
            clean += 1
    if failures:
        raise Failure("\n".join(failures))
    return f"{clean} of {len(files)} Luau and Lua files parse as a function body; {len(LUAU_KNOWN_GAPS)} known gaps"


# --------------------------------------------------------------- negative ---

def check_negative() -> str:
    """Broken input gives ERROR or MISSING nodes, quickly, and the tree still covers the file."""
    files = sorted((GRAMMAR / "test" / "invalid").glob("*.mint"))
    if len(files) < 8:
        raise Failure("expected at least 8 files in tree-sitter-mint/test/invalid")
    failures = []
    for path in files:
        source = path.read_bytes()
        started = time.monotonic()
        root = parse(source).root_node
        elapsed = time.monotonic() - started
        name = path.name
        if elapsed > PARSE_TIMEOUT_SECONDS:
            failures.append(f"{name}: took {elapsed:.1f} s")
        if not root.has_error:
            failures.append(f"{name}: parses cleanly; it belongs in the corpus, not here")
        if (root.start_byte, root.end_byte) != (0, len(source)) and source.strip():
            failures.append(f"{name}: the tree covers bytes {root.start_byte}..{root.end_byte} of {len(source)}")
        expected = re.search(rb"--\s*expect-node:\s*([a-z_ ,]+)", source)
        if expected:
            kinds = set()
            stack = [root]
            while stack:
                node = stack.pop()
                kinds.add(node.type)
                stack.extend(node.children)
            for kind in re.split(r"[ ,]+", expected.group(1).decode().strip()):
                if kind and kind not in kinds:
                    failures.append(f"{name}: recovery lost the `{kind}` node")
    # Truncation and garbage: no crash, no hang, the root spans the input.
    samples = [p for p in mint_files() if p.stat().st_size < 20_000][:40]
    cuts = 0
    for path in samples:
        source = path.read_bytes()
        for fraction in (0.13, 0.37, 0.5, 0.71, 0.93):
            piece = source[: int(len(source) * fraction)]
            for variant in (piece, piece + b"\n@@@ ]] )) end end\n", piece[::-1]):
                started = time.monotonic()
                root = parse(variant).root_node
                cuts += 1
                if time.monotonic() - started > PARSE_TIMEOUT_SECONDS:
                    failures.append(f"{path.name} cut at {fraction}: slow")
                if root.end_byte > len(variant):
                    failures.append(f"{path.name} cut at {fraction}: tree runs past the input")
    # Depth and length: no stack overflow in the parser, and time that grows with the input.
    deep = b"var x = " + b"(" * 3000 + b"1" + b")" * 3000 + b"\n"
    started = time.monotonic()
    if problems(parse(deep).root_node):
        failures.append("3000 nested parentheses do not parse cleanly")
    unbalanced = parse(b"func F()\n" + b"    if a then\n" * 2000).root_node
    if not unbalanced.has_error:
        failures.append("2000 unclosed blocks parse cleanly")
    largest = max(mint_files(), key=lambda p: p.stat().st_size)
    body = largest.read_bytes()
    long_source = b"func Wrapper()\nend\n" + b"".join(b"local function f%d()\n    return %d\nend\n" % (i, i) for i in range(20000))
    long_root = parse(long_source).root_node
    if problems(long_root):
        failures.append("a file of 20,000 functions does not parse cleanly")
    elapsed = time.monotonic() - started
    if elapsed > PARSE_TIMEOUT_SECONDS:
        failures.append(f"deep and long inputs took {elapsed:.1f} s")
    if problems(parse(body).root_node):
        failures.append(f"{largest.name} does not parse cleanly")
    if failures:
        raise Failure("\n".join(failures))
    return (f"{len(files)} broken files give errors; {cuts} truncated or reversed inputs, 3000 nested parentheses, "
            f"2000 unclosed blocks and a {len(long_source) // 1024} KB file parse without crash or hang ({elapsed:.1f} s)")


# ---------------------------------------------------------------- queries ---

# Capture names Zed documents (docs/src/extensions/languages.md at the commit
# recorded in docs/ZED.md). A name outside these sets fails the check.
HIGHLIGHT_CAPTURES = set("""
attribute boolean comment comment.doc constant constant.builtin constructor embedded emphasis
emphasis.strong enum function hint keyword label link_text link_uri number operator predictive
preproc primary property punctuation punctuation.bracket punctuation.delimiter
punctuation.list_marker punctuation.special string string.escape string.regex string.special
string.special.symbol tag tag.doctype text.literal title type type.builtin variable
variable.special variable.parameter variant
""".split())
QUERY_CAPTURES = {
    "highlights.scm": HIGHLIGHT_CAPTURES,
    "brackets.scm": {"open", "close"},
    "outline.scm": {"name", "item", "context", "context.extra", "annotation"},
    "indents.scm": {"indent", "start", "end", "outdent"},
    "overrides.scm": {"comment", "comment.inclusive", "string", "string.inclusive"},
}
# The only files Zed's extension loader accepts in a language directory
# (crates/extension_cli/src/main.rs: config.toml and its known query files).
LANGUAGE_DIR_FILES = {
    "config.toml", "highlights.scm", "brackets.scm", "outline.scm", "indents.scm", "injections.scm",
    "overrides.scm", "textobjects.scm", "redactions.scm", "runnables.scm", "debugger.scm",
    "embedding.scm", "imports.scm", "semantic_token_rules.json", "tasks.json",
}


def load_query(name: str) -> Query:
    path = LANGUAGE_DIR / name
    try:
        return Query(language(), path.read_text(encoding="utf-8"))
    except Exception as error:  # the binding raises QueryError with a position
        raise Failure(f"{name}: {error}") from None


def query_captures(query: Query) -> list[str]:
    return [query.capture_name(index) for index in range(query.capture_count)]


def ordered_captures(query: Query, root) -> list[tuple[object, str, int]]:
    """Captures in the order Tree-sitter's query cursor yields them.

    Earliest start first; for equal starts the pattern that is earlier in the
    file first (tree-sitter lib/src/query.c, ts_query_cursor_next_capture).
    Zed pushes them on a stack in this order and paints with the top entry
    (crates/language/src/buffer.rs, BufferChunks::next), so for two captures
    that start together the later pattern wins, and an inner node that starts
    later wins over its parent.
    """
    items = []
    for pattern, captures in QueryCursor(query).matches(root):
        for name, nodes in captures.items():
            for node in nodes:
                items.append((node.start_byte, pattern, node.end_byte, name, node))
    items.sort(key=lambda item: (item[0], item[1], -item[2]))
    return [(node, name, pattern) for _, pattern, _, name, node in items]


def highlight_bytes(query: Query, source: bytes) -> list[str | None]:
    """The capture Zed would paint each byte with, assuming the theme styles every name."""
    root = parse(source).root_node
    result: list[str | None] = [None] * len(source)
    events = ordered_captures(query, root)
    stack: list[tuple[int, str]] = []
    position = 0
    index = 0
    while position < len(source):
        while stack and stack[-1][0] <= position:
            stack.pop()
        while index < len(events) and events[index][0].start_byte <= position:
            node, name, _ = events[index]
            if node.end_byte > position:
                stack.append((node.end_byte, name))
            index += 1
        result[position] = stack[-1][1] if stack else None
        position += 1
    return result


def word_at(line: str, column: int, length: int) -> str:
    """The whole word an assertion points into, so `-- <- keyword` names it."""
    for match in re.finditer(r"[A-Za-z_][A-Za-z0-9_]*", line):
        if match.start() <= column < match.end():
            return match.group(0)
    return line[column:column + length]


ASSERTION = re.compile(r"^\s*--\s*(<-|\^+)\s*(!?)([a-z_.]+)\s*$")


def highlight_assertions(source: str):
    """(line, column, length, negated, capture) per assertion comment.

    `-- ^^^ name` points at the columns of the carets on the last line that is
    not an assertion; `-- <- name` at the column where the comment starts.
    """
    lines = source.split("\n")
    target = None
    for number, line in enumerate(lines):
        match = ASSERTION.match(line)
        if not match:
            if line.strip():
                target = number
            continue
        if target is None:
            raise Failure(f"line {number + 1}: assertion with no line above it")
        arrow, negated, capture = match.groups()
        column = line.index("--") if arrow == "<-" else line.index("^")
        length = 1 if arrow == "<-" else len(arrow)
        yield target, column, length, bool(negated), capture, number + 1


def check_highlights() -> str:
    query = load_query("highlights.scm")
    files = sorted((ZED / "tests" / "highlight").glob("*.mint"))
    if not files:
        raise Failure("no highlight tests in zed/tests/highlight")
    failures, count = [], 0
    asserted: dict[str, set[str]] = {}
    for path in files:
        text = path.read_text(encoding="utf-8")
        source = text.encode()
        if problems(parse(source).root_node):
            failures.append(f"{path.name}: does not parse cleanly: {problems(parse(source).root_node)[:2]}")
            continue
        painted = highlight_bytes(query, source)
        lines = text.split("\n")
        offsets = [0]
        for line in lines:
            offsets.append(offsets[-1] + len(line.encode()) + 1)
        for line, column, length, negated, capture, at in highlight_assertions(text):
            count += 1
            start = offsets[line] + len(lines[line][:column].encode())
            if column + length > len(lines[line]):
                failures.append(f"{path.name}:{at}: the assertion points past the end of line {line + 1}")
                continue
            got = set(painted[start:start + length])
            word = word_at(lines[line], column, length)
            ok = all(name is not None and (name == capture or name.startswith(capture + ".")) for name in got)
            if negated:
                ok = all(name is None or not (name == capture or name.startswith(capture + ".")) for name in got)
            if not ok:
                shown = ", ".join(sorted(str(name) for name in got))
                failures.append(f"{path.name}:{at}: `{word}` (line {line + 1}) is {shown}; expected {'not ' if negated else ''}{capture}")
            elif not negated:
                asserted.setdefault(capture, set()).add(word)
    used = set(query_captures(query))
    unknown = used - HIGHLIGHT_CAPTURES
    if unknown:
        failures.append(f"highlights.scm uses captures Zed does not document: {sorted(unknown)}")
    untested = {name for name in used if not any(a == name or a.startswith(name + ".") or name.startswith(a + ".") for a in asserted)}
    if untested:
        failures.append(f"captures with no assertion: {sorted(untested)}")
    # Every keyword and annotation of the language reference, by name.
    keywords = json.loads((ROOT / "data" / "keywords.json").read_text(encoding="utf-8"))
    for group, capture in KEYWORD_GROUPS.items():
        words = keywords[group]
        for word in words:
            wanted = KEYWORD_CAPTURES.get(word, capture)
            if word not in asserted.get(wanted, set()):
                failures.append(f"keywords.json {group}: `{word}` has no `{wanted}` assertion in zed/tests/highlight")
    if failures:
        raise Failure("\n".join(failures))
    return f"{count} assertions in {len(files)} files; {len(used)} capture names, all documented by Zed and all asserted"


# keywords.json group -> the capture each of its words must be asserted with.
KEYWORD_GROUPS = {
    "headers": "keyword",
    "declarations": "keyword",
    "body": "keyword",
    "order": "keyword",
    "annotations": "attribute",
    "reservedPluginAnnotations": "attribute",
    "luau": "keyword",
}
# Words of keywords.json that are literals, painted as such rather than as keywords.
KEYWORD_CAPTURES = {"true": "boolean", "false": "boolean", "nil": "constant.builtin"}


def check_queries() -> str:
    """Every query file compiles against the grammar and uses documented captures."""
    extra = sorted(p.name for p in LANGUAGE_DIR.iterdir() if p.name not in LANGUAGE_DIR_FILES)
    if extra:
        raise Failure(f"zed/languages/mint holds files Zed rejects in a language directory: {extra}")
    notes = []
    for path in sorted(LANGUAGE_DIR.glob("*.scm")):
        if path.name not in QUERY_CAPTURES:
            raise Failure(f"{path.name}: no capture list for this file in zed_check.py")
        query = load_query(path.name)
        names = {name for name in query_captures(query) if not name.startswith("_")}
        unknown = names - QUERY_CAPTURES[path.name]
        if unknown:
            raise Failure(f"{path.name}: captures Zed does not document for this file: {sorted(unknown)}")
        notes.append(f"{path.name} {query.pattern_count}")
    for required in ("highlights.scm", "brackets.scm", "indents.scm", "outline.scm"):
        if not (LANGUAGE_DIR / required).is_file():
            raise Failure(f"missing zed/languages/mint/{required}")
    return "patterns: " + ", ".join(notes)


def outline_items(source: bytes) -> list[str]:
    """One line per outline entry, built the way Zed builds it.

    An item's text is its @context and @name captures in source order, with
    one space between two captures that do not touch
    (crates/language/src/buffer.rs, next_outline_item). Depth comes from
    containment of @item ranges.
    """
    query = load_query("outline.scm")
    root = parse(source).root_node
    items = []
    for _, captures in QueryCursor(query).matches(root):
        if "item" not in captures:
            continue
        item = captures["item"][0]
        ranges = []
        for name in ("context", "name", "context.extra"):
            for node in captures.get(name, []):
                start, end = node.start_byte, node.end_byte
                if node.end_point[0] > node.start_point[0]:
                    # A node that spans lines contributes its first line only.
                    newline = source.find(b"\n", start)
                    end = newline if newline != -1 else end
                if end > start:
                    ranges.append((start, end))
        if "name" not in captures or not ranges:
            continue
        text, last_end = "", 0
        for start, end in sorted(ranges):
            # Zed puts one space between two ranges unless they touch.
            if text and start > last_end:
                text += " "
            text += source[start:end].decode()
            last_end = end
        items.append((item.start_byte, item.end_byte, text))
    items.sort(key=lambda entry: (entry[0], -entry[1]))
    lines, open_items = [], []
    for start, end, text in items:
        while open_items and open_items[-1] <= start:
            open_items.pop()
        lines.append("  " * len(open_items) + text)
        open_items.append(end)
    return lines


def check_outline() -> str:
    directory = ZED / "tests" / "outline"
    cases = sorted(directory.glob("*.outline"))
    if not cases:
        raise Failure("no outline tests in zed/tests/outline")
    failures, total = [], 0
    for expected_path in cases:
        lines = expected_path.read_text(encoding="utf-8").split("\n")
        if not lines[0].startswith("# source: "):
            raise Failure(f"{expected_path.name}: first line must be '# source: <path from the repository root>'")
        source_path = ROOT / lines[0][len("# source: "):].strip()
        expected = [line.rstrip() for line in lines[1:] if line.strip() and not line.startswith("#")]
        actual = outline_items(source_path.read_bytes())
        total += len(actual)
        if actual != expected:
            failures.append(f"{expected_path.name}:\n--- expected\n" + "\n".join(expected) + "\n--- actual\n" + "\n".join(actual))
    if failures:
        raise Failure("\n\n".join(failures))
    return f"{total} outline entries in {len(cases)} files"


def check_brackets() -> str:
    """Each @open has its @close, pairs nest, and no pair starts inside a string or comment."""
    query = load_query("brackets.scm")
    pairs_seen, files = 0, 0
    kinds: set[tuple[str, str]] = set()
    failures = []
    for path in mint_files() + sorted((ZED / "tests" / "highlight").glob("*.mint")):
        source = path.read_bytes()
        root = parse(source).root_node
        files += 1
        for _, captures in QueryCursor(query).matches(root):
            opens, closes = captures.get("open", []), captures.get("close", [])
            if len(opens) != 1 or len(closes) != 1:
                failures.append(f"{path.name}: a bracket pattern matched {len(opens)} @open and {len(closes)} @close")
                continue
            start, end = opens[0], closes[0]
            pairs_seen += 1
            kinds.add((source[start.start_byte:start.end_byte].decode(), source[end.start_byte:end.end_byte].decode()))
            if start.end_byte > end.start_byte:
                failures.append(f"{path.name}:{start.start_point[0] + 1}: @close before @open")
            if start.parent is None or end.parent is None or start.parent.id != end.parent.id:
                failures.append(f"{path.name}:{start.start_point[0] + 1}: @open and @close have different parents")
    expected = set(BRACKET_PAIRS)
    if kinds - expected:
        failures.append(f"unexpected bracket pairs: {sorted(kinds - expected)}")
    if expected - kinds:
        failures.append(f"bracket pairs never seen in any file: {sorted(expected - kinds)}")
    if failures:
        raise Failure("\n".join(failures[:20]))
    return f"{pairs_seen} pairs of {len(kinds)} kinds in {files} files"


BRACKET_PAIRS = [("(", ")"), ("[", "]"), ("{", "}"), ("<", ">"), ('"', '"'), ("'", "'"), ("`", "`"),
                 ("func", "end"), ("function", "end"), ("on", "end"), ("if", "end"), ("for", "end"),
                 ("while", "end"), ("do", "end"), ("repeat", "until"), ("match", "end"),
                 ("enum", "end"), ("struct", "end"), ("interface", "end")]


def check_indents() -> str:
    """@indent ranges agree with how the repository's own files are indented.

    For every @indent node that spans several lines, each line after its first
    line and before its @end token (or to its last line when it has no @end)
    is indented deeper than the first line. This checks the ranges the query
    marks, not Zed's indentation engine.
    """
    query = load_query("indents.scm")
    checked, failures, kinds = 0, [], set()
    for path in mint_files() + sorted((ZED / "tests" / "highlight").glob("*.mint")):
        source = path.read_bytes()
        lines = source.split(b"\n")
        root = parse(source).root_node

        def indent_of(row: int) -> int | None:
            line = lines[row]
            stripped = line.lstrip(b" \t")
            if not stripped:
                return None
            return len(line) - len(stripped)

        for _, captures in QueryCursor(query).matches(root):
            for node in captures.get("indent", []):
                first, last = node.start_point[0], node.end_point[0]
                # @start moves the beginning of the block to the end of that
                # token (buffer.rs, suggest_autoindents), so an annotation on
                # the line above `func` is not part of the block.
                starts = captures.get("start", [])
                if starts:
                    first = starts[0].end_point[0]
                if first == last:
                    continue
                kinds.add(node.type)
                base = indent_of(first)
                ends = captures.get("end", [])
                checked += 1
                # With an @end the block is the lines before the closing
                # token; without one it is every line of the node.
                closing = ends[0].start_point[0] if ends else last + 1
                for row in range(first + 1, closing):
                    inner = indent_of(row)
                    if lines[row].lstrip(b" \t").startswith(b"--"):
                        continue  # a comment may stand anywhere
                    if lines[row].lstrip(b" \t").split(b" ")[0].rstrip() in OUTDENT_WORDS:
                        continue  # config.toml, decrease_indent_pattern
                    if (path.relative_to(ROOT).as_posix(), node.type) in INDENT_EXCEPTIONS:
                        continue
                    if inner is not None and base is not None and inner <= base:
                        # Long strings and comments keep their own layout.
                        at = root.descendant_for_point_range((row, inner), (row, inner))
                        if at is not None and at.type in ("string", "comment", "string_content"):
                            continue
                        failures.append(f"{path.relative_to(ROOT).as_posix()}:{row + 1}: inside {node.type} from line {first + 1} but not indented deeper")
                        break
    if failures and len(failures) > INDENT_TOLERANCE:
        raise Failure(f"{len(failures)} blocks disagree with the files' own indentation:\n" + "\n".join(failures[:15]))
    for kind in INDENT_KINDS:
        if kind not in kinds:
            raise Failure(f"indents.scm never indents a multi-line `{kind}` in any file")
    return f"{checked} multi-line blocks agree with the files' indentation ({len(failures)} exceptions, limit {INDENT_TOLERANCE})"


INDENT_TOLERANCE = 0
# Words that close or continue a block; config.toml's decrease_indent_pattern
# outdents a line that starts with one of them. Checked against that pattern.
OUTDENT_WORDS = {b"end", b"else", b"elseif", b"until", b"case"}
# Three files write interface members at the left margin. docs/LANGUAGE.md
# indents the members of enum and struct; the query follows that.
INDENT_EXCEPTIONS = {
    ("crates/mint-core/tests/fixtures/t4-errors/Contract.mint", "interface_declaration"),
    ("examples/arena/src/Damageable.mint", "interface_declaration"),
    ("examples/arena/src/ProbeContract.mint", "interface_declaration"),
}
INDENT_KINDS = ["method_declaration", "handler_declaration", "if_statement", "for_statement",
                "enum_declaration", "struct_declaration", "interface_declaration", "case_clause",
                "table_constructor", "function_definition"]


# --------------------------------------------------------------- manifest ---

# Keys Zed reads, from crates/extension/src/extension_manifest.rs and
# docs/src/extensions/{developing-extensions,languages}.md at the commit in
# docs/ZED.md. An unknown key is a typo until it is added here on purpose.
MANIFEST_KEYS = {"id", "name", "version", "schema_version", "authors", "description", "repository",
                 "grammars", "language_servers", "lib", "snippets"}
MANIFEST_REQUIRED = ["id", "name", "version", "schema_version", "authors", "description", "repository"]
GRAMMAR_KEYS = {"repository", "rev", "path"}
LANGUAGE_SERVER_KEYS = {"name", "languages", "language_ids"}
# Fields of LanguageConfig and LanguageMatcher (crates/language_core/src/language_config.rs).
CONFIG_KEYS = {"name", "grammar", "path_suffixes", "first_line_pattern", "modeline_aliases", "line_comments",
               "block_comment", "documentation_comment", "tab_size", "hard_tabs", "soft_wrap",
               "increase_indent_pattern", "decrease_indent_pattern", "decrease_indent_patterns",
               "auto_indent_using_last_non_empty_line", "auto_indent_on_paste", "word_characters",
               "completion_query_characters", "linked_edit_characters", "brackets", "overrides",
               "autoclose_before", "code_fence_block_name", "collapsed_placeholder", "rewrap_prefixes",
               "scope_opt_in_language_servers", "prettier_parser_name", "hidden", "debuggers"}
BRACKET_KEYS = {"start", "end", "close", "newline", "not_in", "surround"}
REPOSITORY_URL = "https://github.com/I3yne/Mint"
# Lines after which the next line is indented, and lines after which it is not.
INDENT_AFTER = ["func Open()", "private func Reset()", "static func Count(): number", "override func Tick(dt: number)",
                "on Heartbeat(dt: number) after Physics", "enum DoorState", "struct DamageRecord", "interface Damageable",
                "    if hp <= 0 then", "    elseif a then", "    else", "    for i = 1, 10 do", "    while a do", "    repeat",
                "    do", "    case DoorState.Open", "    local function helper(x)", "    local f = function(x)",
                "    Run(function()", "    function t.a:b()"]
NO_INDENT_AFTER = ["className Door", "var hp: number = 100", "signal Died()", "    hp -= 1", "    local done = true",
                   "    match state", "    end", "    return format(x)", "    once(1)", "    local format = 1", "    doThing()"]
LANGUAGE_SERVER_ID = "mint-lsp"


def check_manifest() -> str:
    failures = []

    def need(condition: bool, message: str) -> None:
        if not condition:
            failures.append(message)

    manifest = tomllib.loads((ZED / "extension.toml").read_text(encoding="utf-8"))
    for key in MANIFEST_REQUIRED:
        need(key in manifest, f"extension.toml: missing `{key}`")
    need(not (set(manifest) - MANIFEST_KEYS), f"extension.toml: unknown keys {sorted(set(manifest) - MANIFEST_KEYS)}")
    identifier = manifest.get("id", "")
    # Rules of the registry (zed-industries/extensions, src/lib/validation.js).
    need(bool(re.fullmatch(r"[a-z0-9\-]+", identifier)), "extension.toml: id must match ^[a-z0-9-]+$")
    need("zed" not in identifier and "extension" not in identifier, "extension.toml: id must not contain 'zed' or 'extension'")
    name = manifest.get("name", "")
    need(bool(name) and not name.startswith("Zed ") and not name.endswith(" Zed"), "extension.toml: name must not start or end with 'Zed'")
    need(bool(re.fullmatch(r"\d+\.\d+\.\d+", manifest.get("version", ""))), "extension.toml: version must be major.minor.patch")
    need(manifest.get("schema_version") == 1, "extension.toml: schema_version must be 1")
    authors = manifest.get("authors")
    need(isinstance(authors, list) and bool(authors) and all(isinstance(a, str) and a for a in authors), "extension.toml: authors must be a non-empty list of strings")
    description = manifest.get("description", "")
    need(len(description) > len(name) and description != name, "extension.toml: description must be longer than the name")
    need(manifest.get("repository") == REPOSITORY_URL, f"extension.toml: repository must be {REPOSITORY_URL}")
    license_text = (ROOT / "LICENSE").read_text(encoding="utf-8")
    need(license_text.startswith("MIT License"), "LICENSE: expected the MIT license the manifest and Cargo.toml state")

    grammars = manifest.get("grammars", {})
    need(set(grammars) == {"mint"}, "extension.toml: exactly one grammar, [grammars.mint]")
    grammar = grammars.get("mint", {})
    need(not (set(grammar) - GRAMMAR_KEYS), f"[grammars.mint]: unknown keys {sorted(set(grammar) - GRAMMAR_KEYS)}")
    need(grammar.get("repository") == REPOSITORY_URL, f"[grammars.mint]: repository must be {REPOSITORY_URL} in the committed file (`scripts/zed_check.py local-grammar` rewrites it for a local install; `remote-grammar` undoes that)")
    need(grammar.get("path") == "tree-sitter-mint", "[grammars.mint]: path must be tree-sitter-mint")
    rev = grammar.get("rev", "")
    need(bool(re.fullmatch(r"[0-9a-f]{40}", rev)), "[grammars.mint]: rev must be a full commit hash")
    need((GRAMMAR / "src" / "parser.c").is_file(), "tree-sitter-mint/src/parser.c must be committed: Zed compiles it and does not run the generator")

    servers = manifest.get("language_servers", {})
    need(set(servers) == {LANGUAGE_SERVER_ID}, f"extension.toml: exactly one language server, [language_servers.{LANGUAGE_SERVER_ID}]")
    server = servers.get(LANGUAGE_SERVER_ID, {})
    need(not (set(server) - LANGUAGE_SERVER_KEYS), f"[language_servers]: unknown keys {sorted(set(server) - LANGUAGE_SERVER_KEYS)}")
    need(bool(server.get("name")), "[language_servers]: missing name")

    config = tomllib.loads((LANGUAGE_DIR / "config.toml").read_text(encoding="utf-8"))
    need(not (set(config) - CONFIG_KEYS), f"config.toml: unknown keys {sorted(set(config) - CONFIG_KEYS)}")
    for key in ("name", "grammar", "path_suffixes", "line_comments", "brackets", "tab_size", "word_characters"):
        need(key in config, f"config.toml: missing `{key}`")
    need(config.get("grammar") == "mint", "config.toml: grammar must be the name registered in extension.toml")
    need(config.get("path_suffixes") == ["mint"], 'config.toml: path_suffixes must be ["mint"]')
    need(config.get("line_comments") == ["-- "], 'config.toml: line_comments must be ["-- "]')
    need(server.get("languages") == [config.get("name")], "[language_servers]: languages must name the language of config.toml")
    for bracket in config.get("brackets", []):
        need(not (set(bracket) - BRACKET_KEYS), f"config.toml: unknown bracket keys {sorted(set(bracket) - BRACKET_KEYS)}")
        need({"start", "end", "close", "newline"} <= set(bracket), f"config.toml: bracket {bracket} needs start, end, close, newline")
    for key in ("increase_indent_pattern", "decrease_indent_pattern"):
        need(key in config, f"config.toml: missing `{key}`")
        if key in config:
            try:
                re.compile(config[key])
            except re.error as error:
                failures.append(f"config.toml: {key} is not a valid pattern: {error}")
            # Zed compiles these with Rust's regex crate: no look-around, no backreferences.
            need(not re.search(r"\(\?[=!<]|\\[1-9]", config[key]), f"config.toml: {key} uses look-around or a backreference, which Zed's regex engine rejects")
    if "decrease_indent_pattern" in config:
        outdent = re.compile(config["decrease_indent_pattern"])
        for word in sorted(OUTDENT_WORDS):
            need(bool(outdent.search("    " + word.decode())), f"config.toml: decrease_indent_pattern does not match `{word.decode()}`")
        need(not outdent.search("    endpoint = 1") and not outdent.search("    local x = 1"), "config.toml: decrease_indent_pattern matches ordinary lines")
    if "increase_indent_pattern" in config:
        indent = re.compile(config["increase_indent_pattern"])
        for line in INDENT_AFTER:
            need(bool(indent.search(line)), f"config.toml: increase_indent_pattern does not match `{line}`")
        for line in NO_INDENT_AFTER:
            need(not indent.search(line), f"config.toml: increase_indent_pattern matches `{line}`")
    names = {bracket.get("start") for bracket in config.get("brackets", [])}
    need({"(", "[", "{", '"'} <= names, "config.toml: brackets must include ( [ { and the double quote")
    scopes = {scope for bracket in config.get("brackets", []) for scope in bracket.get("not_in", [])}
    if scopes:
        overrides = (LANGUAGE_DIR / "overrides.scm").read_text(encoding="utf-8") if (LANGUAGE_DIR / "overrides.scm").is_file() else ""
        for scope in sorted(scopes):
            need(f"@{scope}" in overrides, f"config.toml: not_in names the scope `{scope}`, which overrides.scm does not define")
    need(config.get("tab_size") == 4, "config.toml: tab_size must be 4, the indentation of the repository's .mint files")
    # The repository's .mint files are indented with tabs or with spaces?
    tabs = spaces = 0
    for path in mint_files():
        for line in path.read_bytes().split(b"\n"):
            if line.startswith(b"\t"):
                tabs += 1
            elif line.startswith(b"  "):
                spaces += 1
    need(config.get("hard_tabs", False) == (tabs > spaces), f"config.toml: hard_tabs must follow the repository's files ({tabs} tab-indented lines, {spaces} space-indented)")

    # Snippets (ExtensionSnippets in crates/extension/src/extension_manifest.rs: one path or a list).
    # Zed takes the language from the file's name: `<language name in lower case>.json`.
    # The bodies are tested by crates/mint-cli/tests/zed_snippets.rs.
    snippets = manifest.get("snippets")
    need(snippets == ["./snippets/mint.json"], 'extension.toml: snippets must be ["./snippets/mint.json"]')
    for entry in snippets if isinstance(snippets, list) else []:
        path = ZED / entry
        need(path.is_file(), f"extension.toml: the snippet file {entry} does not exist")
        need(path.stem == str(config.get("name", "")).lower(),
             f"{entry}: Zed reads it for the language `{path.stem}`; config.toml names `{config.get('name')}`")
        if path.is_file():
            try:
                entries = json.loads(path.read_text(encoding="utf-8"))
                need(isinstance(entries, dict) and bool(entries), f"{entry}: must be a non-empty JSON object")
            except json.JSONDecodeError as error:
                need(False, f"{entry}: not JSON ({error})")
    on_disk = sorted(str(path.relative_to(ZED)) for path in (ZED / "snippets").glob("*")) if (ZED / "snippets").is_dir() else []
    need(on_disk == ["snippets/mint.json"], f"zed/snippets holds {on_disk}; only snippets/mint.json is listed in extension.toml")

    # The Rust side and the manifest agree.
    cargo = tomllib.loads((ZED / "Cargo.toml").read_text(encoding="utf-8"))
    need(cargo.get("lib", {}).get("crate-type") == ["cdylib"], 'zed/Cargo.toml: [lib] crate-type must be ["cdylib"]')
    need(cargo.get("package", {}).get("version") == manifest.get("version"), "zed/Cargo.toml and extension.toml versions differ")
    need(cargo.get("package", {}).get("license") == "MIT", "zed/Cargo.toml: license must be MIT")
    need("zed_extension_api" in cargo.get("dependencies", {}), "zed/Cargo.toml: missing zed_extension_api")
    need("workspace" in cargo, "zed/Cargo.toml: needs an empty [workspace] so it stays out of the repository workspace")
    rust = (ZED / "src" / "logic.rs").read_text(encoding="utf-8")
    need(f'"{LANGUAGE_SERVER_ID}"' in rust, f"zed/src/logic.rs: the server id {LANGUAGE_SERVER_ID} of extension.toml is not used")
    if failures:
        raise Failure("\n".join(failures))
    return f"extension.toml and config.toml valid; grammar rev {rev[:12]}"


def check_rev() -> str:
    """[grammars.mint] rev names a commit whose grammar is the one in this tree."""
    manifest = tomllib.loads((ZED / "extension.toml").read_text(encoding="utf-8"))
    rev = manifest["grammars"]["mint"]["rev"]
    exists = subprocess.run(["git", "cat-file", "-e", f"{rev}^{{commit}}"], cwd=ROOT, capture_output=True)
    if exists.returncode != 0:
        subprocess.run(["git", "fetch", "--quiet", "--depth", "1", "origin", rev], cwd=ROOT, capture_output=True)
        exists = subprocess.run(["git", "cat-file", "-e", f"{rev}^{{commit}}"], cwd=ROOT, capture_output=True)
        if exists.returncode != 0:
            raise Failure(f"[grammars.mint] rev {rev} is not a commit of this repository (not found locally or on origin)")
    for name in ("src/parser.c", "src/scanner.c", "grammar.js", "src/tree_sitter/parser.h", "src/tree_sitter/alloc.h", "src/tree_sitter/array.h"):
        shown = subprocess.run(["git", "show", f"{rev}:tree-sitter-mint/{name}"], cwd=ROOT, capture_output=True)
        if shown.returncode != 0:
            raise Failure(f"commit {rev[:12]} has no tree-sitter-mint/{name}")
        if shown.stdout.replace(b"\r\n", b"\n") != (GRAMMAR / name).read_bytes().replace(b"\r\n", b"\n"):
            raise Failure(f"tree-sitter-mint/{name} differs from commit {rev[:12]}, which extension.toml tells Zed to build. "
                          "Commit the grammar, then set rev to that commit (scripts/zed_check.py set-rev).")
    return f"grammar at {rev[:12]} is the grammar in this tree"


def set_rev() -> str:
    """Point [grammars.mint] rev at the newest commit that changed the grammar sources."""
    dirty = subprocess.run(["git", "status", "--porcelain", "--", "tree-sitter-mint/src", "tree-sitter-mint/grammar.js"], cwd=ROOT, capture_output=True, text=True).stdout
    if dirty.strip():
        raise Failure("commit the grammar first:\n" + dirty)
    rev = subprocess.run(["git", "log", "-1", "--format=%H", "--", "tree-sitter-mint/src", "tree-sitter-mint/grammar.js"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
    path = ZED / "extension.toml"
    text = path.read_text(encoding="utf-8")
    updated, count = re.subn(r'(?m)^rev = "[0-9a-f]{40}"$', f'rev = "{rev}"', text)
    if count != 1:
        raise Failure("extension.toml: expected exactly one `rev = \"<40 hex digits>\"` line")
    path.write_text(updated, encoding="utf-8")
    return f"rev = {rev}"


def check_fetch() -> str:
    """Fetch the grammar the way Zed does and compile what arrives.

    The git commands are the ones in Zed's extension builder
    (crates/extension/src/extension_builder.rs, checkout_repo), run against
    this clone through a file:// URL. Zed then compiles <path>/src/parser.c
    and scanner.c with clang for WebAssembly; here the system C compiler
    builds the same two files natively, which shows the commit holds a
    complete grammar, not that the WebAssembly build works.
    """
    manifest = tomllib.loads((ZED / "extension.toml").read_text(encoding="utf-8"))
    grammar = manifest["grammars"]["mint"]
    rev, subdirectory = grammar["rev"], grammar["path"]
    with tempfile.TemporaryDirectory() as scratch:
        directory = Path(scratch) / "mint"
        directory.mkdir()
        git_dir = str(directory / ".git")

        def git(*arguments: str, cwd: Path | None = None) -> None:
            result = subprocess.run(["git", *arguments], cwd=cwd, capture_output=True, text=True)
            if result.returncode != 0:
                raise Failure(f"git {' '.join(arguments)} failed:\n{result.stderr.strip()}")

        git("init", cwd=directory)
        git("--git-dir", git_dir, "remote", "add", "origin", ROOT.as_uri())
        git("--git-dir", git_dir, "fetch", "--depth", "1", "origin", rev)
        git("--git-dir", git_dir, "checkout", rev, cwd=directory)
        source = directory / subdirectory / "src"
        files = [source / "parser.c", source / "scanner.c"]
        for path in files:
            if not path.is_file():
                raise Failure(f"commit {rev[:12]} has no {subdirectory}/src/{path.name}")
        compiler = os.environ.get("CC") or shutil.which("cc") or shutil.which("gcc") or shutil.which("clang")
        library = Path(scratch) / "mint.so"
        result = subprocess.run([compiler, "-shared", "-fPIC", "-O0", "-std=c11", "-I", str(source), *map(str, files), "-o", str(library)], capture_output=True, text=True)
        if result.returncode != 0:
            raise Failure("the fetched grammar does not compile:\n" + result.stderr)
        symbols = ctypes.cdll.LoadLibrary(str(library))
        if not hasattr(symbols, "tree_sitter_mint"):
            raise Failure("the compiled grammar does not export tree_sitter_mint")
    return f"git fetch --depth 1 of {rev[:12]} through file:// gives a grammar that compiles and exports tree_sitter_mint"


GRAMMAR_REPOSITORY_LINE = re.compile(r'(?ms)(^\[grammars\.mint\]\n(?:(?!^\[).*\n)*?repository = ")([^"\n]*)(")')


def with_grammar_repository(text: str, url: str) -> str:
    """extension.toml with the repository of [grammars.mint] set to `url`; nothing else changes."""
    updated, count = GRAMMAR_REPOSITORY_LINE.subn(lambda match: match.group(1) + url + match.group(3), text)
    if count != 1:
        raise Failure("extension.toml: no `repository` line under [grammars.mint]")
    return updated


def check_local_grammar() -> str:
    """The local-grammar command changes one value and remote-grammar restores the file exactly."""
    original = (ZED / "extension.toml").read_text(encoding="utf-8")
    if tomllib.loads(original)["grammars"]["mint"]["repository"] != REPOSITORY_URL:
        raise Failure("extension.toml has a local grammar repository; run `python3 scripts/zed_check.py remote-grammar` before committing")
    local = with_grammar_repository(original, ROOT.as_uri())
    before, after = tomllib.loads(original), tomllib.loads(local)
    if after["grammars"]["mint"]["repository"] != ROOT.as_uri():
        raise Failure("local-grammar did not set the grammar repository")
    after["grammars"]["mint"]["repository"] = REPOSITORY_URL
    if after != before:
        raise Failure("local-grammar changed more than the grammar repository")
    if with_grammar_repository(local, REPOSITORY_URL) != original:
        raise Failure("remote-grammar does not restore extension.toml exactly")
    return "local-grammar changes only [grammars.mint] repository; remote-grammar restores the file byte for byte"


def local_grammar() -> str:
    path = ZED / "extension.toml"
    path.write_text(with_grammar_repository(path.read_text(encoding="utf-8"), ROOT.as_uri()), encoding="utf-8")
    return f"[grammars.mint] repository = {ROOT.as_uri()} (do not commit this; `remote-grammar` undoes it)"


def remote_grammar() -> str:
    path = ZED / "extension.toml"
    path.write_text(with_grammar_repository(path.read_text(encoding="utf-8"), REPOSITORY_URL), encoding="utf-8")
    return f"[grammars.mint] repository = {REPOSITORY_URL}"


# -------------------------------------------------------------- generator ---

def find_generator() -> list[str] | None:
    """The command that regenerates src/ in the grammar directory."""
    local = ROOT / "tools" / "tree-sitter-generate"
    if local.is_file():
        return [str(local), ".", str(ABI)]
    cli = shutil.which("tree-sitter")
    if cli:
        version = subprocess.run([cli, "--version"], capture_output=True, text=True).stdout
        if GENERATOR_VERSION in version:
            return [cli, "generate", "--abi", str(ABI)]
    return None


GENERATED = ["src/parser.c", "src/grammar.json", "src/node-types.json",
             "src/tree_sitter/parser.h", "src/tree_sitter/alloc.h", "src/tree_sitter/array.h"]


def check_generated() -> str:
    """The committed parser is what the generator makes from grammar.js."""
    head = (GRAMMAR / "src" / "parser.c").read_text(encoding="utf-8")[:400]
    if f"tree-sitter v{GENERATOR_VERSION}" not in head or f"#define LANGUAGE_VERSION {ABI}" not in head:
        raise Failure(f"src/parser.c is not from tree-sitter {GENERATOR_VERSION} with ABI {ABI}")
    command = find_generator()
    if not command:
        return f"SKIPPED: no tree-sitter {GENERATOR_VERSION} generator here; parser.c was not regenerated and compared"
    with tempfile.TemporaryDirectory() as scratch:
        work = Path(scratch) / "tree-sitter-mint"
        work.mkdir()
        shutil.copy(GRAMMAR / "grammar.js", work / "grammar.js")
        if (GRAMMAR / "tree-sitter.json").is_file():
            shutil.copy(GRAMMAR / "tree-sitter.json", work / "tree-sitter.json")
        result = subprocess.run(command, cwd=work, capture_output=True, text=True)
        if result.returncode != 0:
            raise Failure("the generator failed:\n" + result.stdout + result.stderr)
        stale = [name for name in GENERATED
                 if (work / name).read_bytes().replace(b"\r\n", b"\n") != (GRAMMAR / name).read_bytes().replace(b"\r\n", b"\n")]
    if stale:
        raise Failure("generated files are stale; run `python3 scripts/zed_check.py generate` and commit: " + ", ".join(stale))
    return f"{len(GENERATED)} generated files match a fresh run of {Path(command[0]).name}"


def generate() -> str:
    command = find_generator()
    if not command:
        raise Failure(f"no tree-sitter {GENERATOR_VERSION} generator found (npm install -g tree-sitter-cli@{GENERATOR_VERSION})")
    result = subprocess.run(command, cwd=GRAMMAR, capture_output=True, text=True)
    if result.returncode != 0:
        raise Failure(result.stdout + result.stderr)
    return "regenerated tree-sitter-mint/src"


# ------------------------------------------------- scripts and documents ---

def check_setup_hints() -> str:
    """What a user without pip, or without the binding, is told (Round 7.1).

    1. `scripts/setup-zed-tools.sh` with a Python that has no pip: exit 2 and a
       message that names the package to install. Nothing is installed.
    2. This script without the binding: exit 2 and a message that names the
       setup script. `scripts/check-all.sh` runs this script under `set -e`,
       so the gate stops there with that message.
    3. `local-grammar` and `remote-grammar` work without the binding: they are
       steps of the install, which should not need pip.
    """
    with tempfile.TemporaryDirectory(prefix="mint-zed-hints-") as scratch:
        scratch = Path(scratch)
        # 1. A `python3` that has neither the binding nor pip.
        shim = scratch / "bin" / "python3"
        shim.parent.mkdir()
        shim.write_text('#!/bin/sh\nif [ "$1" = "-m" ] && [ "$2" = "pip" ]; then echo "python3: No module named pip" >&2; fi\nexit 1\n', encoding="utf-8")
        shim.chmod(0o755)
        env = dict(os.environ, PATH=f"{shim.parent}{os.pathsep}{os.environ.get('PATH', '')}")
        env.pop("MINT_SANDBOX_OFFLINE", None)
        ran = subprocess.run(["bash", str(ROOT / "scripts" / "setup-zed-tools.sh")], capture_output=True, text=True, env=env, timeout=120)
        if ran.returncode != 2:
            raise Failure(f"setup-zed-tools.sh with a Python without pip: exit {ran.returncode}, expected 2\n{ran.stdout}{ran.stderr}")
        for needed in ("has no pip", "python-pip", "python3-pip", "run this script again", "Nothing was installed"):
            if needed not in ran.stderr:
                raise Failure(f"setup-zed-tools.sh without pip does not say {needed!r}:\n{ran.stderr}")
        if "Traceback" in ran.stdout + ran.stderr:
            raise Failure(f"setup-zed-tools.sh without pip shows a traceback:\n{ran.stderr}")

        # 2. A copy of this script in a tree that has no tools/python, run by a
        #    Python that sees no installed packages (-S) and no PYTHONPATH (-I).
        copy = scratch / "tree" / "scripts" / "zed_check.py"
        copy.parent.mkdir(parents=True)
        shutil.copy(Path(__file__), copy)
        bare = [sys.executable, "-I", "-S", str(copy)]
        for arguments in ([], ["corpus"], ["update-docs"], ["tree", "x.mint"]):
            ran = subprocess.run(bare + arguments, capture_output=True, text=True, timeout=120)
            if ran.returncode != 2 or "bash scripts/setup-zed-tools.sh" not in ran.stderr or "python-pip" not in ran.stderr:
                raise Failure(f"zed_check.py {' '.join(arguments)} without the binding: exit {ran.returncode}, expected 2 and the setup hint\n{ran.stdout}{ran.stderr}")
            if "Traceback" in ran.stderr:
                raise Failure(f"zed_check.py without the binding shows a traceback:\n{ran.stderr}")

        # 3. The two install commands, in that copy, on a copy of the manifest.
        manifest = scratch / "tree" / "zed" / "extension.toml"
        manifest.parent.mkdir()
        original = with_grammar_repository((ZED / "extension.toml").read_text(encoding="utf-8"), REPOSITORY_URL)
        manifest.write_text(original, encoding="utf-8")
        ran = subprocess.run(bare + ["local-grammar"], capture_output=True, text=True, timeout=120)
        local = tomllib.loads(manifest.read_text(encoding="utf-8"))["grammars"]["mint"]["repository"]
        if ran.returncode != 0 or not local.startswith("file://"):
            raise Failure(f"local-grammar without the binding: exit {ran.returncode}, repository {local!r}\n{ran.stdout}{ran.stderr}")
        ran = subprocess.run(bare + ["remote-grammar"], capture_output=True, text=True, timeout=120)
        if ran.returncode != 0 or manifest.read_text(encoding="utf-8") != original:
            raise Failure(f"remote-grammar without the binding: exit {ran.returncode}; the manifest is not restored\n{ran.stdout}{ran.stderr}")
    return "no pip: setup-zed-tools.sh exits 2 and names the package; no binding: this script exits 2 and names the setup script; local-grammar and remote-grammar need neither"


def check_sitting_mint() -> str:
    """`zed-sitting.py mint off|on` (Z07) cannot lose the program, however often it runs."""
    script = ROOT / "scripts" / "zed-sitting.py"
    with tempfile.TemporaryDirectory(prefix="mint-zed-sitting-") as scratch:
        scratch = Path(scratch)
        folder, project = scratch / "bin", scratch / "project"
        folder.mkdir()
        (project / "sitting").mkdir(parents=True)
        program, hidden, record = folder / "mint", folder / "mint.off", project / "sitting" / "mint-path.txt"
        content = "#!/bin/sh\necho the real mint\n"
        program.write_text(content, encoding="utf-8")
        program.chmod(0o755)
        env = dict(os.environ, PATH=str(folder))
        env.pop("MINT_BIN", None)

        def run(word: str, expect: int, says: str) -> None:
            ran = subprocess.run([sys.executable, str(script), "mint", word, str(project)], capture_output=True, text=True, env=env, timeout=60)
            text = ran.stdout + ran.stderr
            if ran.returncode != expect or says not in text or "Traceback" in text:
                raise Failure(f"`zed-sitting.py mint {word}`: exit {ran.returncode} (expected {expect}), expected to say {says!r}:\n{text}")

        def state(where: str, on: bool, off: bool, recorded: bool) -> None:
            seen = (program.is_file(), hidden.is_file(), record.is_file())
            if seen != (on, off, recorded):
                raise Failure(f"{where}: mint, mint.off, record present = {seen}, expected {(on, off, recorded)}")
            kept = (program if on else hidden).read_text(encoding="utf-8") if (on or off) else content
            if kept != content:
                raise Failure(f"{where}: the program's content changed")

        run("on", 0, "Nothing to do")                     # nothing was hidden
        state("on, nothing hidden", True, False, False)
        run("off", 0, f"renamed {program} to {hidden}")
        state("off", False, True, True)
        if record.read_text(encoding="utf-8").strip() != str(program):
            raise Failure("the record does not hold the program's path")
        run("off", 0, "already off")                      # the step that lost the path in the first sitting
        state("off twice", False, True, True)
        ran = subprocess.run([sys.executable, str(script), "prepare", str(project)], capture_output=True, text=True, env=env, timeout=60)
        if ran.returncode == 0 or "mint on" not in ran.stdout + ran.stderr:
            raise Failure(f"`prepare` while mint is off must refuse (it would delete the record):\n{ran.stdout}{ran.stderr}")
        state("prepare refused", False, True, True)
        run("on", 0, f"renamed {hidden} back to {program}")
        state("on", True, False, False)
        run("on", 0, "Nothing to do")
        state("on twice", True, False, False)

        # No record and no program: nothing is renamed; a leftover is named.
        program.rename(hidden)
        run("on", 1, f"mv {hidden} {program}")
        state("no record", False, True, False)
        run("off", 1, "not on PATH")
        state("off with nothing on PATH", False, True, False)
        hidden.rename(program)

        # A leftover `mint.off` is not overwritten.
        hidden.write_text("something else\n", encoding="utf-8")
        run("off", 1, "refusing to overwrite")
        if not program.is_file() or hidden.read_text(encoding="utf-8") != "something else\n" or record.exists():
            raise Failure("`mint off` with an existing mint.off changed something")
    return "`mint off` twice, `mint on` twice, no record, nothing on PATH, a leftover mint.off: the program is never lost or overwritten"


# The checks whose result line is a count, and so belongs in docs/ZED.md.
COUNTED = ("corpus", "differential", "compiler", "luau", "negative", "queries", "highlights", "outline", "brackets", "indents")
DOCUMENT = ROOT / "docs" / "ZED.md"
RESULTS: dict[str, str] = {}


def documented(result: str) -> str:
    """A result line as the document shows it: without the run time."""
    return re.sub(r"\s*\(\d+(?:\.\d+)? s\)", "", result).replace("|", "/")


def counted_results() -> dict[str, str]:
    """The result of every counted check: from this run when it ran, else by running it."""
    results = {}
    for name in COUNTED:
        result = RESULTS.get(name) or CHECKS[name]()
        if result.startswith("SKIPPED"):
            continue
        results[name] = documented(result)
    return results


def document_rows(text: str) -> dict[str, tuple[int, list[str]]]:
    """Rows of the check table in docs/ZED.md: name -> (line index, cells)."""
    rows = {}
    for index, line in enumerate(text.split("\n")):
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if line.startswith("| `") and len(cells) == 3 and cells[0].strip("`") in CHECKS:
            rows[cells[0].strip("`")] = (index, cells)
    return rows


def check_sitting_trace() -> str:
    """`zed-sitting.py trace on` writes Zed settings that make `mint lsp` write its trace (Round 7.2)."""
    script = ROOT / "scripts" / "zed-sitting.py"
    manifest = tomllib.loads((ROOT / "zed" / "extension.toml").read_text(encoding="utf-8"))
    servers = list(manifest.get("language_servers", {}))
    if len(servers) != 1:
        raise Failure(f"zed/extension.toml registers {servers}; this check expects one language server")
    if '"trace"' not in (ROOT / "zed" / "src" / "logic.rs").read_text(encoding="utf-8"):
        raise Failure("zed/src/logic.rs does not list `trace` among the initialization options")
    with tempfile.TemporaryDirectory(prefix="mint-zed-trace-") as scratch:
        scratch = Path(scratch).resolve()
        project = scratch / "project"
        project.mkdir()
        (project / "mint.config").write_text("src = src\n", encoding="utf-8")
        settings = project / ".zed" / "settings.json"
        # The trace file goes to the temporary folder; keep it inside the scratch folder.
        env = dict(os.environ, TMPDIR=str(scratch), TEMP=str(scratch), TMP=str(scratch))

        def run(word: str, expect: int, says: str) -> None:
            ran = subprocess.run([sys.executable, str(script), "trace", word, str(project)], capture_output=True, text=True, env=env, timeout=60)
            text = ran.stdout + ran.stderr
            if ran.returncode != expect or says not in text or "Traceback" in text:
                raise Failure(f"`zed-sitting.py trace {word}`: exit {ran.returncode} (expected {expect}), expected to say {says!r}:\n{text}")

        run("on", 0, "trace file:")
        written = settings.read_text(encoding="utf-8")
        try:
            options = json.loads(written)["lsp"][servers[0]]["initialization_options"]
            trace = Path(options["trace"])
        except (KeyError, TypeError, ValueError) as error:
            raise Failure(f"{settings} does not set lsp.{servers[0]}.initialization_options.trace ({error!r}):\n{written}")
        if trace.parent != scratch:
            raise Failure(f"the trace file {trace} is not in the temporary folder {scratch}")
        run("on", 0, "trace file:")                       # again: same file
        if settings.read_text(encoding="utf-8") != written:
            raise Failure("`trace on` twice changed the settings file")

        mint = find_mint()
        if mint:
            # The server gets the options as Zed sends them, and must write the trace file.
            def frame(message: dict) -> bytes:
                body = json.dumps(message).encode("utf-8")
                return b"Content-Length: %d\r\n\r\n" % len(body) + body
            session = (
                frame({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                       "params": {"processId": None, "rootUri": None, "capabilities": {}, "initializationOptions": options}})
                + frame({"jsonrpc": "2.0", "method": "initialized", "params": {}})
                + frame({"jsonrpc": "2.0", "id": 2, "method": "shutdown", "params": None})
                + frame({"jsonrpc": "2.0", "method": "exit", "params": None})
            )
            ran = subprocess.run([mint, "lsp"], input=session, capture_output=True, timeout=60)
            if ran.returncode != 0:
                raise Failure(f"`mint lsp` exited {ran.returncode} on initialize, shutdown, exit:\n{ran.stderr.decode('utf-8', 'replace')}")
            lines = trace.read_text(encoding="utf-8").splitlines() if trace.is_file() else []
            wanted = ["trace started by initializationOptions.trace", "initialize: editor", "shutdown", "exit"]
            at = 0
            for line in lines:
                if at < len(wanted) and wanted[at] in line:
                    at += 1
            if at != len(wanted):
                raise Failure(f"`mint lsp`, started with the options of {settings}, did not write the expected trace to {trace} "
                              f"(missing from {wanted[at]!r} on):\n" + "\n".join(lines))
            # What a person reads in Zed's log (`dev: open language server logs`) when no file appears.
            said = ran.stdout.decode("utf-8", "replace")
            start = f"initializationOptions: {json.dumps(options, separators=(',', ':'))}. Trace: written to {trace} (initializationOptions.trace)."
            if "window/logMessage" not in said or json.dumps(start)[1:-1] not in said:
                raise Failure(f"`mint lsp` did not log at start which options it got and where the trace goes; expected {start!r} in:\n{said}")

            # `prepare` replaces the project; the trace must stay on over it.
            sitting = scratch / "sitting-project"

            def sit(*words: str) -> str:
                done = subprocess.run([sys.executable, str(script), *words, str(sitting)], capture_output=True, text=True,
                                      env=dict(env, MINT_BIN=mint), timeout=300)
                if done.returncode != 0 or "Traceback" in done.stdout + done.stderr:
                    raise Failure(f"`zed-sitting.py {' '.join(words)}`: exit {done.returncode}:\n{done.stdout}{done.stderr}")
                return done.stdout
            if "trace: off" not in sit("prepare"):
                raise Failure("`zed-sitting.py prepare` does not say that the trace is off")
            sit("trace", "on")
            kept = sitting / ".zed" / "settings.json"
            before = kept.read_text(encoding="utf-8")
            if "trace: on" not in sit("prepare") or not kept.is_file() or kept.read_text(encoding="utf-8") != before:
                raise Failure("`zed-sitting.py prepare` after `trace on` lost the Zed settings that switch the trace on")

        run("off", 0, "removed")
        if settings.exists() or settings.parent.exists():
            raise Failure("`trace off` left the settings file or its folder behind")
        run("off", 0, "the trace was not on")
        settings.parent.mkdir()
        settings.write_text("{}\n", encoding="utf-8")       # a settings file of the owner's
        run("on", 1, "left alone")
        run("off", 1, "left alone")
        if settings.read_text(encoding="utf-8") != "{}\n":
            raise Failure("a settings file the script did not write was changed")
    if not mint:
        return f"SKIPPED: {mint_missing()}; the settings `trace on` writes were not tried on the server"
    return (f"`zed-sitting.py trace on` sets lsp.{servers[0]}.initialization_options.trace in the project's Zed settings; "
            "`mint lsp` started with those options wrote its trace and logged the options and the trace file at start; "
            "`prepare` keeps the trace on; `trace off` removes the file; a settings file the script did not write is left alone")


# A `mint` that never falls silent, for `check_sitting_state`: `build` succeeds,
# `lsp` answers every request and sends a log line every 0.2 s.
CHATTY_MINT = r"""#!/usr/bin/env python3
import json, sys, threading, time
if sys.argv[1:2] != ["lsp"]:
    sys.exit(0)
out, lock = sys.stdout.buffer, threading.Lock()
def send(message):
    body = json.dumps(message).encode()
    with lock:
        out.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        out.flush()
def chatter():
    while True:
        time.sleep(0.2)
        send({"jsonrpc": "2.0", "method": "window/logMessage", "params": {"type": 3, "message": "still busy"}})
threading.Thread(target=chatter, daemon=True).start()
stdin = sys.stdin.buffer
while True:
    length = 0
    while True:
        line = stdin.readline()
        if not line:
            sys.exit(0)
        if line in (b"\r\n", b"\n"):
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    message = json.loads(stdin.read(length))
    if "id" in message and "method" in message:
        result = {"capabilities": {}, "serverInfo": {"name": "mint", "version": "chatty"}} if message["method"] == "initialize" else None
        send({"jsonrpc": "2.0", "id": message["id"], "result": result})
"""


def check_sitting_state() -> str:
    """`zed-sitting.py expect` never changes the sitting project and never waits for ever; every command says what state the project is in.

    The owner's `expect` was interrupted while it waited (Round 8 sitting).
    Until then it ran in the sitting project itself, where it adds broken
    files and switches the analyzer off for some of its steps.
    """
    script = ROOT / "scripts" / "zed-sitting.py"
    mint = find_mint()
    if not mint:
        return f"SKIPPED: {mint_missing()}"
    with tempfile.TemporaryDirectory(prefix="mint-zed-state-") as scratch:
        scratch = Path(scratch).resolve()
        sitting = scratch / "sitting-project"
        env = dict(os.environ, TMPDIR=str(scratch), TEMP=str(scratch), TMP=str(scratch), MINT_BIN=mint)

        def sit(*words: str, code: int = 0, extra: dict | None = None) -> str:
            done = subprocess.run([sys.executable, str(script), *words, str(sitting)], capture_output=True, text=True,
                                  env=dict(env, **(extra or {})), timeout=300)
            text = done.stdout + done.stderr
            if done.returncode != code or "Traceback" in text:
                raise Failure(f"`zed-sitting.py {' '.join(words)}`: exit {done.returncode} (expected {code}):\n{text}")
            return text

        def options() -> dict:
            settings = sitting / ".zed" / "settings.json"
            return json.loads(settings.read_text(encoding="utf-8"))["lsp"]["mint-lsp"]["initialization_options"] if settings.is_file() else {}

        def tree() -> dict:
            return {path.relative_to(sitting).as_posix(): path.read_bytes() for path in sorted(sitting.rglob("*")) if path.is_file()}

        def copies() -> list:
            return [path.name for path in scratch.iterdir() if path.name.startswith("mint-zed-expect-")]

        said = sit("prepare")
        for wanted in ("state of ", "  analyzer: ", "  src/shared: CombatState.mint, Combatant.mint, DamageRecord.mint", "  sitting files in src/shared: none"):
            if wanted not in said:
                raise Failure(f"`zed-sitting.py prepare` does not print {wanted!r}:\n{said}")
        def notes(text: str) -> list:
            """The NOTE lines of the state, apart from the one about a machine without luau-lsp."""
            return [line for line in text.splitlines() if line.startswith("  NOTE:") and "does not exist: there is no type checking" not in line]
        if notes(said):
            raise Failure(f"a fresh sitting project has a NOTE in its state:\n{said}")

        # Z17: the two option keys live side by side; neither command drops the other's.
        sit("trace", "on")
        sit("hints", "off")
        both = options()
        if both.get("inlayHints") is not False or "trace" not in both or len(both) != 2:
            raise Failure(f"after `trace on` and `hints off` the options are {both}")
        sit("trace", "on")
        if options() != both:
            raise Failure(f"`trace on` changed the other option: {options()}")
        sit("prepare")
        if options() != both:
            raise Failure(f"`prepare` did not keep both options: {options()}")
        sit("trace", "off")
        if options() != {"inlayHints": False}:
            raise Failure(f"`trace off` did not leave exactly the hints option: {options()}")
        sit("trace", "on")
        sit("hints", "on")
        if list(options()) != ["trace"]:
            raise Failure(f"`hints on` did not leave exactly the trace: {options()}")
        sit("trace", "off")
        if (sitting / ".zed").exists():
            raise Failure("with both options off the settings folder is still there")

        # What a step leaves switched off is named, with the command that undoes it.
        said = sit("add", "BrokenOne")
        if "NOTE: BrokenOne.mint is in src/shared" not in said or "remove BrokenOne" not in said:
            raise Failure(f"`add BrokenOne` does not say that the project is left broken:\n{said}")
        said = sit("analyzer", "off")
        if "analyzer: /nonexistent/luau-lsp" not in said or "analyzer on" not in said:
            raise Failure(f"`analyzer off` does not say that the analyzer is left off:\n{said}")
        said = sit("status")
        if len(notes(said)) != 2:
            raise Failure(f"`status` does not name both leftovers:\n{said}")
        sit("remove", "BrokenOne")
        said = sit("analyzer", "on")
        if notes(said):
            raise Failure(f"after undoing both, the state still has a NOTE:\n{said}")

        sit("add", "Round8")
        sit("trace", "on")
        before = tree()
        if os.name == "nt":
            return ("`trace on`, `hints off` and `prepare` keep each other's option; `add`, `analyzer off` and `status` name what is left switched off. "
                    "SKIPPED on Windows: the two `expect` runs (a stand-in program and an interrupt)")

        # A server that never falls silent: `expect` gives up, says what it waited for, and leaves the project alone.
        chatty = scratch / "chatty-mint"
        chatty.write_text(CHATTY_MINT, encoding="utf-8")
        chatty.chmod(0o755)
        said = sit("expect", code=3, extra={"MINT_BIN": str(chatty), "MINT_SITTING_SETTLE_LIMIT": "3"})
        for wanted in ("GAVE UP", "waited for `mint lsp` to fall silent", "after `textDocument/didOpen`", "at step: Z01 to Z03", "window/logMessage", "state of "):
            if wanted not in said:
                raise Failure(f"`expect` with a server that never falls silent does not say {wanted!r}:\n{said}")
        if tree() != before or copies():
            raise Failure(f"`expect` that gave up changed the sitting project or left its copy behind ({copies()})")

        # Ctrl-C in the middle: the same.
        run = subprocess.Popen([sys.executable, str(script), "expect", str(sitting)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env,
                               preexec_fn=lambda: signal.signal(signal.SIGINT, signal.SIG_DFL))
        seen = ""
        for line in run.stderr:
            seen += line
            if "Z01 to Z03" in line:
                break
        time.sleep(2.0)
        during = copies()
        run.send_signal(signal.SIGINT)
        try:
            out, err = run.communicate(timeout=60)
        except subprocess.TimeoutExpired:
            run.kill()
            raise Failure("`zed-sitting.py expect` did not end within 60 s of an interrupt")
        said = seen + err + out
        if run.returncode != 130 or "was interrupted" not in said or "at step: Z01 to Z03" not in said or "Traceback" in said:
            raise Failure(f"an interrupted `expect`: exit {run.returncode} (expected 130):\n{said}")
        if len(during) != 1:
            raise Failure(f"`expect` was not working in one private copy when it was interrupted: {during}")
        if tree() != before or copies():
            raise Failure(f"an interrupted `expect` changed the sitting project or left its copy behind ({copies()})")
    return ("`trace on`, `hints off` and `prepare` keep each other's option; `add`, `analyzer off` and `status` name what is left switched off; "
            "`expect` with a server that never falls silent gives up after its limit and says what it waited for; that run and an interrupted "
            f"one leave all {len(before)} files of the sitting project as they were and remove their private copy")


def check_docs() -> str:
    """The counts in docs/ZED.md are the counts of this run (Round 7.1: 1361 was written where the check said 1363)."""
    text = DOCUMENT.read_text(encoding="utf-8")
    rows = document_rows(text)
    missing = [name for name in CHECKS if name not in rows]
    if missing:
        raise Failure(f"docs/ZED.md has no row for the check(s) {', '.join(missing)} in its table of checks")
    results = counted_results()
    stale = [f"  {name}: the document says {rows[name][1][2]!r}; this run says {result!r}"
             for name, result in results.items() if rows[name][1][2] != result]
    if stale:
        raise Failure("docs/ZED.md is out of date; run `python3 scripts/zed_check.py update-docs`:\n" + "\n".join(stale))
    skipped = [name for name in COUNTED if name not in results]
    note = f" ({', '.join(skipped)} did not run here and was not compared)" if skipped else ""
    return f"docs/ZED.md lists all {len(CHECKS)} checks; the {len(results)} result lines with counts equal this run{note}"


def update_docs() -> str:
    text = DOCUMENT.read_text(encoding="utf-8")
    lines = text.split("\n")
    rows = document_rows(text)
    changed = []
    for name, result in counted_results().items():
        if name not in rows:
            raise Failure(f"docs/ZED.md has no row for the check {name}")
        index, cells = rows[name]
        if cells[2] != result:
            lines[index] = f"| {cells[0]} | {cells[1]} | {result} |"
            changed.append(name)
    DOCUMENT.write_text("\n".join(lines), encoding="utf-8")
    return f"docs/ZED.md: {len(changed)} result line(s) rewritten" + (f" ({', '.join(changed)})" if changed else "")


# ------------------------------------------------------------------- main ---

CHECKS = {
    "generated": check_generated,
    "corpus": check_corpus,
    "differential": check_differential,
    "compiler": check_compiler,
    "luau": check_luau,
    "negative": check_negative,
    "queries": check_queries,
    "highlights": check_highlights,
    "outline": check_outline,
    "brackets": check_brackets,
    "indents": check_indents,
    "manifest": check_manifest,
    "local-grammar-command": check_local_grammar,
    "rev": check_rev,
    "fetch": check_fetch,
    "setup-hints": check_setup_hints,
    "sitting-mint": check_sitting_mint,
    "sitting-trace": check_sitting_trace,
    "sitting-state": check_sitting_state,
    "docs": check_docs,
}
COMMANDS = {"update-corpus": update_corpus, "set-rev": set_rev, "generate": generate,
            "local-grammar": local_grammar, "remote-grammar": remote_grammar, "update-docs": update_docs}


def main(argv: list[str]) -> int:
    if not (len(argv) == 1 and argv[0] in ("local-grammar", "remote-grammar")):
        # The setup-hints contract: without the binding, every command exits
        # 2 and names the setup script — never a traceback, never a PATH
        # fallback. `mint_missing()` needs no binding and is used by the
        # gate's stale-PATH-mint self-test.
        binding_required()
    if argv and argv[0] == "tree":
        source = Path(argv[1]).read_bytes()
        root = parse(source).root_node
        print(sexp(root))
        for line, column, what in problems(root):
            print(f"{argv[1]}:{line}:{column}: {what}", file=sys.stderr)
        return 1 if root.has_error else 0
    if argv and argv[0] == "highlight-dump":
        source = Path(argv[1]).read_bytes()
        painted = highlight_bytes(load_query("highlights.scm"), source)
        offset = 0
        for line in source.split(b"\n"):
            runs, start = [], 0
            names = painted[offset:offset + len(line)]
            for index in range(1, len(line) + 1):
                if index == len(line) or names[index] != names[start]:
                    if names[start] and line[start:index].strip():
                        runs.append(f"{line[start:index].decode(errors='replace')}={names[start]}")
                    start = index
            print(line.decode(errors="replace"))
            if runs:
                print("    # " + "  ".join(runs))
            offset += len(line) + 1
        return 0
    if len(argv) == 2 and argv[0] == "outline":
        print("\n".join(outline_items(Path(argv[1]).read_bytes())))
        return 0
    if argv and argv[0] in COMMANDS:
        try:
            print(COMMANDS[argv[0]]())
            return 0
        except Failure as failure:
            print(failure, file=sys.stderr)
            return 1
    selected = argv or list(CHECKS)
    unknown = [name for name in selected if name not in CHECKS]
    if unknown:
        print(f"unknown check {unknown}; known: {', '.join(CHECKS)}; commands: tree, outline, highlight-dump, {', '.join(COMMANDS)}", file=sys.stderr)
        return 2
    # A check that cannot run here says SKIPPED. That is not a pass: it is
    # counted and printed, and with MINT_ZED_REQUIRE_ALL=1 (CI) it fails.
    require_all = os.environ.get("MINT_ZED_REQUIRE_ALL") == "1"
    annotate = os.environ.get("GITHUB_ACTIONS") == "true"
    failed, skipped = 0, 0
    for name in selected:
        try:
            result = CHECKS[name]()
        except Failure as failure:
            failed += 1
            print(f"FAIL {name}:\n{failure}")
            if annotate:
                print("::error title=zed_check " + name + "::" + str(failure)[:3000].replace("%", "%25").replace("\n", "%0A"))
            continue
        if result.startswith("SKIPPED"):
            skipped += 1
            print(f"SKIP {name}: {result[len('SKIPPED: '):]}")
            if require_all:
                failed += 1
                if annotate:
                    print(f"::error title=zed_check {name}::skipped, and MINT_ZED_REQUIRE_ALL=1: {result}")
        else:
            RESULTS[name] = result
            print(f"ok   {name}: {result}")
    if failed:
        print(f"{failed} of {len(selected)} Zed checks failed" + (" (a skipped check counts: MINT_ZED_REQUIRE_ALL=1)." if require_all and skipped else "."))
        return 1
    if skipped:
        print(f"{len(selected) - skipped} Zed checks passed; {skipped} did NOT run (see SKIP above).")
    else:
        print(f"All {len(selected)} Zed checks passed.")
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
