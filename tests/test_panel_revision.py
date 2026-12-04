"""T61 #88 lines 21–25: loaded code belongs to Base, not the project being viewed."""
import subprocess
import tempfile
import unittest
from pathlib import Path

from watchdog_app import installation


class PanelRevisionTests(unittest.TestCase):
    def test_loaded_revision_stays_fixed_while_its_branch_advances(self):
        # #88 L21–25, L31–32: main/dev use their own checkout, refreshed without restart.
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            def git(*args):
                return subprocess.check_output(['git', '-C', str(repo), '-c', 'user.name=Test',
                                               '-c', 'user.email=test@example.invalid', *args], text=True).strip()
            git('init', '-q', '-b', 'main')
            git('commit', '--allow-empty', '-qm', 'base')
            loaded = installation.LoadedRevision.capture(repo)
            self.assertEqual(loaded.status(), ('main', 0))
            git('commit', '--allow-empty', '-qm', 'next')
            self.assertEqual(loaded.status(), ('main', 1))
            git('checkout', '-qb', 'feature')
            dev = installation.LoadedRevision.capture(repo)
            git('commit', '--allow-empty', '-qm', 'dev next')
            git('commit', '--allow-empty', '-qm', 'dev next again')
            self.assertEqual(dev.status(), ('dev', 2))
            self.assertEqual(loaded.status(), ('main', 1))

    def test_missing_history_does_not_claim_current(self):
        # #88 L22: a green check requires equality, not simply a zero count.
        with tempfile.TemporaryDirectory() as directory:
            self.assertIsNone(installation.LoadedRevision.capture(Path(directory)))
