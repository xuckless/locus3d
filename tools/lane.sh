#!/usr/bin/env bash
# Lanes: one checkout and one branch for each agent, so that many work at once and none sees another's half-done files.
#   tools/lane.sh new <name>    makes ../locus3d-<name> from the branch `next`, with the builds that are there already
#   tools/lane.sh land          in a lane: takes it into `next`, if the two together still compile
#   tools/lane.sh list          the lanes, and what each has that `next` has not
#   tools/lane.sh drop <name>   removes a lane that has landed
# Nothing is pushed here: `next` goes to `main` with the owner's word.
set -euo pipefail
here=$(git rev-parse --show-toplevel)
common=$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)
lanes=$(dirname "$common")/..

checkout_of() { git -C "$here" worktree list --porcelain | awk -v b="branch refs/heads/$1" '/^worktree /{w=substr($0,10)} $0==b{print w}'; }
clean() { [ -z "$(git -C "$1" status --porcelain)" ] || { echo "$1 has changes that are not committed" >&2; exit 1; }; }
next=$(checkout_of next)

case "${1:-}" in
new)
  name=${2:?a name}
  lane=$(realpath "$lanes")/locus3d-$name
  git -C "$here" worktree add -b "lane/$name" "$lane" next
  # On btrfs, XFS and APFS this takes no room until something changes. Without it each lane compiles Bevy again.
  if [ -d "$next/target/debug" ]; then
    mkdir -p "$lane/target"
    flock "$next/target/debug/.cargo-build-lock" cp -a --reflink=auto "$next/target/debug" "$lane/target/"
  fi
  echo "$lane"
  ;;
land)
  branch=$(git -C "$here" branch --show-current)
  case "$branch" in lane/*) ;; *) echo "land is for a lane; this is ${branch:-no branch}" >&2; exit 1 ;; esac
  clean "$here"
  # One lands after the other, so each is checked with all before it.
  exec 8>"$common/locus-land"
  flock 8
  clean "$next"
  git -C "$here" merge --no-edit next || { echo "settle the conflicts here, commit, and land again" >&2; exit 1; }
  # In one checkout for all, which has looked at every crate before: a lane of its own would begin with Bevy.
  landing=$(realpath "$lanes")/locus3d-landing
  [ -e "$landing" ] || git -C "$here" worktree add --detach "$landing" next
  git -C "$landing" checkout --quiet --detach "$branch"
  cd "$landing"
  cargo fmt --all --check
  # Not the libraries alone: a command that is new here and a list of all commands there meet in a test.
  tools/heavy.sh cargo check --workspace --all-targets
  git -C "$next" merge --ff-only "$branch"
  ;;
list)
  git -C "$here" for-each-ref --format='%(refname:short)' refs/heads/lane | while read -r branch; do
    lane=$(checkout_of "$branch")
    echo "$branch: $(git -C "$here" rev-list --count "next..$branch") commits to land, $([ -z "$lane" ] || git -C "$lane" status --porcelain | wc -l) files changed"
  done
  ;;
drop)
  name=${2:?a name}
  lane=$(checkout_of "lane/$name")
  # Both refuse what would lose work.
  git -C "$next" merge-base --is-ancestor "lane/$name" next || { echo "lane/$name has not landed" >&2; exit 1; }
  git -C "$here" worktree remove "$lane"
  git -C "$next" branch -d "lane/$name"
  ;;
*)
  sed -n '2,8s/^# \{0,1\}//p' "$0" >&2
  exit 2
  ;;
esac
