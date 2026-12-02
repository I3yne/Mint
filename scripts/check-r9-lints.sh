#!/usr/bin/env bash
# Round 9 M4: the runtime lints, on code Mint built, in Lune. One build per
# level (`allow`, `warn`, `deny`, `forbid`, and the defaults), then a release
# build, then the `forbid` conflict and what `mint lints` and `mint explain`
# print.
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-env.sh"
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/mint-bin.sh"
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
fail() { echo "check-r9-lints: $*" >&2; exit 1; }

# A copy of the fixture with the `lint.` lines of one configuration.
project() {
  local dir="$tmp/$1"; shift
  mkdir -p "$dir"
  cp -R "$ROOT/tests/fixtures/r9-lints/." "$dir/"
  rm -rf "$dir/out" "$dir/.mint"
  python3 - "$dir/mint.config" "$ROOT" "$@" <<'PY_CONFIG'
from pathlib import Path
import shutil, sys
p = Path(sys.argv[1]); root = Path(sys.argv[2])
s = p.read_text().replace('analyzer = tools/luau-lsp', 'analyzer = ' + shutil.which('luau-lsp')).replace('definitions = spikes/analyze/globalTypes.d.luau', 'definitions = ' + str(root / 'spikes/analyze/globalTypes.d.luau'))
p.write_text(s + ''.join(line + '\n' for line in sys.argv[3:]))
PY_CONFIG
}
project default
project allow 'lint.double-destroy-pooled = allow' 'lint.use-after-destroy = allow' 'lint.MINT2103 = allow' 'lint.slow-startup-phase = allow'
project warn 'lint.double-destroy-pooled = warn' 'lint.MINT2102 = warn' 'lint.reentrant-changed = warn' 'lint.slow-startup-phase = warn'
project deny 'lint.memory = deny' 'lint.lifecycle = deny'
project forbid 'lint.memory = forbid' 'lint.lifecycle = forbid'

for level in default allow warn deny forbid; do
  "$mint" build "$tmp/$level" --target lune --mode debug >"$tmp/build.log" 2>&1 || { cat "$tmp/build.log" >&2; fail "the $level project does not build"; }
  status=0
  (cd "$tmp/$level" && MINT_TEST_LEVEL="$level" lune run run.luau >"$tmp/stdout.log" 2>"$tmp/stderr.log") || status=$?
  cat "$tmp/stdout.log"
  # Every check of the run passed when its last line says so. Lune exits with
  # a failure when a thread raised, which is what `deny` asks MINT2103 to do.
  grep -q "^r9-lints ($level): [0-9]* checks passed$" "$tmp/stdout.log" || { cat "$tmp/stderr.log" >&2; fail "the $level run failed"; }
  # MINT2103 is raised in the thread of the Changed handler, so the engine
  # prints it: once, with the .mint line of the write, exactly when the level
  # raises. Nothing else is printed as an error at any level.
  raised=$(grep -c '^out/shared/Gauge:8: \[MINT2103\] Mint: suppressed reentrant LevelChanged$' "$tmp/stderr.log" || true)
  others=$(grep -c 'MINT2[0-9][0-9][0-9]' "$tmp/stderr.log" || true)
  case $level in
    deny|forbid) [[ $raised == 1 && $others == 1 ]] || { cat "$tmp/stderr.log" >&2; fail "$level: MINT2103 was not raised once in the handler"; } ;;
    *) [[ $status == 0 && ! -s "$tmp/stderr.log" ]] || { cat "$tmp/stderr.log" >&2; fail "$level: something was printed as an error"; } ;;
  esac
done

# A level changes the generated text of a class, so it must not be served
# from the build cache: the same directory rebuilt with another level.
python3 - "$tmp/default/mint.config" <<'PY_CACHE'
from pathlib import Path
import sys
p = Path(sys.argv[1])
p.write_text(p.read_text() + 'lint.double-destroy-pooled = allow\nlint.use-after-destroy = allow\nlint.MINT2103 = allow\nlint.slow-startup-phase = allow\n')
PY_CACHE
"$mint" build "$tmp/default" --target lune --mode debug >/dev/null 2>&1
(cd "$tmp/default" && MINT_TEST_LEVEL=allow lune run run.luau) | sed 's/^/rebuilt after a level change: /'

# Release: no level applies. The checks that exist only in a debug build are
# absent, and the lines that a release build prints are the ones from before
# Round 9, without a code.
"$mint" build "$tmp/deny" --target lune --mode release >/dev/null 2>&1
(cd "$tmp/deny" && MINT_TEST_LEVEL=release lune run run.luau)
if grep -rlE 'MINT21[0-9][0-9]|Parent\.Explain|/Explain"' "$tmp/deny/out" | grep -v '/Mint/Mint.luau$\|/Mint/Object.luau$'; then fail "release output names a runtime lint outside the two modules that carry the inert calls"; fi

