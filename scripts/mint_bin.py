"""Shared resolution of the workspace `mint` binary for the Python checks.

Policy (Round 13 follow-up, item 0; docs/DECISIONS.md D187): a check never
silently uses a `mint` found on PATH — a stale binary from an older round was
once used by the gate and reported MINT0101/MINT0102 on a tree that compiles.
Resolution order:

1. An explicit override in the environment (`MINT_BIN`, else `MINT`); it must
   be an executable file or the resolution fails. Callers pass their own
   override variable name (e.g. mint-snapshot's --mint) separately.
2. The binary this tree builds: `$CARGO_TARGET_DIR/debug/mint` (default
   `<repo>/target/debug/mint`).
3. Otherwise the resolution fails and `explain_missing()` reports the stale
   PATH `mint` — its path and version — as NOT used, or says there is none.

Nothing here consults PATH for the binary to run; PATH is only read to report
the stale one.
"""

import os
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def exe_name() -> str:
    return "mint.exe" if os.name == "nt" else "mint"


def tree_candidates() -> list[Path]:
    exe = exe_name()
    candidates: list[Path] = []
    target = os.environ.get("CARGO_TARGET_DIR")
    if target:
        candidates.append(Path(target) / "debug" / exe)
    candidates.append(ROOT / "target" / "debug" / exe)
    return candidates


def explicit_override(*env_vars: str) -> Path | None:
    """The caller-chosen binary, or None when no override is set.

    Raises SystemExit when an override is set but does not name an executable
    file — an explicit choice that cannot be honoured is an error, never a
    silent fall-back to PATH.
    """
    for var in env_vars or ("MINT_BIN", "MINT"):
        value = os.environ.get(var)
        if value:
            path = Path(value)
            if path.is_file() and os.access(path, os.X_OK):
                return path
            raise SystemExit(
                f"{var} is set to {value!r}, which is not an executable file; refusing to fall back to PATH"
            )
    return None


def tree_mint() -> Path | None:
    """The workspace binary if it exists, else None."""
    for candidate in tree_candidates():
        if candidate.is_file():
            return candidate
    return None


def path_mint() -> str | None:
    """The `mint` on PATH (only read to report it, never to run it)."""
    return shutil.which("mint")


def mint_version(exe: str) -> str:
    try:
        result = subprocess.run(
            [exe, "--version"], capture_output=True, text=True, timeout=10
        )
        first = (result.stdout + result.stderr).strip().splitlines()
        return first[0] if first else "version unknown"
    except Exception:
        return "version unknown"


def explain_missing(env_vars: str = "MINT_BIN/MINT") -> str:
    """The message for when neither an override nor the tree binary exists."""
    tree = " or ".join(str(candidate) for candidate in tree_candidates())
    stale = path_mint()
    if stale:
        return (
            f"no workspace `mint` at {tree}.\n"
            f"a 'mint' on PATH was found at {stale} ({mint_version(stale)}) and is NOT used.\n"
            f"build this tree's compiler with `cargo build -p mint-cli`, or set {env_vars}=<path> to name one explicitly."
        )
    return (
        f"no workspace `mint` at {tree}, and no 'mint' on PATH.\n"
        f"build this tree's compiler with `cargo build -p mint-cli`, or set {env_vars}=<path> to name one explicitly."
    )


def find_mint(*env_vars: str) -> str | None:
    """The workspace binary, the explicit override, or None (never PATH)."""
    override = explicit_override(*env_vars)
    if override is not None:
        return str(override)
    tree = tree_mint()
    return str(tree) if tree is not None else None


def require_mint(*env_vars: str) -> str:
    """find_mint() or SystemExit with the stale-naming message."""
    found = find_mint(*env_vars)
    if found is None:
        raise SystemExit(explain_missing("/".join(env_vars) or "MINT_BIN/MINT"))
    return found
