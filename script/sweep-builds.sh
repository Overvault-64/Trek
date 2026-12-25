#!/bin/sh
# Keeps Trek's build output from filling the disk (what goes, and what never does:
# script/lib/sweep-builds.py).
#
#   script/sweep-builds.sh                  # a dry run: says what would go, deletes nothing
#   script/sweep-builds.sh --apply          # deletes it
#   script/sweep-builds.sh --cap 40         # GiB for every target together (45)
#   script/sweep-builds.sh --install-agent  # every hour, but only when over the cap (macOS)
#   script/sweep-builds.sh --print-agent    # the LaunchAgent that would be installed
#   script/sweep-builds.sh --uninstall-agent
#
# --apply holds the build lock, waiting up to TREK_SWEEP_LOCK_WAIT seconds (7200) for it. A dry run
# needs no lock. The hourly run (--apply --scheduled) measures first and takes no lock while the
# total is under the cap; over it, it waits up to 50 minutes for a build, and else leaves it to the
# next hour. It keeps the TREK_CARGO_LOCK, TREK_SHARED_TARGET and TREK_SWEEP_LOCK_WAIT it was
# installed with: launchd starts it without the shell's own.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
LOCK="${TREK_CARGO_LOCK:-/tmp/trek-cargo.lock}"
LABEL=dev.trek.sweep-builds
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
KEPT="$HOME/Library/Application Support/dev.trek.sweep-builds"
LOG="$HOME/Library/Logs/trek-sweep-builds.log"

agent() { # the LaunchAgent, as a property list
  repo=$(git -C "$here" worktree list --porcelain | sed -n '1s/^worktree //p')
  python3 - "$LABEL" "$KEPT/sweep-builds.sh" "$repo" "$LOG" <<'PY'
import os, plistlib, sys
label, script, repo, log = sys.argv[1:]
env = {"PATH": "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"}
for name in ("TREK_CARGO_LOCK", "TREK_SHARED_TARGET"):
    if os.environ.get(name):
        env[name] = os.path.abspath(os.environ[name])  # launchd starts it in /
if os.environ.get("TREK_SWEEP_LOCK_WAIT"):
    env["TREK_SWEEP_LOCK_WAIT"] = os.environ["TREK_SWEEP_LOCK_WAIT"]
plistlib.dump({
    "Label": label,
    "ProgramArguments": ["/bin/sh", script, "--apply", "--scheduled", "--repo", repo],
    "EnvironmentVariables": env,
    "StartCalendarInterval": {"Minute": 15},
    "RunAtLoad": False, "LowPriorityIO": True, "Nice": 10,
    "StandardOutPath": log, "StandardErrorPath": log,
}, sys.stdout.buffer)
PY
}

case "${1:-}" in
  --print-agent)
    agent
    exit ;;
  --install-agent)
    [ "$(uname -s)" = Darwin ] || { echo "sweep-builds: the hourly run is a LaunchAgent, for a Mac" >&2; exit 64; }
    # A copy, so the hourly run doesn't depend on which branch a checkout is on.
    mkdir -p "$KEPT/lib" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs"
    launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
    cp "$here/sweep-builds.sh" "$KEPT/"
    cp "$here/lib/sweep-builds.py" "$here/lib/target-dir.sh" "$KEPT/lib/"
    [ ! -f "$PLIST" ] || [ -f "$KEPT/replaced.plist" ] || cp "$PLIST" "$KEPT/replaced.plist"
    agent > "$KEPT/agent.plist"
    mv "$KEPT/agent.plist" "$PLIST"
    launchctl bootstrap "gui/$(id -u)" "$PLIST"
    echo "Every hour, when over the cap: $KEPT/sweep-builds.sh (log: $LOG)"
    echo "Lock: $LOCK; shared folder: $(unset CARGO_TARGET_DIR TREK_RELEASE_BUILD; sh "$here/lib/target-dir.sh")"
    exit ;;
  --uninstall-agent)
    launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
    rm -f "$PLIST"
    echo "The hourly run is off."
    exit ;;
esac

# The shared folder, whatever one build was told to use.
shared=$(unset CARGO_TARGET_DIR TREK_RELEASE_BUILD; sh "$here/lib/target-dir.sh")
set -- python3 "$here/lib/sweep-builds.py" --shared "$shared" "$@"
apply='' scheduled=''
for arg in "$@"; do
  case "$arg" in
    --apply) apply=yes ;;
    --scheduled) scheduled=yes ;;
  esac
done
[ -n "$apply" ] || exec "$@"

wait="${TREK_SWEEP_LOCK_WAIT:-7200}"
date '+%F %T sweep'
if [ -n "$scheduled" ]; then
  wait="${TREK_SWEEP_LOCK_WAIT:-3000}"
  checked=0
  "$@" --check || checked=$?
  case "$checked" in
    0) ;;
    3) exit 0 ;; # under the cap
    *) exit "$checked" ;;
  esac
fi
status=0
if command -v lockf >/dev/null 2>&1; then
  lockf -k -s -t "$wait" "$LOCK" "$@" || status=$?
elif command -v flock >/dev/null 2>&1; then
  flock -E 75 -w "$wait" "$LOCK" "$@" || status=$?
else
  exec "$@"
fi
if [ "$status" -eq 75 ]; then
  echo "sweep-builds: a build held the lock for $wait s; nothing was deleted"
  [ -z "$scheduled" ] || exit 0 # the next hour's
fi
exit "$status"
