#!/usr/bin/env bash
# Builds naga-glue for wasm32 (release, opt-level z, lto) into target/wasm32-unknown-unknown/release/naga_glue.wasm.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/env.sh"
cd "$here/naga-glue"
CARGO_TARGET_DIR="$here/target" cargo build --release --target wasm32-unknown-unknown --lib
ls -l "$here/target/wasm32-unknown-unknown/release/naga_glue.wasm"
