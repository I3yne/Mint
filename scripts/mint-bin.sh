#!/usr/bin/env bash
# scripts/mint-bin.sh — resolve the workspace `mint` for the check scripts.
#
# Source this file; it is not run on its own. It sets `mint` to the absolute
# path of the binary this tree builds, building it first if needed (the same
# shape as D181 for the site checks). The checks must never silently run a
# `mint` found on PATH: a stale binary from an older round was once used by
# the gate and reported MINT0101/MINT0102 on a tree that compiles (Round 13
# follow-up, item 0; docs/DECISIONS.md D187).
#
# Resolution, in order:
#   1. An explicit override named in the environment — `MINT_BIN`, else `MINT`.
#      It must be an executable file; anything else is refused (exit 2), never
#      a silent fall-back to PATH.
#   2. The binary this tree builds: `$CARGO_TARGET_DIR/debug/mint` (default
#      `<repo>/target/debug/mint`), built with `cargo build --bin mint`. A
#      no-op build costs a moment on a warm cache and removes the stale-binary
#      failure mode instead of detecting it by mtime.
#   3. Otherwise: exit 2, naming the stale PATH `mint` — its path and version —
#      when there is one, so the fix is obvious.
#
# stdout is kept clean; cargo prints to stderr.

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
_mint_exe="mint"
if [[ "${OS:-}" == "Windows_NT" ]]; then _mint_exe="mint.exe"; fi

_override=""; _override_name=""
if [[ -n "${MINT_BIN:-}" ]]; then _override="$MINT_BIN"; _override_name="MINT_BIN";
elif [[ -n "${MINT:-}" ]]; then _override="$MINT"; _override_name="MINT"; fi

if [[ -n "$_override" ]]; then
  if [[ ! -f "$_override" || ! -x "$_override" ]]; then
    echo "mint-bin: $_override_name is set to '$_override', which is not an executable file; refusing to fall back to PATH" >&2
    exit 2
  fi
  mint="$_override"
  mint_source="override"
  echo "mint-bin: $_override_name is set; the checks will use $mint" >&2
else
  if ! cargo build --manifest-path "$ROOT/Cargo.toml" --bin mint; then
    _stale=$(command -v mint || true)
    if [[ -n "$_stale" ]]; then
      _version=$("$_stale" --version 2>&1 | head -n 1 || true)
      echo "mint-bin: could not build the workspace mint (see the cargo output above)." >&2
      echo "mint-bin: a 'mint' on PATH was found at $_stale (${_version:-version unknown}) and was NOT used." >&2
      echo "mint-bin: fix the build, or set MINT_BIN=<path> to name a different binary explicitly." >&2
    else
      echo "mint-bin: could not build the workspace mint (see the cargo output above); no 'mint' is on PATH either." >&2
      echo "mint-bin: fix the build, or set MINT_BIN=<path> to name a binary explicitly." >&2
    fi
    exit 2
  fi
  mint="$CARGO_TARGET_DIR/debug/$_mint_exe"
  mint_source="tree"
fi
unset _override _override_name _stale _version _mint_exe
