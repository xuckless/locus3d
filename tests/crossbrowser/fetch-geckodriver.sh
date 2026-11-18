#!/usr/bin/env bash
# Downloads the pinned static geckodriver (Linux x86_64) into tools/toolchain/geckodriver/ (gitignored, no sudo). Idempotent.
set -euo pipefail
VERSION=0.37.1
SHA256=e815130ea95983e162ae91843b48d3a3ce991735635fce83a647afde21e09f7e
dest="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/tools/toolchain/geckodriver"
if [ -x "$dest/geckodriver" ] && "$dest/geckodriver" --version | grep -q "$VERSION"; then echo "geckodriver $VERSION already installed"; exit 0; fi
mkdir -p "$dest"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL "https://github.com/mozilla/geckodriver/releases/download/v$VERSION/geckodriver-v$VERSION-linux64.tar.gz" -o "$tmp/gd.tgz"
echo "$SHA256  $tmp/gd.tgz" | sha256sum -c -
tar xzf "$tmp/gd.tgz" -C "$dest"
"$dest/geckodriver" --version | head -1
