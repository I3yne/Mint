#!/usr/bin/env python3
"""Restricted-egress sandbox bootstrap using only PyPI and GitHub source archives.

This is an explicit fallback, not a claim that substituted tool versions are the
plan's pins. setup-tools.sh first tries the pinned rustup/GitHub release route.
All wheels are SHA-256 verified; source archives are immutable commit checkouts.

The `crates` component replaces crates.io with a Git-source vendor tree
(.cargo/vendor + .cargo/config.toml, both gitignored) and is strictly opt-in:
it refuses to run unless MINT_SANDBOX_OFFLINE=1 is set. Normal machines never
need it: the committed Cargo.lock resolves every dependency from crates.io.
"""
from __future__ import annotations
import argparse, concurrent.futures, hashlib, io, json, os, pathlib, re, shutil, subprocess, sys, tarfile, tempfile, time, urllib.error, urllib.request, zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
TMP = pathlib.Path(os.environ.get("MINT_BOOTSTRAP_DIR", "/tmp/mint-bootstrap"))
RUST = pathlib.Path(os.environ.get("MINT_RUST_DIR", "/tmp/mint-rust"))
VENDOR = ROOT / ".cargo" / "vendor"
RUST_FALLBACK = "1.97.0"

def fetch(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": "Mint-bootstrap/1"})
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=120) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code < 500 or attempt == 3: raise
            time.sleep(attempt + 1)

def json_url(url: str):
    return json.loads(fetch(url))

def safe_extract(archive: pathlib.Path, dest: pathlib.Path):
    dest.mkdir(parents=True, exist_ok=True)
    with tarfile.open(archive) as t:
        for m in t:
            p = pathlib.PurePosixPath(m.name)
            if p.is_absolute() or ".." in p.parts:
                raise RuntimeError(f"Unsafe archive member: {m.name}")
            if m.issym() or m.islnk():
                linked = (dest / p.parent / m.linkname).resolve()
                if not linked.is_relative_to(dest.resolve()):
                    raise RuntimeError(f"Unsafe archive link: {m.name}")
        t.extractall(dest)

def rust():
    cargo = RUST / "prefix/bin/cargo"
    if cargo.exists():
        print(f"Offline Rust fallback already installed: {RUST_FALLBACK}", flush=True)
        return
    wheels = []
    for name in ["arena-rust-toolchain"] + [f"arena-rust-toolchain-data{i}" for i in range(1, 4)]:
        meta = json_url(f"https://pypi.org/pypi/{name}/{RUST_FALLBACK}/json")
        wheel = next(x for x in meta["urls"] if x["filename"].endswith(".whl"))
        path = TMP / wheel["filename"]
        path.parent.mkdir(parents=True, exist_ok=True)
        if not path.exists() or hashlib.sha256(path.read_bytes()).hexdigest() != wheel["digests"]["sha256"]:
            path.write_bytes(fetch(wheel["url"]))
        if hashlib.sha256(path.read_bytes()).hexdigest() != wheel["digests"]["sha256"]:
            raise RuntimeError(f"Checksum mismatch: {name}")
        wheels.append(path)
    subprocess.run([sys.executable, "-m", "pip", "install", "--target", str(TMP / "python"), *map(str, wheels)], check=True)
    sys.path.insert(0, str(TMP / "python"))
    try:
        import zstandard
    except ImportError:
        subprocess.run([sys.executable, "-m", "pip", "install", "--target", str(TMP / "python"), "zstandard"], check=True)
        import zstandard
    parts = sorted((TMP / "python").glob("arena_rust_toolchain_data*/part*"))
    if len(parts) != 3:
        raise RuntimeError("Expected exactly three Rust archive parts")
    RUST.mkdir(parents=True, exist_ok=True)
    with open(parts[0], "rb") as a, open(parts[1], "rb") as b, open(parts[2], "rb") as c:
        class Concat(io.RawIOBase):
            streams = [a, b, c]
            def readable(self): return True
            def readinto(self, buffer):
                while self.streams:
                    n = self.streams[0].readinto(buffer)
                    if n: return n
                    self.streams.pop(0)
                return 0
        with zstandard.ZstdDecompressor().stream_reader(Concat()) as stream:
            with tarfile.open(fileobj=stream, mode="r|") as tar:
                for m in tar:
                    p = pathlib.PurePosixPath(m.name)
                    if p.is_absolute() or ".." in p.parts or m.issym() or m.islnk():
                        raise RuntimeError(f"Unsafe archive member: {m.name}")
                    tar.extract(m, RUST)
    print(subprocess.check_output([str(cargo), "--version"], text=True).strip(), flush=True)

