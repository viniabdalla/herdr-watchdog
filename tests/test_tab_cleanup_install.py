"""Issue #92 L24: the bundled skill resolves its installed checkout."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class CleanupInstallTests(unittest.TestCase):
    def test_installer_links_cleanup_for_both_harnesses(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            args = [sys.executable, str(ROOT / 'install-skills.py'), '--skill', 'watchdog-cleanup',
                    '--claude-skills-dir', str(home / '.claude/skills'),
                    '--codex-skills-dir', str(home / '.agents/skills')]
            for _ in range(2):
                result = subprocess.run(args, capture_output=True, text=True,
                                        env=dict(os.environ, HOME=tmp))
                self.assertEqual(result.returncode, 0, result.stderr)
            for harness in ('.claude', '.agents'):
                skill = home / harness / 'skills/watchdog-cleanup/SKILL.md'
                self.assertEqual(skill.resolve(), ROOT / 'skills/watchdog-cleanup/SKILL.md')
                self.assertTrue((skill.resolve().parents[2] / 'watchdog').is_file())
