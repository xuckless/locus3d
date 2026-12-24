#!/bin/sh
# Deletes the old builds of our own crates in every checkout: tools/clean-builds.sh [hours]. What is older than that, 3 if
# not given, goes. Each full build of the tests leaves about 35 GB, and cargo sweep does not know the directories that cargo
# makes now. The builds of other crates stay, as they are small and slow to make again. A checkout that builds or tests at
# the moment is left alone; cargo's own lock keeps a build from beginning meanwhile.
set -eu
minutes=$((${1:-3} * 60))
here=$(cd "$(dirname "$0")/.." && pwd)
git -C "$here" worktree list --porcelain | sed -n 's/^worktree //p' | while read -r checkout; do
  builds=$checkout/target/debug
  [ -e "$builds/.cargo-build-lock" ] || continue
  for test in $(pgrep -x cargo-nextest || true); do
    [ "$(readlink "/proc/$test/cwd")" != "$checkout" ] || { echo "$checkout: its tests run"; continue 2; }
  done
  flock -n "$builds/.cargo-build-lock" \
    find "$builds"/build/locus-* "$builds/incremental" -mindepth 1 -maxdepth 1 -type d -mmin "+$minutes" -exec rm -rf {} + \
    || { echo "$checkout: it builds"; continue; }
  echo "$checkout: $(du -sh "$builds" | cut -f1) left"
done
df -h "$here" | tail -1
