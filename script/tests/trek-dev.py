#!/usr/bin/env python3
"""Tests for which crates `trek-dev check` tests (verify-trek's driver, macOS and Linux): those a
branch changed against origin/main and everything depending on them, all of them when that can't be
told. A throwaway repository with a stand-in for `cargo metadata`.

    python3 script/tests/trek-dev.py
"""
import importlib.machinery
import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
loader = importlib.machinery.SourceFileLoader('trek_dev', str(ROOT / '.agents/skills/verify-trek/scripts/trek-dev'))
spec = importlib.util.spec_from_loader('trek_dev', loader)
dev = importlib.util.module_from_spec(spec)
loader.exec_module(dev)

# name -> workspace crates it depends on
CRATES = {'trek-core': [], 'trek-agents': ['trek-core'], 'trek-app': ['trek-agents'], 'trek-phone': [], 'trek-parity': []}


class Scope(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name).resolve()
        for name in CRATES:
            self.write(f'crates/{name}/Cargo.toml', f'[package]\nname = "{name}"\n')
            self.write(f'crates/{name}/src/lib.rs', '// root\n')
        self.write('Cargo.toml', '[workspace]\n')
        os.makedirs(self.root / 'script')
        shutil.copy(ROOT / 'script' / 'ci-plan.py', self.root / 'script' / 'ci-plan.py')
        self.git('init', '-q', '-b', 'main')
        self.commit()
        self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
        self.git('checkout', '-q', '-b', 'work')
        self.metadata = {
            'workspace_root': str(self.root), 'workspace_members': list(CRATES),
            'packages': [{'id': n, 'name': n, 'manifest_path': str(self.root / 'crates' / n / 'Cargo.toml'),
                          'dependencies': [{'name': d} for d in deps]} for n, deps in CRATES.items()],
        }

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, path, text):
        full = self.root / path
        full.parent.mkdir(parents=True, exist_ok=True)
        full.write_text(text, encoding='utf-8')

    def git(self, *args):
        subprocess.run(['git', '-c', 'user.name=t', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false', *args],
                       cwd=self.root, check=True, capture_output=True)

    def commit(self):
        self.git('add', '.')
        self.git('commit', '-qm', 'change')

    def scope(self, **kw):
        return dev.check_scope(self.root, metadata=self.metadata, **kw)

    def test_the_changed_crate_and_what_depends_on_it(self):
        self.write('crates/trek-agents/src/lib.rs', '// changed\n')
        self.commit()
        found = self.scope()
        self.assertFalse(found['full'], found)
        self.assertEqual(found['packages'], ['trek-agents', 'trek-app', 'trek-parity'])
        self.assertIn('trek-agents: changed crates/trek-agents/src/lib.rs', found['why'])
        self.assertIn('trek-app: depends on trek-agents', found['why'])

    def test_what_is_not_committed_counts(self):
        self.write('crates/trek-phone/src/new.rs', '')
        self.write('crates/trek-app/src/lib.rs', '// edited\n')
        self.assertEqual(self.scope()['packages'], ['trek-app', 'trek-parity', 'trek-phone'])

    def test_mains_own_commits_are_not_the_branchs(self):
        self.write('crates/trek-phone/src/lib.rs', '// mine\n')
        self.commit()
        self.git('checkout', '-q', 'main')
        self.write('crates/trek-core/src/lib.rs', '// theirs\n')
        self.commit()
        self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
        self.git('checkout', '-q', 'work')
        self.assertEqual(self.scope()['packages'], ['trek-parity', 'trek-phone'])

    def test_what_every_crate_builds_on_runs_everything(self):
        for path in ('Cargo.toml', 'Cargo.lock', 'vendor/x/src/lib.rs', 'crates/trek-phone/build.rs', 'rust-toolchain.toml'):
            self.write(path, '# changed\n')
            found = self.scope()
            self.assertTrue(found['full'], path)
            self.assertIn(path, found['why'][0])
            self.git('checkout', '-q', '.')
            self.git('clean', '-qfd')

    def test_docs_alone_test_no_crate(self):
        self.write('docs/a.md', 'words\n')
        found = self.scope()
        self.assertEqual((found['full'], found['packages']), (False, []))

    def test_everything_when_asked_or_when_nothing_can_be_told(self):
        self.assertTrue(self.scope(every=True)['full'])
        self.assertTrue(self.scope()['full'])  # nothing differs: main itself, a tag
        self.write('crates/trek-phone/src/lib.rs', '// mine\n')
        self.git('update-ref', '-d', 'refs/remotes/origin/main')
        self.assertTrue(self.scope()['full'])


class Stopped(unittest.TestCase):
    """What stops a check without saying anything about the code (exit 1, never CHECK_FAILED)."""

    def test_a_full_disk_or_a_killed_build(self):
        for rc, output in ((1, 'cargo-locked: only 9 GB free, and a build wants 20; trim first (./bin/agent-cli disk)\n'),
                           (-9, ''), (137, 'error: could not compile\n')):
            self.assertEqual(dev.never_ran(rc, output).exit_code, 1, (rc, output))

    def test_a_compiler_or_toolchain_that_never_ran(self):
        for output in ("error: could not compile `trek-app`\n\nCaused by:\n  process didn't exit successfully: "
                       "`/x/bin/rustc --crate-name trek_app` (signal: 9, SIGKILL: kill)\n",
                       "error: toolchain '1.99.0-aarch64-apple-darwin' is not installed\n",
                       'error: failed to write x.o: No space left on device (os error 28)\n'):
            self.assertEqual(dev.never_ran(101, output).exit_code, 1, output)
        self.assertTrue(dev.out_of_space('shot failed: No space left on device (os error 28)'))
        self.assertFalse(dev.out_of_space('nothing on screen called basecamp'))

    def test_a_failed_test_or_compile_is_the_codes(self):
        crashed = ("error: test failed, to rerun pass `-p trek-core --lib`\n\nCaused by:\n  process didn't exit successfully: "
                   "`/x/target/debug/deps/trek_core-1a2b` (signal: 11, SIGSEGV: invalid memory reference)\n")
        for output in (crashed, 'error: test failed, to rerun pass `-p trek-core --lib`\n', 'error[E0308]: mismatched types\n'):
            self.assertIsNone(dev.never_ran(101, output), output)



class SharedFolder(unittest.TestCase):
    def test_a_relative_one_is_the_checkouts(self):
        root = Path(tempfile.gettempdir()).resolve() / 'checkout'
        env = {'TREK_SHARED_TARGET': 'cache', 'PATH': os.environ['PATH'], 'HOME': os.environ.get('HOME', '')}
        with mock.patch.dict(os.environ, env, clear=True), mock.patch.object(dev.platform, 'system', return_value='Darwin'):
            self.assertEqual(dev.Driver(root).cargo_target_dir(), root / 'cache')
            os.environ['TREK_SHARED_TARGET'] = str(root / 'elsewhere')
            self.assertEqual(dev.Driver(root).cargo_target_dir(), root / 'elsewhere')


if __name__ == '__main__':
    unittest.main(verbosity=1)
