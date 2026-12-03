#!/usr/bin/env python3
"""The project for the Zed sitting (docs/ZED.md), and what the server says about it.

    python3 scripts/zed-sitting.py prepare [DIR]   create the project (default: ~/mint-zed-sitting)
    python3 scripts/zed-sitting.py expect [DIR]    run `mint lsp` without an editor and print what
                                                   it reports at each sitting step. It works on a
                                                   private copy of the project that is removed
                                                   afterwards: DIR is never changed, so it is safe
                                                   to interrupt and safe while Zed has DIR open.
                                                   Takes two to three minutes
    python3 scripts/zed-sitting.py status [DIR]    print the state of the project: the analyzer, the
                                                   files in src/shared, the trace, and what a
                                                   sitting step left switched off
    python3 scripts/zed-sitting.py add NAME [DIR]      copy sitting/NAME.mint into src/shared and build
    python3 scripts/zed-sitting.py remove NAME [DIR]   take it out again and build
                                                   (NAME `Round8`: the three files of Z12 to Z17)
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
                                                   file's path; `off` removes the key again
    python3 scripts/zed-sitting.py hints off|on [DIR]  Z17: `off` puts `"inlayHints": false` into the
                                                   same settings file, next to the trace; `on`
                                                   takes it out

`expect` talks to the same `mint lsp` that Zed starts, over the same protocol.
Its output is what Zed should show; whether Zed shows it is what the sitting
checks. Needs `luau-lsp` and `rojo` for the
type-checking items. The `mint` under test is MINT_BIN when set, else the
binary this tree builds (`cargo build --bin mint`); a `mint` found on PATH is
reported and refused, never used (D187).

Every command that changes DIR ends with the state of DIR (see `status`), so
that nothing a step switched off stays unnoticed.
"""
from __future__ import annotations

import json
import os
import queue
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import mint_bin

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
    # Z13 (Round 8): a class that another one can inherit from.
    "Mentor.mint": """--!strict
className Mentor

var rank: number = 1

func Advise(): string
    return "rest"
end
""",
    # Z13 (Round 8): a component that a class can `use`.
    "Stamina.mint": """--!strict
extends Component
className Stamina

var stamina: number = 10

func Rest()
    stamina = 10
end
""",
    # Z12 to Z17 (Round 8): completion, signature help and inlay hints. It
    # compiles and type checks; the steps type into it without saving.
    "Trainee.mint": """--!strict
className Trainee

var hp: number = 100
var where: Vector3 = Vector3.zero

func Hurt(amount: number)
    local left = hp - amount
    local far = where.Magnitude
    Heal(left)
    print(far)
end

func Heal(amount: number)
    hp += amount
end
""",
}
# The files of the Round 8 steps.
ROUND8 = ("Mentor.mint", "Stamina.mint", "Trainee.mint")
# The line of `Trainee.mint` the Round 8 steps type a new line under.
TRAINEE_ANCHOR = "    local far = where.Magnitude\n"
CLASS = "src/shared/Combatant.mint"
HOVER = ("Health -= record.amount", "record")   # hover on `record` in the body of ApplyDamage
DEFINITION = ("func ApplyDamage", "DamageRecord")   # go to definition on the type name


def mint_binary() -> str:
    """The binary under test: MINT_BIN, else the one this tree builds (D187).

    A `mint` found on PATH is reported and refused, never used silently.
    """
    found = mint_bin.find_mint()
    if not found:
        sys.exit(mint_bin.explain_missing())
    return found


def make_project(directory: Path, mint: str) -> str:
    """Copy `examples/combat` to `directory` (which must not exist), point it at the tools, build it,
    and put the sitting files into `sitting/`. Returns the analyzer."""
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
    return analyzer


