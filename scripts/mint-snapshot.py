#!/usr/bin/env python3
"""Round 5 regression oracle: byte-for-byte snapshot of build output and schema JSON.

Usage:
  mint-snapshot.py write [--mint PATH]   Build every example/fixture project (debug and
                                         release) and record sha256 of every file under
                                         out/, plus the `mint schema` JSON of every .mint
                                         file, into tests/snapshot/manifest.json.
  mint-snapshot.py check [--mint PATH]   Rebuild and compare with the committed manifest.

Rules baked into the oracle:
  * a failing build must produce no files under out/ (the no-half-output rule); the
    snapshot records the failure and fails the check if anything was written;
  * diagnostics text is NOT snapshotted (renderers change); only success/failure status;
  * schema JSON is snapshotted only for files that pass strict schema, so a file that
    starts/stops failing strict parse flips its status and is reported.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "tests" / "snapshot" / "manifest.json"
SKIP_DIRS = {"out", ".mint", "target", "node_modules", ".git", "vendor", ".scratch"}

def find_projects():
    projects = []
    for base in ("examples", "tests", "crates", "plugins", "spikes"):
        for dirpath, dirnames, filenames in os.walk(ROOT / base):
            dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
            if "mint.config" in filenames:
                projects.append(pathlib.Path(dirpath).relative_to(ROOT))
    return sorted(projects, key=str)

def find_mint_files():
    files = []
    for base in ("examples", "tests", "crates", "plugins", "spikes"):
        for dirpath, dirnames, filenames in os.walk(ROOT / base):
            dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
            for name in filenames:
                if name.endswith(".mint"):
                    files.append((pathlib.Path(dirpath) / name).relative_to(ROOT))
    return sorted(files, key=str)

def config_cache(project: pathlib.Path) -> str:
    config = project / "mint.config"
    try:
        for line in config.read_text().splitlines():
            line = line.split("--", 1)[0].strip()
            match = re.match(r"^cache\s*=\s*(\S+)", line)
            if match:
                return match.group(1).strip('"')
    except OSError:
        pass
    return ".mint"

def clean_project(project: pathlib.Path):
    for name in ("out", config_cache(project)):
        target = (project / name).resolve()
        if not str(target).startswith(str(project.resolve()) + os.sep):
            raise SystemExit(f"refusing to remove outside project: {target}")
        if target.exists():
            shutil.rmtree(target)

def tree_hashes(out_dir: pathlib.Path) -> dict:
    hashes = {}
    for dirpath, dirnames, filenames in os.walk(out_dir):
        dirnames.sort()
        for name in sorted(filenames):
            full = pathlib.Path(dirpath) / name
            rel = full.relative_to(out_dir).as_posix()
            hashes[rel] = hashlib.sha256(full.read_bytes()).hexdigest()
    return hashes

def run(mint, *args, stdin=None):
    return subprocess.run(
        [mint, *args], cwd=ROOT, input=stdin,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=600,
    )

def build_snapshot(mint, projects):
    builds = {}
    for project in projects:
        key = project.as_posix()
        builds[key] = {}
        for mode in ("debug", "release"):
            clean_project(project)
            result = run(mint, "build", key, "--mode", mode)
            out_dir = project / "out"
            files = tree_hashes(out_dir) if out_dir.is_dir() else {}
            if result.returncode != 0:
                if files:
                    return {"error": f"{key} ({mode}): build failed but wrote {len(files)} files under out/"}
                builds[key][mode] = {"status": "failed", "files": {}}
            else:
                builds[key][mode] = {"status": "ok", "files": files}
    return builds

def schema_snapshot(mint, files):
    schemas = {}
    for rel in files:
        result = run(mint, "schema", rel.as_posix())
        if result.returncode == 0:
            schemas[rel.as_posix()] = {"status": "ok", "json": result.stdout.decode()}
        else:
            schemas[rel.as_posix()] = {"status": "failed"}
    return schemas

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["write", "check"])
    parser.add_argument("--mint", default=os.environ.get("MINT"))
    args = parser.parse_args()
    mint = args.mint
    if not mint:
        candidate = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug" / "mint"
        mint = str(candidate if candidate.exists() else "mint")
    projects = find_projects()
    print(f"projects: {len(projects)}")
    builds = build_snapshot(mint, projects)
    if isinstance(builds, dict) and "error" in builds:
        raise SystemExit(builds["error"])
    files = find_mint_files()
    print(f"mint files: {len(files)}")
    schemas = schema_snapshot(mint, files)
    manifest = {"version": 1, "mint": mint, "builds": builds, "schemas": schemas}
    if args.command == "write":
        MANIFEST.write_text(json.dumps(manifest, indent=1, sort_keys=True) + "\n", newline="")
        ok = sum(1 for p in builds.values() for b in p.values() if b["status"] == "ok")
        print(f"wrote {MANIFEST.relative_to(ROOT)} ({ok} ok builds, {len(files)} schema files)")
        return 0
    if not MANIFEST.exists():
        raise SystemExit(f"missing {MANIFEST}; run scripts/mint-snapshot.py write first")
    expected = json.loads(MANIFEST.read_text())
    del expected["mint"]
    del manifest["mint"]
    if expected == manifest:
        print("snapshot OK: build outputs and schema JSON are byte-identical")
        return 0
    problems = []
    for project, modes in manifest["builds"].items():
        for mode, result in modes.items():
            old = expected.get("builds", {}).get(project, {}).get(mode)
            if old is None:
                problems.append(f"new build entry: {project} [{mode}]")
                continue
            if old["status"] != result["status"]:
                problems.append(f"{project} [{mode}]: status {old['status']} -> {result['status']}")
                continue
            for name, digest in result["files"].items():
                if old["files"].get(name) != digest:
                    problems.append(f"{project} [{mode}]: {name} differs or is new")
            for name in old["files"]:
                if name not in result["files"]:
                    problems.append(f"{project} [{mode}]: {name} missing")
    for name, result in manifest["schemas"].items():
        old = expected.get("schemas", {}).get(name)
        if old is None:
            problems.append(f"new schema entry: {name}")
        elif old != result:
            problems.append(f"schema {name}: {old['status']} -> {result['status']} (json changed)")
    for name in expected.get("schemas", {}):
        if name not in manifest["schemas"]:
            problems.append(f"schema entry missing from repo: {name}")
    print(f"snapshot MISMATCH ({len(problems)} differences); first 40:")
    for problem in problems[:40]:
        print(f"  {problem}")
    print("if this is an intentional behavior change, regenerate with: scripts/mint-snapshot.py write")
    return 1

if __name__ == "__main__":
    sys.exit(main())
