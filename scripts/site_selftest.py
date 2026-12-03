#!/usr/bin/env python3
"""Proof that the site's checks can fail: one deliberate mutation per check.

    python3 scripts/site_selftest.py            # every case
    python3 scripts/site_selftest.py -k lints   # cases whose name contains "lints"
    python3 scripts/site_selftest.py --list

The script copies what the checks read into a temporary directory (the checks
find the repository from their own location, so the copies of the scripts
work on the copy of the tree), runs each check once unchanged (it must
pass), then applies one mutation at a time and requires the check to exit
with 1 and to name the problem. Nothing in the working tree is touched.

A check that still passes after its mutation is a broken check: this script
then fails, and so does the gate.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from site_lib import ROOT, find_mint  # noqa: E402

COPY = [
    "scripts/mint_bin.py",  # site_lib imports it; the copy needs it too (D187)
    "scripts/site_lib.py", "scripts/site_gen.py", "scripts/site_snippets.py", "scripts/site_i18n.py",
    "scripts/site_check.py", "scripts/site_firstrun.py", "scripts/site_keywords_check.py",
    "data", "runtime", "plugins", "examples", "README.md",
    "crates/mint-cli/src/main.rs", "crates/mint-cli/src/lsp/server.rs", "crates/mint-cli/src/tools.rs", "crates/mint-cli/src/setup.rs",
    "crates/mint-core/src/config.rs", "crates/mint-core/src/plugins/mod.rs", "crates/mint-cli/tests/golden/setup-json.json",
    "site/nav.json", "site/glossary.json", "site/data", "site/pages", "site/.vitepress/source-hash.mjs",
    "site/.vitepress/dist",
]
SKIP = shutil.ignore_patterns("out", ".mint", "node_modules", "cache", "__pycache__")


def edit(path: Path, old: str, new: str, count: int = 1) -> None:
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise AssertionError(f"self-test is out of date: {path.name} has no {old!r}")
    path.write_text(text.replace(old, new, count), encoding="utf-8")


def edit_json(path: Path, change) -> None:
    data = json.loads(path.read_text(encoding="utf-8"))
    change(data)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def append(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as handle:
        handle.write(text)


# --- mutations: (name, check, what must appear in the output, function(root)) ---
GEN = "gen"
I18N = "i18n"
SOURCES = "sources"
BUILT = "built"
SNIPPETS = "snippets"
FIRSTRUN = "firstrun"
KEYWORDS = "keywords"


def first_html(root: Path, relative: str) -> Path:
    return root / "site/.vitepress/dist" / relative


def cases() -> list[tuple[str, str, str, object]]:
    def errors_title(root):
        edit_json(root / "data/errors.json", lambda data: data[0].__setitem__("title", data[0]["title"] + " (changed)"))

    def lints_default(root):
        edit_json(root / "data/lints.json", lambda data: data["lints"][0].__setitem__("default", "deny" if data["lints"][0]["default"] != "deny" else "warn"))

    def keywords_new(root):
        edit_json(root / "data/keywords.json", lambda data: data["headers"].append("brandnew"))

    def keywords_extra(root):
        page = root / "site/pages/reference/keywords.md"
        page.write_text(page.read_text(encoding="utf-8") + "\n### `fleeb` {#fleeb}\n\nNot a keyword.\n", encoding="utf-8")

    def cli_exit(root):
        edit(root / "crates/mint-cli/src/main.rs", "const INTERNAL_ERROR: u8 = 3;", "const INTERNAL_ERROR: u8 = 4;")

    def tools_route(root):
        edit(root / "crates/mint-cli/src/tools.rs", "Rokit (the Rojo docs list this route first)", "Rokit (the Rojo docs list this route last)")

    def cli_ghost(root):
        edit_json(root / "site/data/reference.json", lambda data: data["cli"]["commands"].__setitem__("deploy", "Deploys."))

    def cli_flag(root):
        edit_json(root / "site/data/reference.json", lambda data: data["cli"]["flags"]["build"].pop("--watch"))

    def config_key(root):
        append(root / "data/default.config", "brandNewKey = 1\n")

    def config_text(root):
        edit_json(root / "site/data/reference.json", lambda data: data["config"].pop("remoteRate"))

    def plugin_key(root):
        edit(root / "crates/mint-core/src/plugins/mod.rs", '| "templates"', '| "templates"\n                | "brandnew"')

    def lsp_key(root):
        edit(root / "crates/mint-cli/src/lsp/server.rs", 'value.get("buildOnSave")', 'value.get("buildOnSaving")')

    def lsp_default(root):
        edit(root / "crates/mint-cli/src/lsp/server.rs", "Duration::from_millis(150)", "Duration::from_millis(175)")

    def schema_text(root):
        edit_json(root / "site/data/reference.json", lambda data: data["schema"]["keys"].pop("usesMaid"))

    def runtime_new(root):
        append(root / "runtime/Timer.luau", "\nfunction Timer.brandNew(seconds: number)\nend\n")

    def runtime_gone(root):
        edit(root / "runtime/Spring.luau", "function Spring.critical<T>(", "local function critical<T>(")

    def runtime_signature(root):
        edit(root / "runtime/Timer.luau", "function Timer.after(seconds: number,", "function Timer.after(delay: number,")

    def runtime_allowlist_reason(root):
        edit_json(root / "site/data/runtime-api.json", lambda data: data.pop("internalReason"))

    def runtime_reach(root):
        edit_json(root / "site/data/runtime-api.json", lambda data: data["modules"]["TableUtil"].__setitem__("byName", True))

    def runtime_module(root):
        (root / "runtime/Brand.luau").write_text("local Brand = {}\nfunction Brand.new()\nend\nreturn Brand\n", encoding="utf-8")

    def runtime_example_gone(root):
        edit_json(root / "site/data/runtime-api.json", lambda data: data["modules"]["Timer"]["symbols"]["after"].pop("example"))

    def runtime_params_gone(root):
        edit_json(root / "site/data/runtime-api.json", lambda data: data["modules"]["Timer"]["symbols"]["after"].pop("parameters"))

    def runtime_returns_gone(root):
        edit_json(root / "site/data/runtime-api.json", lambda data: data["modules"]["Timer"]["symbols"]["after"].pop("returns"))

    def runtime_example_mode(root):
        edit_json(root / "site/data/runtime-api.json", lambda data: data["modules"]["Timer"]["symbols"]["after"].__setitem__("exampleMeta", "call it by hand"))

    def runtime_example_broken(root):
        append(root / "site/pages/reference/runtime/timer.md", "\n```mint check id=api-mutation name=KwMutation\nclassName KwMutation\nfunc Run(\n```\n")

    def runtime_example_lune_broken(root):
        append(root / "site/pages/reference/runtime/tableutil.md", "\n```luau run\nassert(false)\n```\n")

    def verification_schema(root):
        edit_json(root / "data/verification.json", lambda data: data["features"][0]["studio"].__setitem__("state", "probably"))

    def verification_value(root):
        edit_json(root / "data/verification.json", lambda data: data["features"][0]["tests"].__setitem__("note", data["features"][0]["tests"]["note"] + " More."))

    def verification_sitting(root):
        edit_json(root / "data/verification.json", lambda data: [feature["studio"].__setitem__("sittings", ["no-such-sitting"]) for feature in data["features"][:1]])

    def readme_table(root):
        edit(root / "README.md", "| Feature | Tests of the gate |", "| Feature | Tests |")

    def hand_edit(root):
        append(root / "site/pages/reference/lints.md", "\nA sentence added by hand.\n")

    # i18n (D167)
    def thai_stub_stale(root):
        append(root / "site/pages/th/reference/cli.md", "\nเพิ่มด้วยมือ\n")

    def thai_orphan(root):
        (root / "site/pages/th/guide/no-such-page.md").write_text("---\ntitle: x\ntranslationOf: guide/no-such-page.md\ngenerated: untranslated\n---\n", encoding="utf-8")

    def thai_missing(root):
        (root / "site/pages/th/reference/cli.md").unlink()

    def nav_label(root):
        edit_json(root / "site/glossary.json", lambda data: data["navLabels"].pop("Troubleshooting"))

    def translated(root) -> Path:
        """The first translated Thai page (one with `sourceHash`)."""
        for path in sorted((root / "site/pages/th").rglob("*.md")):
            if "sourceHash:" in path.read_text(encoding="utf-8")[:600]:
                return path
        raise AssertionError("self-test: no translated Thai page to mutate")

    def thai_code(root):
        path = translated(root)
        text = path.read_text(encoding="utf-8")
        match = re.search(r"```[^\n]*\n(.*?)```", text, re.S)
        if not match:
            # A translation without a code block: add one that English does not have.
            append(path, "\n```sh\necho changed\n```\n")
        else:
            path.write_text(text[: match.start(1)] + "changed in the translation only\n" + text[match.end(1):], encoding="utf-8")

    def thai_source(root):
        path = translated(root)
        edit(path, "translationOf: ", "translationOf: no-such/")

    def thai_term(root):
        append(translated(root), "\nเซิร์ฟเวอร์ส่งข้อมูล\n")

    def thai_hash(root):
        path = translated(root)
        text = path.read_text(encoding="utf-8")
        path.write_text(re.sub(r"sourceHash: [0-9a-f]{16}", "sourceHash: 0000000000000000", text, count=1), encoding="utf-8")

    def thai_anchor(root):
        path = translated(root)
        text = path.read_text(encoding="utf-8")
        changed = re.sub(r"^(## .*?) \{#[^}]+\}$", r"\1", text, count=1, flags=re.M)
        assert changed != text, "self-test: the translated page has no heading with an anchor"
        path.write_text(changed, encoding="utf-8")

    def thai_heading(root):
        append(translated(root), "\n## หัวข้อที่ต้นฉบับไม่มี\n\nข้อความ\n")

    def thai_number(root):
        path = root / "site/pages/th/concepts/performance.md"
        edit(path, "209 ns", "219 ns")

    def thai_labels(root):
        append(root / "site/pages/th/project/verification.md", "\nเพิ่มด้วยมือ\n")

    def thai_of_generated(root):
        path = root / "site/pages/th/reference/cli.md"
        path.write_text("---\ntitle: บรรทัดคำสั่ง\ntranslationOf: reference/cli.md\nsourceHash: 0000000000000000\nreviewed: false\n---\n\n# บรรทัดคำสั่ง\n", encoding="utf-8")

    # sources
    def absolute_link(root):
        append(root / "site/pages/guide/index.md", "\nSee [the reference](/reference/cli).\n")

    def leftover(root):
        append(root / "site/pages/guide/index.md", "\nTODO: write this part.\n")

    def overclaim(root):
        append(root / "site/pages/guide/index.md", "\nMint is production-ready.\n")

    def nav_dead(root):
        edit_json(root / "site/nav.json", lambda data: data["sidebar"][0]["items"].append({"text": "Install", "link": "/start/no-such-page"}))

    # snippets
    def snippet_mode(root):
        append(root / "site/pages/guide/index.md", "\n```mint\nclassName NoMode\n```\n")

    def snippet_broken(root):
        append(root / "site/pages/guide/index.md", "\n```mint check\nclassName Broken\nfunc Run(\n```\n")

    def readme_example(root):
        edit(root / "README.md", "        self:Destroy()", "        Destroy()")

    def readme_mode(root):
        edit(root / "README.md", "```mint check\n--!strict\nclassName Hero", "```mint\n--!strict\nclassName Hero")

    def snippet_output(root):
        edit(root / "site/pages/index.md", "    self.Uses += 1", "    self.Uses += 2")

    def snippet_excerpt(root):
        for path in sorted((root / "site/pages/examples").glob("*.md")):
            text = path.read_text(encoding="utf-8")
            match = re.search(r"```mint file=[^\n]*\n([^\n]+)\n", text)
            if match:
                path.write_text(text[: match.start(1)] + match[1] + " -- edited on the page" + text[match.end(1):], encoding="utf-8")
                return
        raise AssertionError("self-test: no `mint file=` excerpt to mutate")

    def excerpt_text(root):
        edit(root / "site/pages/examples/plugin.md", '"init", "{{ class.name }}"){% endif %}', '"other", "{{ class.name }}"){% endif %}')

    def plugin_parse(root):
        edit(root / "site/pages/guide/write-a-plugin.md", "annotations = audit:class", "annotations = audit:bogus")

    def plugin_excerpt(root):
        edit(root / "site/pages/reference/plugins-built-in.md", "annotations = component:class", "annotations = component:field")

    # built HTML
    def built_lang(root):
        edit(first_html(root, "th/index.html"), 'lang="th"', 'lang="en"')

    def built_viewport(root):
        edit(first_html(root, "index.html"), 'name="viewport"', 'name="viewpoint"')

    def built_host(root):
        edit(first_html(root, "index.html"), "</head>", '<script src="https://cdn.example.com/a.js"></script></head>')

    def built_link(root):
        edit(first_html(root, "index.html"), "</body>", '<a href="/Mint/no-such-page">x</a></body>')

    def built_anchor(root):
        edit(first_html(root, "index.html"), "</body>", '<a href="/Mint/reference/cli#no-such-anchor">x</a></body>')

    def built_thai_missing(root):
        shutil.rmtree(first_html(root, "th/guide"))

    def built_heading(root):
        path = first_html(root, "th/start/first-project.html")
        text = path.read_text(encoding="utf-8")
        changed = re.sub(r'(<h2\s[^>]*\bid=")[^"]*(")', r"\1another-anchor\2", text, count=1)
        assert changed != text, "self-test: no h2 with an id in the built Thai page"
        path.write_text(changed, encoding="utf-8")

    def built_size(root):
        append(first_html(root, "index.html"), "<!--" + "x" * 1_600_000 + "-->")

    def built_ai_notice(root):
        edit(first_html(root, "index.html"), "All of the code in this project was written by AI coding agents", "a tool")

    def built_ai_notice_page(root):
        edit(first_html(root, "reference/runtime/timer.html"), "All of the code in this project was written by AI coding agents", "a tool")

    def readme_ai_notice(root):
        edit(root / "README.md", "All of the code in this project was written by AI coding agents", "a tool")

    guide = "site/pages/start/first-project.md"

    def firstrun_command(root):
        edit(root / guide, "mint build\n", "mint build --no-such-flag\n")

    def firstrun_template(root):
        edit(root / guide, 'var message := "Hello, Mint!"', 'var message := "Hello, guide!"')

    def firstrun_output(root):
        edit(root / guide, "Built 13 file(s).", "Built 14 file(s).")

    def firstrun_tree(root):
        edit(root / guide, "out/server/Greeter.luau\n", "")

    return [
        ("firstrun: a command of the guide fails", FIRSTRUN, "exited with", firstrun_command),
        ("firstrun: the guide shows a file that `mint init` does not write", FIRSTRUN, "src/Hello.mint", firstrun_template),
        ("firstrun: the output shown is not what the command prints", FIRSTRUN, "differs from what the command printed", firstrun_output),
        ("firstrun: the file list shown is not what the build wrote", FIRSTRUN, "out", firstrun_tree),
        ("gen errors: a title changes in data/errors.json", GEN, "stale: site/pages/reference/errors.md", errors_title),
        ("gen lints: a default level changes in data/lints.json", GEN, "stale: site/pages/reference/lints.md", lints_default),
        ("keywords: a keyword is added to the shared list", KEYWORDS, "no section for `brandnew`", keywords_new),
        ("keywords: the page documents a word that is not a keyword", KEYWORDS, "documents `fleeb`", keywords_extra),
        ("gen tools: an install route changes in tools.rs", GEN, "stale: site/pages/start/tools.md", tools_route),
        ("gen cli: an exit code changes in main.rs", GEN, "stale: site/pages/reference/cli.md", cli_exit),
        ("gen cli: text for a command that does not exist", GEN, "describes `mint deploy`", cli_ghost),
        ("gen cli: a flag without text", GEN, "no text for `--watch`", cli_flag),
        ("gen config: a key only in data/default.config", GEN, "only in default.config ['brandNewKey']", config_key),
        ("gen config: a key without text", GEN, "no text for the key `remoteRate`", config_text),
        ("gen plugins: the loader accepts a new key", GEN, "plugins.keys has no text for `brandnew`", plugin_key),
        ("gen lsp: an option is renamed in server.rs", GEN, "lsp.options has no text for `buildOnSaving`", lsp_key),
        ("gen lsp: a default changes in server.rs", GEN, "stale: site/pages/reference/lsp.md", lsp_default),
        ("gen schema: an output key without text", GEN, "schema.keys has no text for `usesMaid`", schema_text),
        ("gen runtime: a module gains an export", GEN, "Timer.brandNew is exported", runtime_new),
        ("gen runtime: a module loses an export", GEN, "Spring.critical has an entry", runtime_gone),
        ("gen runtime: a signature changes", GEN, "stale: site/pages/reference/runtime/timer.md", runtime_signature),
        ("gen runtime: a documented symbol loses its example", GEN, "has no example", runtime_example_gone),
        ("gen runtime: a documented symbol loses its parameters", GEN, "has no parameters", runtime_params_gone),
        ("gen runtime: a documented symbol loses its returns", GEN, "has no returns", runtime_returns_gone),
        ("gen runtime: the undocumented-exports allowlist loses its reason", GEN, "internalReason", runtime_allowlist_reason),
        ("gen runtime: a mint example without a mode", GEN, "without a mode", runtime_example_mode),
        ("snippets: a runtime-API example that does not compile", SNIPPETS, "runtime/timer.md", runtime_example_broken),
        ("snippets: a runtime-API example that fails under Lune", SNIPPETS, "runtime/tableutil.md", runtime_example_lune_broken),
        ("gen runtime: byName differs from the probe build", GEN, "TableUtil.byName is true", runtime_reach),
        ("gen runtime: a new module", GEN, "no entry for the module `Brand`", runtime_module),
        ("gen verification: a state outside the schema", GEN, "`studio` must be", verification_schema),
        ("gen verification: a Studio sitting that is not recorded", GEN, "names `no-such-sitting`", verification_sitting),
        ("gen verification: a note changes", GEN, "stale: site/pages/project/verification.md", verification_value),
        ("gen verification: the README table is edited", GEN, "stale: README.md", readme_table),
        ("gen verification: the Thai page is edited by hand", GEN, "stale: site/pages/th/project/verification.md", thai_labels),
        ("gen: a generated page is edited by hand", GEN, "stale: site/pages/reference/lints.md", hand_edit),
        ("i18n: a stub is edited", I18N, "th/reference/cli.md", thai_stub_stale),
        ("i18n: a Thai page without an English page", I18N, "th/guide/no-such-page.md", thai_orphan),
        ("i18n: an English page without a Thai page", I18N, "th/reference/cli.md", thai_missing),
        ("i18n: a nav label without Thai", I18N, 'no Thai label for "Troubleshooting"', nav_label),
        ("i18n: a code block differs in the translation", I18N, "code block", thai_code),
        ("i18n: translationOf names another page", I18N, "translationOf", thai_source),
        ("i18n: a term the glossary says to avoid", I18N, "เซิร์ฟเวอร์", thai_term),
        ("i18n: a translation of a generated page", I18N, "th/reference/cli.md", thai_of_generated),
        ("i18n: a Thai heading without the English anchor", I18N, "does not carry the anchor", thai_anchor),
        ("i18n: a number differs in the translation", I18N, "the numbers differ", thai_number),
        ("i18n: a Thai page with a heading the English page lacks", I18N, "headings do not line up", thai_heading),
        ("sources S1: a root-absolute link", SOURCES, "S1", absolute_link),
        ("sources S2: a leftover marker", SOURCES, "S2", leftover),
        ("sources S3: an overclaim", SOURCES, "S3", overclaim),
        ("sources S4: a nav link without a page", SOURCES, "S4", nav_dead),
        ("sources S5: the README loses the AI-authorship notice", SOURCES, "S5", readme_ai_notice),
        ("snippets: a block without a mode", SNIPPETS, "needs a mode", snippet_mode),
        ("snippets: a block that does not compile", SNIPPETS, "guide/index.md", snippet_broken),
        ("snippets: the README example does not compile", SNIPPETS, "README.md:11", readme_example),
        ("snippets: the README example loses its mode", SNIPPETS, "README.md:11", readme_mode),
        ("snippets: generated Luau edited on the page", SNIPPETS, "index.md", snippet_output),
        ("snippets: an excerpt that differs from its file", SNIPPETS, "examples/", snippet_excerpt),
        ("snippets: an excerpt of a Luau template that differs from its file", SNIPPETS, "differs from its source", excerpt_text),
        ("snippets: a plugin.config block that does not parse", SNIPPETS, "does not build as plugin 'audit'", plugin_parse),
        ("snippets: a plugin.config block that differs from the file it names", SNIPPETS, "the block differs from plugins/component/plugin.config", plugin_excerpt),
        ("built B1: wrong lang on a Thai page", BUILT, "B1", built_lang),
        ("built B2: no viewport tag", BUILT, "B2", built_viewport),
        ("built B3: a script from another host", BUILT, "B3", built_host),
        ("built B4: a link to a page that was not built", BUILT, "B4", built_link),
        ("built B5: a dead anchor", BUILT, "B5", built_anchor),
        ("built B6: a section without Thai pages", BUILT, "B6", built_thai_missing),
        ("built B7: a page above the size limit", BUILT, "B7", built_size),
        ("built B8: a Thai heading with another anchor than the English one", BUILT, "B8", built_heading),
        ("built B9: the built home page loses the AI-authorship notice", BUILT, "B9", built_ai_notice),
        ("built B9: a non-home page loses the AI-authorship notice", BUILT, "reference/runtime/timer.html", built_ai_notice_page),
    ]


COMMANDS = {
    GEN: ["scripts/site_gen.py", "--check"],
    I18N: ["scripts/site_i18n.py", "--check"],
    SOURCES: ["scripts/site_check.py", "--sources"],
    SNIPPETS: ["scripts/site_snippets.py", "--check"],
    BUILT: ["scripts/site_check.py", "--built"],
    FIRSTRUN: ["scripts/site_firstrun.py"],
    KEYWORDS: ["scripts/site_keywords_check.py"],
}
# Which generators a `gen` case has to run (the whole set takes several seconds).
ONLY = [("errors", "errors,lints"), ("lints", "errors,lints"), ("cli", "cli"), ("config", "config"),
        ("plugins", "plugins"), ("lsp", "lsp"), ("tools", "tools"), ("schema", "schema"), ("runtime", "runtime"), ("verification", "verification"), ("gen:", "lints")]


def snapshot(root: Path) -> dict[Path, bytes]:
    return {path: path.read_bytes() for path in root.rglob("*") if path.is_file()}


def restore(root: Path, before: dict[Path, bytes]) -> None:
    for path in list(root.rglob("*")):
        if path.is_file() and path not in before:
            path.unlink()
    for path, content in before.items():
        if not path.exists() or path.read_bytes() != content:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("-k", help="only cases whose name contains this text")
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    todo = [case for case in cases() if not args.k or args.k in case[0]]
    if args.list:
        for name, check, _, _ in todo:
            print(f"{check:9} {name}")
        return 0

    has_dist = (ROOT / "site/.vitepress/dist/index.html").is_file()
    skipped = []
    if not has_dist:
        skipped = [case[0] for case in todo if case[1] == BUILT]
        todo = [case for case in todo if case[1] != BUILT]
    if not (ROOT / "data/verification.json").exists():
        skipped += [case[0] for case in todo if "verification" in case[0]]
        todo = [case for case in todo if "verification" not in case[0]]

    env = dict(os.environ, MINT=find_mint(), PYTHONDONTWRITEBYTECODE="1")
    work = Path(tempfile.mkdtemp(prefix="mint-site-selftest-"))
    root = work / "repo"
    failures = []
    try:
        for name in COPY:
            source = ROOT / name
            if not source.exists():
                continue
            target = root / name
            target.parent.mkdir(parents=True, exist_ok=True)
            if source.is_dir():
                shutil.copytree(source, target, ignore=None if name.endswith("dist") else SKIP)
            else:
                shutil.copy2(source, target)
        before = snapshot(root)

        def run(check: str, name: str = "") -> subprocess.CompletedProcess:
            command = [sys.executable, *COMMANDS[check]]
            if check == GEN and name:
                only = next((value for key, value in ONLY if name.startswith(f"gen {key}:") or (key == "gen:" and name.startswith("gen:"))), None)
                if only:
                    command += ["--only", only]
            return subprocess.run(command, cwd=root, env=env, capture_output=True, text=True)

        for check in sorted({case[1] for case in todo}):
            clean = run(check)
            if clean.returncode != 0:
                print(f"site selftest: `{' '.join(COMMANDS[check])}` fails on the unchanged copy:\n{(clean.stdout + clean.stderr)[-1500:]}", file=sys.stderr)
                return 1
        for name, check, expected, mutate in todo:
            mutate(root)
            done = run(check, name)
            output = done.stdout + done.stderr
            if done.returncode != 1:
                failures.append(f"{name}: the check exited with {done.returncode}, not 1\n{output[-400:]}")
            elif expected not in output:
                failures.append(f"{name}: the check failed without naming the problem (expected `{expected}`)\n{output[-400:]}")
            restore(root, before)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    for failure in failures:
        print(f"site selftest: FAILED: {failure}", file=sys.stderr)
    for name in skipped:
        print(f"site selftest: skipped (needs {'the built site' if name.startswith('built') else 'data/verification.json'}): {name}")
    if failures:
        return 1
    print(f"site selftest: {len(todo)} mutations, each one made its check fail")
    return 0


if __name__ == "__main__":
    sys.exit(main())
