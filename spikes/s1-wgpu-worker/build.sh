#!/usr/bin/env bash
# Builds spikes/s1-wgpu-worker/triangle.wasm for js_wasm32. Usage: build.sh [--release]. Also copies the two vendor JS files next to it.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/../../tools/env.sh"
OUT="$HERE/triangle.wasm"
FLAGS=(-target:js_wasm32 -out:"$OUT" -extra-linker-flags:"--export-table")
if [ "${1:-}" = "--release" ]; then
  odin build "$HERE" "${FLAGS[@]}" -o:speed
  # --all-features enables compact imports, which Chrome stable rejects: disable explicitly.
  wasm-opt -O3 --all-features --disable-compact-imports "$OUT" -o "$OUT"
else
  odin build "$HERE" "${FLAGS[@]}" -debug -o:none
fi
# Vendor JS is served as-is from the toolchain; copied (gitignored) so the page can fetch it.
mkdir -p "$HERE/vendor"
cp "$ODIN_ROOT/core/sys/wasm/js/odin.js" "$ODIN_ROOT/vendor/wgpu/wgpu.js" "$HERE/vendor/"
echo "built $OUT ($(stat -c %s "$OUT") bytes)"
