#!/usr/bin/env bash
# Builds the S2/S3/S5 spike module (debug + speed) for js_wasm32 over an imported shared memory, plus dist/memory.json.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/../../tools/env.sh"

# Memory limits are declared once here; the page reads them from dist/memory.json.
INITIAL_PAGES=256   # 16 MiB
MAXIMUM_PAGES=4096  # 256 MiB
PAGE=65536

LINK_FLAGS=(
  --import-memory --shared-memory
  "--initial-memory=$((INITIAL_PAGES * PAGE))" "--max-memory=$((MAXIMUM_PAGES * PAGE))"
  # A second instance needs its own stack and TLS block; these are hidden unless exported.
  --export=__stack_pointer --export=__wasm_init_tls --export=__tls_base --export=__tls_size --export=__tls_align
)
COMMON=(-target:js_wasm32 -no-entry-point -target-features:atomics,bulk-memory "-extra-linker-flags:${LINK_FLAGS[*]}")

# variant name -> optimisation flags
declare -A VARIANTS=(
  [debug]="-debug -o:none"
  [speed]="-o:speed"
)

mkdir -p "$HERE/dist"
for name in "${!VARIANTS[@]}"; do
  # shellcheck disable=SC2086
  odin build "$HERE/src" "${COMMON[@]}" ${VARIANTS[$name]} -out:"$HERE/dist/spike-$name.wasm"
  echo "built dist/spike-$name.wasm ($(stat -c %s "$HERE/dist/spike-$name.wasm") bytes)"
done
printf '{ "initialPages": %d, "maximumPages": %d }\n' "$INITIAL_PAGES" "$MAXIMUM_PAGES" > "$HERE/dist/memory.json"
