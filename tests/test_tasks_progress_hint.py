"""#89 L25–27: Tasks observes Progress lifecycle and its loaded revision."""
import time
import os
import subprocess
import sys
import unittest
from test_parity import ROOT
import test_tasks_port_parity as task_support


class TasksProgressHintTests(unittest.TestCase):
    box = task_support.TasksPortParity.box
    panel = task_support.TasksPortParity.panel

    def progress(self, box, revision='current', binding=None):
        # A real isolated process holds the presence record until it exits. Using
        # the same code root for two revisions catches comparisons by path alone.
        script = '''
import sys,time
from pathlib import Path
from dataclasses import replace
from watchdog_app.installation import LoadedRevision
from watchdog_app.panel_presence import register
loaded=LoadedRevision.capture()
if sys.argv[3]!='current': loaded=replace(loaded,revision=sys.argv[3])
register(Path(sys.argv[1]),Path(sys.argv[2]),loaded)
print('ready',flush=True)
time.sleep(60)
'''
        process = subprocess.Popen([sys.executable, '-c', script, str(box.repo),
            str(binding or box.root / 'binding.json'), revision], cwd=ROOT,
            env=box.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        def close():
            if process.poll() is None: process.terminate()
            process.communicate(timeout=5)
        self.addCleanup(close)
        self.assertEqual(process.stdout.readline().strip(), 'ready', 'Progress presence must start')
        return process

    def test_closed_reopen_and_close_refresh_without_tasks_restart(self):
        # #89 L26: reopening clears the hint; death must ignore a stale record.
        box = self.box()
        tasks = self.panel(box)
        self.assertIn('Progress fechado', tasks.wait_text('Progress fechado'))
        progress = self.progress(box)
        deadline = time.monotonic() + 8
        screen = tasks.read(.1)
        while 'Progress fechado' in screen and time.monotonic() < deadline:
            screen = tasks.read(.1)
        self.assertNotIn('Progress fechado', screen)
        self.assertNotIn('Progress em outra versão', tasks.read(.2))
        progress.terminate(); progress.communicate(timeout=5)
        self.assertIn('Progress fechado', tasks.wait_text('Progress fechado'))

    def test_old_revision_at_same_path_is_not_current(self):
        # #89 L17,25,27: compare loaded hashes, never just launcher paths.
        box = self.box()
        self.progress(box, 'a' * 40)
        tasks = self.panel(box)
        self.assertIn('Progress em outra versão', tasks.wait_text('Progress em outra versão'))

    def test_another_binding_does_not_count_as_own_progress(self):
        # #89 L16: only the same binding counts.
        box = self.box()
        self.progress(box, binding=box.root / 'other-binding.json')
        tasks = self.panel(box)
        self.assertIn('Progress fechado', tasks.wait_text('Progress fechado'))

    def test_real_progress_panel_publishes_its_revision(self):
        # #89 L26–27: opening the actual Progress clears the closed hint.
        box = self.box()
        progress = task_support.Panel(box, role='progress')
        self.addCleanup(progress.close)
        self.assertIsNone(progress.process.poll())
        tasks = self.panel(box)
        screen = tasks.read(1)
        self.assertNotIn('Progress fechado', screen)
        self.assertNotIn('Progress em outra versão', screen)

    def test_live_progress_without_revision_record_counts_as_another_version(self):
        # #89 L17,19,25: a panel started before revision reporting is still open.
        box = self.box()
        process = subprocess.Popen([sys.executable, '-c', 'import time;time.sleep(60)',
            'panel', 'progress', '--repo', str(box.repo), '--binding-file', str(box.root / 'binding.json')], env=box.env)
        def close():
            process.terminate()
            process.wait(timeout=5)
        self.addCleanup(close)
        tasks = self.panel(box)
        self.assertIn('Progress em outra versão', tasks.wait_text('Progress em outra versão'))

    def test_legacy_preview_without_revision_record_is_open(self):
        # #89 L19,25: the launcher also reuses the legacy preview command.
        box = self.box()
        process = subprocess.Popen([sys.executable, '-c', 'import time;time.sleep(60)',
            str(ROOT / 'tools/watchdog-preview.py'), 'progress', '--repo', str(box.repo),
            '--binding-file', str(box.root / 'binding.json')], env=box.env)
        def close():
            process.terminate()
            process.wait(timeout=5)
        self.addCleanup(close)
        tasks = self.panel(box)
        self.assertIn('Progress em outra versão', tasks.wait_text('Progress em outra versão'))

    def test_runtime_presence_keeps_watchdog_state_read_only_with_or_without_xdg(self):
        # #49 L54–55 and leader ruling: liveness is runtime, not Watchdog state.
        for xdg in (True, False):
            with self.subTest(xdg=xdg):
                box = self.box()
                if xdg:
                    directory = box.root / 'xdg-runtime/herdr-watchdog/panel-presence'
                else:
                    box.env.pop('XDG_RUNTIME_DIR', None)
                    box.env['TMPDIR'] = str(box.root / 'tmp')
                    directory = box.root / ('tmp/herdr-watchdog-' + str(os.getuid())) / 'panel-presence'
                before = box.files()
                progress = task_support.Panel(box, role='progress')
                self.addCleanup(progress.close)
                self.assertIsNone(progress.process.poll())
                self.assertTrue((directory / (str(progress.process.pid) + '.json')).is_file())
                self.assertEqual(before, box.files())
                # Python records and the selected panel implementation share both paths.
                self.progress(box)
                tasks = self.panel(box)
                screen = tasks.read(1)
                self.assertNotIn('Progress fechado', screen)
                self.assertNotIn('Progress em outra versão', screen)
