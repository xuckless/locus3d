#!/bin/sh
# Runs rustc through sccache in one of a few places that all checkouts share, so that several agents that build at once
# never start more compilers than the machine has memory for. tools/agent-limits.sh puts it to use.
slots=${LOCUS_RUSTC_SLOTS:-6}
places=${XDG_RUNTIME_DIR:?}/locus-rustc
# A server of its own: the shared one would run the compilers outside the memory limit of who asked for them. A cache of
# its own for all checkouts: Bevy and Parallax alone nearly fill the usual one, and other projects push them out of it.
export SCCACHE_SERVER_PORT=4227 SCCACHE_DIR="$HOME/.cache/sccache-locus3d" SCCACHE_CACHE_SIZE=40G
# Cargo builds Parallax incrementally, as it comes by path, and what is built so can't be cached. Nobody changes it here.
case " $* " in
  *"/parallax-locus3d/"*.rs\ *)
    flag=
    for argument; do
      shift
      case $argument in
        -C) flag=-C ;;
        incremental=*) flag= ;;
        *) set -- "$@" $flag "$argument"; flag= ;;
      esac
    done
    ;;
esac
mkdir -p "$places"
while :; do
  slot=1
  while [ "$slot" -le "$slots" ]; do
    exec 9>"$places/$slot"
    if flock -n 9; then
      # Not handed on, or the server that this may start would keep the place.
      sccache "$@" 9>&-
      exit
    fi
    slot=$((slot + 1))
  done
  sleep 0.1
done
