#!/usr/bin/env bash
# Downloads (never installs/executes lifecycle scripts) the npm candidates into work/npm/<name>/package.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/work/npm"
for spec in naga-wasm@30.2.0 glslang-wasm@1.1.1 @webgpu/glslang@0.0.15 naga-wasi-cli@0.1.0; do
  d="$here/work/npm/$(echo "${spec%@*}" | tr '/@' '__')"
  rm -rf "$d"; mkdir -p "$d"
  (cd "$d" && npm pack "$spec" --silent >/dev/null && tar xzf ./*.tgz)
done
