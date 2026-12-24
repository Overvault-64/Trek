#!/bin/sh
# Prints the folder this checkout's cargo output goes to. Every script asks here, so the main
# checkout and its worktrees share one folder on a Mac, instead of some 25 GB each:
#
#   CARGO_TARGET_DIR when set; else, on a Mac outside CI, ~/Library/Caches/Trek/target.nosync
#   (TREK_SHARED_TARGET names another); else target, as cargo has it.
#
# A release build (TREK_RELEASE_BUILD=1) keeps to target: script/release.sh reads its symbols there.
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  echo "$CARGO_TARGET_DIR"
elif [ -z "${CI:-}" ] && [ "${TREK_RELEASE_BUILD:-}" != 1 ] && [ "$(uname -s)" = Darwin ]; then
  echo "${TREK_SHARED_TARGET:-$HOME/Library/Caches/Trek/target.nosync}"
else
  echo target
fi
