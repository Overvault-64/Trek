#!/usr/bin/env python3
"""Tests for script/live-plan.py (what counts as app code for the live checks) and script/merge-pr
(it won't merge a pull request whose head lacks a passing CI run, or, for app code, a passing Live
run on all three platforms). GitHub's API is a stand-in.

    python3 script/tests/merge-pr.py
"""
import importlib.machinery
import importlib.util
import os
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    spec = importlib.util.spec_from_loader(name, loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


plan = load('live_plan', os.path.join(ROOT, 'script', 'live-plan.py'))
merge = load('merge_pr', os.path.join(ROOT, 'script', 'merge-pr'))

SHA = 'a' * 40
LIVE_OK = [{'name': n, 'conclusion': 'success'} for n in merge.LIVE_JOBS] + [{'name': 'Live plan', 'conclusion': 'success'}]


class AppCode(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = self.tmp.name
        os.makedirs(os.path.join(self.root, 'crates', 'trek-app', 'src'))
        with open(os.path.join(self.root, 'crates', 'trek-app', 'src', 'phone.rs'), 'w') as f:
            f.write('const S: &str = include_str!("../../../ios/scripts/phone-update.sh");\n'
                    'fn t() { std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/brand")); }\n')

    def tearDown(self):
        self.tmp.cleanup()

    def app(self, *files):
        return plan.app_code(list(files), self.root)

    def test_docs_the_site_and_the_phone_apps_are_not_app_code(self):
        self.assertFalse(self.app('docs/CI.md', 'README.md', 'site/index.html', 'ios/Trek/App.swift',
                                  'android/app/src/main/java/dev/trek/mobile/MainActivity.kt', 'android/build.gradle.kts',
                                  '.github/workflows/ci.yml', 'media/x.mp4', 'LICENSE',
                                  'script/ci-gate.py', 'script/tests/ci-gate.py', 'script/site/stamp.py',
                                  '.config/nextest.toml', '.github/actions/rust-setup/action.yml'))

    def test_anything_in_a_crate_is_app_code_markdown_too(self):
        self.assertTrue(self.app('crates/trek-core/skills/create-verification-skill/SKILL.md'))
        self.assertTrue(self.app('crates/trek-app/README.md'))
        self.assertTrue(self.app('docs/a.md', 'crates/trek-app/src/lib.rs'))

    def test_a_file_outside_the_crates_that_a_crate_reads_is_app_code(self):
        self.assertTrue(self.app('ios/scripts/phone-update.sh'))
        self.assertTrue(self.app('assets/brand/mark.svg'))
        self.assertFalse(self.app('ios/scripts/other.sh'))

    def test_a_root_file_is_app_code_only_where_a_crate_reaches_it_by_a_path(self):
        with open(os.path.join(self.root, 'crates', 'trek-app', 'src', 'demo.rs'), 'w') as f:
            f.write('let files = vec![file("README.md", Modified)]; let n = "NOTICE";\n'
                    'let map = skill.join("references/features/README.md"); let l = "fonts/../NOTICE";\n')
        self.assertFalse(self.app('README.md'))
        with open(os.path.join(self.root, 'crates', 'trek-app', 'src', 'about.rs'), 'w') as f:
            f.write('const NOTICE: &str = include_str!("../../../NOTICE");\n')
        self.assertTrue(self.app('NOTICE'))

    def test_a_workflow_is_not_app_code_even_where_a_crate_names_it(self):
        with open(os.path.join(self.root, 'crates', 'trek-app', 'src', 'kinds.rs'), 'w') as f:
            f.write('assert_eq!(kind(".github/workflows/ci.yml"), Kind::Yaml);\n')
        self.assertFalse(self.app('.github/workflows/ci.yml'))

    def test_the_ledger_live_yml_and_unknown_places_are_app_code(self):
        self.assertTrue(self.app('docs/parity/ledger.toml'))
        self.assertTrue(self.app('.github/workflows/live.yml'))
        self.assertTrue(self.app('plugins/trail-notes/plugin.toml'))
        self.assertTrue(self.app('script/linux/packages.sh'))
        self.assertTrue(self.app('Cargo.lock'))


class TestOnly(unittest.TestCase):
    """A change to a crate's tests alone needs no live run; anything a build of Trek compiles does."""

    FILES = {
        'crates/trek-app/src/lib.rs': (
            '#[cfg(test)]\nmod gated;\n#[cfg(all(test, windows))]\nmod shims;\n'
            '#[cfg(any(test, feature = "shots"))]\nmod demo;\n#[cfg(not(test))]\nmod real;\n'
            'mod speed_test;\n#[cfg(test)] // why\nmod commented;\nmod outer;\n#[cfg(test)]\nmod whole;\n'
            '#[cfg(test)]\nmod borrowed;\n#[path = "borrowed.rs"]\nmod shipped;\n'
            '#[cfg(test)]\n#[macro_use] mod helpers;\nmod after;\nmod sample;\n#[cfg(test)]\nmod upper;\n'
            '#[path = "upper.rs"]\nmod reused;\n'),
        'crates/trek-app/src/sample.rs': 'const S: &str = r#"\n#![cfg(test)]\n"#;\n',
        'crates/trek-app/src/upper.rs': 'mod lower;\n',
        'crates/trek-app/src/upper/lower.rs': '',
        'crates/trek-app/src/gated.rs': '',
        'crates/trek-app/src/shims.rs': '',
        'crates/trek-app/src/demo.rs': '',
        'crates/trek-app/src/real.rs': '',
        'crates/trek-app/src/speed_test.rs': '',
        'crates/trek-app/src/commented.rs': '',
        'crates/trek-app/src/borrowed.rs': '',
        'crates/trek-app/src/after.rs': '',
        'crates/trek-app/src/whole.rs': 'mod inside;\n',
        'crates/trek-app/src/whole/inside.rs': '',
        'crates/trek-app/src/outer.rs': '#[cfg(test)]\nmod tests;\nmod part;\n',
        'crates/trek-app/src/outer/tests.rs': '',
        'crates/trek-app/src/outer/part.rs': '',
        'crates/trek-app/src/own.rs': '#![cfg(test)]\n',
        'crates/trek-app/tests/browser.rs': '',
        'crates/trek-app/tests/fixtures/page.html': '',
        'crates/trek-app/tests/fixtures/shipped.json': '',
        'crates/trek-app/src/shipped_data.rs': 'const S: &str = include_str!(\n    "../tests/fixtures/shipped.json"\n);\n',
    }

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = self.tmp.name
        for path, text in self.FILES.items():
            full = os.path.join(self.root, path)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, 'w', encoding='utf-8') as f:
                f.write(text)

    def tearDown(self):
        self.tmp.cleanup()

    def needs_live(self, path, tree=None):
        return plan.app_code([path], self.root, tree)

    def test_tests_and_test_only_modules(self):
        for path in ('tests/browser.rs', 'tests/fixtures/page.html', 'tests/gone.rs', 'src/gated.rs', 'src/shims.rs',
                     'src/outer/tests.rs', 'src/own.rs', 'src/whole.rs', 'src/whole/inside.rs'):
            self.assertFalse(self.needs_live(f'crates/trek-app/{path}'), path)

    def test_everything_a_build_compiles_or_cannot_be_told(self):
        for path in ('src/lib.rs', 'src/demo.rs', 'src/real.rs', 'src/speed_test.rs', 'src/commented.rs',
                     'src/outer.rs', 'src/outer/part.rs', 'src/borrowed.rs', 'src/after.rs', 'src/sample.rs', 'src/upper/lower.rs', 'src/deleted.rs', 'src/notes.md',
                     'tests/fixtures/shipped.json', 'Cargo.toml', 'examples/x.rs', 'build.rs'):
            self.assertTrue(self.needs_live(f'crates/trek-app/{path}'), path)
        self.assertTrue(plan.app_code(['crates/trek-app/tests/browser.rs', 'crates/trek-app/src/real.rs'], self.root))

    def test_a_test_source_a_build_compiles_takes_the_tests_folders_with_it(self):
        with open(os.path.join(self.root, 'crates/trek-app/src/helped.rs'), 'w', encoding='utf-8') as f:
            f.write('#[path = "../tests/helper.rs"]\nmod helper;\n')
        for path in ('tests/fixtures/page.html', 'tests/browser.rs'):
            self.assertTrue(self.needs_live(f'crates/trek-app/{path}'), path)

    def test_ci_still_counts_tests(self):
        self.assertTrue(plan.app_code(['crates/trek-app/tests/browser.rs'], self.root, tests_count=True))
        self.assertFalse(plan.app_code(['docs/CI.md'], self.root, tests_count=True))

    def test_a_commit_is_read_whatever_is_checked_out(self):
        def git(*args):
            return subprocess.run(['git', '-c', 'user.name=t', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false',
                                   *args], cwd=self.root, check=True, capture_output=True, text=True).stdout.strip()

        git('init', '-q')
        git('add', '.')
        git('commit', '-qm', 'one')
        sha = git('rev-parse', 'HEAD')
        # The checkout moves on: the module is no longer gated here, and still is in that commit.
        with open(os.path.join(self.root, 'crates/trek-app/src/lib.rs'), 'w', encoding='utf-8') as f:
            f.write('mod gated;\n')
        self.assertTrue(self.needs_live('crates/trek-app/src/gated.rs'))
        commit = plan.Commit(self.root, sha)
        self.assertFalse(self.needs_live('crates/trek-app/src/gated.rs', commit))
        self.assertFalse(self.needs_live('crates/trek-app/tests/browser.rs', commit))
        self.assertTrue(self.needs_live('crates/trek-app/tests/fixtures/shipped.json', commit))


class FakeGh:
    def __init__(self, files, ci=(('completed', 'success'),), live=()):
        self.pr_data = {'state': 'open', 'draft': False, 'merged': False, 'head': {'sha': SHA}}
        self.file_list = files
        self.ci = [{'id': 100 + i, 'status': s, 'conclusion': c, 'created_at': f'2026-11-28T0{i}:00:00Z'}
                   for i, (s, c) in enumerate(ci)]
        self.live = [{'id': 200 + i, 'status': 'completed', 'conclusion': 'success', 'created_at': f'2026-11-28T0{i}:00:00Z'}
                     for i in range(len(live))]
        self.live_jobs = {200 + i: jobs for i, jobs in enumerate(live)}
        self.ci_jobs = {}
        self.merged = None
        # What GitHub answers each time it's asked; the last answer repeats.
        self.mergeable = [('MERGEABLE', 'CLEAN')]
        self.asked = 0
        self.readable = True

    def tree(self, n, sha, root):
        assert sha == SHA
        return plan.Checkout(root) if self.readable else None

    def mergeability(self, n):
        self.asked += 1
        return self.mergeable[min(self.asked, len(self.mergeable)) - 1]

    def pr(self, n):
        return self.pr_data

    def files(self, n):
        return self.file_list

    def runs(self, workflow, sha):
        assert sha == SHA
        return self.ci if workflow == 'ci.yml' else self.live

    def jobs(self, run_id):
        return self.live_jobs[run_id] if run_id in self.live_jobs else self.ci_jobs.get(run_id, [])


class MergePr(unittest.TestCase):
    def verdict(self, gh):
        return merge.verdict(7, gh, ROOT, delay=0)[0]

    def passed(self, **kw):
        return FakeGh(['crates/trek-app/src/lib.rs'], live=[LIVE_OK], **kw)

    def test_a_conflict_does_not_merge_whatever_passed(self):
        # #168: CI and Live had passed on its head, and it conflicted with main.
        for answer in (('CONFLICTING', 'DIRTY'), ('CONFLICTING', 'UNKNOWN'), ('MERGEABLE', 'DIRTY')):
            gh = self.passed()
            gh.mergeable = [answer]
            ok, why = merge.verdict(7, gh, ROOT, delay=0)
            self.assertFalse(ok, answer)
            self.assertTrue(any('conflicts with its base' in line for line in why), why)

    def test_unknown_is_asked_again(self):
        gh = self.passed()
        gh.mergeable = [('UNKNOWN', 'UNKNOWN'), ('UNKNOWN', 'UNKNOWN'), ('MERGEABLE', 'CLEAN')]
        self.assertTrue(self.verdict(gh))
        self.assertEqual(gh.asked, 3)
        gh = self.passed()
        gh.mergeable = [('UNKNOWN', 'UNKNOWN'), ('CONFLICTING', 'DIRTY')]
        self.assertFalse(self.verdict(gh))
        # Never worked out: not merged on a guess.
        gh = self.passed()
        gh.mergeable = [('UNKNOWN', 'UNKNOWN')]
        ok, why = merge.verdict(7, gh, ROOT, tries=4, delay=0)
        self.assertFalse(ok)
        self.assertEqual(gh.asked, 4)
        self.assertTrue(any('try again' in line for line in why), why)

    def test_behind_and_blocked_say_so(self):
        for state, said in (('BEHIND', 'is behind its base'), ('BLOCKED', "blocked by its base's protection")):
            gh = self.passed()
            gh.mergeable = [('MERGEABLE', state)]
            ok, why = merge.verdict(7, gh, ROOT, delay=0)
            self.assertFalse(ok, state)
            self.assertTrue(any(said in line for line in why), why)

    def test_checks_outside_the_gate_do_not_hold_it(self):
        # UNSTABLE: a check that isn't required failed or is running. CI and Live are what count here.
        for state in ('UNSTABLE', 'HAS_HOOKS'):
            gh = self.passed()
            gh.mergeable = [('MERGEABLE', state)]
            self.assertTrue(self.verdict(gh), state)

    def test_an_app_change_with_ci_and_live_passed_merges(self):
        self.assertTrue(self.verdict(FakeGh(['crates/trek-app/src/lib.rs'], live=[LIVE_OK])))

    def test_an_app_change_without_a_live_run_does_not(self):
        self.assertFalse(self.verdict(FakeGh(['crates/trek-app/src/lib.rs'])))

    def test_a_live_run_with_a_platform_that_failed_or_skipped_does_not_count(self):
        for bad in ('failure', 'skipped', 'cancelled'):
            jobs = [dict(j, conclusion=bad) if j['name'] == 'Live (Windows)' else j for j in LIVE_OK]
            self.assertFalse(self.verdict(FakeGh(['crates/trek-app/src/lib.rs'], live=[jobs])), bad)
        # An older failed run beside a passing one: the passing one counts.
        jobs = [dict(j, conclusion='failure') for j in LIVE_OK]
        self.assertTrue(self.verdict(FakeGh(['crates/trek-app/src/lib.rs'], live=[jobs, LIVE_OK])))

    def test_a_cancelled_ci_or_live_run_is_refused(self):
        app = ['crates/trek-app/src/lib.rs']
        # The run ends "failure" when its summary job still ran, "cancelled" when nothing did.
        for ended in ('cancelled', 'failure'):
            ok, why = merge.verdict(7, FakeGh(app, ci=(('completed', ended),), live=[LIVE_OK]), ROOT, delay=0)
            self.assertFalse(ok, ended)
            self.assertTrue(any(f'ended {ended}' in line for line in why), why)
        # Live, all three platforms cancelled or only one: its status ("Cancelled") isn't asked.
        for stopped in (merge.LIVE_JOBS, merge.LIVE_JOBS[:1]):
            jobs = [dict(j, conclusion='cancelled') if j['name'] in stopped else j for j in LIVE_OK]
            ok, why = merge.verdict(7, FakeGh(app, live=[jobs + [{'name': 'Live result', 'conclusion': 'failure'}]]), ROOT, delay=0)
            self.assertFalse(ok, stopped)
            self.assertTrue(any('no Live run passed' in line for line in why), why)

    def test_a_docs_change_needs_no_live_run(self):
        self.assertTrue(self.verdict(FakeGh(['docs/CI.md'])))
        self.assertTrue(self.verdict(FakeGh(['docs/CI.md'], ci=())))

    def test_a_change_to_tests_alone_needs_ci_and_no_live_run(self):
        ok, why = merge.verdict(7, FakeGh(['crates/trek-app/tests/browser.rs', 'docs/CI.md']), ROOT, delay=0)
        self.assertTrue(ok, why)
        self.assertTrue(any('only tests' in line for line in why), why)
        # CI is what runs them: no run on the head is not a pass.
        self.assertFalse(self.verdict(FakeGh(['crates/trek-app/tests/browser.rs'], ci=())))
        self.assertFalse(self.verdict(FakeGh(['crates/trek-app/tests/browser.rs'], ci=(('completed', 'failure'),))))
        # With anything else, or a head whose files can't be had, Live is needed.
        self.assertFalse(self.verdict(FakeGh(['crates/trek-app/tests/browser.rs', 'crates/trek-app/src/lib.rs'])))
        gh = FakeGh(['crates/trek-app/tests/browser.rs'])
        gh.readable = False
        self.assertFalse(self.verdict(gh))

    def test_ci_must_have_passed_on_the_head(self):
        for ci in ((('completed', 'failure'),), (('in_progress', None),), (('completed', 'success'), ('completed', 'failure'))):
            self.assertFalse(self.verdict(FakeGh(['crates/trek-app/src/lib.rs'], ci=ci, live=[LIVE_OK])), ci)
        # The newest run decides: a rerun that passed after a failure.
        self.assertTrue(self.verdict(FakeGh(['crates/trek-app/src/lib.rs'], ci=(('completed', 'failure'), ('completed', 'success')), live=[LIVE_OK])))
        # Two runs made in the same second: the later id (which cancelled the other) decides,
        # in whatever order GitHub lists them.
        for order in (1, -1):
            gh = FakeGh(['crates/trek-app/src/lib.rs'], ci=(('completed', 'cancelled'), ('completed', 'success')), live=[LIVE_OK])
            for r in gh.ci:
                r['created_at'] = '2026-12-11T04:37:19Z'
            gh.ci = gh.ci[::order]
            self.assertTrue(self.verdict(gh), order)
            gh.ci[0]['conclusion'], gh.ci[1]['conclusion'] = gh.ci[1]['conclusion'], gh.ci[0]['conclusion']
            self.assertFalse(self.verdict(gh), order)
        # No CI run at all on an app change.
        self.assertFalse(self.verdict(FakeGh(['crates/trek-app/src/lib.rs'], ci=(), live=[LIVE_OK])))

    def test_a_linux_only_run_is_never_proof_for_a_merge(self):
        # The label on the pull request: refused whatever the run says.
        gh = self.passed()
        gh.pr_data['labels'] = [{'name': 'live'}, {'name': 'ci:linux'}]
        ok, why = merge.verdict(7, gh, ROOT, delay=0)
        self.assertFalse(ok)
        self.assertTrue(any('Linux only' in line and 'never proof' in line for line in why), why)
        # A draft with the label hears both reasons (so a dry run on a draft names the label).
        gh = self.passed()
        gh.pr_data['labels'] = [{'name': 'ci:linux'}]
        gh.pr_data['draft'] = True
        ok, why = merge.verdict(7, gh, ROOT, delay=0)
        self.assertFalse(ok)
        self.assertTrue(any('draft' in line for line in why) and any('ci:linux' in line for line in why), why)
        # Another label alone changes nothing.
        gh = self.passed()
        gh.pr_data['labels'] = [{'name': 'live'}]
        self.assertTrue(self.verdict(gh))
        # The label taken off but the newest run on the head still the Linux-only one.
        gh = self.passed()
        gh.ci_jobs[100] = [{'name': 'Plan', 'conclusion': 'success'}, {'name': 'CI result (Linux only)', 'conclusion': 'success'}]
        ok, why = merge.verdict(7, gh, ROOT, delay=0)
        self.assertFalse(ok)
        self.assertTrue(any('Linux-only run' in line for line in why), why)
        # A full run's summing-up job is named "CI result".
        gh = self.passed()
        gh.ci_jobs[100] = [{'name': 'Plan', 'conclusion': 'success'}, {'name': 'CI result', 'conclusion': 'success'}]
        self.assertTrue(self.verdict(gh))

    def test_a_draft_or_closed_pull_request_does_not_merge(self):
        gh = FakeGh(['docs/CI.md'])
        gh.pr_data['draft'] = True
        self.assertFalse(self.verdict(gh))
        gh = FakeGh(['docs/CI.md'])
        gh.pr_data['state'] = 'closed'
        self.assertFalse(self.verdict(gh))


if __name__ == '__main__':
    unittest.main(verbosity=1)
