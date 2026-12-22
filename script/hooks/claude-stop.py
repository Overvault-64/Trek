#!/usr/bin/env python3
"""Claude Code's Stop hook for this repo, registered in .claude/settings.json.

Catches the most repeated failure in this repo's threads: a turn that ends "waiting for the
build / tests / checks". Nothing wakes that thread again, so the person it works for or the
session that started it has to nudge it (9 of 25 worker threads were, in one count).

Exit 2 sends stderr back to Claude, which keeps working; exit 0 lets it stop. It asks once per
stop (`stop_hook_active`), and Claude Code itself ends the turn after 8 blocks in a row. It
never holds a turn that hands over to the person it works for ("needs you", "your go", the
maintainer, or their own first name as git's `user.name` has it; `TREK_STOP_HOOK_NAMES` lists
others), says what it is blocked on, or reports a finished merge, and a broken input never
holds a session.

One wait has one owner. A session that handed the work to a sub-agent or a thread of its own is
woken by that helper's finish notice, so it may stop while the helper sits the wait out. The
hook lets that stop go only when both hold: the ending says a helper has the wait, and the
transcript shows a helper this session started that has not reported back. The words alone
are not enough: a session with nobody to wake it can write them too.

Its cases are in script/tests/hooks.sh.
"""
import json
import os
import re
import subprocess
import sys

# A wait, and within the next few words what is waited for.
WAIT = (
    r"\b(waiting|wait for|queued|will (notify|report|pick (it |this )?up|continue|resume)"
    r"|once (it|they|the \w+) (finish|finishes|report|reports|pass|passes))\b"
)
WAITED_FOR = r".{0,80}\b(build|builds|tests?|checks?|CI|cargo|lock|run|watcher|live)\b"
WAITING = re.compile(WAIT + WAITED_FOR, re.I | re.S)
EACH_WAIT = re.compile(WAIT + "(?=" + WAITED_FOR + ")", re.I | re.S)  # one that starts inside another too
# The turn is the person's to move, or there is nothing left to wait for. Their name is added by
# `for_person`: nobody's is written here.
FOR_PERSON = (
    r"\b(%sthe (maintainer|owner)|your (go|answer|approval|yes|call|decision)|blocked (on|by)|blocker"
    r"|needs? you|waiting (on|for) you)\b"
)
# A merge that happened, as against one still to come ("once it is merged", "can be merged").
MERGED = re.compile(r"\b(is|are|was|were|been|now|and|already|#\d+) merged\b|\bmerged (it|into|to main|as |#\d|PR\b|pull request)", re.I)
TO_COME = re.compile(r"\b(once|until|when|after|before|if|will|be|get|can|cannot|not)\b|n't\b", re.I)
# Who a session can hand a wait to: its finish notice starts the session's next turn. A watcher
# (a background shell loop) is not one: it ends with its command, 30 minutes in at the latest.
# "This thread" is the session itself.
HELPER = re.compile(r"\b(sub-?agents?|helpers?|workers?|(?<!this )(?<!my )threads?|background agents?)\b", re.I)
SENTENCE_END = re.compile(r"[.!?;:](\s|$)|\n")

# The transcript's marks of a helper going out and coming back.
THREAD_ID = re.compile(r'"id":\s*"([0-9a-f-]{36})"')
AGENT_ID = re.compile(r"agentId:\s*(\w+)")
THREAD_FINISHED = re.compile(r"\[Trek\] Thread [^\n]{0,400}?thread ([0-9a-f-]{36})\) (?:finished|failed)")
TASK_FINISHED = re.compile(r"<task-id>(\w+)</task-id>")
MARKS = (b"start_thread", b"send_to_thread", b'"Agent"', b'"Task"', b"SendMessage", b"[Trek] Thread", b"task-notification", b"task_status")
# Bytes of transcript read, from its end. A long session's file nears a gigabyte, and the hook has
# 10 seconds on a machine that may be busy; a helper started further back than this counts as not out.
MOST = 32_000_000

