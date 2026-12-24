#!/usr/bin/env python3
"""What script/sweep-builds.sh runs, under the machine's build lock: keeps Cargo's output in a budget.

Looks at two build folders: the one checkouts share, and the main checkout's own. The targets of
other worktrees are counted and never touched. Without --apply it only says what would go.

A unit is one compiled crate variant: its `.fingerprint` folder and the files in deps/, build/ and
examples/ that carry the same hash. Whole units go, record first, so Cargo never takes a missing
file for a built one: it builds the unit again when something needs it.

  1. Under --prune-below GiB free: units, and leftovers without a record, unused for --aged-days.
  2. Over --cap GiB for all targets together: units least recently used first, this workspace's own
     before the dependencies (which take longest to build), none used within --keep-hours.
  3. Under --notify-below GiB free: a notification.

Never followed: symbolic links. Never entered: a profile folder that holds a .dSYM, and `release`
and `bundle` ones, since what shipped can only be read with those symbols.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

GIB = 1024 ** 3
UNIT = re.compile(r"^(.+)-([0-9a-f]{16})$")
IN_FILE = re.compile(r"-([0-9a-f]{16})(?=[.]|$)")
KEPT_PROFILES = {"release", "bundle"}


def real_dir(path):
    return path.is_dir() and not path.is_symlink()


def entries(path):
    try:
        return list(os.scandir(path))
    except OSError:
        return []


def files(path):
    """Every file at or under `path`, as lstat results; links are themselves, not what they name."""
    try:
        st = os.lstat(path)
    except OSError:
        return
    if not os.path.isdir(path) or os.path.islink(path):
        yield st
        return
    for entry in entries(path):
        yield from files(entry.path)


def size(path, seen=None):
    """Bytes on disk, a file with several names counted once per `seen`."""
    seen = set() if seen is None else seen
    total = 0
    for st in files(path):
        if (st.st_dev, st.st_ino) not in seen:
            seen.add((st.st_dev, st.st_ino))
            total += st.st_blocks * 512
    return total


def last_used(path):
    """Cargo reads a unit's record whenever it checks it, so a read counts as a use."""
    return max((max(st.st_mtime, st.st_atime) for st in files(path)), default=0)


def profiles(target, depth=4):
    """The folders under `target` Cargo builds a profile into, but for those to keep."""
    if not real_dir(target) or depth == 0:
        return
    if (target / ".fingerprint").is_dir():
        if target.name not in KEPT_PROFILES and not has_symbols(target):
            yield target
        return
    for entry in entries(target):
        if entry.is_dir(follow_symlinks=False) and entry.name not in KEPT_PROFILES:
            yield from profiles(Path(entry.path), depth - 1)


def has_symbols(profile):
    folders = [profile, profile / "deps", profile / "examples"]
    return any(entry.name.endswith(".dSYM") for folder in folders for entry in entries(folder))


def units(profile):
    """[{name, used, bytes, paths}] of one profile folder; the record is the first of `paths`."""
    found = {}
    for entry in entries(profile / ".fingerprint"):
        match = UNIT.match(entry.name)
        if match:
            found[match[2]] = {"name": match[1], "used": last_used(entry.path), "paths": [entry.path]}
    for folder in ("deps", "build", "examples"):
        for entry in entries(profile / folder):
            match = IN_FILE.search(entry.name)
            if not match:
                continue
            unit = found.get(match[1])
            if unit is None:
                name = entry.name[: match.start()].removeprefix("lib")
                unit = found[match[1]] = {"name": name, "used": 0, "paths": []}
            unit["paths"].append(entry.path)
            if not unit["paths"][0].startswith(str(profile / ".fingerprint")):
                unit["used"] = max(unit["used"], last_used(entry.path))  # no record: its own age
    for unit in found.values():
        unit["bytes"] = sum(size(path) for path in unit["paths"])
    return list(found.values())


def remove(unit):
    for path in unit["paths"]:
        if os.path.isdir(path) and not os.path.islink(path):
            shutil.rmtree(path)
        else:
            os.unlink(path)


def worktrees(repo):
    out = subprocess.run(["git", "-C", str(repo), "worktree", "list", "--porcelain"], capture_output=True, text=True)
    return [Path(line[9:]) for line in out.stdout.splitlines() if line.startswith("worktree ")]


def own_crates(repo):
    """The names this workspace's crates have in a target folder."""
    names = set()
    for manifest in repo.glob("crates/*/Cargo.toml"):
        match = re.search(r'^name\s*=\s*"([^"]+)"', manifest.read_text(), re.M)
        if match:
            names.add(match[1])
    return names


def plan(all_units, *, free, total, now, opts):
    """What goes, and why: [(unit, "aged" | "cap")]."""
    going = []
    if free < opts.prune_below * GIB:
        going = [(u, "aged") for u in all_units if now - u["used"] > opts.aged_days * 86400]
    left = total - sum(u["bytes"] for u, _ in going)
    gone = {id(u) for u, _ in going}
    rest = [u for u in all_units if id(u) not in gone and now - u["used"] > opts.keep_hours * 3600]
    for unit in sorted(rest, key=lambda u: (not u["own"], u["used"])):
        if left <= opts.cap * GIB:
            break
        going.append((unit, "cap"))
        left -= unit["bytes"]
    return going, left


