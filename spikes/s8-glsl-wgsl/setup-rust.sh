#!/usr/bin/env bash
# Installs a project-local Rust toolchain (rustup + wasm32 target) into tools/toolchain/rust. Never touches ~/.cargo or ~/.rustup.
set -euo pipefail
RUST_VERSION=1.100.0
root="$(cd "$(dirname "$0")/../.." && pwd)"
R="$root/tools/toolchain/rust"
export RUSTUP_HOME="$R/rustup" CARGO_HOME="$R/cargo"
if [ -x "$CARGO_HOME/bin/rustc" ] && "$CARGO_HOME/bin/rustc" --version | grep -q "$RUST_VERSION"; then echo "rust $RUST_VERSION already installed"; exit 0; fi
mkdir -p "$R" "$root/tools/toolchain/dl-rustup"
curl -sSf -o "$root/tools/toolchain/dl-rustup/rustup-init" https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
chmod +x "$root/tools/toolchain/dl-rustup/rustup-init"
"$root/tools/toolchain/dl-rustup/rustup-init" -y --no-modify-path --profile minimal --default-toolchain "$RUST_VERSION" -t wasm32-unknown-unknown
