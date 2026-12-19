#!/usr/bin/env python3
"""Claude Code's Stop hook for this repo, registered in .claude/settings.json.

Catches the most repeated failure in this repo's threads: a turn that ends "waiting for the
build / tests / checks". Nothing wakes that thread again, so Toby or the orchestrating thread
has to nudge it (9 of the 25 most recent worker threads were nudged at least once).

Exit 2 sends stderr back to Claude, which keeps working; exit 0 lets it stop. It asks once per
stop (`stop_hook_active`), and Claude Code itself ends the turn after 8 blocks in a row. It
never holds a turn that names Toby, says what it is blocked on, or reports a finished merge,
and a broken input never holds a session.

Its cases are in script/tests/hooks.sh.
"""
import json
import re
import sys

# A wait, and within the next few words what is waited for.
WAITING = re.compile(
    r"\b(waiting|wait for|queued|will (notify|report|pick (it |this )?up|continue|resume)"
    r"|once (it|they|the \w+) (finish|finishes|report|reports|pass|passes))\b"
    r".{0,80}\b(build|builds|tests?|checks?|CI|cargo|lock|run|watcher|live)\b",
    re.I | re.S,
)
# The turn is Toby's to move, or there is nothing left to wait for.
FOR_TOBY = re.compile(
    r"\b(Toby|Tobias|your (go|answer|approval|yes|call|decision)|blocked (on|by)|blocker"
    r"|needs? you|waiting (on|for) you)\b",
    re.I,
)
# A merge that happened, as against one still to come ("once it is merged", "can be merged").
MERGED = re.compile(r"\b(is|are|was|were|been|now|and|already|#\d+) merged\b|\bmerged (it|into|to main|as |#\d|PR\b|pull request)", re.I)
TO_COME = re.compile(r"\b(once|until|when|after|before|if|will|be|get|can|cannot|not)\b|n't\b", re.I)

SEND_BACK = (
    "You ended the turn while waiting on a build, a check or CI, and nothing wakes this thread "
    "when it finishes. Wait in the foreground, in this same turn, in steps of about a minute: "
    "`timeout 80 gh pr checks <n> --watch --interval 20`, run again until it exits (for a build, "
    "run the build command again). Then carry on with what is left. If only Toby can unblock it, "
    "end by saying what you need from them.\n"
)


def last_message(data):
    """What the turn ended on: the hook's own field, or the transcript's last assistant text."""
    message = data.get("last_assistant_message")
    if isinstance(message, str) and message.strip():
        return message
    try:
        with open(data["transcript_path"], "rb") as transcript:
            transcript.seek(0, 2)
            transcript.seek(max(0, transcript.tell() - 400_000))
            lines = transcript.read().decode("utf-8", "replace").splitlines()
    except (KeyError, OSError, TypeError):
        return ""
    for line in reversed(lines):
        try:
            entry = json.loads(line)
        except ValueError:
            continue  # the first line of the tail may be cut
        if not isinstance(entry, dict) or entry.get("type") != "assistant":
            continue
        content = (entry.get("message") or {}).get("content")
        parts = content if isinstance(content, list) else []
        text = "\n".join(p.get("text", "") for p in parts if isinstance(p, dict) and p.get("type") == "text")
        if text.strip():
            return text
    return ""


def ends_waiting(message):
    """True when the message ends on a wait for a build or check that is the thread's own to sit out.

    The ending is the last 1,500 characters, and the recap's "Still to do" part wherever it is: a
    long report puts its recap first.
    """
    still = re.search(r"\*\*Still to do:?\*\*:?(.*?)(\n\s*\n|\*\*Found|\Z)", message, re.I | re.S)
    ending = message[-1500:] + ("\n" + still.group(1) if still else "")
    if not WAITING.search(ending) or FOR_TOBY.search(ending):
        return False
    merged = any(not TO_COME.search(ending[max(0, m.start() - 40):m.start()]) for m in MERGED.finditer(ending))
    return not merged


def main():
    try:
        data = json.load(sys.stdin)
    except Exception:
        return 0  # a broken input never holds a session
    if not isinstance(data, dict) or data.get("stop_hook_active"):
        return 0  # already sent back once for this stop: let it go
    if ends_waiting(last_message(data)):
        sys.stderr.write(SEND_BACK)
        return 2
    return 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception:
        code = 0  # the hook's own mistake is never the session's problem
    sys.exit(code)
