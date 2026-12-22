#!/usr/bin/env python3
"""A long run of the random tests: crates/trek-app/tests/odd_texts.rs, and a model server's streams
in crates/trek-agents (.github/workflows/odd-texts.yml).

    python3 script/odd-texts.py --seconds 720 --seed 7 [--windows 3]

Runs the tests with new texts for that long, with --windows copies of the one that draws threads
(it takes one processor). Prints what each tried and, for a failure, the test and its seed. Never
the text, nor anything else the tests print: this log is public.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile

# The lines of a test's output that say nothing of a text.
SAFE = re.compile(r'(\w+ failed at TREK_ODD_SEED=\d+|\d+ (threads drawn|answers parsed|answers with charts drawn|model streams read|texts cut|pieces of terminal output|pictures, \d+ drawn)'
                  r'|test [\w:]+ \.\.\. (ok|FAILED)|test result: .*)')
# Seeds apart, so that no two copies try the same texts.
APART = 200_000

CARGO = ['cargo', 'test', '--config', '.github/ci-profile.toml', '--locked']
APP = ['-p', 'trek-app', '--test', 'odd_texts', '--', '--nocapture']
# What a model's server streams is read in a crate of its own, by a test beside the code.
MODELS = ['-p', 'trek-agents', '--lib', '--', '--nocapture', 'any_stream_ends_in_an_answer_or_an_error']


def safe_lines(output):
    """What of `output` may be shown: whole lines, or the end of one another test began."""
    return [m[0] for line in output.splitlines() if (m := re.search(SAFE.pattern + r'$', line.strip()))]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--seconds', type=int, required=True)
    ap.add_argument('--seed', type=int, required=True)
    ap.add_argument('--windows', type=int, default=3)
    a = ap.parse_args()
    if a.seconds < 1 or a.windows < 1:
        ap.error('at least one second and one window')
    print(f'{a.seconds} seconds from seed {a.seed}', flush=True)
    runs = []
    with tempfile.TemporaryDirectory() as tmp:
        threads = [CARGO + APP + [*(['threads_with_anything_in_them_draw'] if n else [])] for n in range(a.windows)]
        for n, cmd in enumerate([*threads, CARGO + MODELS]):
            at, out = os.path.join(tmp, f'at-{n}'), open(os.path.join(tmp, f'out-{n}'), 'w+b')
            os.mkdir(at)
            env = dict(os.environ, TREK_ODD_SECONDS=str(a.seconds), TREK_ODD_SEED=str(a.seed + n * APART), TREK_ODD_AT=at)
            runs.append((at, out, subprocess.Popen(cmd, env=env, stdout=out, stderr=subprocess.STDOUT)))
        failed = False
        for at, out, run in runs:
            try:
                # As much again as it was given: a text may come at the very end, and it isn't fast.
                code = run.wait(timeout=2 * a.seconds + 300)
            except subprocess.TimeoutExpired:
                run.kill()
                code = 'none: it hung'
            out.seek(0)
            print('\n'.join(safe_lines(out.read().decode(errors='replace'))), flush=True)
            if code != 0:
                failed = True
                # A used-up stack or a hang says nothing itself: where each test was.
                places = [f'{t} at {open(os.path.join(at, t)).read()}' for t in sorted(os.listdir(at))]
                print(f'::error::ended with {code}. The seeds it was at: {", ".join(places) or "none yet"}', flush=True)
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
