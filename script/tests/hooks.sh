#!/usr/bin/env bash
# Tests for what keeps agents out of each other's way on a shared machine: the build lock
# (script/cargo-locked), the pre-push hook's use of it and its early return for a push that only
# deletes, Claude Code's Stop hook (script/hooks/claude-stop.py), and the check's reading of every
# failed test file (trek-dev). A stand-in cargo answers, so nothing compiles and it takes seconds,
# on the Mac's bash 3.2, on Linux, and in Git Bash on Windows (where there is no lock to take):
#
#   bash script/tests/hooks.sh
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fails=0
same() { # what, actual, expected
  if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: got '$2', wanted '$3'"; fails=$((fails + 1)); fi
}
has() { # what, text, the part it must hold
  case "$2" in *"$3"*) echo "ok    $1" ;; *) echo "FAIL  $1: no '$3' in '$2'"; fails=$((fails + 1)) ;; esac
}

# A cargo that says what it was asked and with which settings, and can fail, or stay until a file
# appears (a build that has the lock for as long as the test wants).
mkdir -p "$WORK/bin"
cat > "$WORK/bin/cargo" <<'EOF'
#!/bin/sh
echo "cargo $*" >> "$CALLS"
echo "cargo $* jobs=${CARGO_BUILD_JOBS:-unset} incremental=${CARGO_INCREMENTAL:-unset}"
if [ -n "${FAKE_CARGO_UNTIL:-}" ]; then
  while [ ! -e "$FAKE_CARGO_UNTIL" ]; do sleep 0.2; done
fi
exit "${FAKE_CARGO_EXIT:-0}"
EOF
chmod +x "$WORK/bin/cargo"
export CALLS="$WORK/calls" TREK_CARGO_LOCK="$WORK/build.lock"
export PATH="$WORK/bin:$PATH"
unset CI CARGO_BUILD_JOBS CARGO_INCREMENTAL TREK_CARGO_MIN_FREE_GB TREK_CARGO_LOCK_WAIT CARGO_TARGET_DIR
locked="$ROOT/script/cargo-locked"
if command -v lockf >/dev/null 2>&1 || command -v flock >/dev/null 2>&1; then locks=yes; else locks=no; fi
echo "      (a lock to take here: $locks)"
building() { # a build named $1 takes the lock and keeps it until `built`
  rm -f "$WORK/built"
  FAKE_CARGO_UNTIL="$WORK/built" "$locked" build -p "$1" >/dev/null &
  build=$!
  tries=0
  until grep -q -- "-p $1" "$CALLS" 2>/dev/null || [ "$tries" -ge 100 ]; do sleep 0.2; tries=$((tries + 1)); done
}
built() { : > "$WORK/built"; wait "$build"; }

# --- script/cargo-locked
cd "$ROOT"
if [ "$locks" = yes ]; then
  same "cargo gets its arguments and the shared machine's settings" "$("$locked" check -p trek-words)" "cargo check -p trek-words jobs=6 incremental=0"
  same "settings already made are kept" "$(CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=1 "$locked" build)" "cargo build jobs=2 incremental=1"
  same "in CI the jobs are the runner's own" "$(CI=true "$locked" build)" "cargo build jobs=unset incremental=0"
  has "a full disk is refused, and says how to make room" "$(TREK_CARGO_MIN_FREE_GB=1000000 "$locked" build 2>&1)" "trim first (./bin/agent-cli disk)"
  same "with no build" "$(TREK_CARGO_MIN_FREE_GB=1000000 "$locked" build >/dev/null 2>&1; echo $?)" 1
  same "but not in CI, whose runners are small" "$(CI=true TREK_CARGO_MIN_FREE_GB=1000000 "$locked" build >/dev/null 2>&1; echo $?)" 0
  same "nor when the refusal is turned off" "$(TREK_CARGO_MIN_FREE_GB=0 "$locked" build >/dev/null 2>&1; echo $?)" 0
else
  same "with no lock to take, cargo runs as it is" "$("$locked" check -p trek-words)" "cargo check -p trek-words jobs=unset incremental=unset"
