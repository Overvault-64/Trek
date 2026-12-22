#!/usr/bin/env python3
"""Does a change touch app code, so the live checks (.github/workflows/live.yml) must run on it?

    python3 script/live-plan.py [FILE...]      (no files: git diff --name-only --no-renames HEAD^1 HEAD)

Prints `true` or `false`. App code is anything but what no build of Trek reads: the docs (but
docs/parity/, the ledger the live checks run), the site, the iPhone and Android apps, media, the brand files,
the workflows other than live.yml, CI's own scripts and test-runner config, the scripts' tests,
Markdown and the
licence files. And even those count when a
crate names the file, or a folder of it two levels deep or more, in a string that ends there:
crates/trek-core/skills/*/SKILL.md (inside a crate), ios/scripts/phone-update.sh and
ios/TrekDriver/… (read by crates), assets/brand (read by tests).

A file in crates/ counts unless it is provably only tests, which no build Live runs compiles (CI
runs them): a file under crates/<crate>/tests/ that no other source embeds, or a module under src/
that only a test build has (`#![cfg(test)]`, or every `mod` line for it, at the file's top level,
is under `#[cfg(test)]` or `#[cfg(all(test, …))]`). A name (`*_test.rs`, `tests.rs`) proves nothing.
Used by live.yml's first job, the nightly and script/merge-pr; script/tests/merge-pr.py tests it.
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

ALWAYS = ('crates/', 'vendor/', 'docs/parity/', '.github/workflows/live.yml', '.agents/skills/verify-trek/')
# Never built into Trek, whatever a crate's example strings say (file_kind's tests name ci.yml).
NEVER = ('.github/', 'script/ci-', 'script/tests/', '.config/nextest.toml')
NOT_APP = re.compile(r'^(docs/|site/|ios/|android/|media/|evidence/|assets/brand/|\.github/|script/(ci-|tests/|site/)|\.config/nextest\.toml$)|\.md$|'
                     r'^(LICENSE|NOTICE|\.gitignore|\.gitattributes)$')


def crate_sources(root):
    out = []
    for base, dirs, files in os.walk(os.path.join(root, 'crates')):
        dirs[:] = [d for d in dirs if d != 'target']
        for f in files:
            if f.endswith('.rs') or f == 'Cargo.toml':
                try:
                    with open(os.path.join(base, f), encoding='utf-8', errors='replace') as fh:
                        out.append(fh.read())
                except OSError:
                    pass
    return out


def named_by_a_crate(path, sources):
    parts = path.split('/')
    needles = [path] + ['/'.join(parts[:i]) for i in range(len(parts) - 1, 1, -1)]
    if len(parts) == 1:
        # A crate reaches a file at the root only by climbing to it (include_str!("../../README.md")).
        # The name alone, or at the end of a deeper path ("references/features/README.md"), is some
        # other file: crates' tests and demo data write "README.md" by the dozen.
        climb = re.compile(r'"(\.\./)+' + re.escape(path) + '"')
        return any(climb.search(t) for t in sources)
    pattern = re.compile('(' + '|'.join(re.escape(n) for n in needles) + ')/?"')
    return any(pattern.search(t) for t in sources)


class Checkout:
    """The files of a checkout, as the test-only rule reads them."""

    def __init__(self, root):
        self.root, self.kept = root, {}

    def read(self, path):
        if path not in self.kept:
            self.kept[path] = self._read(path)
        return self.kept[path]

    def _read(self, path):
        try:
            with open(os.path.join(self.root, path), encoding='utf-8', errors='replace') as fh:
                return fh.read()
        except OSError:
            return None

    def grep(self, needles):
        """The Rust files and manifests under crates/ that hold one of `needles`."""
        out = []
        for base, dirs, files in os.walk(os.path.join(self.root, 'crates')):
            dirs[:] = [d for d in dirs if d != 'target']
            for f in files:
                if f.endswith('.rs') or f == 'Cargo.toml':
                    path = os.path.relpath(os.path.join(base, f), self.root).replace(os.sep, '/')
                    text = self.read(path) or ''
                    if any(n in text for n in needles):
                        out.append(path)
        return out


class Commit:
    """The same, of a commit this repository has, whatever is checked out."""

    def __init__(self, root, sha):
        self.root, self.sha, self.kept = root, sha, {}

    def _git(self, *args):
        return subprocess.run(['git', *args], cwd=self.root, capture_output=True)

    def read(self, path):
        if path not in self.kept:
            p = self._git('show', f'{self.sha}:{path}')
            self.kept[path] = p.stdout.decode('utf-8', 'replace') if p.returncode == 0 else None
        return self.kept[path]

    def grep(self, needles):
        p = self._git('grep', '-l', '-F', *[x for n in needles for x in ('-e', n)], self.sha, '--',
                      'crates/*.rs', 'crates/*Cargo.toml')
        if p.returncode > 1:
            raise RuntimeError(p.stderr.decode('utf-8', 'replace').strip())
        return [line.split(':', 1)[1] for line in p.stdout.decode().splitlines()]


# What compiles a file into a build by its path: the strings in one of these.
EMBEDS = re.compile(r'(?:include(?:_str|_bytes)?!\s*\(|#\s*\[\s*(?:path|folder)\s*=|^\s*path\s*=)'
                    r'([^;\n]*(?:\n[^;\n]*){0,3})', re.M)
# What a file holding one of those has in it.
EMBED_MARKS = ('include_str!', 'include_bytes!', 'include!', '#[path', 'folder = "', 'path = "')
TEST_DIR = re.compile(r'^crates/[^/]+/(tests/.+)$')


def embedded(tree):
    """The strings by which sources outside the tests folders embed files (looked for once)."""
    if getattr(tree, 'embeds', None) is None:
        tree.embeds = []
        for path in tree.grep(EMBED_MARKS):
            if TEST_DIR.match(path):
                continue
            for m in EMBEDS.finditer(tree.read(path) or ''):
                tree.embeds += re.findall(r'"([^"\n]*)"', m.group(1))
    return tree.embeds


def split_args(s):
    out, depth, cur = [], 0, ''
    for ch in s:
        depth += {'(': 1, ')': -1}.get(ch, 0)
        if ch == ',' and depth == 0:
            out.append(cur.strip())
            cur = ''
        else:
            cur += ch
    return out + ([cur.strip()] if cur.strip() else [])


def needs_test(pred):
    """Whether a cfg predicate is false in every build but a test one."""
    pred = pred.strip()
    m = re.fullmatch(r'(all|any)\s*\((.*)\)', pred, re.S)
    if not m:
        return pred == 'test'
    args = split_args(m.group(2))
    return (any if m.group(1) == 'all' else all)(needs_test(a) for a in args) and bool(args)


def declarations(text, name):
    """For each top-level `mod name;` line of a file, whether it is under a test-only cfg; None when
    the file declares it in a way this can't read (indented, inline, #[path], cfg_attr)."""
    lines = text.splitlines()
    decl = re.compile(r'^((?:#\[[^\]]*\]\s*)*)(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+' + re.escape(name) + r'\s*;')
    mention = re.compile(r'\bmod\s+' + re.escape(name) + r'\b')
    out = []
    for i, line in enumerate(lines):
        m = decl.match(line)
        if not m:
            if mention.search(line) and not line.lstrip().startswith('//'):
                return None
            continue
        attrs = re.findall(r'#\[[^\]]*\]', m.group(1))
        for above in reversed(lines[:i]):
            s = above.strip()
            if s.startswith('#[') and s.split('//')[0].rstrip().endswith(']'):
                attrs.append(s)
            elif not s.startswith('//'):
                if s and not s.endswith((';', '{', '}')):
                    return None  # the inside of an attribute spread over lines
                break
        if any(a.startswith(('#[path', '#[cfg_attr')) for a in attrs):
            return None
        cfgs = [re.fullmatch(r'#\[cfg\((.*)\)\]', a) for a in attrs]
        out.append(any(c and needs_test(c.group(1)) for c in cfgs))
    return out


