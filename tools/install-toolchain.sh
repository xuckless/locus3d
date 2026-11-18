#!/usr/bin/env bash
# Installs the pinned Odin, wasm-ld (from LLVM) and wasm-opt (binaryen) into tools/toolchain/. Idempotent.
set -euo pipefail

# ---- Pins: the single place versions and checksums are recorded ----
ODIN_TAG="dev-2026-11a"
ODIN_URL="https://github.com/odin-lang/Odin/releases/download/${ODIN_TAG}/odin-linux-amd64-${ODIN_TAG}.tar.gz"
ODIN_SHA256="65c9f6e97d6f8a30930e151f270ce5aeaa98fe8b2ba49fe067394e2af04f7618"
# Odin of this release embeds LLVM 20.1.8; wasm-ld is taken from the matching LLVM release.
LLVM_VERSION="20.1.8"
LLVM_URL="https://github.com/llvm/llvm-project/releases/download/llvmorg-${LLVM_VERSION}/LLVM-${LLVM_VERSION}-Linux-X64.tar.xz"
LLVM_SHA256="1ead36b3dfcb774b57be530df42bec70ab2d239fbce9889447c7a29a4ddc1ae6"
BINARYEN_VERSION="version_133"
BINARYEN_URL="https://github.com/WebAssembly/binaryen/releases/download/${BINARYEN_VERSION}/binaryen-${BINARYEN_VERSION}-x86_64-linux.tar.gz"
BINARYEN_SHA256="2dc9c7813f5375db93d96ead4b78222fcc3e2677bbb832297af4797782a37489"
# ---------------------------------------------------------------------

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TC="$ROOT/tools/toolchain"
mkdir -p "$TC"

# fetch_extract <name> <url> <sha256> <dest> <tar flags...>: streams the archive, verifies its hash, extracts into <dest>.
fetch_extract() {
  local name="$1" url="$2" sha="$3" dest="$4"; shift 4
  local tmp="$TC/.$name.partial" got
  rm -rf "$tmp"; mkdir -p "$tmp"
  echo "installing $name from $url"
  got="$(curl -fsSL "$url" | tee >(tar -x -C "$tmp" "$@") | sha256sum | cut -d' ' -f1)"
  wait
  if [ "$got" != "$sha" ]; then echo "checksum mismatch for $name: got $got, want $sha" >&2; rm -rf "$tmp"; exit 1; fi
  rm -rf "$dest"; mv "$tmp" "$dest"
}

[ -x "$TC/odin/odin" ] && [ "$(cat "$TC/odin/.pin" 2>/dev/null)" = "$ODIN_SHA256" ] || {
  fetch_extract odin "$ODIN_URL" "$ODIN_SHA256" "$TC/odin" -z --strip-components=1
  echo "$ODIN_SHA256" > "$TC/odin/.pin"
}

[ -x "$TC/llvm/bin/wasm-ld" ] && [ "$(cat "$TC/llvm/.pin" 2>/dev/null)" = "$LLVM_SHA256" ] || {
  # Only lld is kept; the full LLVM tarball is ~2 GB and is streamed, never stored.
  fetch_extract llvm "$LLVM_URL" "$LLVM_SHA256" "$TC/llvm" -J --strip-components=1 --wildcards '*/bin/lld' '*/bin/wasm-ld'
  echo "$LLVM_SHA256" > "$TC/llvm/.pin"
}

[ -x "$TC/binaryen/bin/wasm-opt" ] && [ "$(cat "$TC/binaryen/.pin" 2>/dev/null)" = "$BINARYEN_SHA256" ] || {
  fetch_extract binaryen "$BINARYEN_URL" "$BINARYEN_SHA256" "$TC/binaryen" -z --strip-components=1
  echo "$BINARYEN_SHA256" > "$TC/binaryen/.pin"
}

# shellcheck source=env.sh
. "$ROOT/tools/env.sh"
odin version
wasm-ld --version
wasm-opt --version
