#!/usr/bin/env bash
# Runs a heavy job, such as a build, the tests or an emulator, when there is room for it: tools/heavy.sh cargo build ...
# All checkouts share the slots, so agents may start jobs whenever they like: the ones too many wait here. Each job has a
# memory limit of its own, and all together have one too, so that a greedy one ends and the person's session does not.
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
# Without systemd, as in a container, only the queue is left.
systemctl --user show-environment >/dev/null 2>&1 || exec "$@"
# The slice has to be there before it takes a limit.
systemctl --user set-property --runtime locus3d.slice "MemoryMax=$((slots * each))G" MemorySwapMax=0
exec systemd-run --user --scope --quiet --collect --slice=locus3d.slice \
  -p "MemoryMax=${each}G" -p MemorySwapMax=0 -p CPUWeight=30 nice -n 5 "$@"