# The Roblox build in both modes: the modules with the lint line, in its debug
# form and in its release form, and the classes whose reports were rewritten,
# pass both solvers.
for mode in debug release; do
  "$mint" build "$tmp/deny" --mode "$mode" >/dev/null 2>&1
  rojo sourcemap "$tmp/deny/default.project.json" -o "$tmp/map.json" >/dev/null
  files=("$tmp/deny/out/shared/Mint/Object.luau" "$tmp/deny/out/shared/Mint/Mint.luau" "$tmp/deny/out/shared/Bullet.luau" "$tmp/deny/out/shared/Enemy.luau" "$tmp/deny/out/shared/Gauge.luau" "$tmp/deny/out/shared/Slow.luau")
  if [[ $mode == debug ]]; then
    files+=("$tmp/deny/out/shared/Mint/Explain.luau")
    grep -qF 'local lint = require(script.Parent.Explain).lint -- [mint:lint-hook]' "$tmp/deny/out/shared/Mint/Object.luau" || fail "debug Object is not wired to Explain.lint"
  fi
  for solver in true false; do
    status=0
    (cd "$tmp/deny"; luau-lsp analyze --platform=roblox --defs="$ROOT/spikes/analyze/globalTypes.d.luau" --sourcemap "$tmp/map.json" --formatter=gnu --flag:LuauSolverV2="$solver" "${files[@]}") >"$tmp/analyze" 2>&1 || status=$?
    diagnostics=$(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" | grep -v '/Mint/vendor/' || true)
    if [[ -n "$diagnostics" || ( "$status" -ne 0 && -z $(grep -E ':[0-9]+\.[0-9]+(-[0-9]+\.[0-9]+)?: ' "$tmp/analyze" || true) ) ]]; then echo "analyze, $mode, new solver $solver:" >&2; cat "$tmp/analyze" >&2; exit 1; fi
  done
done

# `forbid` cannot be lowered: a line for one lint below a forbidden category
# fails the build, names the line, and nothing is written.
project lowered 'lint.memory = forbid' 'lint.use-after-destroy = allow'
status=0
"$mint" build "$tmp/lowered" --target lune --mode debug >"$tmp/lowered.log" 2>&1 || status=$?
[[ $status -ne 0 ]] || fail "lowering a forbidden runtime lint did not fail the build"
grep -q 'MINT0007' "$tmp/lowered.log" || { cat "$tmp/lowered.log" >&2; fail "the failure is not MINT0007"; }
grep -q 'lint.use-after-destroy = allow' "$tmp/lowered.log" || { cat "$tmp/lowered.log" >&2; fail "the failure does not name the line"; }
grep -q 'mint.config:11' "$tmp/lowered.log" || { cat "$tmp/lowered.log" >&2; fail "the failure is not located at the line"; }
[[ ! -e "$tmp/lowered/out" ]] || fail "the failed build wrote output"

# An inline comment cannot name a runtime lint.
project inline
python3 - "$tmp/inline/src/Enemy.mint" <<'PY_INLINE'
from pathlib import Path
import sys
p = Path(sys.argv[1])
p.write_text(p.read_text().replace('var hp: number = 100', 'var hp: number = 100 -- mint:allow(use-after-destroy, "the owner is gone")'))
PY_INLINE
status=0
"$mint" build "$tmp/inline" --target lune --mode debug >"$tmp/inline.log" 2>&1 || status=$?
[[ $status -ne 0 ]] || fail "an inline allow of a runtime lint was accepted"
grep -q 'MINT0005' "$tmp/inline.log" && grep -q 'is a runtime lint' "$tmp/inline.log" && grep -q 'src/Enemy.mint:2' "$tmp/inline.log" || { cat "$tmp/inline.log" >&2; fail "the inline failure is not MINT0005 at the comment"; }

# `mint lints`: the runtime lints are listed with stage `runtime` and the
# level and setting of the project.
(cd "$tmp/forbid" && "$mint" lints) >"$tmp/lints.txt"
(cd "$tmp/forbid" && "$mint" lints --message-format json) >"$tmp/lints.json"
python3 - "$tmp/lints.txt" "$tmp/lints.json" "$ROOT/data/lints.json" <<'PY_LINTS'
import json, sys
text = open(sys.argv[1]).read()
listed = json.load(open(sys.argv[2]))
registry = [lint for lint in json.load(open(sys.argv[3]))['lints'] if lint['stage'] == 'runtime']
assert len(registry) == 14, len(registry)
rows = listed['lints'] if isinstance(listed, dict) else listed
by_code = {row['code']: row for row in rows}
for lint in registry:
    row = by_code[lint['code']]
    assert row['stage'] == 'runtime', row
    expected = 'forbid' if lint['category'] in ('memory', 'lifecycle') else lint['default']
    assert row['level'] == expected, (row, expected)
    lines = [line for line in text.splitlines() if lint['code'] in line and lint['name'] in line]
    assert len(lines) == 1, (lint['code'], lines)
    assert 'runtime' in lines[0] and expected in lines[0], lines[0]
assert not any(row['stage'] == 'runtime' and not row['code'].startswith('MINT21') for row in rows)
print(f"mint lints: {len(registry)} runtime lints listed with stage runtime and the project's levels")
PY_LINTS

# `mint explain`: each runtime lint has an entry that says what a release
# build does and gives possible causes, not a fix.
for code in MINT2101 MINT2102 MINT2103 MINT2104 MINT2105 MINT2106 MINT2107 MINT2108 MINT2109 MINT2110 MINT2111 MINT2112 MINT2113 MINT2114; do
  "$mint" explain "$code" >"$tmp/explain.txt"
  grep -q 'A release build' "$tmp/explain.txt" || { cat "$tmp/explain.txt" >&2; fail "$code: no sentence about release builds"; }
  grep -qi 'possible causes' "$tmp/explain.txt" || { cat "$tmp/explain.txt" >&2; fail "$code: no possible causes"; }
  grep -q 'category' "$tmp/explain.txt" || { cat "$tmp/explain.txt" >&2; fail "$code: the lint line is missing"; }
done
echo "check-r9-lints: passed"
