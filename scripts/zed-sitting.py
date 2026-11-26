#!/usr/bin/env python3
"""The project for the Zed sitting (docs/ZED.md), and what the server says about it.

    python3 scripts/zed-sitting.py prepare [DIR]   create the project (default: ~/mint-zed-sitting)
    python3 scripts/zed-sitting.py expect [DIR]    run `mint lsp` on it without an editor and
                                                   print what it reports at each sitting step
    python3 scripts/zed-sitting.py add NAME [DIR]      copy sitting/NAME.mint into src/shared and build
    python3 scripts/zed-sitting.py remove NAME [DIR]   take it out again and build
    python3 scripts/zed-sitting.py analyzer off|on [DIR]   point `analyzer` in mint.config at a
                                                   program that does not exist, or back
    python3 scripts/zed-sitting.py mint off|on [DIR]   take `mint` off PATH by renaming it to
                                                   `mint.off`, or put it back. Safe to repeat:
                                                   the path is written down first, printed, and
                                                   never guessed
    python3 scripts/zed-sitting.py trace on|off [DIR]  make `mint lsp` write a trace of what Zed
                                                   sends and what the server does with it
                                                   (docs/LSP.md, "Trace"). `on` writes
                                                   DIR/.zed/settings.json and prints the trace
                                                   file's path; `off` removes that settings file

`expect` talks to the same `mint lsp` that Zed starts, over the same protocol.
Its output is what Zed should show; whether Zed shows it is what the sitting
checks. Needs `mint` on PATH (or MINT_BIN), and `luau-lsp` and `rojo` for the
type-checking items.
"""
from __future__ import annotations

import json
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_DIR = Path.home() / "mint-zed-sitting"

# Files the sitting adds to the project one at a time. They wait in
# `sitting/` (outside `src`, so the compiler does not see them) until a step
# copies one in. Lines are counted from 1.
FILES = {
    # Z04: valid Mint, wrong types. Only luau-lsp can see it, and it sees it in
    # the generated Luau; the server maps it back to line 8 of this file.
    "TypeMismatch.mint": """--!strict
className TypeMismatch

var hp: number = 100

func Label(): string
    local half = hp / 2
    local text: string = half
    return text
end
""",
    # Z09: two files with one Mint error each (line 5 in both).
    "BrokenOne.mint": """--!strict
className BrokenOne

func First(): number
    return Missing.Value
end
""",
    "BrokenTwo.mint": """--!strict
className BrokenTwo

func Second()
    Undeclared(1)
end
""",
}
CLASS = "src/shared/Combatant.mint"
HOVER = ("Health -= record.amount", "record")   # hover on `record` in the body of ApplyDamage
DEFINITION = ("func ApplyDamage", "DamageRecord")   # go to definition on the type name


def mint_binary() -> str:
    for candidate in (os.environ.get("MINT_BIN"), shutil.which("mint")):
        if candidate and Path(candidate).is_file():
            return candidate
    sys.exit("`mint` is not on PATH. Install it: cargo install --path crates/mint-cli --locked")


