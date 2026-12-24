#!/bin/sh
# Keeps Trek's build output from filling the disk (what goes, and what never does:
# script/lib/sweep-builds.py).
#
#   script/sweep-builds.sh                  # a dry run: says what would go, deletes nothing
#   script/sweep-builds.sh --apply          # deletes it
#   script/sweep-builds.sh --cap 40         # GiB for every target together (45)
#   script/sweep-builds.sh --install-agent  # runs it with --apply every night at 4:15 (macOS)
#   script/sweep-builds.sh --uninstall-agent
#
# --apply holds the build lock, waiting up to TREK_SWEEP_LOCK_WAIT seconds (7200) for it: skipping
# whenever a build ran meant a busy Mac was hardly ever swept. A dry run needs no lock.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
LOCK="${TREK_CARGO_LOCK:-/tmp/trek-cargo.lock}"
LABEL=dev.trek.sweep-builds
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
KEPT="$HOME/Library/Application Support/dev.trek.sweep-builds"
LOG="$HOME/Library/Logs/trek-sweep-builds.log"

case "${1:-}" in
  --install-agent)
    [ "$(uname -s)" = Darwin ] || { echo "sweep-builds: the nightly run is a LaunchAgent, for a Mac" >&2; exit 64; }
    repo=$(git -C "$here" worktree list --porcelain | sed -n '1s/^worktree //p')
    # A copy, so the nightly run doesn't depend on which branch a checkout is on.
    mkdir -p "$KEPT/lib" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs"
    cp "$here/sweep-builds.sh" "$KEPT/"
    cp "$here/lib/sweep-builds.py" "$here/lib/target-dir.sh" "$KEPT/lib/"
    [ ! -f "$PLIST" ] || [ -f "$KEPT/replaced.plist" ] || cp "$PLIST" "$KEPT/replaced.plist"
    python3 - "$PLIST" "$LABEL" "$KEPT/sweep-builds.sh" "$repo" "$LOG" <<'PY'
import plistlib, sys
path, label, script, repo, log = sys.argv[1:]
with open(path, "wb") as f:
    plistlib.dump({
        "Label": label,
        "ProgramArguments": ["/bin/sh", script, "--apply", "--repo", repo],
        "EnvironmentVariables": {"PATH": "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"},
        "StartCalendarInterval": {"Hour": 4, "Minute": 15},
        "RunAtLoad": False, "LowPriorityIO": True, "Nice": 10,
        "StandardOutPath": log, "StandardErrorPath": log,
    }, f)
PY
    launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
    launchctl bootstrap "gui/$(id -u)" "$PLIST"
    echo "Every night at 4:15: $KEPT/sweep-builds.sh --apply --repo $repo (log: $LOG)"
    exit ;;
  --uninstall-agent)
    launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
    rm -f "$PLIST"
    echo "The nightly run is off."
    exit ;;
esac

# The shared folder, whatever one build was told to use.
shared=$(unset CARGO_TARGET_DIR TREK_RELEASE_BUILD; sh "$here/lib/target-dir.sh")
set -- python3 "$here/lib/sweep-builds.py" --shared "$shared" "$@"
apply=
for arg in "$@"; do [ "$arg" != --apply ] || apply=yes; done
[ -n "$apply" ] || exec "$@"

date '+%F %T sweep'
wait="${TREK_SWEEP_LOCK_WAIT:-7200}"
if command -v lockf >/dev/null 2>&1; then
  exec lockf -k -t "$wait" "$LOCK" "$@"
elif command -v flock >/dev/null 2>&1; then
  exec flock -E 75 -w "$wait" "$LOCK" "$@"
fi
exec "$@"
