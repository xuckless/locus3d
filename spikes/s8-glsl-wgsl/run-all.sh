#!/usr/bin/env bash
# Reproduces every number in README.md. Run from anywhere; needs network once (rustup, crates.io, npm) and `pnpm install` + playwright chromium.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
"$here/setup-rust.sh"; "$here/fetch-candidates.sh"; "$here/build.sh"
cd "$root"
run() { npx tsx "$here/scripts/$1" "${@:2}"; }
run capture-three.ts                 # corpus/three/*.glsl from real three r187 (ground truth, optional: files are committed)
run run-corpus.ts                    # out/naga/results.json
run validate-browser.ts naga         # real WebGPU verdicts
run try-glue-with-other-backends.ts  # out/naga-wasm-npm, out/glslang+naga-spv
run validate-browser.ts naga-wasm-npm
run validate-browser.ts 'glslang+naga-spv'
run try-glslang-path.ts              # glslang -> naga spv-in without glue
run error-quality.ts
run instantiate-time.ts
"$here/scripts/sizes.sh"