# Known upstreams where the registry's repository field is absent or ambiguous.
REPOS = {
    "notify": "notify-rs/notify", "inotify": "inotify-rs/inotify", "inotify-sys": "inotify-rs/inotify-sys", "mio": "tokio-rs/mio", "walkdir": "BurntSushi/walkdir", "same-file": "BurntSushi/same-file", "filetime": "alexcrichton/filetime", "libc": "rust-lang/libc", "bitflags": "bitflags/bitflags", "log": "rust-lang/log", "kqueue": "meta-introspector/rust-kqueue", "wasi": "bytecodealliance/wasi-rs", "winapi-util": "BurntSushi/winapi-util",
    "windows-sys": "microsoft/windows-rs", "windows-link": "microsoft/windows-rs", "windows-targets": "microsoft/windows-rs", "windows_x86_64_msvc": "microsoft/windows-rs", "windows_x86_64_gnu": "microsoft/windows-rs", "windows_x86_64_gnullvm": "microsoft/windows-rs", "windows_i686_gnu": "microsoft/windows-rs", "windows_i686_msvc": "microsoft/windows-rs", "windows_i686_gnullvm": "microsoft/windows-rs", "windows_aarch64_msvc": "microsoft/windows-rs", "windows_aarch64_gnullvm": "microsoft/windows-rs",
    "full_moon": "Kampfkarren/full-moon", "full_moon_derive": "Kampfkarren/full-moon",
    "serde": "serde-rs/serde", "serde_core": "serde-rs/serde", "serde_derive": "serde-rs/serde",
    "serde_json": "serde-rs/json", "zmij": "dtolnay/zmij", "smol_str": "rust-analyzer/smol_str",
    "syn": "dtolnay/syn", "proc-macro2": "dtolnay/proc-macro2", "quote": "dtolnay/quote",
    "unicode-ident": "dtolnay/unicode-ident", "unicode-xid": "unicode-rs/unicode-xid",
    "derive_more": "JelteF/derive_more", "derive_more-impl": "JelteF/derive_more",
    "indexmap": "indexmap-rs/indexmap", "hashbrown": "rust-lang/hashbrown",
    "autocfg": "cuviper/autocfg", "bytecount": "llogiq/bytecount", "cfg-if": "rust-lang/cfg-if",
    "cfg_aliases": "katharostech/cfg_aliases", "paste": "dtolnay/paste", "borsh": "near/borsh-rs",
    "bytes": "tokio-rs/bytes", "itoa": "dtolnay/itoa", "memchr": "BurntSushi/memchr", "ryu": "dtolnay/ryu",
    "ariadne": "zesterer/ariadne", "yansi": "SergioBenitez/yansi", "unicode-width": "unicode-rs/unicode-width",
}

def index_path(name):
    if len(name) == 1: return f"1/{name}"
    if len(name) == 2: return f"2/{name}"
    if len(name) == 3: return f"3/{name[0]}/{name}"
    return f"{name[:2]}/{name[2:4]}/{name}"

def metadata(name, version=None):
    data = json_url(f"https://api.github.com/repos/rust-lang/crates.io-index/contents/{index_path(name)}")
    lines = __import__("base64").b64decode(data["content"]).decode().splitlines()
    records = [json.loads(x) for x in lines]
    if version is not None:
        return next(x for x in records if x["vers"] == version)
    return records

