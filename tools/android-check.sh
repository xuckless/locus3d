#!/usr/bin/env bash
# Plays the runner on an Android device or emulator, by hand and never in CI:
#   tools/android-check.sh make <android|android-x86_64>   its APK; best while no emulator takes the memory
#   tools/android-check.sh <serial> [pictures]         installs and plays it; adb devices lists the serials
# Its scripts are the Rust ones of a new project, as TypeScript does not run there yet. Checks that fingers walk, turn and
# jump, and that the game goes on after it was put away. Pictures of what was seen go into the directory `pictures`.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
if [ "${1:-}" = make ]; then
  walk=$here/target/android/walk
  mkdir -p "$walk/scripts"
  cp -r "$here"/examples/runner/{input.json,scenes} "$walk"
  cp "$here"/crates/project/template/*.rs "$walk/scripts"
  sed -i 's/\.ts"/.rs"/' "$walk"/scenes/*.bsn
  target=${2:?for which target?}
  "$here/tools/player.sh" "$target"
  (cd "$here" && cargo build --workspace --bins)
  cd "$walk"
  exec "$here/target/debug/locus" package --target "$target" --trial --out "$here/target/android"
fi
serial=${1:?which device? adb devices lists them}
pictures=${2:-$here/target/android}
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
adb() { "$sdk/platform-tools/adb" -s "$serial" "$@"; }
game=dev.locus3d.game.walk
activity=$game/android.app.NativeActivity
mkdir -p "$pictures"

target=$(adb shell getprop ro.product.cpu.abi | sed 's/arm64-v8a/android/; s/^x86_64/android-x86_64/')
adb install -r "$here/target/android/walk-$target.apk"

# Sends one command to the engine and gives the value of its answer.
ask() {
  local line
  line=$(jq -cn --argjson command "$1" '{number: 1, command: $command}' | base64 -w0)
  adb shell "run-as $game sh -c '(echo $line | base64 -d; sleep 1) | toybox nc -U files/engine.sock'" |
    jq -c 'select(.answer) | .answer.result | if .Ok then .Ok.value else error(tostring) end'
}
# A number out of an entity's component.
number() { ask "{\"do\": \"get\", \"id\": $1}" | jq ".components.$2"; }
fail() { echo "FAILED: $1" >&2; exit 1; }
# Whether two numbers are not about the same.
differ() { jq -en "($1) - ($2) | fabs > 0.3" > /dev/null; }
picture() { adb exec-out screencap -p > "$pictures/$1.png"; }

adb shell am force-stop $game
adb shell am start -W -n $activity > /dev/null
for _ in $(seq 60); do
  [ "$(ask '{"do": "status"}' 2>/dev/null | jq '.tick > 30')" = true ] && break
  sleep 1
done
process=$(adb shell pidof $game) || fail "it does not run"
[ "$(ask '{"do": "scripts"}' | jq 'length == 3 and all(.state == "running")')" = true ] || fail "a script does not run"
picture start

read -r width height < <(adb shell wm size | tail -1 | sed 's/.* //; s/x/ /')
# The game lies on its side.
[ "$width" -gt "$height" ] || { side=$width; width=$height; height=$side; }
swipe() { adb shell input swipe $((width * $1 / 100)) $((height * $2 / 100)) $((width * $3 / 100)) $((height * $4 / 100)) "$5"; }

before=$(number 4 Orbit.yaw)
swipe 70 50 80 50 400
differ "$before" "$(number 4 Orbit.yaw)" || fail "a finger on the right does not turn the camera"
swipe 80 50 70 50 400
before=$(number 1 Transform.translation[2])
swipe 20 70 20 40 1500
differ "$before" "$(number 1 Transform.translation[2])" || fail "a finger on the left does not walk"
picture walked
# A jump lasts a second, so one may be over before it is asked for.
jumped=false
for _ in $(seq 10); do
  adb shell input tap $((width * 70 / 100)) $((height * 30 / 100))
  jumped=$(ask '{"do": "get", "id": 1}' | jq '.components.Stance.ground == null')
  [ "$jumped" = true ] && break
  sleep 1
done
[ "$jumped" = true ] || fail "a tap on the right does not jump"

for _ in 1 2 3; do
  adb shell input keyevent HOME
  sleep 2
  adb shell am start -n $activity > /dev/null 2>&1
  sleep 2
done
[ "$(adb shell pidof $game)" = "$process" ] || fail "it did not live through being put away"
before=$(ask '{"do": "status"}' | jq .tick)
differ "$before" "$(ask '{"do": "status"}' | jq .tick)" || fail "it stands still after being put away"
picture back
echo "all is well; pictures are in $pictures"