def prepare(directory: Path) -> None:
    if mint_record(directory).is_file():
        # `prepare` replaces the directory, and with it the note of where the real `mint` is.
        sys.exit(f"`mint` is off ({mint_record(directory).read_text(encoding='utf-8').strip()} was renamed). "
                 "Run `python3 scripts/zed-sitting.py mint on` first.")
    mint = mint_binary()
    # `prepare` replaces the directory and with it the Zed settings `trace on` and `hints off` wrote.
    kept = read_options(directory) if directory.exists() else {}
    if directory.exists():
        # Replace an earlier sitting project, and nothing else.
        if not (directory / "sitting").is_dir() or not (directory / "mint.config").is_file():
            sys.exit(f"{directory} exists and is not a sitting project; choose another directory or remove it yourself")
        if kept is None:
            sys.exit(f"{zed_settings(directory)} was not written by this script; move it away first, `prepare` would delete it")
        shutil.rmtree(directory)
    analyzer = make_project(directory, mint)
    if kept:
        write_options(directory, kept)
    print(f"sitting project: {directory}")
    print(f"trace: {'on, as before (' + str(kept['trace']) + ')' if kept and 'trace' in kept else 'off'}")
    print(f"analyzer: {analyzer}{'' if shutil.which(analyzer) or Path(analyzer).is_file() else '  (NOT FOUND: Z05 to Z07 will show no type information)'}")
    print("open it with:  zed " + str(directory))
    print_state(directory)


class Stuck(Exception):
    """A wait that did not end. The text says what was waited for."""


# What `expect` is doing, for the message of a wait that does not end.
STEP = ["starting"]
# Every server this script started, so that none outlives it.
SESSIONS: list = []
# The longest a server may keep sending messages after one step, in seconds.
SETTLE_LIMIT = float(os.environ.get("MINT_SITTING_SETTLE_LIMIT", "90"))
REQUEST_LIMIT = float(os.environ.get("MINT_SITTING_REQUEST_LIMIT", "60"))


class Session:
    """A minimal LSP client over stdio."""

    def __init__(self, command: list[str]) -> None:
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.inbox: queue.Queue = queue.Queue()
        self.next_id = 0
        self.diagnostics: dict[str, list] = {}
        self.messages: list[str] = []
        # The last message sent, and the last ones received: for `Stuck`.
        self.sent = "(nothing yet)"
        self.received: list[str] = []
        SESSIONS.append(self)
        threading.Thread(target=self._read, daemon=True).start()

    def close(self) -> None:
        """End the server now, whatever it is doing."""
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()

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
        if "method" in message:
            self.sent = message["method"]
        body = json.dumps(message).encode()
        self.process.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.process.stdin.flush()

    def notify(self, method: str, params: dict) -> None:
        self.send({"jsonrpc": "2.0", "method": method, "params": params})

    def _file(self, message: dict) -> None:
        method = message.get("method")
        self.received = (self.received + [method or "a response"])[-6:]
        if method == "textDocument/publishDiagnostics":
            self.diagnostics[message["params"]["uri"]] = message["params"]["diagnostics"]
        elif method in ("window/showMessage", "window/logMessage"):
            self.messages.append(f"{method}: {message['params'].get('message', '')}")
        elif method and "id" in message:
            # A request from the server (configuration, registration): answer with nothing.
            self.send({"jsonrpc": "2.0", "id": message["id"], "result": None})

    def request(self, method: str, params: dict, timeout: float | None = None):
        timeout = REQUEST_LIMIT if timeout is None else timeout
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
                raise Stuck(f"`mint lsp` ended (exit {self.process.poll()}) before it answered `{method}`, at step: {STEP[0]}")
            if message.get("id") == wanted and "method" not in message:
                return message.get("result")
            self._file(message)
        raise Stuck(f"`mint lsp` gave no answer to the request `{method}` within {timeout:.0f} s, at step: {STEP[0]}. "
                    f"The last messages it sent: {', '.join(self.received) or '(none)'}")

    def settle(self, seconds: float, limit: float | None = None) -> None:
        """Read messages until none has arrived for `seconds`.

        A server that never falls silent would keep this waiting for ever
        (the owner's `expect` was interrupted in here), so the wait ends
        after `limit` seconds with a message that says what was waited for.
        """
        limit = SETTLE_LIMIT if limit is None else limit
        started = last = time.monotonic()
        count = 0
        while time.monotonic() - last < seconds:
            if time.monotonic() - started > limit:
                raise Stuck(f"waited for `mint lsp` to fall silent for {seconds:.0f} s after `{self.sent}`, at step: {STEP[0]}. "
                            f"It did not within {limit:.0f} s: {count} messages arrived, the last ones {', '.join(self.received)}")
            try:
                message = self.inbox.get(timeout=0.2)
            except queue.Empty:
                continue
            if message is None:
                return
            self._file(message)
            count += 1
            last = time.monotonic()


