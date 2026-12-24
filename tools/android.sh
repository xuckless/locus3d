#!/usr/bin/env bash
# Makes an APK of a project, signed for trying out: tools/android.sh <project> [x86_64|aarch64] [scene]
# The engine is built as a library that a NativeActivity loads, so there is no Java and no Gradle. The project's files are
# its assets, with textures cooked for phones and Rust scripts compiled; the engine unpacks them (crates/engine/src/unpack.rs).
# Needs Rust's target <arch>-linux-android and an SDK (ANDROID_HOME) with an NDK, build-tools 35 or later and a platform.
# PROFILE=release for a build to give away; LOCUS_ENGINE for an engine that cooks, else that is built too.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
project=$(cd "${1:?which project?}" && pwd)
arch=${2:-aarch64}
scene=${3:-scenes/main.bsn}
profile=${PROFILE:-dev}
# So that adb gets at the files and the commands of a game that is tried out, and never of one that is given away.
debuggable=true
[ "$profile" != release ] || debuggable=false
# Android 12.
least=31

case $arch in
  x86_64) abi=x86_64 ;;
  aarch64) abi=arm64-v8a ;;
  *) echo "there is no architecture $arch, only x86_64 and aarch64" >&2; exit 2 ;;
esac
[ -e "$project/$scene" ] || { echo "the project has no $scene" >&2; exit 2; }

sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
newest() { find "$sdk/$1" -mindepth 1 -maxdepth 1 | sort -V | tail -1; }
tools=$(newest build-tools)
platform=$(newest platforms)
bin=$(newest ndk)/toolchains/llvm/prebuilt/linux-x86_64/bin

cd "$here"
target=$arch-linux-android
under=${target//-/_}
# All of C++ goes into the library, so that it needs no other in the APK.
env "CC_$under=$bin/$target$least-clang" "CXX_$under=$bin/$target$least-clang++" "AR_$under=$bin/llvm-ar" \
  "CXXSTDLIB_$under=c++_static" "CARGO_TARGET_${under^^}_LINKER=$bin/$target$least-clang++" \
  cargo rustc -p locus-engine --lib --crate-type cdylib --target "$target" --profile "$profile" -- \
  -C link-arg=-lc++abi -C link-arg=-Wl,-z,max-page-size=16384
engine=${LOCUS_ENGINE:-}
if [ -z "$engine" ]; then
  cargo build --workspace --bin locus-engine
  engine=$here/target/debug/locus-engine
fi
(cd "$project" && "$engine" --cook android)

name=$(basename "$project" | tr '[:upper:]' '[:lower:]' | tr -c 'a-z0-9\n' _)
out=$here/target/android
stage=$out/stage
rm -rf "$stage"
mkdir -p "$stage/assets/project" "$stage/lib/$abi"
"$bin/llvm-strip" -o "$stage/lib/$abi/liblocus_engine.so" \
  "target/$target/${profile/#dev/debug}/liblocus_engine.so"

# Nothing hidden but what was made for phones, and not the inputs that someone chose here.
(
  cd "$project"
  find . -name '.?*' -prune -o -name node_modules -prune -o -name target -prune -o -name input.user.json -o -path ./saves -prune -o -type f -print
  find .locus/cooked/astc -type f 2>/dev/null || true
  find .locus/rust/target/wasm32-unknown-unknown/release -maxdepth 1 -name '*.wasm' 2>/dev/null || true
) | sed 's|^\./||' | sort > "$out/paths"
{
  echo "$scene"
  (cd "$project" && tr '\n' '\0' < "$out/paths" | xargs -0 -r sha256sum)
} > "$stage/assets/files"
(cd "$project" && tr '\n' '\0' < "$out/paths" | xargs -0 -r cp --parents -t "$stage/assets/project")

# The activity is told of changes, as a new one for each would start the game again.
cat > "$out/AndroidManifest.xml" <<END
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="dev.locus3d.game.$name"
    android:versionCode="1" android:versionName="1">
  <uses-sdk android:minSdkVersion="$least" android:targetSdkVersion="35" />
  <uses-feature android:name="android.hardware.vulkan.version" android:version="0x401000" android:required="true" />
  <application android:label="$(basename "$project")" android:hasCode="false" android:debuggable="$debuggable"
      android:extractNativeLibs="false" android:allowBackup="false">
    <activity android:name="android.app.NativeActivity" android:exported="true" android:launchMode="singleTask"
        android:screenOrientation="sensorLandscape" android:theme="@android:style/Theme.NoTitleBar.Fullscreen"
        android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|keyboard|keyboardHidden|navigation|uiMode|density|locale|layoutDirection|fontScale|colorMode|touchscreen|mcc|mnc">
      <meta-data android:name="android.app.lib_name" android:value="locus_engine" />
      <meta-data android:name="android.app.func_name" android:value="locus_activity" />
      <intent-filter>
        <action android:name="android.intent.action.MAIN" />
        <category android:name="android.intent.category.LAUNCHER" />
      </intent-filter>
    </activity>
  </application>
</manifest>
END
apk=$out/$name-$arch.apk
rm -f "$out/loose.apk" "$apk"
"$tools/aapt2" link -o "$out/loose.apk" --manifest "$out/AndroidManifest.xml" -I "$platform/android.jar"
(cd "$stage" && zip -qr "$out/loose.apk" assets && zip -qr0 "$out/loose.apk" lib)
"$tools/zipalign" -P 16 4 "$out/loose.apk" "$apk"
# The key, and its password, that every debug build has: it proves nothing.
key=$out/debug.keystore
[ -e "$key" ] || keytool -genkeypair -keystore "$key" -storepass android -alias debug -keyalg RSA -keysize 2048 \
  -validity 10000 -dname "CN=Android Debug" 2>/dev/null
"$tools/apksigner" sign --ks "$key" --ks-pass pass:android "$apk"
rm -rf "$stage" "$out/loose.apk"
echo "$apk"