def inner_cfgs(text):
    """The `#![cfg(…)]` lines at a file's head (one further down may be inside a string)."""
    for line in text.splitlines():
        s = line.strip()
        m = re.fullmatch(r'#!\[cfg\((.*)\)\]', s)
        if m:
            yield m.group(1)
        elif s and not s.startswith(('//', '#![')):
            return


def gated_to_tests(tree, path, depth=0):
    """Whether the file's own cfg, or every `mod` line for it, asks for a test build."""
    m = re.fullmatch(r'(crates/[^/]+/src)/(.+)\.rs', path)
    text = tree.read(path) if m else None
    if text is None or depth > 20:
        return False
    src, parts = m.group(1), m.group(2).split('/')
    if parts[-1] == 'mod':
        parts = parts[:-1]
    if not parts or parts in (['lib'], ['main']) or parts[0] == 'bin':
        return False
    if any(needs_test(pred) for pred in inner_cfgs(text)):
        return True
    up = '/'.join(parts[:-1])
    parents = [f'{src}/{up}.rs', f'{src}/{up}/mod.rs'] if up else [f'{src}/lib.rs', f'{src}/main.rs']
    found = False
    for parent in parents:
        above = tree.read(parent)
        if above is None:
            continue
        gated = declarations(above, parts[-1])
        if gated is None:
            return False
        if gated:
            found = True
            if not (all(gated) or test_module(tree, parent, depth + 1)):
                return False
    return found