def close_sessions() -> None:
    while SESSIONS:
        SESSIONS.pop().close()


def progress(step: str) -> None:
    """Remember the step, and say it on stderr when stdout goes to a file: `expect` takes minutes."""
    STEP[0] = step
    if not sys.stdout.isatty():
        print(f"zed-sitting expect: {step}", file=sys.stderr, flush=True)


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


def round8(directory: Path, mint: str, wait: float) -> None:
    """Z12 to Z17: what the server answers at each step of the Round 8 sitting.

    The steps type into `Trainee.mint` without saving, as the sitting does.
    What is printed is what the server sends; Zed filters a completion list
    by the letters typed and sorts it its own way.
    """
    shared = directory / "src" / "shared"
    trainee = shared / "Trainee.mint"
    for name in ROUND8:
        shutil.copy(directory / "sitting" / name, shared / name)
    build = subprocess.run([mint, "build", str(directory)], capture_output=True, text=True)
    text = trainee.read_text(encoding="utf-8")
    uri = trainee.as_uri()
    version = [1]

    def start(options: dict) -> tuple[Session, dict]:
        session = Session([mint, "lsp"])
        result = session.request("initialize", {
            "processId": os.getpid(), "rootUri": directory.as_uri(),
            # What Zed announces, as far as these steps go.
            "capabilities": {
                "textDocument": {"completion": {"completionItem": {"snippetSupport": True}}},
                "workspace": {"inlayHint": {"refreshSupport": True}, "didChangeWatchedFiles": {"dynamicRegistration": True}},
            },
            "workspaceFolders": [{"uri": directory.as_uri(), "name": directory.name}],
            "initializationOptions": options,
        })
        session.notify("initialized", {})
        session.notify("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "mint", "version": 1, "text": text}})
        session.settle(wait)
        return session, result["capabilities"]

    def stop(session: Session) -> None:
        session.request("shutdown", {})
        session.notify("exit", {})

    def typed(session: Session, old: str, new: str, cursor: str) -> dict:
        """Replace `old` by `new` in the buffer; the position after `cursor` in the new text."""
        changed = text.replace(old, new, 1)
        if changed == text:
            raise ValueError(old)
        version[0] += 1
        session.notify("textDocument/didChange", {"textDocument": {"uri": uri, "version": version[0]}, "contentChanges": [{"text": changed}]})
        before = changed[:changed.index(cursor) + len(cursor)]
        return {"line": before.count("\n"), "character": len(before.split("\n")[-1])}

    last: list[dict] = []

    def labels(session: Session, position: dict) -> list[str]:
        result = session.request("textDocument/completion", {"textDocument": {"uri": uri}, "position": position})
        last[:] = result.get("items", []) if isinstance(result, dict) else (result or [])
        return sorted(item["label"] for item in last)

    def inserted(label: str) -> str:
        """What accepting the item `label` of the last list puts in place of the typed word."""
        for item in last:
            if item["label"] == label:
                return (item.get("textEdit") or {}).get("newText") or item.get("insertText") or label
        return "(not offered)"

    def listed(names: list[str], limit: int = 12) -> str:
        if not names:
            return "(nothing)"
        more = len(names) - limit
        return ", ".join(names[:limit]) + (f", and {more} more" if more > 0 else "")

    def has(names: list[str], wanted: tuple[str, ...]) -> str:
        return ", ".join(f"{name}: {'yes' if name in names else 'NO'}" for name in wanted)

    print(f"\nRound 8: src/shared/Trainee.mint, with Mentor.mint and Stamina.mint, after `mint build` (exit {build.returncode})")
    session, capabilities = start({})
    show(session, uri)

    # Z12: `@` on a new line above `className`.
    names = labels(session, typed(session, "className Trainee\n", "@\nclassName Trainee\n", "@"))
    print("\nZ12  completion after `@` on a new line 2")
    print(f"  {len(names)} items: {listed(names, 40)}")

    # Z13: a class name after `extends`.
    names = labels(session, typed(session, "className Trainee\n", "className Trainee\nextends \n", "extends "))
    print("\nZ13  completion after `extends ` on a new line 3")
    print(f"  {len(names)} items: {listed(names, 40)}")
    names = labels(session, typed(session, "className Trainee\n", "className Trainee\nuse \n", "use "))
    print("     completion after `use ` on a new line 3")
    print(f"  {len(names)} items: {listed(names, 40)}")

    # Z14: members in a function body.
    names = labels(session, typed(session, TRAINEE_ANCHOR, TRAINEE_ANCHOR + "    where.\n", "    where."))
    print("\nZ14  completion after `where.` on a new line 10, in `Hurt`")
    print(f"  {len(names)} items: {listed(names, 40)}")
    names = labels(session, typed(session, TRAINEE_ANCHOR, TRAINEE_ANCHOR + "    He\n", "    He"))
    print("     completion after `He` on that line")
    print(f"  {len(names)} items; {has(names, ('Heal', 'Hurt', 'hp', 'where', 'left', 'far', 'amount'))}")
    print(f"  accepting `Heal` writes: {inserted('Heal')}")

    # Z15: a line that is not finished.
    names = labels(session, typed(session, TRAINEE_ANCHOR, TRAINEE_ANCHOR + "    local reach = where.Mag\n", "where.Mag"))
    print("\nZ15  completion after `local reach = where.Mag` (a half-typed member)")
    print(f"  {len(names)} items; {has(names, ('Magnitude',))}")
    names = labels(session, typed(session, TRAINEE_ANCHOR, TRAINEE_ANCHOR + "    if where.\n", "    if where."))
    print("     completion after `if where.` (an `if` without `then` and `end`)")
    print(f"  {len(names)} items; {has(names, ('Magnitude',))}")
    # The same request while another file of the project does not compile.
    shutil.copy(directory / "sitting" / "BrokenOne.mint", shared / "BrokenOne.mint")
    session.notify("workspace/didChangeWatchedFiles", {"changes": [{"uri": (shared / "BrokenOne.mint").as_uri(), "type": 1}]})
    session.settle(wait)
    names = labels(session, typed(session, TRAINEE_ANCHOR, TRAINEE_ANCHOR + "    where.\n", "    where."))
    print("     completion after `where.` while BrokenOne.mint is in the project")
    print(f"  {len(names)} items: {listed(names)}")
    (shared / "BrokenOne.mint").unlink()
    session.notify("workspace/didChangeWatchedFiles", {"changes": [{"uri": (shared / "BrokenOne.mint").as_uri(), "type": 3}]})
    session.settle(wait)
    names = labels(session, typed(session, TRAINEE_ANCHOR, TRAINEE_ANCHOR + "    where.\n", "    where."))
    print("     the same after BrokenOne.mint is removed")
    print(f"  {len(names)} items; {has(names, ('Magnitude',))}")

    # Z16: signature help. Zed closes the bracket as it is typed.
    print("\nZ16  signature help on a new line 10")
    for line in ("Heal()", "Heal("):
        position = typed(session, TRAINEE_ANCHOR, TRAINEE_ANCHOR + f"    {line}\n", "    Heal(")
        help_ = session.request("textDocument/signatureHelp", {"textDocument": {"uri": uri}, "position": position})
        print(f"     the line is `{line}`, the cursor after the `(`:")
        if help_ and help_.get("signatures"):
            signature = help_["signatures"][help_.get("activeSignature") or 0]
            active = help_.get("activeParameter", signature.get("activeParameter"))
            parameters = signature.get("parameters") or []
            label = parameters[active]["label"] if active is not None and active < len(parameters) else None
            if isinstance(label, list):
                label = signature["label"][label[0]:label[1]]
            print(f"  {signature['label']}")
            print(f"  parameter at the cursor: {label}")
        else:
            print("  (nothing)")

    # Z17: inlay hints for the file as it is on disk.
    version[0] += 1
    session.notify("textDocument/didChange", {"textDocument": {"uri": uri, "version": version[0]}, "contentChanges": [{"text": text}]})
    session.settle(wait)
    whole = {"start": {"line": 0, "character": 0}, "end": {"line": text.count("\n") + 1, "character": 0}}
    hints = session.request("textDocument/inlayHint", {"textDocument": {"uri": uri}, "range": whole}) or []
    print(f"\nZ17  inlay hints (the server announces them: {'yes' if capabilities.get('inlayHintProvider') else 'NO'})")
    lines = text.split("\n")
    for hint in sorted(hints, key=lambda hint: (hint["position"]["line"], hint["position"]["character"])):
        line, column = hint["position"]["line"], hint["position"]["character"]
        content = lines[line]
        label = hint["label"] if isinstance(hint["label"], str) else "".join(part["value"] for part in hint["label"])
        padded = label + " " if hint.get("paddingRight") else label
        print(f"  line {line + 1}: {(content[:column] + '[' + padded + ']' + content[column:]).strip()}")
    if not hints:
        print("  (none)")
    # A line is typed; Zed asks again after the edit.
    more = text.replace("    print(far)\n", "    local twice = far * 2\n    print(far)\n", 1)
    version[0] += 1
    session.notify("textDocument/didChange", {"textDocument": {"uri": uri, "version": version[0]}, "contentChanges": [{"text": more}]})
    session.settle(wait)
    after = session.request("textDocument/inlayHint", {"textDocument": {"uri": uri}, "range": whole}) or []
    print("     after a line `local twice = far * 2` is typed above `print(far)`:")
    for hint in sorted(after, key=lambda hint: (hint["position"]["line"], hint["position"]["character"])):
        line, column = hint["position"]["line"], hint["position"]["character"]
        content = more.split("\n")[line]
        label = hint["label"] if isinstance(hint["label"], str) else "".join(part["value"] for part in hint["label"])
        print(f"  line {line + 1}: {(content[:column] + '[' + label + (' ' if hint.get('paddingRight') else '') + ']' + content[column:]).strip()}")
    stop(session)
    session, capabilities = start({"inlayHints": False})
    answer = session.request("textDocument/inlayHint", {"textDocument": {"uri": uri}, "range": whole})
    print(f"     with `\"inlayHints\": false` in the server's options: announced: {'yes' if capabilities.get('inlayHintProvider') else 'no'}; answer: {json.dumps(answer)}")
    stop(session)

    for name in ROUND8:
        (shared / name).unlink()
    subprocess.run([mint, "build", str(directory)], capture_output=True)


def expect(sitting: Path) -> int:
    """Do what the sitting does, in its order, and print what the server reports at each step.

    The steps add broken files and switch the analyzer off. They do that in
    a private copy of the project, made here the way `prepare` makes the
    sitting project and removed at the end, so the project that Zed has open
    is never changed: not when this is interrupted, and not when it is
    killed (then the copy stays in the temporary folder, where Zed does not
    look).
    """
    mint = mint_binary()
    scratch = Path(tempfile.mkdtemp(prefix="mint-zed-expect-")).resolve()

    def ended(number, _frame):
        raise SystemExit(128 + number)
    for name in ("SIGTERM", "SIGHUP"):
        if hasattr(signal, name):
            signal.signal(getattr(signal, name), ended)
    started = time.monotonic()
    code = 0
    try:
        progress(f"making a private copy of the project in {scratch} (the sitting project {sitting} is not touched); the run takes two to three minutes")
        directory = scratch / "mint-zed-sitting"
        make_project(directory, mint)
        print(f"expect: run on a private copy of the sitting project; {sitting} is not touched")
        run_expect(directory, mint)
        progress(f"done in {time.monotonic() - started:.0f} s")
    except Stuck as stuck:
        code = 3
        for stream in (sys.stdout, sys.stderr):
            print(f"\nzed-sitting.py expect GAVE UP after {time.monotonic() - started:.0f} s: {stuck}", file=stream)
            print("The output above is incomplete. Nothing was changed in the sitting project.", file=stream)
    except KeyboardInterrupt:
        code = 130
        print(f"\nzed-sitting.py expect was interrupted after {time.monotonic() - started:.0f} s, at step: {STEP[0]}. "
              "The output is incomplete. Nothing was changed in the sitting project.", file=sys.stderr)
    finally:
        close_sessions()
        shutil.rmtree(scratch, ignore_errors=True)
    if (sitting / "mint.config").is_file() and (sitting / "sitting").is_dir():
        print()
        print_state(sitting)
        if not sys.stdout.isatty():
            print_state(sitting, sys.stderr)
    return code


def run_expect(directory: Path, mint: str) -> None:
    """The steps of `expect`, on `directory`, which is the private copy."""
    wait = 5.0
    progress("Z01 to Z03, the class and a typo")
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
    progress("Z04 to Z06, a type error, hover, definition")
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
    progress("Z09, two broken files")
    z09(directory, mint, wait)
    progress("Z10, an edit that is not saved")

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
    progress("Z08, the analyzer is missing")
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

    # Round 8, in servers of its own.
    progress("Z12 to Z17, completion, signature help, inlay hints")
    round8(directory, mint, wait)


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


def analyzer_of(directory: Path) -> str:
    for line in (directory / "mint.config").read_text(encoding="utf-8").splitlines():
        if line.split("=")[0].strip() == "analyzer":
            return line.split("=", 1)[1].strip()
    return "(not set)"


def print_state(directory: Path, stream=None) -> None:
    """The state of the sitting project, and what a step left behind in it."""
    stream = stream or sys.stdout
    shared = directory / "src" / "shared"
    present = sorted(path.name for path in shared.glob("*.mint")) if shared.is_dir() else []
    added = [name for name in present if name in FILES]
    analyzer = analyzer_of(directory)
    options = read_options(directory)
    print(f"state of {directory}:", file=stream)
    print(f"  analyzer: {analyzer}", file=stream)
    print(f"  src/shared: {', '.join(present) or '(empty)'}", file=stream)
    print(f"  sitting files in src/shared: {', '.join(added) or 'none'}", file=stream)
    if options is None:
        print(f"  Zed settings: {zed_settings(directory)} was not written by this script", file=stream)
    else:
        print(f"  trace: {'on, ' + str(options['trace']) if 'trace' in options else 'off'}", file=stream)
        print(f"  inlayHints option: {'false (Z17)' if options.get('inlayHints') is False else 'not set'}", file=stream)
    notes = []
    if analyzer == MISSING_ANALYZER:
        notes.append("the analyzer is switched off (a step of Z08): there is no type checking. Put it back: python3 scripts/zed-sitting.py analyzer on")
    elif not (shutil.which(analyzer) or Path(analyzer).is_file()):
        notes.append(f"the analyzer {analyzer} does not exist: there is no type checking")
    for name in added:
        if name.startswith("Broken"):
            notes.append(f"{name} is in src/shared (a step of Z09 or Z15): the project does not compile with it. "
                         f"Take it out: python3 scripts/zed-sitting.py remove {name[:-5]}")
    if mint_record(directory).is_file():
        notes.append("`mint` is off (a step of Z07). Put it back: python3 scripts/zed-sitting.py mint on")
    for note in notes:
        print(f"  NOTE: {note}", file=stream)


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


SERVER = "mint-lsp"
# The option keys this script may write into the project's Zed settings.
OPTION_KEYS = ("trace", "inlayHints")


def zed_settings(directory: Path) -> Path:
    return directory / ".zed" / "settings.json"


def settings_text(options: dict) -> str:
    """Zed project settings that give `options` to the server as initialization options."""
    return json.dumps({"lsp": {SERVER: {"initialization_options": options}}}, indent=2) + "\n"


def trace_settings() -> str:
    """Zed project settings that switch the server's trace on."""
    return settings_text({"trace": trace_file().as_posix()})


def read_options(directory: Path) -> dict | None:
    """The options this script wrote to DIR/.zed/settings.json: `{}` without the file, `None` when the file is not this script's."""
    settings = zed_settings(directory)
    if not settings.is_file():
        return {}
    try:
        content = json.loads(settings.read_text(encoding="utf-8"))
        options = content["lsp"][SERVER]["initialization_options"]
    except (ValueError, KeyError, TypeError):
        return None
    ours = isinstance(options, dict) and options and all(key in OPTION_KEYS for key in options)
    return options if ours and content == {"lsp": {SERVER: {"initialization_options": options}}} else None


def write_options(directory: Path, options: dict) -> None:
    """Write the settings file, or remove it (and its folder, when empty) when no option is left."""
    settings = zed_settings(directory)
    if options:
        settings.parent.mkdir(exist_ok=True)
        settings.write_text(settings_text(options), encoding="utf-8")
    elif settings.is_file():
        settings.unlink()
        if not any(settings.parent.iterdir()):
            settings.parent.rmdir()


def options_or_exit(directory: Path, wanted: dict) -> dict:
    if not (directory / "mint.config").is_file():
        sys.exit(f"{directory} is not a Mint project; run `python3 scripts/zed-sitting.py prepare` first")
    options = read_options(directory)
    if options is None:
        sys.exit(f"{zed_settings(directory)} exists and was not written by this script; it is left alone.\n"
                 "Add this to it by hand (or to Zed's own settings, `zed: open settings file`; Zed merges the two key by key):\n"
                 + settings_text(wanted))
    return options


def set_hints(directory: Path, on: bool) -> int:
    """Z17: give the server `"inlayHints": false`, or take the key out again.

    The key goes into the project's Zed settings, next to `trace` when that
    is on. Zed starts a new server when the options of a running one change.
    """
    options = options_or_exit(directory, {"inlayHints": False})
    settings = zed_settings(directory)
    if on:
        if options.pop("inlayHints", None) is None:
            print("the inlayHints option was not set")
        else:
            write_options(directory, options)
            print(f"took `inlayHints` out of {settings}" if options else f"removed {settings}")
    else:
        options["inlayHints"] = False
        write_options(directory, options)
        print(f"wrote {settings}")
    print("Zed starts the language server again when this file changes. The server's first line in")
    print("`dev: open language server logs` (mint-lsp, `Server Logs`) shows the options it got:")
    print(f"  initializationOptions: {json.dumps(options, separators=(',', ':')) if options else 'none'}")
    print("If no new line with these options appears within a few seconds, run `editor: restart language server`")
    print("in a Mint file.")
    print_state(directory)
    return 0


def set_trace(directory: Path, on: bool) -> int:
    """Switch `mint lsp`'s trace on or off for the sitting project.

    The switch is the key `trace` in the server's initialization options, set
    in the project's own Zed settings (DIR/.zed/settings.json), so no other
    project and no user setting is touched. Another key this script wrote
    there (`inlayHints`) stays. A settings file this script did not write is
    left alone.
    """
    options = options_or_exit(directory, {"trace": trace_file().as_posix()})
    settings = zed_settings(directory)
    if not on:
        if options.pop("trace", None) is not None:
            write_options(directory, options)
            what = f"removed the trace from {settings}" if options else f"removed {settings}"
            print(f"{what}; the trace stops when the language server next starts")
        else:
            print("the trace was not on")
        print(f"the trace so far: {trace_file()}")
        print_state(directory)
        return 0
    options["trace"] = trace_file().as_posix()
    ours = settings_text(options)
    write_options(directory, options)
    # Each capture starts with an empty file.
    trace_file().unlink(missing_ok=True)
    print(f"wrote {settings}")
    print(f"trace file: {trace_file()}")
    print("The server reads the setting when it starts: quit Zed before this command, or run")
    print("`editor: restart language server` in a Mint file now.")
    print("Check 1: after a .mint file is open in Zed, the trace file exists and its first line says")
    print("`trace started by initializationOptions.trace`.")
    print("Check 2, if the file is not there: in Zed run `dev: open language server logs`, choose")
    print("mint-lsp and `Server Logs`. The server's first line there says which options it was")
    print("given and where its trace goes:")
    print(f"  mint lsp ... started, pid ... initializationOptions: {json.dumps(options, separators=(',', ':'))}. Trace: written to ...")
    print("- no such line at all: the `mint` Zed runs is older than Round 8; install it again.")
    print("- `initializationOptions: none`: Zed did not pass the project's settings. Put this block")
    print("  into Zed's own settings (`zed: open settings file`) and restart the language server:")
    print("    " + ours.replace("\n", "\n    ").rstrip())
    print("- `Trace: not started: cannot open ...`: the line says why.")
    print("A way that needs no Zed setting: quit Zed and start it from a terminal with the variable set,")
    print(f"  env MINT_LSP_TRACE={trace_file().as_posix()} zeditor {directory}")
    print("(`zed` instead of `zeditor` where the program has that name).")
    print_state(directory)
    return 0


def add_or_remove(directory: Path, name: str, add: bool) -> int:
    if name.lower() == "round8":
        names = ROUND8
    else:
        name = name if name.endswith(".mint") else name + ".mint"
        if name not in FILES:
            sys.exit(f"unknown sitting file {name}; choose from {', '.join(FILES)}, or Round8 for {', '.join(ROUND8)}")
        names = (name,)
    for name in names:
        target = directory / "src" / "shared" / name
        if add:
            shutil.copy(directory / "sitting" / name, target)
        else:
            target.unlink(missing_ok=True)
    result = subprocess.run([mint_binary(), "build", str(directory)], capture_output=True, text=True)
    print(f"{'added' if add else 'removed'} {', '.join('src/shared/' + name for name in names)}; mint build exit {result.returncode}")
    if result.returncode != 0:
        print((result.stdout + result.stderr).strip())
    print_state(directory)
    return 0


def main(argv: list[str]) -> int:
    if not argv or argv[0] not in ("prepare", "expect", "status", "add", "remove", "analyzer", "mint", "trace", "hints"):
        print(__doc__)
        return 2
    command, rest = argv[0], argv[1:]
    takes_word = command in ("add", "remove", "analyzer", "mint", "trace", "hints")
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
    if command == "status":
        if not (directory / "mint.config").is_file():
            sys.exit(f"{directory} is not a sitting project; run `prepare` first")
        print_state(directory)
        return 0
    if command == "hints":
        if word not in ("on", "off"):
            sys.exit("hints on|off")
        return set_hints(directory, word == "on")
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
        if not (directory / "sitting").is_dir():
            sys.exit(f"{directory} is not a sitting project; run `prepare` first")
        set_analyzer(directory, word == "on")
        print(f"analyzer {'restored' if word == 'on' else 'set to ' + MISSING_ANALYZER} in {directory / 'mint.config'}")
        print_state(directory)
        return 0
    return add_or_remove(directory, word, command == "add")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
