#!/usr/bin/env bash
# Puts the Parallax the editor is built with beside this repository, until a release has what we need (Cargo.toml).
set -euo pipefail
commit=bf147518
dir=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)/../parallax-locus3d
[ -e "$dir" ] || git clone https://github.com/xuckless/parallax "$dir"
git -C "$dir" cat-file -e "$commit^{commit}" 2>/dev/null || git -C "$dir" fetch origin
git -C "$dir" checkout --quiet --detach "$commit"
"$dir/scripts/apply-patches.sh"
