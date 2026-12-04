"""#88 L31–34: observable title refresh, code checkout vs project, narrow pane."""
import fcntl
import os
import shutil
import struct
import subprocess
import termios
import unittest
from pathlib import Path

import test_tasks_port_parity as fixture


class TasksTitleBadgeTests(unittest.TestCase):
    def test_loaded_code_badge_refreshes_and_drops_before_title_wraps(self):
        box = fixture.TasksPortParity.box(self)
        code = box.root / 'code'
        code.mkdir()
        # Python resolves __file__; Rust resolves WATCHDOG_PY_ENTRY. Both use this
        # isolated Watchdog checkout, deliberately different from --repo.
        root = Path(__file__).resolve().parents[1]
        shutil.copy(root / 'watchdog', code / 'watchdog')
        shutil.copytree(root / 'watchdog_app', code / 'watchdog_app',
                        ignore=shutil.ignore_patterns('__pycache__'))
        shutil.copytree(root / 'tools', code / 'tools', ignore=shutil.ignore_patterns('__pycache__'))
        def git(*args):
            subprocess.run(['git', '-C', str(code), '-c', 'user.name=Test',
                            '-c', 'user.email=test@example.invalid', *args], check=True,
                           stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        git('init', '-q', '-b', 'main')
        git('commit', '--allow-empty', '-qm', 'start')
        box.env['WATCHDOG_PY_ENTRY'] = str(code / 'watchdog')
        binary = os.environ.get('WATCHDOG_BIN', str(code / 'watchdog'))
        panel = fixture.Panel(box, binary=binary)
        self.addCleanup(panel.close)
        self.assertIsNone(panel.process.poll(), panel.process.stderr.read().decode() if panel.process.poll() is not None else '')
        self.assertIn('main ✓', panel.wait_text('main ✓').splitlines()[0])
        before = fixture.terminal_text(panel.output).splitlines()[1]
        git('commit', '--allow-empty', '-qm', 'new code')
        screen = panel.wait_text('main ↓1')
        self.assertIn('main ↓1', screen.splitlines()[0])
        self.assertEqual(screen.splitlines()[1], before)
        self.assertNotRegex(screen.splitlines()[0], r'[0-9a-f]{7,40}')
        # #88 L34: 22 cells cannot hold title, separator and badge.
        fcntl.ioctl(panel.master, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 22, 0, 0))
        screen = panel.read(1)
        self.assertIn('TASKS', screen.splitlines()[0][:22].upper())
        self.assertNotIn('main', screen.splitlines()[0][:22])
        self.assertEqual(screen.splitlines()[1][:21].rstrip(), before[:21].rstrip())
        git('checkout', '-qb', 'feature')
        panel = fixture.Panel(box, binary=binary)
        self.addCleanup(panel.close)
        self.assertIn('dev ✓', panel.wait_text('dev ✓').splitlines()[0])
        git('commit', '--allow-empty', '-qm', 'dev change')
        git('commit', '--allow-empty', '-qm', 'dev change two')
        self.assertIn('dev ↓2', panel.wait_text('dev ↓2').splitlines()[0])