fi
same "cargo's exit is the script's" "$(FAKE_CARGO_EXIT=101 "$locked" test >/dev/null 2>&1; echo $?)" 101
same "no arguments is a usage error" "$("$locked" >/dev/null 2>&1; echo $?)" 64

if [ "$locks" = yes ]; then
  # Two at once: the first has the lock, the second gives up after its wait and says so.
  : > "$CALLS"
  building first
  second=$(TREK_CARGO_LOCK_WAIT=1 "$locked" build -p second 2>&1)
  same "a second build gives up after its wait, with 75" "$?" 75
  same "naming the build that has the lock" "${second##*: }" "cargo build -p first); run this again"
  TREK_CARGO_LOCK_WAIT=30 "$locked" build -p third >/dev/null 2>&1 &
  third=$!
  sleep 1
  same "a third waits for it" "$(tr '\n' ',' < "$CALLS")" "cargo build -p first,"
  built
  wait "$third"
  same "and runs once the first is done" "$?" 0
  same "one at a time, and the second never started cargo" "$(tr '\n' ',' < "$CALLS")" "cargo build -p first,cargo build -p third,"

  # A command that already holds the lock (the old habit, `lockf -k <lock> <command>`, or this
  # script's own cargo starting it again) must not wait for itself.
  if command -v lockf >/dev/null 2>&1; then
    outer() { lockf -k "$TREK_CARGO_LOCK" "$@"; }
  else
    outer() { flock "$TREK_CARGO_LOCK" "$@"; }
  fi
  same "under the lock already: cargo at once" "$(TREK_CARGO_LOCK_WAIT=1 outer "$locked" build -p inside 2>&1)" "cargo build -p inside jobs=6 incremental=0"
  printf '#!/bin/sh\nsh -c '"'"'"$0" build -p deep'"'"' "$1"\n' > "$WORK/bin/deeper"
  chmod +x "$WORK/bin/deeper"
  same "and two shells further down" "$(TREK_CARGO_LOCK_WAIT=1 outer deeper "$locked" 2>&1)" "cargo build -p deep jobs=6 incremental=0"
  same "a shell that only names the lock holds nothing" "$(building other; TREK_CARGO_LOCK_WAIT=1 sh -c ": lockf $TREK_CARGO_LOCK ; \"\$0\" build -p outside" "$locked" >/dev/null 2>&1; echo $?; built)" 75
fi

# --- script/lib/own-sources.py: checkouts that share a target folder. The stand-in cargo does what
# matters of the real one: it builds a crate again only when a source is newer than what it built.
if [ "$locks" = yes ] && command -v python3 >/dev/null 2>&1; then
  mkdir -p "$WORK/fresh" "$WORK/shared"
  cat > "$WORK/fresh/cargo" <<'EOF'
#!/bin/sh
for crate in $*; do
  out="$CARGO_TARGET_DIR/$crate"
  if [ ! -f "$out" ] || [ -n "$(find "crates/$crate" -type f -newer "$out")" ]; then
    : > "$out.new"
    mkdir -p "$CARGO_TARGET_DIR/debug/.fingerprint/$crate"
    : > "$CARGO_TARGET_DIR/debug/.fingerprint/$crate/invoked.timestamp"
    cat "crates/$crate/lib.rs" > "$out.text"
    if [ -n "${EDIT:-}" ]; then sleep 1; echo "$EDIT" > "crates/$crate/lib.rs"; fi
    mv "$out.new" "$out"
    echo "$crate" >> "$CARGO_TARGET_DIR/built"
  fi
  printf '%s=%s ' "$crate" "$(cat "$out.text")"
