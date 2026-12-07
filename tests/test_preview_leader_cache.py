"""Ticket #94 Change 1–3 and Acceptance: keep polling without full process scans."""
from dataclasses import asdict, replace
import json
import os
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from test_actions import FakeBinding
from test_parity import Sandbox
from watchdog_app.actions import Session


class PreviewLeaderCacheTests(unittest.TestCase):
    def setUp(self):
        self.box = Sandbox(todo='## Next\n- [ ] A\n')
        self.addCleanup(self.box.close)
        self.box.herdr.update_pane('w1:p1', agent='codex', session='new')
        self.binding = FakeBinding(pane='w1:p1', terminal='T1', session='new', history='')
        self.file = self.box.repo / 'binding.json'
        self.file.write_text(json.dumps(dict(repo=str(self.box.repo), binding=asdict(self.binding))))
        self.addCleanup(patch.stopall)
        patch.dict(os.environ, self.box.env, clear=True).start()
        patch('watchdog_app.actions.bindings.engine', return_value=SimpleNamespace(Binding=FakeBinding)).start()
        self.scan = patch('watchdog_app.actions.bindings.discover', return_value=([], [])).start()
        self.clock = patch('watchdog_app.actions.time', SimpleNamespace(monotonic=lambda: self.now), create=True).start()
        self.now = 0

    def test_twenty_rounds_scan_once_and_session_change_scans_immediately(self):
        # #94 Acceptance, second bullet; spec #66 stories 17–19: follow the live pane.
        session = Session(self.file, self.box.repo, link=True)
        for _ in range(20):
            session.refresh_leader()
        self.assertEqual(self.scan.call_count, 1)
        self.box.herdr.update_pane('w1:p1', session='after-clear')
        session.refresh_leader()
        self.assertEqual(self.scan.call_count, 2)
        self.assertEqual(session.binding.session, 'after-clear')

    def test_missing_transcript_retries_at_sixty_seconds_then_keeps_found_answer(self):
        # #94 Change 1: both negative and positive answers are remembered.
        session = Session(self.file, self.box.repo, link=True)
        self.now = 59
        session.refresh_leader()
        self.assertEqual(self.scan.call_count, 1)
        self.scan.return_value = ([replace(self.binding, history='/new/transcript')], [])
        self.now = 60
        session.refresh_leader()
        self.assertEqual(session.binding.history, '/new/transcript')
        self.now = 180
        session.refresh_leader()
        self.assertEqual(self.scan.call_count, 2)

    def test_explicit_verification_bypasses_negative_answer(self):
        # #94 Change 3: sends call verify immediately, even inside the retry window.
        session = Session(self.file, self.box.repo, link=True)
        session.verify(force=True)
        self.assertEqual(self.scan.call_count, 2)
        self.box.herdr.update_pane('w1:p1', agent='')
        with self.assertRaisesRegex(RuntimeError, 'não tem Claude nem Codex'):
            session.verify(force=True)

    def test_tasks_key_and_click_force_discovery(self):
        # #94 Acceptance, third bullet; spec #1 Testing Decisions A (keyboard/click input).
        import curses
        from watchdog_app.tasks_ui import TasksUI
        ui = TasksUI(SimpleNamespace(getmaxyx=lambda: (30, 120)), self.box.repo, self.file)
        before = self.scan.call_count
        ui.handle('down')
        self.assertEqual(self.scan.call_count, before + 1)
        ui.targets = [(0, 0, 5, ('key', 'down'))]
        with patch('watchdog_app.tasks_ui.curses.getmouse', return_value=(0, 1, 0, 0, curses.BUTTON1_CLICKED)):
            ui.handle(ui.mouse())
        self.assertEqual(self.scan.call_count, before + 2)

    def test_progress_rounds_share_one_session_and_still_read_project_changes(self):
        # #94 Change 2 and Does not change: all ordinary data reads keep their rhythm.
        from watchdog_app.progress_ui import rows
        from watchdog_app.progress_agents import Agents
        from watchdog_app.session_progress import Progress
        agents = Agents(self.box.repo, self.file)
        progress = Progress(self.box.repo, self.file)
        session = None
        for _ in range(20):
            session = Session.for_panel(self.file, self.box.repo, link=True, previous=session)
            result = rows(self.box.repo, SimpleNamespace(list=lambda repo: []),
                          agents=agents, progress=progress, session=session)
        self.assertEqual(self.scan.call_count, 1)
        self.assertIn('Projeto · 0 de 1 concluída', [r[0] for r in result])
        (self.box.repo / 'TODO.md').write_text('## Done\n- [x] A\n')
        result = rows(self.box.repo, SimpleNamespace(list=lambda repo: []),
                      agents=agents, progress=progress, session=session)
        self.assertIn('Projeto · 1 de 1 concluída', [r[0] for r in result])

    def test_forced_panel_round_bypasses_the_same_sessions_cache(self):
        # #94 Change 3: Progress wakes its background reader on keyboard/click input.
        session = Session.for_panel(self.file, self.box.repo, link=True)
        Session.for_panel(self.file, self.box.repo, link=True, previous=session, force=True)
        self.assertEqual(self.scan.call_count, 2)

    def test_progress_send_rechecks_a_cached_miss_before_delivery(self):
        # #94 Change 3 and spec #66 "Recusas de envio": live pane checks still gate sends.
        from watchdog_app.progress_agents import Agents
        session = Session(self.file, self.box.repo, link=True)
        agents = Agents(self.box.repo, self.file)
        agents.poll(session=session)
        sent = []
        item = SimpleNamespace(unblock='Please unblock', unblock_key=('T1',), ticket='T1')
        agents.unblock(item, send=lambda *args: sent.append(args))
        self.assertEqual(self.scan.call_count, 2)
        self.assertEqual(sent[0][0], 'w1:p1')
        self.box.herdr.update_pane('w1:p1', agent='')
        agents.sent.clear()
        with self.assertRaisesRegex(RuntimeError, 'não tem Claude nem Codex'):
            agents.unblock(item, send=lambda *args: sent.append(args))
        self.assertEqual(len(sent), 1)
