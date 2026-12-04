"""Spec #78: setup checks diagnose an incompatible launcher without failing."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from watchdog_app import project_setup


class SetupGlobalWarningTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.repo = self.root/'project with spaces'
        self.repo.mkdir()
        repo, items = project_setup.proposals(
            self.repo, area='personal', priority='alta', summary='Demo',
            dispatch={'model': 'gpt', 'effort': 'medium', 'permissions': 'full access',
                      'executor-tests': 'make unit', 'integration-tests': 'make test',
                      'limits': 'Preserve panels',
                      'always-ask': 'Push and deploy'})
        project_setup.apply(repo, items)
        self.bin = self.root/'bin'
        self.bin.mkdir()
        self.global_watchdog = self.bin/'watchdog'
        self.calls = self.root/'calls.json'
        self.env = {**os.environ, 'PATH': str(self.bin)+os.pathsep+os.environ['PATH'],
                    'SETUP_TEST_CALLS': str(self.calls)}

    def fake(self, code):
        self.global_watchdog.write_text(
            '#!'+sys.executable+'\nimport json, os, sys\n'
            'with open(os.environ["SETUP_TEST_CALLS"], "w") as stream:\n'
            '    json.dump(sys.argv[1:], stream)\n'
            'print("TODO rejected", file=sys.stderr)\n'
            'sys.exit('+str(code)+')\n')
        self.global_watchdog.chmod(0o755)

    def check(self, *options):
        return subprocess.run([str(ROOT/'watchdog'), 'setup', 'check', '--repo',
                               str(self.repo), *options], env=self.env,
                              capture_output=True, text=True, timeout=15)

    def test_rejecting_global_warns_in_json_and_human_modes_without_failing(self):
        # Spec #78 L48-49, L63, L72: exact validate command; warning is advisory.
        self.fake(1)
        for options in ([], ['--human']):
            with self.subTest(options=options):
                result = self.check(*options)
                self.assertEqual(result.returncode, 0, result.stderr)
                if not options:
                    self.assertEqual(json.loads(result.stdout)['status'], 'current')
                self.assertIn('warning', result.stderr.lower())
                self.assertIn(str(self.global_watchdog), result.stderr)
                self.assertIn('watchdog-dev', result.stderr)
                self.assertEqual(json.loads(self.calls.read_text()),
                                 ['todo', 'validate', '--repo', str(self.repo)])

    def test_compatible_global_does_not_warn(self):
        # Spec #78 L63: only a failing validation warrants a warning.
        self.fake(0)
        result = self.check()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, '')
        self.assertTrue(self.calls.exists())

    def test_same_program_on_path_is_skipped(self):
        # Spec #78 L63: same-program symlinks must not trigger another process.
        self.global_watchdog.symlink_to(ROOT/'watchdog')
        result = self.check()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, '')
        self.assertFalse(self.calls.exists())

    def test_warning_does_not_hide_an_outdated_setup(self):
        # Spec #78 L49, L63: warning never changes the existing check exit status.
        self.fake(1)
        (self.repo/'CLAUDE.md').unlink()
        result = self.check()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)['status'], 'outdated')
        self.assertIn('watchdog-dev', result.stderr)


if __name__ == '__main__':
    unittest.main()