done
EOF
  chmod +x "$WORK/fresh/cargo"
  checkout() { # name, what crate one holds, what crate two holds
    mkdir -p "$WORK/$1/crates/one" "$WORK/$1/crates/two" "$WORK/$1/script/lib"
    cp "$locked" "$WORK/$1/script/"
    cp "$ROOT/script/lib/own-sources.py" "$WORK/$1/script/lib/"
    echo "$2" > "$WORK/$1/crates/one/lib.rs"
    echo "$3" > "$WORK/$1/crates/two/lib.rs"
    touch -t 202601010000 "$WORK/$1/crates/one/lib.rs" "$WORK/$1/crates/two/lib.rs"
    git -C "$WORK/$1" init -q
    git -C "$WORK/$1" add -A
  }
  in_shared() { (cd "$WORK/$1" && shift && PATH="$WORK/fresh:$PATH" CARGO_TARGET_DIR="$WORK/shared" script/cargo-locked "$@" 2>&1); }
  checkout a a1 same
  checkout b b1 same
  checkout c a1 c2
  same "a first build is this checkout's" "$(in_shared a one two)" "one=a1 two=same "
  same "the next checkout's isn't the first one's" "$(in_shared b one two)" "one=b1 two=same "
  same "and what both have alike is built once" "$(tr '\n' ' ' < "$WORK/shared/built")" "one two one "
  same "back in the first, its own again" "$(in_shared a one)" "one=a1 "
  same "a third, whose other crate differs" "$(in_shared c two)" "two=c2 "
  same "a crate only that one built since isn't taken for the first's" "$(in_shared a two)" "two=same "
  same "nor the first's for the third's" "$(in_shared c one two)" "one=a1 two=c2 "
  echo a2 > "$WORK/a/crates/one/lib.rs"
  same "an edit not yet committed counts" "$(in_shared a one)" "one=a2 "
  same "and stays out of the others" "$(in_shared c one)" "one=a1 "
  echo a3 > "$WORK/a/crates/one/lib.rs"
  EDIT=a4 in_shared a one >/dev/null
  same "an edit made while it built stays out of the others too" "$(in_shared c one)" "one=a1 "
  same "and is built next in its own" "$(in_shared a one)" "one=a4 "
  (cd "$WORK/b" && CARGO_TARGET_DIR="$WORK/shared" "$WORK/fresh/cargo" two >/dev/null; echo b2 > crates/two/lib.rs; CARGO_TARGET_DIR="$WORK/shared" "$WORK/fresh/cargo" two >/dev/null)
  same "nor is what cargo built by itself taken for this one's" "$(in_shared a two)" "two=same "
  same "cargo's exit is still the script's" "$(CARGO_TARGET_DIR="$WORK/shared" FAKE_CARGO_EXIT=101 "$locked" test >/dev/null 2>&1; echo $?)" 101
fi