def test_module(tree, path, depth=0):
    """Whether the file crates/<crate>/src/… is compiled in a test build and no other: gated so,
    and no other source embeds it by its path."""
    if not gated_to_tests(tree, path, depth):
        return False
    file = '/'.join(path.split('/')[-2:]) if path.endswith('/mod.rs') else path.split('/')[-1]
    return not any(s == file or s.endswith('/' + file) for s in embedded(tree))


def test_only(path, tree):
    m = TEST_DIR.match(path)
    if not m:
        return test_module(tree, path)
    # A source under tests/ that a build compiles may embed anything beside it by a path this
    # doesn't follow: then none of the tests folders is only tests.
    if any(s.endswith('.rs') and re.search(r'(?:^|/)tests/', s) for s in embedded(tree)):
        return False
    for s in embedded(tree):
        named = re.search(r'(?:^|/)(tests(?:/.*)?)$', s.rstrip('/'))
        if named and (m.group(1) == named.group(1) or m.group(1).startswith(named.group(1) + '/')):
            return False
    return True


def app_code(files, root=ROOT, tree=None, tests_count=False):
    """Whether any of the files is app code. `tree` is where the test-only rule reads them (the
    checkout at `root` by default); with `tests_count` a crate's tests are app code too, as CI
    sees them."""
    tree = tree or Checkout(root)
    sources = None
    for f in files:
        if not tests_count and f.startswith('crates/') and test_only(f, tree):
            continue
        if f.startswith(ALWAYS) or not NOT_APP.search(f):
            return True
        if f.startswith(NEVER):
            continue
        if sources is None:
            sources = crate_sources(root)
        if named_by_a_crate(f, sources):
            return True
    return False


def changed_files(cwd=None):
    out = subprocess.run(['git', 'diff', '--name-only', '--no-renames', 'HEAD^1', 'HEAD'],
                         check=True, capture_output=True, text=True, cwd=cwd).stdout
    return [l for l in out.splitlines() if l]


if __name__ == '__main__':
    files = sys.argv[1:] or changed_files()
    print('true' if app_code(files) else 'false')
