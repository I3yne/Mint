#!/usr/bin/env python3
"""Ask a real luau-lsp what it answers. A measuring tool, not part of any gate.

Round 8 used it for the spike (docs/PROGRESS.md, "R8 M0 spike note"): the raw
`initialize` answer, and what completion, signature help and inlay hints
return for a generated module whose text is changed in memory.

    python3 scripts/luau-lsp-ask.py PROJECT capabilities
    python3 scripts/luau-lsp-ask.py PROJECT ask SCRIPT.json

PROJECT is a Mint project that has been built (`mint build`), with `analyzer`
and `definitions` in its mint.config. SCRIPT.json is a list of steps:

    {"file": "out/server/Enemy.luau",
     "replace": {"line": 20, "text": "    local x = self.position."},   (optional, 1-based)
     "insert":  {"line": 20, "text": "..."},                             (optional: a new line before)
     "ask": "completion" | "signatureHelp" | "inlayHint" | "hover",
     "at": [20, 29],                                                      (1-based line, column)
     "range": [9, 14],                                                    (optional, inlayHint only: first and last line, 1-based)
     "settings": {...},                                                   (optional: merged into luau-lsp's settings)
     "show": 12}                                                          (how many items to print)

Each step starts from the file on disk. Nothing is written to the project
except `.mint/lsp/sourcemap.json`, which `mint lsp` writes too.
"""
import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path


def config(root):
    values = {}
    for line in (root / "mint.config").read_text().splitlines():
        if "=" in line and not line.lstrip().startswith("#"):
            key, value = line.split("=", 1)
            values[key.strip()] = value.strip()
    return values


