#!/usr/bin/env bash
# Fetches the pinned read-only reference checkouts (three r187, wamr3d) into ref/. Idempotent. Never execute anything inside ref/.
set -euo pipefail

# ---- Pins ----
THREE_URL="https://github.com/mrdoob/three.js.git"
THREE_TAG="r187"
WAMR3D_URL="https://github.com/aymen94/wamr3d.git"
WAMR3D_SHA="a5b347390afe8ebd3b0fbf84252e7003043b06b1"
# --------------

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REF="$ROOT/ref"
mkdir -p "$REF"

if [ "$(git -C "$REF/three" describe --tags --exact-match 2>/dev/null || true)" != "$THREE_TAG" ]; then
  rm -rf "$REF/three"
  git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$THREE_TAG" "$THREE_URL" "$REF/three"
fi

if [ "$(git -C "$REF/wamr3d" rev-parse HEAD 2>/dev/null || true)" != "$WAMR3D_SHA" ]; then
  rm -rf "$REF/wamr3d"
  git init --quiet "$REF/wamr3d"
  git -C "$REF/wamr3d" fetch --quiet --depth 1 "$WAMR3D_URL" "$WAMR3D_SHA"
  git -C "$REF/wamr3d" checkout --quiet --detach FETCH_HEAD
fi

echo "three  $(git -C "$REF/three" describe --tags --exact-match)"
echo "wamr3d $(git -C "$REF/wamr3d" rev-parse HEAD)"
