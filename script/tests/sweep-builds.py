#!/usr/bin/env python3
"""Tests for the build output's disk budget (script/sweep-builds.sh, script/lib/sweep-builds.py), on
made-up target folders: python3 script/tests/sweep-builds.py"""
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SWEEP = ROOT / "script" / "lib" / "sweep-builds.py"
MIB = 1024 ** 2
DAY = 24.0


@unittest.skipIf(os.name == "nt", "the shared folder is a Mac's or Linux's")
class Sweep(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name).resolve()
        self.repo, self.shared, self.tree = root / "repo", root / "shared", root / "tree"
        crate = self.repo / "crates" / "one"
        crate.mkdir(parents=True)
        (crate / "Cargo.toml").write_text('[package]\nname = "trek-one"\n')
        git = ["git", "-C", str(self.repo), "-c", "user.name=t", "-c", "user.email=t@example.invalid"]
        for args in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "one"], ["worktree", "add", "-q", str(self.tree)]):
            subprocess.run(git + args, check=True, capture_output=True)

    def unit(self, target, name, number, hours, profile="debug", record=True):
        """A compiled crate of 1 MiB last used `hours` ago; its files."""
        base, mark = target / profile, f"{number:016x}"
        made = []
        if record:
            made.append(base / ".fingerprint" / f"{name}-{mark}" / "invoked.timestamp")
        lib = name.replace("-", "_")
        made += [base / "deps" / f"lib{lib}-{mark}.rlib", base / "deps" / f"{lib}-{mark}.d"]
        (base / ".fingerprint").mkdir(parents=True, exist_ok=True)
        for path in made:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(os.urandom(MIB) if path.suffix == ".rlib" else b"x")
            when = time.time() - hours * 3600
            os.utime(path, (when, when))
        return made

    def sweep(self, *args, cap=1024, prune_below=0):
        out = subprocess.run([sys.executable, str(SWEEP), "--repo", str(self.repo), "--shared", str(self.shared), "--json", "--no-notify",
                              "--cap", str(cap / 1024), "--prune-below", str(prune_below), *args], capture_output=True, text=True)
        self.assertEqual(out.returncode, 0, out.stderr)
        return json.loads(out.stdout)

    def gone(self, paths):
        self.assertEqual([p for p in paths if p.exists()], [])

    def kept(self, paths):
        self.assertEqual([p for p in paths if not p.exists()], [])

    def test_a_dry_run_deletes_nothing(self):
        old = self.unit(self.shared, "serde", 1, 30 * DAY)
        self.assertEqual(self.sweep(prune_below=1e9)["going"], 1)
        self.kept(old)

    def test_aged_units_go_only_when_the_disk_is_short(self):
        old, new = self.unit(self.shared, "serde", 1, 8 * DAY), self.unit(self.shared, "serde", 2, 6 * DAY)
        self.sweep("--apply")
        self.kept(old)
        self.sweep("--apply", prune_below=1e9)
        self.gone(old)
        self.kept(new)

    def test_a_leftover_without_a_record_goes_by_its_own_age(self):
        old = self.unit(self.shared, "serde", 1, 8 * DAY, record=False)
        new = self.unit(self.shared, "serde", 2, 1, record=False)
        self.sweep("--apply", prune_below=1e9)
        self.gone(old)
        self.kept(new)

    def test_the_cap_takes_our_crates_first_and_the_oldest_of_them(self):
        dep = self.unit(self.shared, "serde", 1, 5 * DAY)
        older, newer = self.unit(self.shared, "trek-one", 2, 3 * DAY), self.unit(self.shared, "trek-one", 3, 2 * DAY)
        self.sweep("--apply", cap=2.5)
        self.gone(older)
        self.kept(dep + newer)

    def test_the_cap_covers_both_folders_and_never_takes_what_is_in_use(self):
        used = self.unit(self.shared, "trek-one", 1, 1)
        own = self.unit(self.repo / "target.nosync", "serde", 2, 2 * DAY)
        (self.repo / "target").symlink_to("target.nosync")  # as the main checkout has it: counted once
        result = self.sweep("--apply", cap=0.1)
        self.assertEqual(len(result["targets"]), 2)
        self.gone(own)
        self.kept(used)

    def test_worktrees_symbols_and_releases_stay(self):
        kept = self.unit(self.tree / "target", "serde", 1, 90 * DAY)
        kept += self.unit(self.shared, "serde", 2, 90 * DAY, profile="release")
        kept += self.unit(self.shared, "serde", 3, 90 * DAY, profile="bundle")
        kept += self.unit(self.shared, "serde", 4, 90 * DAY, profile="odd")
        (self.shared / "odd" / "examples" / "film.dSYM").mkdir(parents=True)
        elsewhere = self.unit(Path(self.tmp.name) / "elsewhere", "serde", 5, 90 * DAY)
        (self.shared / "link").symlink_to(Path(self.tmp.name) / "elsewhere")
        self.assertEqual(self.sweep("--apply", cap=0.1, prune_below=1e9)["going"], 0)
        self.kept(kept + elsewhere)

    def test_the_nested_shots_folder_is_swept_too(self):
        old = self.unit(self.shared / "shots", "gpui", 1, 9 * DAY)
        self.sweep("--apply", prune_below=1e9)
        self.gone(old)


if __name__ == "__main__":
    unittest.main()
