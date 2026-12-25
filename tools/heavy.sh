#!/usr/bin/env bash
# Runs a heavy job, such as a build, the tests or an emulator, when there is room for it: tools/heavy.sh cargo build ...
# All checkouts share the slots, so agents may start jobs whenever they like: the ones too many wait here. One that takes too
# much memory ends by itself (capped.sh).
set -euo pipefail
[ $# -gt 0 ] || { echo "usage: tools/heavy.sh <command> [arguments]" >&2; exit 2; }
# One in another, as when a script that is run by this one calls it.
[ -z "${LOCUS_HEAVY:-}" ] || exec "$@"

each=${LOCUS_HEAVY_GB:-10}   # of a job. Linking the tests of the engine takes the most
keep=9                       # for everything else on the machine
total=$(awk '/^MemTotal/ { print int($2 / 1048576) }' /proc/meminfo)
slots=$(((total - keep) / each))
[ "$slots" -ge 1 ] || slots=1
locks=${XDG_RUNTIME_DIR:-/tmp}/locus3d-heavy
mkdir -p "$locks"

told=
while :; do
  for slot in $(seq "$slots"); do
    exec 9>"$locks/$slot"
    flock -n 9 && break 2
  done
  [ -n "$told" ] || echo "heavy.sh: all $slots slots are taken; waiting" >&2
  told=yes
  sleep 2
done

export LOCUS_HEAVY=$slot
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-$(($(nproc) / slots > 10 ? 10 : ($(nproc) + slots - 1) / slots))}
# sccache compiles in a server of its own, which would be outside of every limit. So there is one inside, for these jobs only.
if command -v sccache >/dev/null && [ -S "${XDG_RUNTIME_DIR:-}/systemd/private" ]; then
  export SCCACHE_SERVER_PORT=4236
  # It fails when it runs already.
  systemd-run --user --quiet --collect --unit=locus3d-sccache --slice=locus3d.slice -p OOMPolicy=continue \
    --setenv=SCCACHE_SERVER_PORT=$SCCACHE_SERVER_PORT --setenv=SCCACHE_START_SERVER=1 --setenv=SCCACHE_NO_DAEMON=1 \
    "$(command -v sccache)" 2>/dev/null && sleep 1 || true
fi
exec "$(dirname "$0")/capped.sh" "$each" nice -n 5 "$@"
