#!/usr/bin/env bash
# Size table: raw / wasm-opt -Oz / gzip -9 / brotli -q 11 for each candidate binary, plus the minified TS glue.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
. "$here/env.sh"
mkdir -p "$here/work/sizes"
row() { # name file
  local n="$1" f="$2" o="$here/work/sizes/$(basename "$1" | tr -c 'A-Za-z0-9\n' _).opt.wasm"
  wasm-opt -Oz --all-features "$f" -o "$o" 2>/dev/null || cp "$f" "$o"
  printf '%-28s raw=%9d  wasm-opt=%9d  gzip=%9d  brotli=%9d\n' "$n" "$(stat -c%s "$f")" "$(stat -c%s "$o")" "$(gzip -9c "$o" | wc -c)" "$(brotli -q 11 -c "$o" | wc -c)"
}
row "naga-glue (ours, glsl-in+wgsl-out)" "$here/target/wasm32-unknown-unknown/release/naga_glue.wasm"
row "naga-wasm npm 30.2.0" "$here/work/npm/naga-wasm/package/dist/wasm/naga_bg.wasm"
row "glslang-wasm npm 1.1.1" "$here/work/npm/glslang-wasm/package/dist/glslang.wasm"
row "naga-wasi-cli npm 0.1.0 (WASI)" "$here/work/npm/naga-wasi-cli/package/wasi/naga.wasm"
row "@webgpu/glslang 0.0.15 (2020)" "$here/work/npm/_webgpu_glslang/package/dist/web-devel/glslang.wasm"
E="$(ls -d "$here"/../../node_modules/.pnpm/esbuild@*/node_modules/esbuild/bin/esbuild | head -1)"
"$E" "$here/glue/translate.ts" --bundle --minify --format=esm --outfile="$here/work/sizes/glue.min.js" --log-level=error
printf '%-28s raw=%9d  gzip=%9d  brotli=%9d\n' "TS glue (minified, esbuild)" "$(stat -c%s "$here/work/sizes/glue.min.js")" "$(gzip -9c "$here/work/sizes/glue.min.js" | wc -c)" "$(brotli -q 11 -c "$here/work/sizes/glue.min.js" | wc -c)"