def repository(meta):
    name = meta["name"]
    if name in REPOS: return REPOS[name]
    repo = meta.get("repository") or ""
    m = re.match(r"https://github.com/([^/]+/[^/#]+)", repo)
    if not m: raise RuntimeError(f"No GitHub upstream for {name}; add an explicit mapping")
    return m.group(1).removesuffix(".git")

def revision(repo, name, version):
    refs = subprocess.check_output(["git", "ls-remote", "--tags", f"https://github.com/{repo}.git"], text=True)
    base_version = version.split("+")[0]
    candidates = [f"{name}-{version}", f"{name}/v{version}", f"{name}@{version}", f"v{version}", version, f"v{base_version}", base_version]
    for candidate in candidates:
        key = f"refs/tags/{candidate}"
        if key + "^{}" in refs:
            return next(x.split()[0] for x in refs.splitlines() if x.endswith(key + "^{}"))
        if any(x.endswith(key) for x in refs.splitlines()):
            return next(x.split()[0] for x in refs.splitlines() if x.endswith(key))
    if repo == "zesterer/ariadne" and version == "0.6.0":
        return "afeff531d1571316cbe23cf41cc23be0a117be8e"
    if repo == "Kampfkarren/full-moon" and version == "3.0.0":
        # full-moon publishes no Git tags. This is the commit whose tree
        # crates.io 3.0.0 was published from ("3.0.0 CHANGELOG", after the
        # "If local const" commit). An earlier revision that merely bumped
        # the version string to 3.0.0 predates it and parses differently
        # (it rejects `if local`); do not use it. See docs/parser-gaps.md.
        return "83b6f2957ed63132abcb270dd6f75e685273c02b"
    if repo == "Kampfkarren/full-moon" and version == "0.11.0":
        return "71fb6acfb265ba8239669d764658fd5bfcd29a6c"
    # Some upstreams publish crates from release commits without a Git tag.
    if repo == "rust-analyzer/smol_str" and version == "0.3.7":
        # Upstream stopped tagging patch releases; this is the exact 0.3.7 manifest commit.
        commits = json_url(f"https://api.github.com/repos/{repo}/commits?path=Cargo.toml&per_page=30")
        for commit in commits:
            data = json_url(f"https://api.github.com/repos/{repo}/contents/Cargo.toml?ref={commit['sha']}")
            text = __import__("base64").b64decode(data["content"]).decode()
            if re.search(r'version\s*=\s*"0\.3\.7"', text): return commit["sha"]
    paths = {"borsh": "borsh/Cargo.toml", "smol_str": "Cargo.toml", "bytes": "Cargo.toml"}
    path = paths.get(name, "Cargo.toml")
    commits = json_url(f"https://api.github.com/repos/{repo}/commits?path={path}&per_page=100")
    for commit in commits:
        message = commit["commit"]["message"].splitlines()[0].lower()
        if version in message and any(word in message for word in ["release", "publish", "bump", "prepare"]):
            return commit["sha"]
    raise RuntimeError(f"No source tag for {repo} {name} {version}")

