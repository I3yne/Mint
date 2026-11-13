"""Mutations for scripts/check-replica-facade.sh.

Kept in a file rather than an inline heredoc so the Rust string literals survive
shell quoting. Each mutation keeps the crate compiling but removes exactly one of
the two emissions the Studio session-A bug was missing, so a harness that still
passes is not measuring the generator.

Matching is line-based on purpose. The generator emits these lines from Python
format strings, so an exact-literal match would have to reproduce four levels of
escaping (`"`, `\\"`, `\\\\\\"`) and would silently stop matching the moment
someone reformatted the Rust.
"""
import sys
import pathlib

# The two emissions, matched by the substring that identifies them.
DESCRIBE_MARKER = '"Replication.describe(CLASS,'
SIGNALS_MARKER = "local __signals = Replication.signals(CLASS)"


def replace_line(text: str, marker: str, replacement: str) -> str:
    hits = [index for index, line in enumerate(text.splitlines()) if marker in line]
    if len(hits) != 1:
        raise SystemExit(f"expected exactly one line containing {marker!r}, found {len(hits)}")
    lines = text.splitlines(keepends=True)
    lines[hits[0]] = replacement
    return "".join(lines)


def mutate(text: str, name: str) -> str:
    if name == "no-describe":
        # Control A: the facade stops registering its spec, so every class key is
        # unknown -- exactly the Studio symptom, minus the warning noise. The
        # replacement keeps the two format arguments used so the crate compiles.
        return replace_line(
            text,
            DESCRIBE_MARKER,
            '        "-- NEGATIVE CONTROL: describe omitted {}{}\\n",\n',
        )
    if name == "no-signals":
        # Control B: the signals are no longer created at require time, so a
        # Startup handler that connects before the runtime starts indexes nil.
        return replace_line(
            text,
            SIGNALS_MARKER,
            "-- NEGATIVE CONTROL: no signals at load time\n"
            "local __signals: any = {{ added = nil, removed = nil }}\n",
        )
    raise SystemExit(f"unknown mutation {name!r}")


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    generator = pathlib.Path(sys.argv[1])
    name = sys.argv[2]
    text = generator.read_text()
    if name == "check":
        # Confirm both sites are present, which is what makes the controls meaningful.
        for marker in (DESCRIBE_MARKER, SIGNALS_MARKER):
            if text.count(marker) != 1:
                print(f"generator is not in its expected shape: {marker!r}", file=sys.stderr)
                return 1
        return 0
    generator.write_text(mutate(text, name))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
