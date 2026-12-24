#!/bin/sh
# Runs a build, then copies what it made out of the target folder, for script/cargo-locked to do
# both under one lock: once the lock is free, another checkout's build may replace the files.
#
#   TREK_BUILT_TO=<folder> TREK_BUILT="debug/trek debug/trek-mcp" script/cargo-locked build ...
#
# TREK_BUILT names files in the target folder; each is copied into TREK_BUILT_TO by its own name.
set -eu
to=$TREK_BUILT_TO
built=$TREK_BUILT
unset TREK_BUILT_TO TREK_BUILT # a build inside this one keeps nothing
"$@"
mkdir -p "$to"
for file in $built; do
  from="${CARGO_TARGET_DIR:-target}/$file"
  # A clone where the disk has them (a Mac), which takes no room; else a plain copy.
  cp -c -p "$from" "$to/" 2>/dev/null || cp -p "$from" "$to/"
done