def normalize_manifest(target, workspace_root, name):
    """Make a Git checkout consumable as a Cargo directory source.

    Only manifest metadata is normalized; Rust/Luau source files are untouched.
    Workspace inheritance and path dependencies are resolved as cargo package
    would. Unused optional integrations are pruned to avoid downloading the
    entire optional feature universe in a restricted-egress environment.
    """
    import tomllib
    sys.path.insert(0, str(TMP / "python"))
    try:
        import tomli_w
    except ImportError:
        subprocess.run([sys.executable, "-m", "pip", "install", "--target", str(TMP / "python"), "tomli-w"], check=True)
        import tomli_w
    manifest = tomllib.loads((target / "Cargo.toml").read_text())
    ws = tomllib.loads((workspace_root / "Cargo.toml").read_text()).get("workspace", {})
    pkg = manifest.get("package", {})
    for key, value in list(pkg.items()):
        if isinstance(value, dict) and value.get("workspace"):
            pkg[key] = ws.get("package", {}).get(key, "")
    pkg["name"] = name
    enabled_optional = {
        "notify": {"kqueue", "mio"}, "full_moon": {"serde"}, "serde": {"serde_derive"}, "serde_core": {"serde_derive"},
        "smol_str": {"serde_core"}, "derive_more-impl": {"unicode-xid"},
        "syn": {"quote", "proc-macro"}, "proc-macro2": {"proc-macro"}, "quote": {"proc-macro"},
    }.get(name, set())
    removed = set()
    def dependencies(table):
        for key, dep in list(table.items()):
            if isinstance(dep, str): continue
            if dep.get("workspace"):
                inherited = ws.get("dependencies", {}).get(key)
                if inherited is None: raise RuntimeError(f"Missing workspace dependency {key} in {name}")
                dep = {**inherited, **{k:v for k,v in dep.items() if k != "workspace"}}
                table[key] = dep
            actual = dep.get("package", key)
            if dep.get("optional") and actual not in enabled_optional:
                del table[key]; removed.add(key); continue
            if "path" in dep and "version" in dep: del dep["path"]
    for kind in ["dependencies", "build-dependencies", "dev-dependencies"]:
        dependencies(manifest.get(kind, {}))
    for target_spec in manifest.get("target", {}).values():
        for kind in ["dependencies", "build-dependencies", "dev-dependencies"]:
            dependencies(target_spec.get(kind, {}))
    # Directory sources do not run upstream tests; omit dev-only integration graph.
    for kind in ["dev-dependencies", "bench", "example", "test"]:
        manifest.pop(kind, None)
    for target_spec in manifest.get("target", {}).values(): target_spec.pop("dev-dependencies", None)
    all_deps = set()
    for kind in ["dependencies", "build-dependencies"]:
        all_deps.update(manifest.get(kind, {}).keys())
        for target_spec in manifest.get("target", {}).values(): all_deps.update(target_spec.get(kind, {}).keys())
    for feature, values in manifest.get("features", {}).items():
        manifest["features"][feature] = [v for v in values if (v.removeprefix("dep:").split("?")[0].split("/")[0] in all_deps or v.removeprefix("dep:").split("?")[0].split("/")[0] in manifest.get("features", {})) and v not in removed]
    manifest.pop("workspace", None)
    if "lints" in manifest and manifest["lints"].get("workspace"): manifest.pop("lints")
    (target / "Cargo.toml").write_bytes(tomli_w.dumps(manifest).encode())