def prepare(directory: Path) -> None:
    if mint_record(directory).is_file():
        # `prepare` replaces the directory, and with it the note of where the real `mint` is.
        sys.exit(f"`mint` is off ({mint_record(directory).read_text(encoding='utf-8').strip()} was renamed). "
                 "Run `python3 scripts/zed-sitting.py mint on` first.")
    mint = mint_binary()
    if directory.exists():
        # Replace an earlier sitting project, and nothing else.
        if not (directory / "sitting").is_dir() or not (directory / "mint.config").is_file():
            sys.exit(f"{directory} exists and is not a sitting project; choose another directory or remove it yourself")
        shutil.rmtree(directory)
    shutil.copytree(ROOT / "examples" / "combat", directory,
                    ignore=shutil.ignore_patterns("out", ".mint", "studio", "studio.project.json", "run.luau", "sourcemap.json"))
    # The example points at the repository's own tools; the copy uses the
    # programs on PATH and an absolute path to the Roblox definitions.
    local_analyzer = ROOT / "tools" / "luau-lsp"
    analyzer = shutil.which("luau-lsp") or (str(local_analyzer) if local_analyzer.is_file() else "luau-lsp")
    definitions = (ROOT / "spikes" / "analyze" / "globalTypes.d.luau").as_posix()
    config = directory / "mint.config"
    lines = []
    for line in config.read_text(encoding="utf-8").splitlines():
        key = line.split("=")[0].strip()
        if key == "analyzer":
            line = f"analyzer = {Path(analyzer).as_posix()}"
        elif key == "definitions":
            line = f"definitions = {definitions}"
        lines.append(line)
    config.write_text("\n".join(lines) + "\n", encoding="utf-8")
    # Build first, while every file is valid, so `out/` exists for luau-lsp.
    result = subprocess.run([mint, "build", str(directory)], capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit("mint build failed on the untouched example:\n" + result.stdout + result.stderr)
    (directory / "sitting").mkdir()
    for name, text in FILES.items():
        (directory / "sitting" / name).write_text(text, encoding="utf-8")
    print(f"sitting project: {directory}")
    print(f"analyzer: {analyzer}{'' if shutil.which(analyzer) or Path(analyzer).is_file() else '  (NOT FOUND: Z05 to Z07 will show no type information)'}")
    print("open it with:  zed " + str(directory))


class Session:
    """A minimal LSP client over stdio."""

    def __init__(self, command: list[str]) -> None:
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.inbox: queue.Queue = queue.Queue()
        self.next_id = 0
        self.diagnostics: dict[str, list] = {}
        self.messages: list[str] = []
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        stream = self.process.stdout
        while True:
            length = None
            while True:
                line = stream.readline()
                if not line:
                    self.inbox.put(None)
                    return
                line = line.strip()
                if not line:
                    break
                if line.lower().startswith(b"content-length:"):
                    length = int(line.split(b":")[1])
            self.inbox.put(json.loads(stream.read(length)))

    def send(self, message: dict) -> None:
        body = json.dumps(message).encode()
        self.process.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.process.stdin.flush()

    def notify(self, method: str, params: dict) -> None:
        self.send({"jsonrpc": "2.0", "method": method, "params": params})

    def _file(self, message: dict) -> None:
        method = message.get("method")
        if method == "textDocument/publishDiagnostics":
            self.diagnostics[message["params"]["uri"]] = message["params"]["diagnostics"]
        elif method in ("window/showMessage", "window/logMessage"):
            self.messages.append(f"{method}: {message['params'].get('message', '')}")
        elif method and "id" in message:
            # A request from the server (configuration, registration): answer with nothing.
            self.send({"jsonrpc": "2.0", "id": message["id"], "result": None})

    def request(self, method: str, params: dict, timeout: float = 60.0):
        self.next_id += 1
        wanted = self.next_id
        self.send({"jsonrpc": "2.0", "id": wanted, "method": method, "params": params})
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                message = self.inbox.get(timeout=0.2)
            except queue.Empty:
                continue
            if message is None:
                raise RuntimeError("the server closed its output")
            if message.get("id") == wanted and "method" not in message:
                return message.get("result")
            self._file(message)
        raise TimeoutError(method)

    def settle(self, seconds: float) -> None:
        """Read messages until none has arrived for `seconds`."""
        last = time.monotonic()
        while time.monotonic() - last < seconds:
            try:
                message = self.inbox.get(timeout=0.2)
            except queue.Empty:
                continue
            if message is None:
                return
            self._file(message)
            last = time.monotonic()


def position_of(text: str, after: str, word: str) -> tuple[int, int]:
    """Line and column (from 0) of `word`, first occurrence at or after the line that contains `after`."""
    lines = text.split("\n")
    start = next(index for index, line in enumerate(lines) if after in line)
    for index in range(start, len(lines)):
        column = lines[index].find(word)
        if column != -1:
            return index, column
    raise ValueError(word)


def describe(diagnostic: dict) -> str:
    start = diagnostic["range"]["start"]
    message = diagnostic["message"]
    first = message.split("\n")[0]
    extra = "  [message has 'possible causes']" if "possible causes" in message else ""
    return f"line {start['line'] + 1}, column {start['character'] + 1}: {diagnostic.get('source', '?')} {diagnostic.get('code', '')}: {first}{extra}"


def show(session: Session, uri: str, indent: str = "  ") -> None:
    found = session.diagnostics.get(uri, [])
    if not found:
        print(indent + "(no diagnostics)")
    for diagnostic in sorted(found, key=lambda d: (d["range"]["start"]["line"], d["range"]["start"]["character"])):
        print(indent + describe(diagnostic))


def z09(directory: Path, mint: str, wait: float) -> None:
    """Z09 as the owner ran it in Zed: `TypeMismatch.mint` is the one Mint file in a tab.

    The sessions here are separate from the rest of `expect`, which keeps
    `Combatant.mint` open: with a second Mint file open the server never had
    to remember a project across "no document open", and the first two
    sittings' fault did not show.
    """
    shared = directory / "src" / "shared"
    mismatch = shared / "TypeMismatch.mint"
    names = ("BrokenOne.mint", "BrokenTwo.mint")

    def start() -> Session:
        session = Session([mint, "lsp"])
        # Zed can register file watchers, and the server asks it to.
        session.request("initialize", {
            "processId": os.getpid(), "rootUri": directory.as_uri(),
            "capabilities": {"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": True}}},
            "workspaceFolders": [{"uri": directory.as_uri(), "name": directory.name}],
            "initializationOptions": {},
        })
        session.notify("initialized", {})
        return session

    def stop(session: Session) -> None:
        session.request("shutdown", {})
        session.notify("exit", {})

    def script(session: Session | None, add: bool) -> None:
        """`zed-sitting.py add|remove` for both files, and Zed telling the server."""
        for name in names:
            if add:
                shutil.copy(directory / "sitting" / name, shared / name)
            else:
                (shared / name).unlink(missing_ok=True)
            subprocess.run([mint, "build", str(directory)], capture_output=True)
            if session:
                session.notify("workspace/didChangeWatchedFiles", {"changes": [{"uri": (shared / name).as_uri(), "type": 1 if add else 3}]})
        if session:
            session.settle(wait)

    def open_tab(session: Session) -> None:
        session.notify("textDocument/didOpen", {"textDocument": {"uri": mismatch.as_uri(), "languageId": "mint", "version": 1, "text": mismatch.read_text(encoding="utf-8")}})
        session.settle(wait)

    def report(session: Session, files: tuple[str, ...]) -> None:
        for name in files:
            print(f"       src/shared/{name}:")
            show(session, (shared / name).as_uri(), "         ")

    print("\nZ09  two broken files, and one Mint tab (src/shared/TypeMismatch.mint)")
    session = start()
    open_tab(session)
    print("     step 1, the tab is open and the project compiles:")
    report(session, ("TypeMismatch.mint",))
    script(session, True)
    print("     step 2, BrokenOne and BrokenTwo added, tabs not touched:")
    report(session, names + ("TypeMismatch.mint",))
    script(session, False)
    session.notify("textDocument/didClose", {"textDocument": {"uri": mismatch.as_uri()}})
    session.settle(wait)
    print("     step 3, both removed, the tab closed (nothing is shown for a project without a tab):")
    report(session, ("TypeMismatch.mint",))
    script(session, True)
    open_tab(session)
    print("     step 3, both added again, the tab opened:")
    report(session, names + ("TypeMismatch.mint",))
    script(session, False)
    stop(session)
    script(None, True)
    session = start()
    open_tab(session)
    print("     step 4, both removed, the server stopped (Zed quit), both added, a new server, the tab opened:")
    report(session, names + ("TypeMismatch.mint",))
    script(session, False)
    print("     afterwards, both removed:")
    report(session, names + ("TypeMismatch.mint",))
    stop(session)