# --- script/hooks/pre-push. Its site check is python3's: a stand-in says yes, the hook's order is
# what is under test.
mkdir -p "$WORK/hookbin"
printf '#!/bin/sh\necho "python3 $*" >> "$CALLS"\n' > "$WORK/hookbin/python3"
chmod +x "$WORK/hookbin/python3"
hook() { (PATH="$WORK/hookbin:$PATH" TREK_CARGO_LOCK_WAIT=1 "$ROOT/script/hooks/pre-push" origin https://example.invalid/trek.git); }
zeros=0000000000000000000000000000000000000000
sha=1111111111111111111111111111111111111111

: > "$CALLS"
out=$(printf '(delete) %s refs/heads/gone %s\n' "$zeros" "$sha" | hook 2>&1; echo "exit $?")
same "a push that deletes a branch returns at once" "$out" "exit 0"
out=$(printf '(delete) %s refs/heads/a %s\n(delete) %s%s refs/tags/b %s\n' "$zeros" "$sha" "$zeros" "$zeros" "$sha" | hook 2>&1; echo "exit $?")
same "and one that deletes two, a longer hash among them" "$out" "exit 0"
same "with nothing run" "$(wc -l < "$CALLS" | tr -d ' ')" 0

: > "$CALLS"
printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | hook >/dev/null 2>&1
same "a push of commits runs the checks" "$?" 0
wanted="cargo fmt --all -- --check,python3 script/site/stamp.py site --check,cargo test -q -p trek-words,cargo test -q -p trek-app --lib -- prompt_budget,cargo test -q -p trek-mcp --bin trek-mcp -- prompt_budget,"
same "rustfmt, the site's stamps, the word table and the prompt budgets" "$(tr '\n' ',' < "$CALLS")" "$wanted"
: > "$CALLS"
printf '(delete) %s refs/heads/gone %s\nrefs/heads/new %s refs/heads/new %s\n' "$zeros" "$sha" "$sha" "$zeros" | hook >/dev/null 2>&1
same "a deletion beside commits runs them too" "$(tr '\n' ',' < "$CALLS")" "$wanted"
: > "$CALLS"
hook < /dev/null >/dev/null 2>&1
same "and so does a run with no refs to read" "$(tr '\n' ',' < "$CALLS")" "$wanted"
same "a failed check refuses the push" "$(printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | FAKE_CARGO_EXIT=1 hook >/dev/null 2>&1; echo $?)" 1

if [ "$locks" = yes ]; then
  : > "$CALLS"
  building elsewhere
  out=$(printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | hook 2>&1)
  same "another build in the way: the push stops with 75" "$?" 75
  built
  has "and says to go again" "$out" "cargo build -p elsewhere); run this again"
  same "after rustfmt and the site's stamps, which need no lock" "$(tr '\n' ',' < "$CALLS")" "cargo build -p elsewhere,cargo fmt --all -- --check,python3 script/site/stamp.py site --check,"
fi

# core.hooksPath can point every worktree at one checkout's hooks: a branch from before the lock
# script has none of its own, and still pushes, under the lock of the script beside the hook.
git init -q "$WORK/old"
cd "$WORK/old"
: > "$CALLS"
printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | hook >/dev/null 2>&1
same "a push from a branch with no lock script of its own goes through" "$?" 0
same "with the same checks" "$(tr '\n' ',' < "$CALLS")" "$wanted"
if [ "$locks" = yes ]; then
  : > "$CALLS"
  building ahead
  printf 'refs/heads/new %s refs/heads/new %s\n' "$sha" "$zeros" | hook >/dev/null 2>&1
  same "and waits its turn like any other" "$?" 75
  built
fi
cd "$ROOT"

# --- script/hooks/claude-stop.py
if command -v python3 >/dev/null 2>&1; then python=python3; else python=python; fi
stop() { # the hook's exit for this input, its words on stderr kept in $WORK/said
  printf '%s' "$1" | "$python" -I "$ROOT/script/hooks/claude-stop.py" 2> "$WORK/said" >/dev/null
  echo $?
}
ends() { # what, wanted exit, the turn's last message (JSON string contents)
  input='{"session_id":"s","hook_event_name":"Stop","stop_hook_active":false,"last_assistant_message":"'$3'"}'
  same "$1" "$(stop "$input")" "$2"
}
ends "queued behind another build is sent back" 2 "Tests are queued behind the load check; I will pick up when they report."
has "with how to wait" "$(cat "$WORK/said")" 'Wait in the foreground, in this same turn, in steps of about a minute: `timeout 80 gh pr checks <n> --watch --interval 20`'
ends "waiting for the check is sent back" 2 "Waiting for the check to finish."
ends "a watcher that will notify is sent back" 2 "Stopped my duplicate watcher. One remains, and it will notify me when the tests finish."
ends "a recap that still waits for CI is sent back, however long the report under it" 2 "---\\n**Done** Opened PR #12.\\n**Still to do** Waiting for CI to finish, then merge.\\n\\n$(printf 'detail %.0s' $(seq 1 400))"
ends "a merge still to come is no merge" 2 "Waiting for the checks. Once #12 is merged I will delete the branch."
ends "nor is one that can happen" 2 "Waiting for the checks; once they pass it can be merged into main."
ends "a finished merge ends the turn" 0 "---\\n**Done:** PR #300 is green and merged.\\n**Still to do:** Nothing"
ends "and one with a build still running elsewhere" 0 "PR #300 is merged into main. The nightly is still waiting for a build runner, which is not this thread's to sit out."
ends "a question for Toby ends the turn" 0 "The beta is built. Waiting for your go, Toby, before the stable release run."
ends "so does a named blocker" 0 "Blocked on the macOS runners: none has picked the job up in 40 minutes. Still waiting for the checks."
ends "and a report with no wait in it" 0 "I started the thread; I will report when it is done."
same "a stop already sent back once is let go" "$(stop '{"last_assistant_message":"Waiting for the check to finish.","stop_hook_active":true}')" 0
same "a broken input never holds a session" "$(stop 'not json')" 0
same "nor does one with no message" "$(stop '{"hook_event_name":"Stop"}')" 0
printf '%s\n' '{"type":"user","message":{"content":"go"}}' \
  '{"type":"assistant","message":{"content":[{"type":"text","text":"Waiting for the build to finish."}]}}' \
  '{"type":"system","subtype":"stop"}' > "$WORK/transcript.jsonl"
transcript=$("$python" -I -c 'import json, sys; print(json.dumps(sys.argv[1]))' "$WORK/transcript.jsonl")
input='{"hook_event_name":"Stop","transcript_path":'$transcript'}'
same "without the field, the transcript's last message is read" "$(stop "$input")" 2
"$python" -I -c 'import json, sys; hooks = json.load(open(sys.argv[1]))["hooks"]; assert list(hooks) == ["Stop"] and "script/hooks/claude-stop.py" in hooks["Stop"][0]["hooks"][0]["command"]' "$ROOT/.claude/settings.json" 2>/dev/null
same "the project's settings register this hook and nothing else" "$?" 0
if python3 -I -c '' 2>/dev/null; then
  # The registered command itself, as Claude Code runs it: from the project's folder.
  command=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["hooks"]["Stop"][0]["hooks"][0]["command"])' "$ROOT/.claude/settings.json")
  registered() { # the command's exit for a turn that ends waiting, in the project at $1
    printf '%s' '{"last_assistant_message":"Waiting for the check to finish."}' | CLAUDE_PROJECT_DIR="$1" sh -c "$command" >/dev/null 2>&1
    echo $?
  }
  same "the registered command sends a wait back" "$(registered "$ROOT")" 2
  same "and lets a checkout without the script stop" "$(registered "$WORK/old")" 0
fi

# --- trek-dev (the Mac's and Linux's driver): which test files cargo said failed.
if "$python" -I -c 'import fcntl' 2>/dev/null; then
  targets() {
    "$python" -I -c '
import importlib.machinery, importlib.util, sys
loader = importlib.machinery.SourceFileLoader("trek_dev", sys.argv[1])
module = importlib.util.module_from_spec(importlib.util.spec_from_loader("trek_dev", loader))
sys.modules["trek_dev"] = module
loader.exec_module(module)
print(",".join(module.failed_targets(sys.stdin.read())))' "$ROOT/.agents/skills/verify-trek/scripts/trek-dev"
  }
  same "every failed test file of a run that went on" "$(printf '%s\n' "test result: FAILED." "" "error: 2 targets failed:" '    `-p one --test first`' '    `-p two --lib`' | targets)" "-p one --test first,-p two --lib"
  same "the only one" "$(printf '%s\n' 'error: test failed, to rerun pass `-p one --lib`' | targets)" "-p one --lib"
  same "none in a build error" "$(printf '%s\n' 'error[E0425]: cannot find value `x`' 'error: could not compile `one`' | targets)" ""
  has "check runs every test file" "$(grep -c -- '"test", "--locked", \*chosen, "--no-fail-fast"' "$ROOT/.agents/skills/verify-trek/scripts/trek-dev")" 1
  has "and every crate when it runs them all" "$(grep -c -- 'chosen = \["--workspace"\] if scope\["full"\]' "$ROOT/.agents/skills/verify-trek/scripts/trek-dev")" 1
fi

if [ "$fails" -gt 0 ]; then echo "$fails failed"; exit 1; fi
echo "all passed"