def vendor_one(spec):
    name, version = spec
    target = VENDOR / f"{name}-{version}"
    if (target / ".cargo-checksum.json").exists(): return None
    meta = metadata(name, version)
    if name == "kqueue-sys" and version == "1.0.4":
        # Upstream lives on GitLab; fetch an immutable GitHub cargo-vendor mirror
        # and verify every mirrored file against its cargo-vendor checksum list.
        base = "https://api.github.com/repos/StormWorld0/storm-framework/contents/external/source/dep/vendor/kqueue-sys"
        ref = "c6d2aa57f68b76b71777efa51370cb99cfcddb05"
        import base64
        def contents(path):
            obj = json_url(f"{base}/{path}?ref={ref}")
            return base64.b64decode(obj["content"])
        checksums = json.loads(contents(".cargo-checksum.json"))
        if checksums["package"] != meta["cksum"]:
            raise RuntimeError("kqueue-sys mirror package checksum mismatch")
        target.mkdir(parents=True, exist_ok=True)
        for path, checksum in checksums["files"].items():
            data = contents(path)
            if hashlib.sha256(data).hexdigest() != checksum:
                raise RuntimeError(f"kqueue-sys mirror checksum mismatch: {path}")
            (target / path).parent.mkdir(parents=True, exist_ok=True)
            (target / path).write_bytes(data)
        (target / ".cargo-checksum.json").write_bytes(contents(".cargo-checksum.json"))
        print("Vendored checksum-verified kqueue-sys 1.0.4 from GitHub mirror", flush=True)
        return meta
    repo = repository(meta)
    rev = revision(repo, name, version)
    archive = TMP / f"{name}-{version}-{rev}.tar.gz"
    if not archive.exists(): archive.write_bytes(fetch(f"https://codeload.github.com/{repo}/tar.gz/{rev}"))
    with tempfile.TemporaryDirectory(dir=TMP) as td:
        safe_extract(archive, pathlib.Path(td))
        roots = list(pathlib.Path(td).iterdir())
        matches = []
        for manifest in roots[0].rglob("Cargo.toml"):
            try: import tomllib
            except ImportError: import tomli as tomllib
            doc = tomllib.loads(manifest.read_text())
            if doc.get("package", {}).get("name") == name:
                matches.append(manifest.parent)
        if len(matches) != 1: raise RuntimeError(f"Expected one package {name}, got {matches}")
        shutil.copytree(matches[0], target, symlinks=True)
        for license_file in roots[0].glob("LICENSE*"):
            if not list(target.glob(license_file.name)): shutil.copy2(license_file, target)
        normalize_manifest(target, roots[0], name)
        (target / ".cargo-checksum.json").write_text(json.dumps({"files": {}, "package": meta["cksum"]}))
        (target / ".mint-source.json").write_text(json.dumps({"repository": repo, "revision": rev, "archive_sha256": hashlib.sha256(archive.read_bytes()).hexdigest()}, indent=2) + "\n")
    print(f"Vendored {name} {version} from {repo}@{rev[:12]}", flush=True)
    return meta

def version_key(v):
    parts = tuple(int(x) for x in re.split(r"[.+-]", v)[:3])
    return parts + (0,) * (3 - len(parts))

def satisfies(v, req):
    if any(c in req for c in "<>*=,"):
        actual = version_key(v)
        for clause in req.split(","):
            match = re.fullmatch(r"\s*(>=|<=|>|<|=)?\s*([0-9]+(?:\.[0-9]+)*(?:\.\*)?)\s*", clause)
            if not match: return False
            op, number = match.groups()
            wildcard = number.endswith(".*")
            wanted = version_key(number.removesuffix(".*"))
            if wildcard and op in ("<=", ">"):
                wanted = tuple(999999 if i >= len(number.removesuffix(".*").split(".")) else n for i, n in enumerate(wanted))
            if op == ">=" and not actual >= wanted: return False
            if op == "<=" and not actual <= wanted: return False
            if op == ">" and not actual > wanted: return False
            if op == "<" and not actual < wanted: return False
            if op in (None, "=") and actual != wanted: return False
        return True
    base = v.split("-")[0]
    want = req.lstrip("^~").split(".")
    got = base.split(".")
    wanted = version_key(req.lstrip("^~"))
    actual = version_key(base)
    if actual < wanted: return False
    if req.startswith("~"): return got[:2] == want[:2]
    for i, a in enumerate(want):
        if a != "0": return got[i] == a
    return got[:len(want)] == want

