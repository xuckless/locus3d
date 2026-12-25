#!/bin/sh
# Runs a program that ends when it takes too much memory, and nothing else with it: tools/capped.sh <GB> <program> [arguments]
# Without a limit of its own, a program that runs away has the system end whatever is near, such as the terminal it was
# started in with all that runs there, or stops the machine by swapping. All that we start is in one slice, which has a limit too,
# so that many small ones can't do it either. The engine has this script in it and starts itself by it.
set -eu
most=$1
shift
# In it already, by one that called this one. Or no systemd, as in a container: then there is only the program.
if grep -qs locus3d.slice /proc/self/cgroup || ! [ -S "${XDG_RUNTIME_DIR:-}/systemd/private" ] || ! command -v systemd-run >/dev/null; then
  exec "$@"
fi
# A game that a person plays or edits goes before all else that we run, and is not in the way of the limit for that.
if [ "${LOCUS_FIRST:-}" = yes ]; then
  exec systemd-run --user --scope --quiet --collect --slice=locus3dgame.slice -p CPUWeight=1000 -p IOWeight=1000 -p "MemoryMax=${most}G" -p MemorySwapMax=0 "$@"
fi
# What everything else on the machine keeps: 9 GB, or half of a small one.
total=$(awk '/^MemTotal/ { gb = int($2 / 1048576); print (gb > 18 ? gb - 9 : int((gb + 1) / 2)) }' /proc/meminfo)
systemctl --user set-property --runtime locus3d.slice "MemoryMax=${total}G" MemorySwapMax=0 CPUWeight=20 IOWeight=20
exec systemd-run --user --scope --quiet --collect --slice=locus3d.slice -p "MemoryMax=${most}G" -p MemorySwapMax=0 "$@"