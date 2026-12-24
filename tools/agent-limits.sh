#!/bin/sh
# Run once in a terminal where agents are to work, before they start. All that this terminal runs may then take 18 GB at
# most (LOCUS_MEMORY, in bytes or with K, M, G), without swap; the kernel ends the largest process when it is more. All
# checkouts of this repository share the places of tools/rustc-slot.sh.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
group=/sys/fs/cgroup$(sed -n 's/^0:://p' /proc/self/cgroup)
case $group in
  */terminal-* | *.scope) ;;
  *) echo "$group is not a group of this terminal alone; run in: systemd-run --user --scope sh" >&2; exit 1 ;;
esac
echo "${LOCUS_MEMORY:-18G}" > "$group/memory.max"
echo 0 > "$group/memory.swap.max"

exclude=$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)/info/exclude
grep -qx '/.cargo/' "$exclude" 2>/dev/null || echo '/.cargo/' >> "$exclude"
git -C "$here" worktree list --porcelain | sed -n 's/^worktree //p' | while read -r checkout; do
  mkdir -p "$checkout/.cargo"
  cat > "$checkout/.cargo/config.toml" <<END
# Made by tools/agent-limits.sh.
[build]
jobs = 6
rustc-wrapper = "$here/tools/rustc-slot.sh"
# Lines in backtraces are enough. All that a debugger wants is most of the memory and the disk a build takes.
[profile.dev]
debug = "line-tables-only"
END
done
echo "memory: $(cat "$group/memory.max") bytes, in use $(cat "$group/memory.current")"