def crates():
    # Sandbox-only override of the crates.io source. Never run it by default:
    # the committed Cargo.lock must resolve from crates.io on a normal machine.
    if os.environ.get("MINT_SANDBOX_OFFLINE") != "1":
        raise SystemExit(
            "Refusing to vendor crates from Git sources without explicit opt-in.\n"
            "This fallback generates .cargo/vendor + .cargo/config.toml (both\n"
            "gitignored) and is only for restricted-egress sandboxes where\n"
            "crates.io is unreachable (D003 in docs/DECISIONS.md). On a machine\n"
            "with internet, just run cargo with the committed Cargo.lock.\n"
            "To opt in: MINT_SANDBOX_OFFLINE=1 python3 scripts/bootstrap-offline.py crates"
        )
    # Preserve the exact feasible dependency graph, resolving only new crates.
    import tomllib
    seed = {}
    lock = ROOT / "Cargo.lock"
    lock_file = lock if lock.exists() else ROOT / "spikes/fullmoon/Cargo.lock"
    for p in tomllib.loads(lock_file.read_text()).get("package", []):
        if p.get("source", "").startswith("registry+"):
            name, version = p["name"], p["version"]
            key = name if name not in seed else f"{name}@{version}"
            seed[key] = version
    seed["serde_json"] = "1.0.154"
    seed["ariadne"] = "0.6.0"
    seed["notify"] = "6.1.1"
    seed["kqueue"] = "1.1.1"
    seed["kqueue-sys"] = "1.0.4"
    # 0.3.4 is the newest immutable upstream Git release satisfying full-moon's
    # ^0.3.1 requirement. Later registry-only patches have no upstream source tag.
    seed["smol_str"] = "0.3.4"
    for unused in ["borsh", "bytes", "cfg_aliases"]: seed.pop(unused, None)
    pending, visited = [(name.split("@", 1)[0], version) for name, version in seed.items()], set()
    while pending:
        name, version = pending.pop(0)
        if (name, version) in visited: continue
        visited.add((name, version))
        result = vendor_one((name, version))
        # Follow the normalized (actually used) dependency graph, not every
        # optional integration in the public registry metadata.
        import tomllib
        manifest = tomllib.loads((VENDOR / f"{name}-{version}" / "Cargo.toml").read_text())
        used_deps = []
        def collect(table, kind):
            for key, dep in table.items():
                if isinstance(dep, str): dep = {"version": dep}
                used_deps.append({"name": key, "package": dep.get("package", key), "req": dep["version"], "kind": kind, "optional": dep.get("optional", False)})
        for kind in ["dependencies", "build-dependencies"]:
            collect(manifest.get(kind, {}), "normal" if kind == "dependencies" else "build")
            for target_spec in manifest.get("target", {}).values(): collect(target_spec.get(kind, {}), "normal" if kind == "dependencies" else "build")
        for dep in used_deps:
            if dep["kind"] == "dev": continue
            dn = dep.get("package") or dep["name"]
            same_name = [(n, v) for n, v in seed.items() if n == dn or n.startswith(dn + "@")]
            matching = [(n, v) for n, v in same_name if satisfies(v, dep["req"])]
            if matching:
                dk, dv = matching[0]
            else:
                records = metadata(dn)
                compatible = [r["vers"] for r in records if not r.get("yanked") and satisfies(r["vers"], dep["req"])]
                if not compatible: raise RuntimeError(f"Cannot resolve {dn} {dep['req']}")
                dv = max(compatible, key=version_key)
                dk = dn if dn not in seed or satisfies(seed[dn], dep["req"]) else f"{dn}@{dv}"
                seed[dk] = dv
            # Actual package directories are always name-version, so aliases are
            # only a bookkeeping device for multiple major versions in the seed.
            vendor_one((dn, dv))
            pending.append((dn, dv))
    config = ROOT / ".cargo/config.toml"
    config.write_text('[source.crates-io]\nreplace-with = "mint-vendored"\n\n[source.mint-vendored]\ndirectory = ".cargo/vendor"\n\n[net]\noffline = true\n')
    print("Sandbox source replacement configured (.cargo/vendor + .cargo/config.toml, both gitignored). Git-archive vendor copies are not represented as byte-identical crate archives. Delete .cargo/ to return to the committed Cargo.lock from crates.io.", flush=True)

if __name__ == "__main__":
    parser = argparse.ArgumentParser(); parser.add_argument("component", choices=["rust", "crates", "all"])
    args = parser.parse_args(); TMP.mkdir(parents=True, exist_ok=True)
    if args.component in ("rust", "all"): rust()
    if args.component in ("crates", "all"): crates()
