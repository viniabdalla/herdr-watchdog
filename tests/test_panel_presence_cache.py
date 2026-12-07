"""#94 FIX2-L1 Change 1–4 / Acceptance: idle refreshes reuse unchanged input."""
import json
import os
import subprocess
from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch

from watchdog_app import panel_presence
from watchdog_app.todo import Snapshot


class PanelPresenceCacheTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.repo = Path(self.tmp.name)
        self.addCleanup(patch.stopall)
        patch.dict(os.environ, XDG_RUNTIME_DIR=str(self.repo / 'runtime'),
                   WATCHDOG_STATE_DIR=str(self.repo / 'state')).start()
        (self.repo / 'TODO.md').write_text('## Next\n- [ ] First\n')
        self.loaded = SimpleNamespace(root=self.repo, branch='test', revision='abc')
        panel_presence.register(self.repo, None, self.loaded)

    def test_twenty_tasks_refreshes_read_presence_and_parse_todo_once(self):
        # #94 FIX2 Acceptance 1: actual Tasks refresh; changed inputs appear next round.
        from watchdog_app.tasks_ui import TasksUI
        ui = TasksUI(SimpleNamespace(getmaxyx=lambda: (30, 120)), self.repo, None)
        self.addCleanup(ui.job.close)
        original = Path.glob
        with patch.object(Path, 'glob', autospec=True, side_effect=original) as glob, \
                patch.object(Snapshot, 'parse', wraps=Snapshot.parse) as parse:
            def folder_reads():
                return sum(call.args[0] == panel_presence._directory() for call in glob.call_args_list)
            for _ in range(20):
                ui.refresh()
            self.assertEqual(folder_reads(), 1)
            self.assertEqual(parse.call_count, 1)
            process = subprocess.Popen(['sleep', '60'])
            self.addCleanup(process.wait)
            self.addCleanup(process.terminate)
            record = panel_presence._directory() / f'{process.pid}.json'
            record.write_text(json.dumps(dict(pid=process.pid, started=panel_presence._started(process.pid),
                role='progress', repo=str(self.repo), binding='', revision='old')))
            (self.repo / 'TODO.md').write_text('## Done\n- [x] Second\n')
            ui.refresh()
            self.assertEqual(folder_reads(), 2)
            self.assertEqual(parse.call_count, 2)
            self.assertEqual(ui.progress_hint, 'Progress em outra versão')
            self.assertTrue(ui.snapshot.tasks[0].done)

    def test_presence_dead_records_removed_live_record_kept(self):
        # #94 FIX2 Change 2: gone PID and reused PID both expire, live process survives.
        directory = panel_presence._directory()
        original = (directory / f'{os.getpid()}.json').read_bytes()
        for name, pid, started in [('gone', 999999999, '1'), ('reused', os.getpid(), 'wrong')]:
            (directory / f'{name}.json').write_text(json.dumps(dict(pid=pid, started=started)))
        panel_presence.progress_hint(self.repo, None, self.loaded)
        self.assertEqual(sorted(p.name for p in directory.iterdir()), [f'{os.getpid()}.json'])
        self.assertEqual((directory / f'{os.getpid()}.json').read_bytes(), original)

    def test_live_protocol_progress_skips_legacy_proc_walk(self):
        # #94 FIX2 Change 1: /proc fallback only without a matching live Progress.
        original = Path.glob
        with patch.object(Path, 'glob', autospec=True, side_effect=original) as glob:
            self.assertEqual(panel_presence.progress_hint(self.repo, None, self.loaded), '')
            self.assertFalse(any(call.args[0] == Path('/proc') for call in glob.call_args_list))

    def test_idle_presence_never_rescans_and_input_forces_recompute(self):
        # #94 leader update: no periodic scan, only a bounded per-record crash probe.
        hint = panel_presence.ProgressHint()
        with patch('watchdog_app.panel_presence.time.monotonic', return_value=0):
            hint.read(self.repo, None, self.loaded)
        with patch('watchdog_app.panel_presence.time.monotonic', return_value=100), \
                patch.object(Path, 'glob', autospec=True, side_effect=Path.glob) as glob, \
                patch('watchdog_app.panel_presence._started', wraps=panel_presence._started) as started:
            for _ in range(20):
                hint.read(self.repo, None, self.loaded)
            self.assertEqual(glob.call_count, 0)
            self.assertEqual(started.call_count, 1)
            hint.read(self.repo, None, self.loaded, force=True)
            self.assertEqual(glob.call_count, 1)

    def test_create_and_remove_progress_record_update_immediately_without_proc_walk(self):
        # #94 leader update Acceptance: record events update the same hint without /proc walks.
        hint = panel_presence.ProgressHint()
        record = panel_presence._directory() / f'{os.getpid()}.json'
        record.unlink()
        original = Path.glob
        with patch.object(Path, 'glob', autospec=True, side_effect=original) as glob:
            self.assertEqual(hint.read(self.repo, None, self.loaded), 'Progress fechado')
            panel_presence.register(self.repo, None, self.loaded)
            self.assertEqual(hint.read(self.repo, None, self.loaded), '')
            record.unlink()
            self.assertEqual(hint.read(self.repo, None, self.loaded), 'Progress fechado')
            self.assertFalse(any(call.args[0] == Path('/proc') for call in glob.call_args_list))

    def test_crashed_progress_is_pruned_by_pid_probe_without_periodic_folder_scans(self):
        # #94 leader update Crash cover: a dead shown record is detected within ten seconds.
        (panel_presence._directory() / f'{os.getpid()}.json').unlink()
        process = subprocess.Popen(['sleep', '60'])
        self.addCleanup(lambda: process.poll() is None and process.terminate())
        record = panel_presence._directory() / f'{process.pid}.json'
        record.write_text(json.dumps(dict(pid=process.pid, started=panel_presence._started(process.pid),
            role='progress', repo=str(self.repo), binding='', revision='abc')))
        hint = panel_presence.ProgressHint()
        with patch('watchdog_app.panel_presence.time.monotonic', return_value=0):
            self.assertEqual(hint.read(self.repo, None, self.loaded), '')
        process.terminate(); process.wait(timeout=5)
        original = Path.glob
        with patch('watchdog_app.panel_presence.time.monotonic', return_value=10), \
                patch.object(Path, 'glob', autospec=True, side_effect=original) as glob:
            self.assertEqual(hint.read(self.repo, None, self.loaded), 'Progress fechado')
            self.assertEqual(glob.call_count, 1)
            self.assertFalse(record.exists())

    def test_progress_rounds_parse_once_and_see_todo_change(self):
        # #94 FIX2 Change 4: Progress keeps polling and sees next-refresh changes.
        from watchdog_app.progress_ui import rows
        from watchdog_app.progress_agents import Agents
        poller = Agents(self.repo)
        with patch.object(Snapshot, 'parse', wraps=Snapshot.parse) as parse:
            for _ in range(20):
                result = rows(self.repo, agents=poller, progress=SimpleNamespace(
                    poll=lambda **kw: SimpleNamespace(state='no_checklist', total=None)))
            self.assertEqual(parse.call_count, 1)
            self.assertIn('Projeto · 0 de 1 concluída', [r[0] for r in result])
            (self.repo / 'TODO.md').write_text('## Done\n- [x] First\n')
            result = rows(self.repo, agents=poller, progress=SimpleNamespace(
                poll=lambda **kw: SimpleNamespace(state='no_checklist', total=None)))
            self.assertEqual(parse.call_count, 2)
            self.assertIn('Projeto · 1 de 1 concluída', [r[0] for r in result])

    def test_cached_todo_still_refuses_symlink_and_missing_file(self):
        # #94 Does not change and spec #1: caching must preserve unsafe-file refusal.
        from watchdog_app.todo import SnapshotReader
        reader = SnapshotReader()
        reader.read(self.repo)
        path = self.repo / 'TODO.md'
        target = self.repo / 'other.md'
        path.rename(target)
        with self.assertRaises(OSError): reader.read(self.repo)
        path.symlink_to(target)
        with self.assertRaisesRegex(RuntimeError, 'symlink'): reader.read(self.repo)

    def test_todo_observation_validates_bytes_without_parsing_unchanged_todo(self):
        # #94 FIX2 Change 4: history must not secretly parse again every Progress round.
        from watchdog_app.project_history import observe
        from test_todo_format import TEXT
        (self.repo / 'TODO.md').write_text(TEXT)
        snapshot = Snapshot.read(self.repo)
        with patch.object(Snapshot, 'parse', wraps=Snapshot.parse) as parse:
            observe(snapshot)
            observe(snapshot)
            self.assertEqual(parse.call_count, 0)
            raw = (self.repo / 'TODO.md').read_bytes()
            metadata = (self.repo / 'TODO.md').stat()
            (self.repo / 'TODO.md').write_bytes(raw[:-1] + (b' ' if raw[-1:] != b' ' else b'\n'))
            # Same timestamp/size is not enough to authorize a stale write.
            os.utime(self.repo / 'TODO.md', ns=(metadata.st_atime_ns, metadata.st_mtime_ns))
            with self.assertRaisesRegex(RuntimeError, 'changed'):
                snapshot.assert_current()

    def test_tasks_input_bypasses_presence_cache_even_before_timeout(self):
        # #94 FIX2 Change 1 / #94 Change 3: a key or click forces immediate recheck.
        from watchdog_app.tasks_ui import TasksUI
        ui = TasksUI(SimpleNamespace(getmaxyx=lambda: (30, 120)), self.repo, None)
        self.addCleanup(ui.job.close)
        with patch('watchdog_app.panel_presence._presence', wraps=panel_presence._presence) as scan:
            ui.refresh()
            ui.handle('down')
            ui.refresh()
            self.assertEqual(scan.call_count, 2)

    def test_registration_during_scan_is_seen_on_next_refresh(self):
        # #94 FIX2 Change 1: mtime invalidation must not swallow a concurrent registration.
        hint = panel_presence.ProgressHint()
        scan = panel_presence._presence
        first = True
        def register_after_scan(*args):
            nonlocal first
            result = scan(*args)
            if first:
                first = False
                record = panel_presence._directory() / f'{os.getpid()}.json'
                data = json.loads(record.read_text())
                data['revision'] = 'new-revision'
                panel_presence.store.atomic(record, data)
            return result
        with patch('watchdog_app.panel_presence._presence', side_effect=register_after_scan):
            self.assertEqual(hint.read(self.repo, None, self.loaded), '')
            self.assertEqual(hint.read(self.repo, None, self.loaded), 'Progress em outra versão')

    def test_idle_draw_reuses_wrapping_and_updates_content_and_width(self):
        # #94 FIX2 Change 5 / Does not change: idle formatting is reused; text/resize stay live.
        from watchdog_app import tasks_ui
        from test_task_disclosure import Screen
        screen = Screen(width=50)
        ui = tasks_ui.TasksUI(screen, self.repo, None)
        self.addCleanup(ui.job.close)
        ui.refresh()
        with patch('watchdog_app.tasks_ui.textwrap.wrap', wraps=tasks_ui.textwrap.wrap) as wrap:
            for _ in range(20):
                ui.draw()
            once = wrap.call_count
            self.assertLess(once, 20)
            before = '\n'.join(''.join(parts) for parts in screen.lines.values())
            self.assertIn('First', before)
            (self.repo / 'TODO.md').write_text('## Next\n- [ ] Changed content with a longer title\n')
            ui.refresh(); ui.draw()
            self.assertGreater(wrap.call_count, once)
            changed = '\n'.join(''.join(parts) for parts in screen.lines.values())
            self.assertIn('Changed content', changed)
            count = wrap.call_count
            screen.width = 30
            ui.draw()
            self.assertGreater(wrap.call_count, count)

    def test_folder_mtime_fallback_observes_record_creation_and_removal(self):
        # #94 leader update: platforms without inotify retain cheap mtime invalidation.
        record = panel_presence._directory() / f'{os.getpid()}.json'
        record.unlink()
        with patch('watchdog_app.panel_presence.DirectoryChanges._open', return_value=None):
            hint = panel_presence.ProgressHint()
            self.assertEqual(hint.read(self.repo, None, self.loaded), 'Progress fechado')
            panel_presence.register(self.repo, None, self.loaded)
            self.assertEqual(hint.read(self.repo, None, self.loaded), '')
            record.unlink()
            self.assertEqual(hint.read(self.repo, None, self.loaded), 'Progress fechado')

    def test_pruning_cannot_remove_a_live_replacement_registered_concurrently(self):
        # #94 FIX2 Change 2: a live record must survive even when its PID replaced a dead record.
        import threading
        record = panel_presence._directory() / f'{os.getpid()}.json'
        data = json.loads(record.read_text()); data['started'] = 'old-start'
        record.write_text(json.dumps(data))
        original = Path.unlink
        finished = threading.Event()
        writer = None
        def publish():
            panel_presence.register(self.repo, None, self.loaded)
            finished.set()
        def delete_after_publish(path, *args, **kwargs):
            nonlocal writer
            if path == record and writer is None:
                writer = threading.Thread(target=publish)
                writer.start()
                finished.wait(.1)
            return original(path, *args, **kwargs)
        with patch.object(Path, 'unlink', autospec=True, side_effect=delete_after_publish):
            panel_presence.progress_hint(self.repo, None, self.loaded)
        writer.join(timeout=2)
        self.assertFalse(writer.is_alive())
        self.assertTrue(record.exists(), 'pruning must not unlink the new live record')
        self.assertEqual(panel_presence.progress_hint(self.repo, None, self.loaded), '')

    def test_partial_tasks_refresh_lazily_creates_and_reuses_both_caches(self):
        # #94 event-driven presence / cached TODO and #77 L37-39: partial Tasks views reload safely.
        from test_triage import TriageUITests, TEXT
        fixture = TriageUITests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        ui = fixture.ui
        (ui.repo / 'TODO.md').write_text(TEXT)
        ui.binding_file = None
        ui.session.successor_file = lambda: None
        ui.job.poll.return_value = None
        ui.job.running = False
        original = Path.glob
        with patch.object(Path, 'glob', autospec=True, side_effect=original) as scan, \
                patch.object(Snapshot, 'parse', wraps=Snapshot.parse) as parse:
            for _ in range(20):
                ui.refresh()
            self.assertEqual(scan.call_count, 1)
            self.assertEqual(parse.call_count, 1)
            presence, reader = ui.presence, ui.todo_reader
            ui.handle('down')
            ui.refresh()
            self.assertIs(ui.presence, presence)
            self.assertIs(ui.todo_reader, reader)
            self.assertEqual(scan.call_count, 2)
            self.assertEqual(parse.call_count, 1)
