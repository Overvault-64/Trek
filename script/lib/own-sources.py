#!/usr/bin/env python3
"""Runs a build so that it uses this checkout's sources, in a target folder other checkouts share.

  script/lib/own-sources.py cargo build -p trek-app

Cargo names a workspace crate's artifacts by its path inside the workspace, and calls one fresh
when no source file is newer than it. Two checkouts that share a target folder (CARGO_TARGET_DIR)
therefore take each other's: a crate another checkout built after this one's files were last
written looks fresh here, so a build passes, or fails, on code that isn't in this checkout.

So the target folder keeps a record of what each source file last held there, and since when. A
file that holds something else now is noted as changed now, and every file here is made at least
as new as its note says. Cargo then rebuilds exactly the crates whose last build read other
contents. The record is only used by whoever holds the build lock: script/cargo-locked starts
this, and leaves it out in CI and where the target folder isn't shared.

With a new record, or when something was built here without it (cargo by itself, or a run that was
cut off), every file outside vendor/ counts as changed now; vendor/ is the same in nearly every
checkout, and building it again takes longest.
"""
import glob
import json
import os
import signal
import stat
import subprocess
import sys
import time

RECORD = ".trek-sources.json"


def git(root, *args, stdin=None):
    return subprocess.run(["git", "-C", root, *args], input=stdin, stdout=subprocess.PIPE, check=True).stdout


def names(out):
    return [os.fsdecode(n) for n in out.split(b"\0") if n]


def hashes(root, paths):
    """What each of `paths` holds now, by git's name for it."""
    if not paths:
        return {}
    out = git(root, "hash-object", "--no-filters", "--stdin-paths", stdin=os.fsencode("\n".join(paths)) + b"\n")
    return dict(zip(paths, out.decode().split()))


def sources(root):
    """Every file git knows here or could add, with what it holds now. Unchanged ones cost nothing:
    git has their hash."""
    held = {}
    for line in git(root, "ls-files", "-s", "-z").split(b"\0"):
        if line:
            meta, path = line.split(b"\t", 1)
            held[os.fsdecode(path)] = meta.split()[1].decode()
    edited = set(names(git(root, "ls-files", "-m", "-z")))
    edited |= set(names(git(root, "ls-files", "-o", "--exclude-standard", "-z")))
    for path in edited:
        held.pop(path, None)
    there = [p for p in edited if "\n" not in p and is_file(os.path.join(root, p))]
    held.update(hashes(root, there))
    return held


def is_file(path):
    try:
        return stat.S_ISREG(os.lstat(path).st_mode)
    except OSError:
        return False


def newer(path, at):
    """Make `path` at least as new as `at` (nanoseconds)."""
    try:
        now = os.lstat(path)
        if not stat.S_ISLNK(now.st_mode) and now.st_mtime_ns < at:
            os.utime(path, ns=(now.st_atime_ns, at))
    except OSError:
        pass


def load(path):
    """What each file last held and since when, and when the last build with this record ended."""
    try:
        with open(path) as f:
            record = json.load(f)
        return dict(record["files"]), int(record["ended"])
    except (OSError, ValueError, KeyError, TypeError):
        return None, 0


def save(path, files, ended):
    with open(path + ".new", "w") as f:
        json.dump({"ended": ended, "files": files}, f)
    os.replace(path + ".new", path)


def last_built(target):
    """When cargo last started building anything in `target`: it dates a file for each crate."""
    latest = 0
    for depth in ("*", "*/*"):
        for stamp in glob.iglob(os.path.join(glob.escape(target), depth, ".fingerprint", "*", "invoked.timestamp")):
            try:
                latest = max(latest, os.stat(stamp).st_mtime_ns)
            except OSError:
                pass
    return latest


def before(root, record):
    """Note what changed since the last build here, whoever's it was, and date the files by it."""
    now = time.time_ns()
    held = sources(root)
    files, ended = load(record)
    if files is None:
        files = {p: [h, 0] for p, h in held.items() if p.startswith("vendor/")}
    elif last_built(os.path.dirname(record)) > ended:
        files = {p: note for p, note in files.items() if p.startswith("vendor/")}
    for path, holds in held.items():
        if path not in files or files[path][0] != holds:
            files[path] = [holds, now]
    for path in files.keys() - held.keys():
        # Not in this checkout: a build script that reads the folder looks at the folder's date.
        if files[path][0] is not None:
            files[path] = [None, now]
    save(record, files, 0)
    for path, (holds, at) in files.items():
        full = os.path.join(root, path)
        newer(full if holds is not None else os.path.dirname(full), at)


def after(root, record, since):
    """Note what was edited while the build ran: it may have read either version."""
    held = sources(root)
    files, _ = load(record)
    if files is None:
        return
    for path, holds in held.items():
        if path in files and files[path][0] == holds:
            continue
        try:
            at = os.lstat(os.path.join(root, path)).st_mtime_ns
        except OSError:
            continue
        files[path] = [holds, max(at, since)]
    save(record, files, time.time_ns())


def run(command):
    """The command's own exit status, passing on a request to stop."""
    child = subprocess.Popen(command)
    for sig in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, lambda s, _: child.send_signal(s))
    while True:
        try:
            code = child.wait()
            return code if code >= 0 else 128 - code
        except KeyboardInterrupt:
            pass  # the child got it too, and says when it's done


def main(command):
    if not command:
        print("usage: own-sources.py <command...>", file=sys.stderr)
        return 64
    root = target = None
    try:
        root = os.fsdecode(git(".", "rev-parse", "--show-toplevel")).rstrip("\n")
        target = os.path.realpath(os.environ.get("CARGO_TARGET_DIR") or os.path.join(root, "target"))
        record = os.path.join(target, RECORD)
        os.makedirs(target, exist_ok=True)
        since = time.time_ns()
        before(root, record)
    except (OSError, subprocess.CalledProcessError) as e:
        print(f"own-sources: building without the record of what other checkouts built: {e}", file=sys.stderr)
        return run(command)
    code = run(command)
    try:
        after(root, record, since)
    except (OSError, subprocess.CalledProcessError) as e:
        print(f"own-sources: what was edited during the build isn't noted: {e}", file=sys.stderr)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