def expect(directory: Path) -> int:
    """Do what the sitting does, in its order, and print what the server reports at each step."""
    if not (directory / "mint.config").is_file():
        sys.exit(f"{directory} is not a sitting project; run `prepare` first")
    mint = mint_binary()
    wait = 5.0
    for name in FILES:  # start from the prepared state
        (directory / "src" / "shared" / name).unlink(missing_ok=True)
    subprocess.run([mint, "build", str(directory)], capture_output=True)

    session = Session([mint, "lsp"])
    result = session.request("initialize", {
        "processId": os.getpid(), "rootUri": directory.as_uri(), "capabilities": {},
        "workspaceFolders": [{"uri": directory.as_uri(), "name": directory.name}],
        "initializationOptions": {},
    })
    session.notify("initialized", {})
    print(f"server: {result['serverInfo']['name']} {result['serverInfo'].get('version', '')}")

    def open_file(path: Path) -> tuple[str, str]:
        text = path.read_text(encoding="utf-8")
        session.notify("textDocument/didOpen", {"textDocument": {"uri": path.as_uri(), "languageId": "mint", "version": 1, "text": text}})
        return path.as_uri(), text

    def change(uri: str, version: int, text: str) -> None:
        session.notify("textDocument/didChange", {"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]})

    # Before any change: the untouched class.
    class_uri, class_text = open_file(directory / CLASS)
    session.settle(wait)
    print(f"\nZ01  {CLASS}, untouched")
    show(session, class_uri)

    # Z03: `className` -> `clName` on line 2, not saved.
    change(class_uri, 2, class_text.replace("className Combatant", "clName Combatant", 1))
    session.settle(wait)
    print(f"\nZ03  {CLASS} with `className` changed to `clName` (not saved)")
    show(session, class_uri)
    for diagnostic in session.diagnostics.get(class_uri, [])[:1]:
        print("     full message:")
        for line in diagnostic["message"].split("\n"):
            print("       " + line)
    change(class_uri, 3, class_text)
    session.settle(wait)
    print("     after undoing the change:")
    show(session, class_uri, "       ")

    # Z04: a type error only luau-lsp sees. The file is copied in and built, as the sitting does.
    shutil.copy(directory / "sitting" / "TypeMismatch.mint", directory / "src" / "shared" / "TypeMismatch.mint")
    build = subprocess.run([mint, "build", str(directory)], capture_output=True, text=True)
    session.notify("workspace/didChangeWatchedFiles", {"changes": [{"uri": (directory / "src" / "shared" / "TypeMismatch.mint").as_uri(), "type": 1}]})
    mismatch_uri, mismatch_text = open_file(directory / "src" / "shared" / "TypeMismatch.mint")
    session.settle(wait)
    print(f"\nZ04  src/shared/TypeMismatch.mint after `mint build` (exit {build.returncode})")
    show(session, mismatch_uri)

    # Z05 and Z06: hover and go to definition in the class.
    line, column = position_of(class_text, HOVER[0], HOVER[1])
    hover = session.request("textDocument/hover", {"textDocument": {"uri": class_uri}, "position": {"line": line, "character": column + 1}})
    print(f"\nZ05  hover on `{HOVER[1]}` at {CLASS}:{line + 1}:{column + 1}")
    contents = hover.get("contents") if hover else None
    shown = contents.get("value") if isinstance(contents, dict) else contents
    print("  " + (str(shown).strip().replace("\n", "\n  ") if shown else "(nothing)"))
    # Round 7.1: a parameter on the `func` line is answered; a keyword is not.
    for after, word, what in (("func ApplyDamage", "record", "the parameter"), ("if Health <= 0 then", "if", "the keyword"),
                              ("if Health <= 0 then", "then", "the keyword"), ("Hit:Fire(record.amount)", "end", "the keyword")):
        line, column = position_of(class_text, after, word)
        hover = session.request("textDocument/hover", {"textDocument": {"uri": class_uri}, "position": {"line": line, "character": column + 1}})
        contents = hover.get("contents") if hover else None
        shown = contents.get("value") if isinstance(contents, dict) else contents
        print(f"     hover on {what} `{word}` at {CLASS}:{line + 1}:{column + 1}")
        print("       " + (str(shown).strip().replace("\n", "\n       ") if shown else "(nothing)"))
    line, column = position_of(class_text, DEFINITION[0], DEFINITION[1])
    target = session.request("textDocument/definition", {"textDocument": {"uri": class_uri}, "position": {"line": line, "character": column + 1}})
    print(f"\nZ06  definition of `{DEFINITION[1]}` from {CLASS}:{line + 1}:{column + 1}")
    targets = target if isinstance(target, list) else ([target] if target else [])
    for item in targets:
        where = item.get("uri") or item.get("targetUri")
        at = (item.get("range") or item.get("targetSelectionRange"))["start"]
        print(f"  {where.replace(directory.as_uri() + '/', '')} line {at['line'] + 1}")
    if not targets:
        print("  (nothing)")

    # Z09 runs in servers of its own, with one Mint tab, as the owner ran it.
    z09(directory, mint, wait)

    # Z10: an edit that is not saved. `hp` becomes `hpp` on line 7.
    change(mismatch_uri, 2, mismatch_text.replace("local half = hp / 2", "local half = hpp / 2"))
    session.settle(wait)
    print("\nZ10  src/shared/TypeMismatch.mint with `hp` changed to `hpp` on line 7 (not saved)")
    show(session, mismatch_uri)
    change(mismatch_uri, 3, mismatch_text)
    session.settle(wait)
    print("     after undoing the change:")
    show(session, mismatch_uri, "       ")

    if session.messages:
        print("\nmessages from the server (window/showMessage, window/logMessage)")
        for message in dict.fromkeys(session.messages):
            print("  " + message.replace("\n", " "))
    session.request("shutdown", {})
    session.notify("exit", {})

    # Z08: the analyzer is missing. Mint's own diagnostics must still arrive.
    set_analyzer(directory, False)
    try:
        session = Session([mint, "lsp"])
        session.request("initialize", {"processId": os.getpid(), "rootUri": directory.as_uri(), "capabilities": {}, "initializationOptions": {}})
        session.notify("initialized", {})
        text = (directory / CLASS).read_text(encoding="utf-8")
        session.notify("textDocument/didOpen", {"textDocument": {"uri": class_uri, "languageId": "mint", "version": 1, "text": text}})
        mismatch_text = (directory / "src" / "shared" / "TypeMismatch.mint").read_text(encoding="utf-8")
        session.notify("textDocument/didOpen", {"textDocument": {"uri": mismatch_uri, "languageId": "mint", "version": 1, "text": mismatch_text}})
        session.settle(wait)
        session.notify("textDocument/didChange", {"textDocument": {"uri": class_uri, "version": 2}, "contentChanges": [{"text": text.replace("className Combatant", "clName Combatant", 1)}]})
        session.settle(wait)
        print("\nZ08  `analyzer` in mint.config names a program that does not exist")
        print(f"     {CLASS} with the `clName` typo:")
        show(session, class_uri, "       ")
        print("     src/shared/TypeMismatch.mint (the type error needs luau-lsp):")
        show(session, mismatch_uri, "       ")
        print("     messages from the server:")
        for message in session.messages or ["(none)"]:
            print("       " + message.replace("\n", " "))
        session.request("shutdown", {})
        session.notify("exit", {})
    finally:
        set_analyzer(directory, True)
    (directory / "src" / "shared" / "TypeMismatch.mint").unlink(missing_ok=True)
    subprocess.run([mint, "build", str(directory)], capture_output=True)
    return 0


MISSING_ANALYZER = "/nonexistent/luau-lsp"


def set_analyzer(directory: Path, present: bool) -> None:
    """Point `analyzer` at a program that does not exist, or back at the real one."""
    config = directory / "mint.config"
    saved = directory / "sitting" / "analyzer.txt"
    lines = config.read_text(encoding="utf-8").splitlines()
    for index, line in enumerate(lines):
        if line.split("=")[0].strip() != "analyzer":
            continue
        current = line.split("=", 1)[1].strip()
        if present and saved.is_file():
            lines[index] = f"analyzer = {saved.read_text(encoding='utf-8').strip()}"
            saved.unlink()
        elif not present and current != MISSING_ANALYZER:
            saved.write_text(current + "\n", encoding="utf-8")
            lines[index] = f"analyzer = {MISSING_ANALYZER}"
    config.write_text("\n".join(lines) + "\n", encoding="utf-8")


def mint_record(directory: Path) -> Path:
    """Where `mint off` writes down the program it renamed."""
    return directory / "sitting" / "mint-path.txt"


def hide_mint(directory: Path, hide: bool) -> int:
    """Z07: take `mint` off PATH, or put it back.

    The program is renamed to `<path>.off`. Its path is written to
    `sitting/mint-path.txt` before anything is renamed, so `mint on` does not
    depend on a shell variable. Every case that could lose the program is
    refused with a message that names the paths.
    """
    record = mint_record(directory)
    if not record.parent.is_dir():
        sys.exit(f"{directory} is not a sitting project; run `prepare` first")
    recorded = record.read_text(encoding="utf-8").strip() if record.is_file() else ""
    if hide:
        if recorded:
            hidden = Path(recorded + ".off")
            state = "is there" if hidden.is_file() else "IS NOT THERE"
            print(f"mint is already off: {recorded} was renamed to {hidden} ({state}). Nothing done.")
            print("put it back with: python3 scripts/zed-sitting.py mint on")
            return 0 if hidden.is_file() else 1
        found = shutil.which("mint")
        if not found:
            print("`mint` is not on PATH, and this script has not renamed one. Nothing done.", file=sys.stderr)
            return 1
        path = Path(found).absolute()
        hidden = Path(str(path) + ".off")
        if hidden.exists():
            print(f"{hidden} exists already; refusing to overwrite it. Remove it or put it back by hand, then run this again.", file=sys.stderr)
            return 1
        record.write_text(str(path) + "\n", encoding="utf-8")
        path.rename(hidden)
        print(f"renamed {path} to {hidden}")
        other = shutil.which("mint")
        if other:
            print(f"NOTE: another `mint` is still on PATH: {other}. Zed will start that one, and Z07 will not show the hint.")
        print("put it back with: python3 scripts/zed-sitting.py mint on")
        return 0
    if not recorded:
        print("No path is recorded, so there is nothing this script may rename.", file=sys.stderr)
        found = shutil.which("mint")
        if found:
            print(f"`mint` is on PATH: {found}. Nothing to do.", file=sys.stderr)
            return 0
        leftovers = [str(Path(folder) / "mint.off") for folder in os.environ.get("PATH", "").split(os.pathsep)
                     if folder and (Path(folder) / "mint.off").is_file()]
        for leftover in leftovers:
            print(f"found {leftover}; if that is your mint, put it back with: mv {leftover} {leftover[:-4]}", file=sys.stderr)
        if not leftovers:
            print("No `mint.off` in any PATH directory either. Install mint again: cargo install --path crates/mint-cli --locked", file=sys.stderr)
        return 1
    path = Path(recorded)
    hidden = Path(recorded + ".off")
    if path.exists():
        record.unlink()
        extra = f" {hidden} is still there; remove it if you do not need it." if hidden.exists() else ""
        print(f"{path} is there already. Nothing renamed.{extra}")
        return 0
    if not hidden.is_file():
        print(f"{hidden} is not there, and neither is {path}. Nothing done; the record is kept in {record}.", file=sys.stderr)
        print("Install mint again: cargo install --path crates/mint-cli --locked", file=sys.stderr)
        return 1
    hidden.rename(path)
    record.unlink()
    print(f"renamed {hidden} back to {path}")
    return 0


def trace_file() -> Path:
    """Where the trace goes: outside the project, so Zed does not watch it."""
    return Path(tempfile.gettempdir()) / "mint-lsp-trace.log"


def trace_settings() -> str:
    """Zed project settings that switch the server's trace on."""
    settings = {"lsp": {"mint-lsp": {"initialization_options": {"trace": trace_file().as_posix()}}}}
    return json.dumps(settings, indent=2) + "\n"


def set_trace(directory: Path, on: bool) -> int:
    """Switch `mint lsp`'s trace on or off for the sitting project.

    The switch is the key `trace` in the server's initialization options, set
    in the project's own Zed settings (DIR/.zed/settings.json), so no other
    project and no user setting is touched. A settings file this script did
    not write is left alone.
    """
    if not (directory / "mint.config").is_file():
        sys.exit(f"{directory} is not a Mint project; run `python3 scripts/zed-sitting.py prepare` first")
    settings = directory / ".zed" / "settings.json"
    ours = trace_settings()
    if settings.is_file() and settings.read_text(encoding="utf-8") != ours:
        sys.exit(f"{settings} exists and was not written by this script; it is left alone.\n"
                 "Add this to it by hand (or to Zed's own settings, `zed: open settings file`):\n" + ours)
    if not on:
        if settings.is_file():
            settings.unlink()
            if not any(settings.parent.iterdir()):
                settings.parent.rmdir()
            print(f"removed {settings}; the trace stops when the language server next starts")
        else:
            print("the trace was not on")
        print(f"the trace so far: {trace_file()}")
        return 0
    settings.parent.mkdir(exist_ok=True)
    settings.write_text(ours, encoding="utf-8")
    # Each capture starts with an empty file.
    trace_file().unlink(missing_ok=True)
    print(f"wrote {settings}")
    print(f"trace file: {trace_file()}")
    print("The server reads the setting when it starts: quit Zed before this command, or run")
    print("`editor: restart language server` in a Mint file now.")
    print("Check: after a .mint file is open in Zed, the trace file exists and its first line says")
    print("`trace started by initializationOptions.trace`. If the file is not there, Zed did not")
    print("apply the project's settings; put the same block into Zed's own settings")
    print("(`zed: open settings file`) and restart the language server:")
    print(ours, end="")
    return 0


def add_or_remove(directory: Path, name: str, add: bool) -> int:
    name = name if name.endswith(".mint") else name + ".mint"
    if name not in FILES:
        sys.exit(f"unknown sitting file {name}; choose from {', '.join(FILES)}")
    target = directory / "src" / "shared" / name
    if add:
        shutil.copy(directory / "sitting" / name, target)
    else:
        target.unlink(missing_ok=True)
    result = subprocess.run([mint_binary(), "build", str(directory)], capture_output=True, text=True)
    print(f"{'added' if add else 'removed'} src/shared/{name}; mint build exit {result.returncode}")
    if result.returncode != 0:
        print((result.stdout + result.stderr).strip())
    return 0


def main(argv: list[str]) -> int:
    if not argv or argv[0] not in ("prepare", "expect", "add", "remove", "analyzer", "mint", "trace"):
        print(__doc__)
        return 2
    command, rest = argv[0], argv[1:]
    takes_word = command in ("add", "remove", "analyzer", "mint", "trace")
    if takes_word and not rest:
        print(__doc__)
        return 2
    word = rest.pop(0) if takes_word else ""
    directory = Path(rest[0]).expanduser().resolve() if rest else DEFAULT_DIR
    if command == "prepare":
        prepare(directory)
        return 0
    if command == "expect":
        return expect(directory)
    if command == "mint":
        if word not in ("on", "off"):
            sys.exit("mint on|off")
        return hide_mint(directory, word == "off")
    if command == "trace":
        if word not in ("on", "off"):
            sys.exit("trace on|off")
        return set_trace(directory, word == "on")
    if command == "analyzer":
        if word not in ("on", "off"):
            sys.exit("analyzer on|off")
        set_analyzer(directory, word == "on")
        print(f"analyzer {'restored' if word == 'on' else 'set to ' + MISSING_ANALYZER} in {directory / 'mint.config'}")
        return 0
    return add_or_remove(directory, word, command == "add")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