class Server:
    def __init__(self, root, settings):
        self.root = root
        values = config(root)
        program = (root / values.get("analyzer", "luau-lsp")).resolve() if "analyzer" in values else "luau-lsp"
        arguments = ["lsp"]
        if "definitions" in values:
            arguments.append(f"--definitions=@roblox={(root / values['definitions']).resolve()}")
        for flag in filter(None, (part.strip() for part in values.get("analyzerFlags", "").split(","))):
            arguments.append(f"--flag:{flag}")
        self.sourcemap = root / values.get("cache", ".mint") / "lsp" / "sourcemap.json"
        self.sourcemap.parent.mkdir(parents=True, exist_ok=True)
        project = values.get("project", "default.project.json")
        subprocess.run(["rojo", "sourcemap", project, "--output", str(self.sourcemap)], cwd=root, check=True,
                       stdout=subprocess.DEVNULL)
        self.settings = {
            "platform": {"type": "roblox"},
            "sourcemap": {"enabled": True, "autogenerate": False,
                          "sourcemapFile": str(self.sourcemap.relative_to(root)), "rojoProjectFile": project},
            "diagnostics": {"workspace": False, "includeDependents": True},
        }
        merge(self.settings, settings)
        self.process = subprocess.Popen([str(program), *arguments], cwd=root, stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.next = 0
        self.answers = {}
        self.notes = []
        self.lock = threading.Condition()
        threading.Thread(target=self.read, daemon=True).start()

    def send(self, message):
        body = json.dumps(message).encode()
        self.process.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.process.stdin.flush()

    def read(self):
        stream = self.process.stdout
        while True:
            length = None
            while True:
                line = stream.readline()
                if not line:
                    with self.lock:
                        self.answers[None] = "exited"
                        self.lock.notify_all()
                    return
                line = line.strip()
                if not line:
                    break
                if line.lower().startswith(b"content-length:"):
                    length = int(line.split(b":")[1])
            message = json.loads(stream.read(length))
            if "method" in message and "id" in message:
                result = None
                if message["method"] == "workspace/configuration":
                    result = [self.settings for _ in message["params"]["items"]]
                self.send({"jsonrpc": "2.0", "id": message["id"], "result": result})
            elif "method" in message:
                with self.lock:
                    self.notes.append(message)
                    self.lock.notify_all()
            else:
                with self.lock:
                    self.answers[message["id"]] = message
                    self.lock.notify_all()

    def request(self, method, params, patience=30.0):
        self.next += 1
        wanted = self.next
        started = time.monotonic()
        self.send({"jsonrpc": "2.0", "id": wanted, "method": method, "params": params})
        with self.lock:
            while wanted not in self.answers:
                if None in self.answers or not self.lock.wait(timeout=patience):
                    raise SystemExit(f"FAIL: luau-lsp did not answer {method}")
        return self.answers[wanted], time.monotonic() - started

    def notify(self, method, params):
        self.send({"jsonrpc": "2.0", "method": method, "params": params})

    def start(self):
        uri = self.root.resolve().as_uri()
        answer, _ = self.request("initialize", {
            "processId": os.getpid(),
            "rootUri": uri,
            "workspaceFolders": [{"uri": uri, "name": "mint"}],
            "capabilities": {
                "general": {"positionEncodings": ["utf-8", "utf-16", "utf-32"]},
                "workspace": {"configuration": True, "didChangeWatchedFiles": {"dynamicRegistration": True},
                              "inlayHint": {"refreshSupport": False}},
                "textDocument": {
                    "publishDiagnostics": {"versionSupport": True},
                    "hover": {"contentFormat": ["markdown", "plaintext"]},
                    "definition": {"linkSupport": False},
                    "completion": {"completionItem": {"snippetSupport": True, "labelDetailsSupport": True,
                                                      "documentationFormat": ["markdown", "plaintext"]}},
                    "signatureHelp": {"signatureInformation": {"documentationFormat": ["markdown", "plaintext"],
                                                               "parameterInformation": {"labelOffsetSupport": True},
                                                               "activeParameterSupport": True}},
                    "inlayHint": {},
                },
            },
        })
        self.notify("initialized", {})
        self.notify("workspace/didChangeWatchedFiles", {"changes": [{"uri": self.sourcemap.resolve().as_uri(), "type": 2}]})
        return answer

    def stop(self):
        try:
            self.request("shutdown", None, patience=5.0)
            self.notify("exit", None)
        except SystemExit:
            pass
        self.process.kill()

    def rss_kb(self):
        try:
            for line in Path(f"/proc/{self.process.pid}/status").read_text().splitlines():
                if line.startswith("VmRSS:"):
                    return int(line.split()[1])
        except OSError:
            pass
        return None


def merge(into, other):
    for key, value in (other or {}).items():
        if isinstance(value, dict) and isinstance(into.get(key), dict):
            merge(into[key], value)
        else:
            into[key] = value


def brief(item):
    keep = {}
    for key in ("label", "kind", "detail", "insertText", "insertTextFormat", "textEdit", "additionalTextEdits",
                "command", "sortText", "data", "position", "paddingLeft", "paddingRight", "textEdits"):
        if key in item and item[key] not in (None, [], ""):
            keep[key] = item[key]
    return keep


def main():
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    root = Path(sys.argv[1]).resolve()
    if sys.argv[2] == "capabilities":
        server = Server(root, {})
        print(json.dumps(server.start()["result"], indent=2, sort_keys=True))
        server.stop()
        return
    steps = json.loads(Path(sys.argv[3]).read_text())
    settings = {}
    for step in steps:
        merge(settings, step.get("settings"))
    server = Server(root, settings)
    server.start()
    version = {}
    for number, step in enumerate(steps, 1):
        path = root / step["file"]
        lines = path.read_text().split("\n")
        if "replace" in step:
            lines[step["replace"]["line"] - 1] = step["replace"]["text"]
        if "insert" in step:
            lines.insert(step["insert"]["line"] - 1, step["insert"]["text"])
        text = "\n".join(lines)
        uri = path.as_uri()
        if uri in version:
            version[uri] += 1
            server.notify("textDocument/didChange", {"textDocument": {"uri": uri, "version": version[uri]},
                                                     "contentChanges": [{"text": text}]})
        else:
            version[uri] = 1
            server.notify("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "luau", "version": 1,
                                                                    "text": text}})
        line, column = step["at"]
        position = {"line": line - 1, "character": column - 1}
        ask = step["ask"]
        if ask == "inlayHint":
            first, last = step.get("range", [1, len(lines)])
            params = {"textDocument": {"uri": uri}, "range": {"start": {"line": first - 1, "character": 0},
                                                              "end": {"line": last, "character": 0}}}
        else:
            params = {"textDocument": {"uri": uri}, "position": position}
        answer, took = server.request(f"textDocument/{ask}", params)
        result = answer.get("result")
        print(f"== step {number}: {step.get('name', ask)}")
        print(f"   text at line {line}: {lines[line - 1]!r}, column {column}; answered in {took * 1000:.0f} ms")
        if "error" in answer:
            print(f"   error: {answer['error']}")
            continue
        if ask == "completion":
            items = result if isinstance(result, list) else (result or {}).get("items", [])
            incomplete = None if isinstance(result, list) else (result or {}).get("isIncomplete")
            print(f"   {len(items)} item(s); isIncomplete: {incomplete}; with textEdit: "
                  f"{sum('textEdit' in item for item in items)}; with additionalTextEdits: "
                  f"{sum(bool(item.get('additionalTextEdits')) for item in items)}; with command: "
                  f"{sum('command' in item for item in items)}")
            wanted = step.get("labels")
            shown = [item for item in items if not wanted or item["label"] in wanted][: step.get("show", 10)]
            for item in shown:
                print("   " + json.dumps(brief(item), sort_keys=True))
            dunder = sorted(item["label"] for item in items if item["label"].startswith("__"))
            print(f"   labels that start with `__`: {dunder[:12]}{' ...' if len(dunder) > 12 else ''}")
        elif ask == "inlayHint":
            hints = result or []
            print(f"   {len(hints)} hint(s)")
            for hint in hints[: step.get("show", 10)]:
                print("   " + json.dumps(brief(hint), sort_keys=True))
        else:
            print("   " + json.dumps(result, sort_keys=True)[:1500])
    print(f"== luau-lsp memory (VmRSS): {server.rss_kb()} kB")
    server.stop()


if __name__ == "__main__":
    main()
