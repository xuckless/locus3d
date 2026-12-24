#!/bin/sh
# Runs rustc in one of a few places that all checkouts share, so that several agents that build at once never start more
# compilers than the machine has memory for. tools/agent-limits.sh puts it to use. Without sccache: its server throttles
# by itself, and shares little between checkouts, as crates such as serde have the path of their target directory in them.
slots=${LOCUS_RUSTC_SLOTS:-6}
# Not XDG_RUNTIME_DIR, which tests set to a directory of their own.
places=/run/user/$(id -u)/locus-rustc
mkdir -p "$places"
while :; do
  slot=1
  while [ "$slot" -le "$slots" ]; do
    exec 9>"$places/$slot"
    if flock -n 9; then
      # The place is free again when rustc ends, however it ends.
      exec "$@"
    fi
    slot=$((slot + 1))
  done
  sleep 0.1
done
