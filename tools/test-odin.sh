#!/usr/bin/env bash
# Runs `odin test` (native target) for every Odin test package under tests/odin/; exits non-zero on any failure.
# Tests live in their own packages: _test.odin files inside an engine package would be compiled into the wasm build.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
. "$ROOT/tools/env.sh"

status=0
while IFS= read -r dir; do
  echo "== odin test ${dir#"$ROOT/"}"
  odin test "$dir" -vet -strict-style || status=1
done < <(find "$ROOT/tests/odin" -name '*_test.odin' -printf '%h\n' | sort -u)
exit $status
