#!/usr/bin/env python3
"""Every message saved in this computer's Trek, read and drawn as Trek does it (macOS).

    python3 script/saved-texts.py [--workers 3] [--every 1] [--binary <built test>]

Works on a copy of the database in a temporary folder, deleted at the end however it ends. The run
has no network and can't write outside that folder. Prints counts and places in Trek's code: never
a text, a title, a path or a name. For this computer only: its output is fine to share, its input
isn't, so this runs in no workflow.
"""
import argparse
import os
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile

TEST = 'every_saved_message_is_read_and_drawn'
# All that is passed on of what the test prints.
SAFE = re.compile(r'(\d+ items read, \d+ threads drawn in \d+ rows, \d+ took over five seconds|failed \d+ times at [\w./+@-]*:?\d*)')


def database():
    home = os.path.expanduser('~/Library/Application Support/dev.trek.Trek')
    return os.path.join(os.environ.get('TREK_DATA_DIR') or home, 'trek.sqlite')


def copy(source, to, every):
    """`source` as it is now, Trek running or not; without where its threads worked, which the test
    has no business in."""
    have = sqlite3.connect(f'file:{source}?mode=ro', uri=True)
    made = sqlite3.connect(to)
    have.backup(made)
    have.close()
    made.execute("UPDATE threads SET cwd = NULL, project_id = NULL, native_id = NULL, archived_at = NULL, "
                 "worktree_path = NULL, worktree_branch = NULL, worktree_base = NULL, parent_id = NULL, "
                 "side_of = NULL, run_state = 'idle'")
    if every > 1:
        made.execute('DELETE FROM threads WHERE rowid % ? <> 0', (every,))
    made.commit()
    made.close()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--workers', type=int, default=3)
    ap.add_argument('--every', type=int, default=1, help='only every so many threads')
    ap.add_argument('--binary', help='the built saved_texts test (built here without it)')
    a = ap.parse_args()
    if a.workers < 1 or a.every < 1:
        ap.error('at least one worker, and every thread at most')
    if sys.platform != 'darwin':
        sys.exit("macOS only: it is what keeps the run off the network")
    if a.binary:
        cmd = [os.path.abspath(a.binary)]
    else:
        cmd = ['script/cargo-locked', 'test', '--locked', '-p', 'trek-app', '--test', 'saved_texts', '--no-run', '--message-format=short']
        built = subprocess.run(cmd, stderr=subprocess.PIPE, text=True)
        found = re.search(r'\((\S*saved_texts-\w+)\)', built.stderr)
        if built.returncode or not found:
            sys.exit(f'the test did not build:\n{built.stderr[-3000:]}')
        cmd = [os.path.abspath(found[1])]
    tmp = os.path.realpath(tempfile.mkdtemp(prefix='trek-saved-texts-'))
    os.chmod(tmp, 0o700)
    runs, failed = [], False
    # Stopped from outside, it still deletes the copy.
    for sig in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, lambda *_: sys.exit('stopped'))
    try:
        copy(database(), os.path.join(tmp, 'trek.sqlite'), a.every)
        rules = f'(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* (subpath "{tmp}") (subpath "/dev"))'

        def start(n, first):
            own = os.path.join(tmp, str(n))
            os.makedirs(own, exist_ok=True)
            mine = os.path.join(own, 'trek.sqlite')
            if not os.path.exists(mine):
                # Each its own, a clone where the disk can: opening one brings it up to date.
                subprocess.run(['cp', '-c', os.path.join(tmp, 'trek.sqlite'), mine], check=True)
            env = dict(os.environ, TREK_SAVED_DB=mine, TREK_SAVED_PART=str(n), TREK_SAVED_PARTS=str(a.workers),
                       TREK_SAVED_FROM=str(first), TREK_SAVED_AT=os.path.join(own, 'at'), TMPDIR=own, HOME=own)
            out = open(os.path.join(own, 'out'), 'w+b')
            return n, out, subprocess.Popen(['nice', '-n', '10', 'sandbox-exec', '-p', rules, *cmd, '--ignored', '--nocapture', TEST],
                                            env=env, cwd=own, stdout=out, stderr=subprocess.STDOUT)

        runs = [start(n, 0) for n in range(a.workers)]
        while runs:
            n, out, run = runs.pop(0)
            code = run.wait()
            out.seek(0)
            lines = [m[0] for line in out.read().decode(errors='replace').splitlines() if (m := SAFE.search(line))]
            print('\n'.join(lines), flush=True)
            failed |= any(line.startswith('failed') for line in lines)
            if code:
                # A used-up stack ends the run where it is: said, and gone on from after it.
                failed = True
                at = os.path.join(tmp, str(n), 'at')
                if not os.path.exists(at):
                    print(f'ended with {code} before the first message', flush=True)
                    continue
                print(f'ended with {code}, and goes on after it', flush=True)
                first = int(open(at).read()) + 1
                os.remove(at)
                runs.append(start(n, first))
    finally:
        for _, _, run in runs:
            if run.poll() is None:
                run.kill()
                run.wait()
        shutil.rmtree(tmp, ignore_errors=True)
    print('the copy is deleted' if not os.path.exists(tmp) else 'THE COPY IS STILL THERE: delete it')
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
