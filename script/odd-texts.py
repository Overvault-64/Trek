#!/usr/bin/env python3
"""A long run of the random tests: crates/trek-app/tests/odd_texts.rs, and a model server's streams
in crates/trek-agents (.github/workflows/odd-texts.yml).

    python3 script/odd-texts.py --seconds 720 --seed 7 [--windows 3]

Runs each test with new texts for that long, with --windows copies of the one that draws threads
(it takes one processor). One that fails goes on from the next text, and the others go on
meanwhile, so that one run finds more than one fault. Prints what each tried and, for a failure,
the test and its seed. Never the text, nor anything else the tests print: this log is public.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
import time

# The lines of a test's output that say nothing of a text.
SAFE = re.compile(r'(\w+ (?:failed|hung) at TREK_ODD_SEED=\d+|\d+ (threads drawn|answers parsed|answers with charts drawn|model streams read|texts cut|pieces of terminal output|pictures, \d+ drawn)'
                  r'|test [\w:]+ \.\.\. (ok|FAILED)|test result: .*)')
# Seeds apart, so that no two copies try the same texts.
APART = 200_000

# The most failures of one test that are noted: past that they are likely all the same one.
MOST = 20
# A test this long past its time hangs. Said before the workflow's own limit ends the step
# (odd-texts.yml), which says nothing of where.
LATE = 600

CARGO = ['cargo', 'test', '--config', '.github/ci-profile.toml', '--locked']
APP = CARGO + ['-p', 'trek-app', '--test', 'odd_texts', '--']
THREADS = 'threads_with_anything_in_them_draw'
# What a model's server streams is read in a crate of its own, by a test beside the code.
MODELS = CARGO + ['-p', 'trek-agents', '--lib', '--', '--nocapture', 'any_stream_ends_in_an_answer_or_an_error']


def safe_lines(output):
    """What of `output` may be shown: whole lines, or the end of one another test began."""
    return [m[0] for line in output.splitlines() if (m := re.search(SAFE.pattern + r'$', line.strip()))]


class Part:
    """One test, run again from the next text each time it fails, until its time is over."""

    def __init__(self, cmd, seed, until, folder):
        self.cmd, self.seed, self.until, self.folder = cmd, seed, until, folder
        self.failures = 0
        self.start()

    def start(self):
        # Where the test says which text it is at: a used-up stack or a hang says nothing itself.
        self.at, self.out = tempfile.mkdtemp(dir=self.folder), tempfile.TemporaryFile()
        left = max(1, int(self.until - time.monotonic()))
        env = dict(os.environ, TREK_ODD_SECONDS=str(left), TREK_ODD_SEED=str(self.seed), TREK_ODD_AT=self.at)
        self.run = subprocess.Popen(self.cmd, env=env, stdout=self.out, stderr=subprocess.STDOUT)

    def over(self):
        """Whether this part is done. Prints how a run of it ended, and starts the next one."""
        code, now = self.run.poll(), time.monotonic()
        if code is None:
            if now < self.until + LATE:
                return False
            self.run.kill()
            code = 'none: it hung'
        self.out.seek(0)
        for line in safe_lines(self.out.read().decode(errors='replace')):
            print(line, flush=True)
        if code == 0:
            return True
        self.failures += 1
        places = {t: open(os.path.join(self.at, t)).read() for t in sorted(os.listdir(self.at))}
        named = ', '.join(f'{t} at {seed}' for t, seed in places.items())
        print(f'::error::ended with {code}. The seed it was at: {named or "none yet"}', flush=True)
        # One that got to no text would fail the same way again.
        if not places or self.failures == MOST or now >= self.until:
            return True
        self.seed = max(map(int, places.values())) + 1
        self.start()
        return False


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--seconds', type=int, required=True)
    ap.add_argument('--seed', type=int, required=True)
    ap.add_argument('--windows', type=int, default=3)
    a = ap.parse_args()
    if a.seconds < 1 or a.windows < 1:
        ap.error('at least one second and one window')
    print(f'{a.seconds} seconds from seed {a.seed}', flush=True)
    # Both are built before the time begins.
    listed = subprocess.run(APP + ['--list'], stdout=subprocess.PIPE, text=True, check=True).stdout
    subprocess.run(MODELS[:MODELS.index('--')] + ['--no-run'], check=True)
    tests = re.findall(r'^(\w+): test$', listed, re.M)
    if THREADS not in tests:
        sys.exit('the test that draws threads is gone: name the new one here')
    one = lambda test: APP + ['--nocapture', '--exact', test]
    parts = [(one(t), a.seed) for t in tests] + [(MODELS, a.seed)]
    parts += [(one(THREADS), a.seed + n * APART) for n in range(1, a.windows)]
    until = time.monotonic() + a.seconds
    with tempfile.TemporaryDirectory() as folder:
        parts = [Part(cmd, seed, until, folder) for cmd, seed in parts]
        going = parts
        while going := [p for p in going if not p.over()]:
            time.sleep(1)
    return 1 if any(p.failures for p in parts) else 0


if __name__ == '__main__':
    sys.exit(main())