SEND_BACK = (
    "You ended the turn while waiting on a build, a check or CI, and nothing wakes this thread "
    "when it finishes. Wait in the foreground, in this same turn, in steps of about a minute: "
    "`timeout 80 gh pr checks <n> --watch --interval 20`, run again until it exits (for a build, "
    "run the build command again). Then carry on with what is left. If only the person you work for can "
    "unblock it, end by saying what you need from them. If a sub-agent or thread you started is sitting "
    "this wait out and its finish notice starts your next turn, say which one and stop.\n"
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


def for_person(data):
    """The pattern for a turn handed to the person: the fixed words, and the names they go by.

    The names are `TREK_STOP_HOOK_NAMES` (commas between), or else the first word of git's
    `user.name` in the session's folder. With neither, the fixed words alone.
    """
    names = os.environ.get("TREK_STOP_HOOK_NAMES")
    if names is None:
        try:
            cwd = data.get("cwd") if isinstance(data.get("cwd"), str) and os.path.isdir(data["cwd"]) else None
            said = subprocess.run(["git", "config", "user.name"], cwd=cwd, capture_output=True, text=True, timeout=3)
            names = said.stdout.split()[0] if said.stdout.split() else ""
        except (OSError, ValueError, subprocess.SubprocessError):
            names = ""  # no git, or a name this system can't read
    # A name is matched as written: "Will" is a name, "will notify" is not.
    names = ["(?-i:%s)" % re.escape(name.strip()) for name in names.split(",") if len(name.strip()) > 1]
    return re.compile(FOR_PERSON % "".join(name + "|" for name in names), re.I)


def ending_of(message):
    """The last 1,500 characters, and the recap's "Still to do" part wherever it is: a long report
    puts its recap first."""
    still = re.search(r"\*\*Still to do:?\*\*:?(.*?)(\n\s*\n|\*\*Found|\Z)", message, re.I | re.S)
    return message[-1500:] + ("\n" + still.group(1) if still else "")


def ends_waiting(message, data):
    """True when the message ends on a wait for a build or check that is the thread's own to sit out."""
    ending = ending_of(message)
    if not WAITING.search(ending) or for_person(data).search(ending):
        return False
    merged = any(not TO_COME.search(ending[max(0, m.start() - 40):m.start()]) for m in MERGED.finditer(ending))
    return not merged


def names_helper(message):
    """True when every wait the message ends on has a helper named in its own sentence."""
    ending = ending_of(message)
    ends = [0] + [m.end() for m in SENTENCE_END.finditer(ending)] + [len(ending)]

    def sentence(wait):  # from the last sentence end before the wait to the first one inside or after it
        return ending[max(e for e in ends if e <= wait.start()):min(e for e in ends if e > wait.start())]

    waits = list(EACH_WAIT.finditer(ending))
    return bool(waits) and all(HELPER.search(sentence(wait)) for wait in waits)


def texts(content):
    """A transcript entry's content as (kind, tool call's id, text) parts."""
    if isinstance(content, str):
        yield "text", None, content
    for part in content if isinstance(content, list) else []:
        if not isinstance(part, dict):
            continue
        if part.get("type") == "text":
            yield "text", None, str(part.get("text", ""))
        elif part.get("type") == "tool_result" and not part.get("is_error"):
            inner = part.get("content")
            yield "result", part.get("tool_use_id"), "\n".join(text for _, _, text in texts(inner))


def helpers_out(data):
    """The helpers this session started that have not reported back, from its transcript.

    A thread goes out with `start_thread`, or again with a `send_to_thread` that was taken, and
    comes back with Trek's "Thread … finished" or "failed" notice. A sub-agent goes out with an
    Agent call that answers that it runs in the background, or again with a message to it, and
    comes back with its task notification or its task's ended status. A notice may be a user
    message or one queued during a turn. Anything unreadable counts as nobody out.
    """
    out, asked, agents = set(), {}, set()

    def back(text):
        out.difference_update(THREAD_FINISHED.findall(text))
        if "<task-notification>" in text:
            out.difference_update(TASK_FINISHED.findall(text))

    try:
        with open(data["transcript_path"], "rb") as transcript:
            transcript.seek(0, 2)
            start = max(0, transcript.tell() - MOST)
            transcript.seek(start)
            if start:
                transcript.readline()  # the first line of the tail may be cut
            for line in transcript:
                if not any(mark in line for mark in MARKS) and not any(call in line for call in asked):
                    continue
                try:
                    entry = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(entry, dict) or entry.get("isSidechain"):
                    continue  # a sub-agent's own lines are not this session's
                message, attached = entry.get("message"), entry.get("attachment")
                content = message.get("content") if isinstance(message, dict) else None
                if entry.get("type") == "attachment" and isinstance(attached, dict):
                    if attached.get("type") == "task_status" and attached.get("status") not in ("running", "pending", "queued"):
                        out.discard(attached.get("taskId"))
                    elif attached.get("type") == "queued_command":
                        for _, _, text in texts(attached.get("prompt")):
                            back(text)
                elif entry.get("type") == "assistant":
                    for part in content if isinstance(content, list) else []:
                        if not isinstance(part, dict) or part.get("type") != "tool_use":
                            continue
                        name, given = str(part.get("name", "")), part.get("input")
                        given = given if isinstance(given, dict) else {}
                        call = str(part.get("id", "")).encode()
                        if name.endswith("__start_thread"):
                            asked[call] = "thread"
                        elif name in ("Agent", "Task") and given.get("run_in_background") is not False:
                            asked[call] = "agent"
                        elif name.endswith("__send_to_thread") and isinstance(given.get("id"), str):
                            asked[call] = given["id"]
                        elif name == "SendMessage" and given.get("to") in agents:
                            out.add(given["to"])
                elif entry.get("type") == "user":
                    for kind, call, text in texts(content):
                        if kind == "result":
                            sort = asked.pop(str(call or "").encode(), None)
                            found = THREAD_ID.search(text) if sort == "thread" else None
                            if sort == "agent" and "background" in text:
                                found = AGENT_ID.search(text)
                                agents.update(found.groups() if found else ())
                            out.update(found.groups() if found else ())
                            if sort not in (None, "thread", "agent"):
                                out.add(sort)  # the thread a message was sent to, and taken
                            continue
                        back(text)
    except (KeyError, OSError, TypeError):
        return set()
    return out


def main():
    try:
        data = json.load(sys.stdin)
    except Exception:
        return 0  # a broken input never holds a session
    if not isinstance(data, dict) or data.get("stop_hook_active"):
        return 0  # already sent back once for this stop: let it go
    message = last_message(data)
    if ends_waiting(message, data):
        if names_helper(message) and helpers_out(data):
            return 0  # the helper has the wait, and its finish notice starts the next turn
        sys.stderr.write(SEND_BACK)
        return 2
    return 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception:
        code = 0  # the hook's own mistake is never the session's problem
    sys.exit(code)
