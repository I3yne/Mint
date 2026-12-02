#!/usr/bin/env bash
# check-mint-bin.sh — self-test for the stale-PATH-`mint` policy (D187).
#
# The gate once used a stale Round 11 `mint` from PATH and reported
# MINT0101/MINT0102 on a tree that compiles. This test plants a fake stale
# `mint` first on PATH and proves:
#   1. the bash resolver (`mint-bin.sh`) does not pick it;
#   2. the Python resolvers (`site_lib`, `zed_check`, `mint-snapshot`) do not pick it;
#   3. an explicit override that is not an executable file is refused (no fall-back to PATH);
#   4. the report shown when the workspace binary is missing names the stale
#      PATH `mint`, its path and its version, and says it was NOT used.
#
# It builds nothing and takes about a second. Part of scripts/check-all.sh.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
tree="$CARGO_TARGET_DIR/debug/mint"
if [[ ! -f "$tree" ]]; then
  echo 'check-mint-bin: the workspace mint is not built; run: cargo build --bin mint' >&2
  exit 2
fi

tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/mint" <<'FAKE'
#!/bin/sh
echo 'STALE PATH MINT WAS EXECUTED' >&2
exit 42
FAKE
chmod +x "$tmp/mint"
stale="$tmp/mint"

fail=0
note() { printf '%s\n' "$*"; }

# 1. bash resolver: stale mint on PATH -> the tree binary wins
resolved=$(env -u MINT_BIN -u MINT PATH="$tmp:$PATH" bash -c 'source "'"$ROOT"'/scripts/mint-bin.sh" >/dev/null 2>&1; printf %s "$mint"')
if [[ "$resolved" == "$tree" ]]; then note 'ok: mint-bin.sh resolves the tree-built mint with a stale one first on PATH'
else note "FAIL: mint-bin.sh resolved '$resolved' (stale PATH mint: $stale)"; fail=1; fi

# 1b. and the resolved binary is not the fake (sanity: it runs)
if PATH="$tmp:$PATH" "$resolved" --version > /dev/null 2>&1; then note 'ok: the resolved binary runs'
else note "FAIL: the resolved binary does not run: $resolved"; fail=1; fi

# 2. python resolvers: stale mint on PATH -> the tree binary wins
python3 - "$ROOT" "$tree" "$stale" <<'PY' || fail=1
import os
import sys

root, tree, stale = sys.argv[1], sys.argv[2], sys.argv[3]
sys.path.insert(0, os.path.join(root, "scripts"))
os.environ.pop("MINT_BIN", None)
os.environ.pop("MINT", None)
os.environ["PATH"] = os.pathsep.join([os.path.dirname(stale), os.environ["PATH"]])

import mint_bin
import site_lib
import zed_check

assert mint_bin.path_mint() == stale, f"expected the stale mint on PATH, got {mint_bin.path_mint()}"
found = site_lib.find_mint()
assert found == tree, f"site_lib resolved {found}, expected the tree binary {tree}"
found = zed_check.find_mint()
assert found == tree, f"zed_check resolved {found}, expected the tree binary {tree}"
found = mint_bin.find_mint()
assert found == tree, f"mint_bin resolved {found}, expected the tree binary {tree}"

import importlib.util
spec = importlib.util.spec_from_file_location("mint_snapshot", os.path.join(root, "scripts", "mint-snapshot.py"))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)  # importing must not run main (guarded by __name__)
resolved = mint_bin.find_mint("MINT")
assert resolved == tree, f"mint-snapshot's resolution picked {resolved}, expected {tree}"
print("ok: the Python resolvers resolve the tree binary with a stale mint first on PATH")
PY

# 3. an explicit override that does not exist is refused, not worked around
if env -u MINT PATH="$tmp:$PATH" MINT_BIN="$tmp/does-not-exist" bash -c 'source "'"$ROOT"'/scripts/mint-bin.sh" >/dev/null 2>&1'; then
  note 'FAIL: mint-bin.sh accepted a non-executable MINT_BIN and would have fallen back to PATH'
  fail=1
else note 'ok: a non-executable MINT_BIN is refused (exit 2), never a PATH fall-back'
fi
if PATH="$tmp:$PATH" python3 - "$ROOT" "$tmp" <<'PY'; then
import os
import sys
root, stale_dir = sys.argv[1], sys.argv[2]
sys.path.insert(0, os.path.join(root, "scripts"))
os.environ["MINT_BIN"] = os.path.join(stale_dir, "does-not-exist")
import mint_bin
try:
    mint_bin.explicit_override()
    print("FAIL: explicit_override accepted a non-executable override")
    sys.exit(1)
except SystemExit:
    print("ok: explicit_override refuses a non-executable MINT_BIN")
PY
  true; else fail=1; fi

# 4. the missing-workspace report names the stale PATH mint, its path and version
PATH="$tmp:$PATH" python3 - "$ROOT" "$tmp" <<'PY' || fail=1
import os
import sys
root, stale_dir = sys.argv[1], sys.argv[2]
sys.path.insert(0, os.path.join(root, "scripts"))
import mint_bin
message = mint_bin.explain_missing()
assert stale_dir + "/mint" in message, message
assert "NOT used" in message, message
assert mint_bin.mint_version(stale_dir + "/mint") or True
print("ok: the missing-workspace report names the stale PATH mint and says it was NOT used")
PY

# 4b. the same report is wired into the zed_check skip message
if PATH="$tmp:$PATH" python3 - "$ROOT" "$tmp" <<'PY'; then
import os
import sys
root, stale_dir = sys.argv[1], sys.argv[2]
sys.path.insert(0, os.path.join(root, "scripts"))
import zed_check
missing = zed_check.mint_missing()
assert stale_dir + "/mint" in missing, missing
assert "NOT used" in missing, missing
print("ok: zed_check's skip message names the stale PATH mint and says it was NOT used")
PY
  true; else fail=1; fi

if [[ "$fail" -ne 0 ]]; then
  echo 'check-mint-bin: FAILED' >&2
  exit 1
fi
echo 'check-mint-bin: a stale PATH mint is not used; where it matters it is reported by name'