def notify(text):
    if sys.platform == "darwin":
        subprocess.run(["osascript", "-e", "on run argv", "-e", 'display notification (item 1 of argv) with title "Trek builds"',
                        "-e", "end run", text], capture_output=True, timeout=20)


def main(argv=None):
    p = argparse.ArgumentParser(prog="script/sweep-builds.sh", description="Keeps build output in a disk budget.")
    p.add_argument("--apply", action="store_true", help="delete; without it, only say what would go")
    p.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[2])
    p.add_argument("--shared", type=Path, required=True, help="the build folder checkouts share")
    p.add_argument("--cap", type=float, default=45, help="GiB for all targets together (45)")
    p.add_argument("--notify-below", type=float, default=180, help="GiB free (180)")
    p.add_argument("--prune-below", type=float, default=150, help="GiB free (150)")
    p.add_argument("--aged-days", type=float, default=7)
    p.add_argument("--keep-hours", type=float, default=6, help="the cap never takes what was used since (6)")
    p.add_argument("--no-notify", action="store_true")
    p.add_argument("--json", action="store_true")
    opts = p.parse_args(argv)

    trees = worktrees(opts.repo)
    main_tree = trees[0] if trees else opts.repo
    swept, counted = [], []
    for path in [opts.shared, main_tree / "target.nosync", main_tree / "target"]:
        if real_dir(path) and not any(path.samefile(s) for s in swept):
            swept.append(path)
    for tree in trees[1:]:
        for path in (tree / "target", tree / "target.nosync"):
            if real_dir(path) and not any(path.samefile(s) for s in swept):
                counted.append(path)

    seen = set()
    sizes = {str(path): size(path, seen) for path in swept + counted}
    own = own_crates(main_tree)
    all_units = []
    for target in swept:
        for profile in profiles(target):
            for unit in units(profile):
                unit.update(own=unit["name"] in own or unit["name"].replace("_", "-") in own, profile=str(profile))
                all_units.append(unit)
    free = shutil.disk_usage(main_tree).free
    total = sum(sizes.values())
    going, left = plan(all_units, free=free, total=total, now=time.time(), opts=opts)

    removed = 0
    failed = []
    if opts.apply:
        for unit, _ in going:
            try:
                remove(unit)
                removed += unit["bytes"]
            except OSError as error:
                failed.append(str(error))
    after = shutil.disk_usage(main_tree).free
    by = {}
    for unit, why in going:
        row = by.setdefault((unit["profile"], why, "Trek's crates" if unit["own"] else "dependencies"), [0, 0])
        row[0] += 1
        row[1] += unit["bytes"]
    result = {"applied": opts.apply, "free_gib": round(free / GIB, 1), "free_after_gib": round(after / GIB, 1),
              "total_gib": round(total / GIB, 1), "cap_gib": opts.cap,
              "left_gib": round((total - removed if opts.apply else left) / GIB, 1),
              "targets": {k: round(v / GIB, 1) for k, v in sizes.items()},
              "units": len(all_units), "going": len(going), "going_gib": round(sum(u["bytes"] for u, _ in going) / GIB, 1),
              "rows": [{"where": w, "why": y, "what": k, "units": n, "gib": round(b / GIB, 1)} for (w, y, k), (n, b) in sorted(by.items())],
              "failed": failed}
    if opts.json:
        print(json.dumps(result, indent=1))
    else:
        print(f"{result['free_gib']} GiB free; build output {result['total_gib']} GiB of {opts.cap:g}")
        for where, gib in result["targets"].items():
            note = "" if Path(where) in swept else "  (a worktree's: counted, never touched)"
            print(f"  {gib:6.1f} GiB  {where}{note}")
        verb = "removed" if opts.apply else "would remove"
        for row in result["rows"]:
            print(f"  {verb} {row['units']} of {row['what']}, {row['gib']} GiB ({row['why']}) in {row['where']}")
        print(f"{verb} {result['going_gib']} GiB; {result['left_gib']} GiB of build output {'left' if opts.apply else 'would be left'}")
        for error in failed[:5]:
            print(f"  couldn't remove: {error}", file=sys.stderr)
        if not opts.apply and going:
            print("nothing was deleted; --apply does it")
    if opts.apply and not opts.no_notify:
        words = []
        if after < opts.notify_below * GIB:
            words.append(f"{after / GIB:.0f} GiB free, under {opts.notify_below:g}.")
        if result["left_gib"] > opts.cap:
            words.append(f"Build output is {result['left_gib']:.0f} GiB, over {opts.cap:g}: the rest is in use or a worktree's.")
        if words:
            notify(" ".join(words))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
