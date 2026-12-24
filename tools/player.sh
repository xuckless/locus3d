#!/usr/bin/env bash
# Builds the program that plays finished games on a kind of machine, for `locus package`:
# tools/player.sh <linux|windows|android|android-x86_64> [directory of all players]
# It has no compilers and no cooker: `locus package` has done their work. Beside it go the notices of all that is in it.
# For Android it needs Rust's target and an SDK (ANDROID_HOME) with an NDK; for Windows a linker and the libraries of
# Visual Studio, so best a Windows machine.
set -euo pipefail
name=${1:?for which system?}
cd "$(dirname "$0")/.."
players=${2:-${CARGO_TARGET_DIR:-target}/players}
file=liblocus_engine.so
case $name in
  linux) target=x86_64-unknown-linux-gnu file=locus-player ;;
  windows) target=x86_64-pc-windows-msvc file=locus-player.exe ;;
  android) target=aarch64-linux-android ;;
  android-x86_64) target=x86_64-linux-android ;;
  *) echo "there is no system $name, only linux, windows, android and android-x86_64" >&2; exit 2 ;;
esac
# More of the engine's features, such as `dlss`: `locus package` goes by what is written of them.
features="player ${FEATURES:-}"
what=(-p locus-engine --no-default-features --features "$features")
built=${CARGO_TARGET_DIR:-target}/$target/player

case $target in
  *-android)
    sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
    ndk=$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 | sort -V | tail -1)
    bin=$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin
    clang=$bin/${target}31-clang
    under=${target//-/_}
    # All of C++ goes into the library, so that the APK needs no other.
    env "CC_$under=$clang" "CXX_$under=$clang++" "AR_$under=$bin/llvm-ar" "CXXSTDLIB_$under=c++_static" \
      "CARGO_TARGET_${under^^}_LINKER=$clang++" \
      cargo rustc "${what[@]}" --lib --crate-type cdylib --target "$target" --profile player -- \
      -C link-arg=-lc++abi -C link-arg=-Wl,-z,max-page-size=16384 \
      -C link-arg=-Wl,--pack-dyn-relocs=relr -C link-arg=-Wl,--icf=safe
    ;;
  *) cargo build "${what[@]}" --bin locus-player --target "$target" --profile player ;;
esac

out=$players/$target
mkdir -p "$out/notices"
cp "$built/$file" "$out/"
echo "$features" > "$out/features.txt"
cargo run -p locus-notices -- "$target" "$built" "${what[@]}" > "$out/notices/crates.txt"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$out/notices/rust.html"
cat LICENSE NOTICE THIRD_PARTY_NOTICES.md crates/engine/fonts/LICENSE > "$out/notices/engine.md"
echo "$out"
