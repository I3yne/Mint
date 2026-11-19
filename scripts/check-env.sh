#!/usr/bin/env bash
# Shared by the Linux checks: prefer the caller's pinned PATH, with the optional
# local installer directory as a fallback. No sandbox paths are required.
_mint_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
if ! command -v cargo >/dev/null 2>&1 && [[ -f "$_mint_root/tools/env.sh" ]]; then
  source "$_mint_root/tools/env.sh"
fi
export PATH="$PATH:$_mint_root/tools"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$_mint_root/target}"
unset _mint_root
