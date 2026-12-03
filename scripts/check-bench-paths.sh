#!/usr/bin/env bash
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
# Guards bench/studio/*.server.luau against the failure that broke Studio round 1
# (S04): a script resolved a child path that the built Rojo tree never produces,
# waited on it, and Studio reported "Infinite yield possible" instead of the
# bench ever running. Every path a Studio bench script waits for is checked
# against a real build of the example it is meant to be pasted into.
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

cp -R "$ROOT/examples/combat/." "$tmp/"
"$mint" build "$tmp" >/dev/null

python3 - "$ROOT" "$tmp" <<'PY'
import pathlib, re, sys

root = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2]) / "out"

# examples/combat/default.project.json maps each output folder onto a *named*
# instance, so the folder name is replaced by the instance path, not nested
# under it:
#   ReplicatedStorage.SharedContent          <- out/shared
#   ServerScriptService.ServerCode           <- out/server
#   StarterPlayer.StarterPlayerScripts.ClientCode <- out/client
mounts = [
    ("ReplicatedStorage.SharedContent", "shared"),
    ("ServerScriptService.ServerCode", "server"),
    ("StarterPlayer.StarterPlayerScripts.ClientCode", "client"),
]

# Build the set of instance paths that will exist in the synced place.
existing = set()
for prefix, folder in mounts:
    base = out / folder
    if not base.is_dir():
        continue
    for path in base.rglob("*.luau"):
        rel = path.relative_to(base)
        # Rojo strips the extension; reports keep the leading part only.
        name = rel.name
        for suffix in (".server.luau", ".client.luau", ".luau"):
            if name.endswith(suffix):
                name = name[: -len(suffix)]
                break
        parts = [*prefix.split("."), *rel.parent.parts, name]
        # Every ancestor of a real Instance also exists.
        for i in range(1, len(parts) + 1):
            existing.add(".".join(parts[:i]))

failures = []
scripts = sorted((root / "bench/studio").glob("*.server.luau"))
checked = 0
for script in scripts:
    text = script.read_text()
    # Paths the script spells out: either a dotted literal, or a chain of
    # WaitForChild("<name>") calls rooted at a game:GetService service. Both forms
    # have shipped bugs, so both are checked.
    literals = set(re.findall(r'"((?:ReplicatedStorage|ServerScriptService|StarterPlayer)[\w.]*)"', text))
    for service, body in re.findall(
        r'game:GetService\("(\w+)"\)((?:\s*:\s*WaitForChild\(\s*"[^"]+"\s*(?:,[^)]*)?\))+)', text
    ):
        hops = re.findall(r'WaitForChild\(\s*"([^"]+)"', body)
        if hops:
            literals.add(".".join([service, *hops]))
    for literal in sorted(literals):
        checked += 1
        if literal not in existing:
            failures.append(f"{script.name}: '{literal}' is not in the built tree")

if failures:
    print("bench path check failed:", file=sys.stderr)
    for failure in failures:
        print("  " + failure, file=sys.stderr)
    print("\nBuilt paths (ReplicatedStorage.SharedContent.*):", file=sys.stderr)
    for path in sorted(p for p in existing if p.startswith("ReplicatedStorage.SharedContent.Mint")):
        print("  " + path, file=sys.stderr)
    sys.exit(1)

assert checked > 0, "no bench script paths were checked; the lint has gone stale"
print(f"bench studio paths verified against the built tree ({checked} paths, {len(scripts)} scripts)")
PY
