"""T52 (#77): isolated TODO and Tasks behavior, spec #44 L53-60, L77-83."""
import curses
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from test_todo_format import HEADER, BLOCK, KEY, OTHER
import test_tasks_quit
from watchdog_app.todo import Snapshot, change
from watchdog_app.todo_cli import describe
from watchdog_app import long_run

TRIAGE = '## Triagem\n' + BLOCK
STATE = '## Em andamento\n\n## Próximo\n' + BLOCK.replace(KEY, OTHER).replace('Resolver o áudio', 'Ready task') + '\n## Bloqueado\n\n## Feito\n'
TEXT = HEADER + TRIAGE + '\n' + STATE


class TriageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name)
        self.env = patch.dict(os.environ, WATCHDOG_STATE_DIR=str(self.repo / 'state'),
                                   XDG_STATE_HOME=str(self.repo / 'xdg'))
        self.env.start(); self.addCleanup(self.env.stop)

    def read(self, text=TEXT):
        (self.repo / 'TODO.md').write_bytes(text.encode())
        return Snapshot.read(self.repo)

    def test_separate_items_and_counts(self):
        # #77 L33, L36, L41; spec #44 L56.
        for heading in ('Triagem', 'Triage'):
            snap = self.read(TEXT.replace('## Triagem', '## ' + heading))
            self.assertEqual([t.id for t in snap.triage], [KEY])
            self.assertEqual([t.id for t in snap.tasks], [OTHER])
            self.assertEqual({k: describe(snap)[k] for k in ('tasks', 'open', 'done', 'triage')},
                             dict(tasks=1, open=1, done=0, triage=1))
        self.assertEqual(self.read(HEADER + '## Triagem\n' + STATE).triage, ())
        self.assertEqual(self.read(HEADER + STATE).triage, ())

    def test_invalid_triage_and_cross_section_duplicate_have_line(self):
        # #77 L34, L61: normal schema validation still applies.
        for text in (TEXT.replace('- [ ] Resolver', '- [x] Resolver'),
                     TEXT.replace('  Origem: pedido-humano\n', '', 1),
                     TEXT.replace(OTHER, KEY),
                     TEXT.replace('## Triagem', '## Unknown')):
            with self.subTest(text=text), self.assertRaisesRegex(RuntimeError, r'linha \d+'):
                self.read(text)

    def test_direct_ids_cannot_enter_selection_preview_or_group(self):
        # #77 L40, spec #44 L56. Selection is the shared dispatch boundary.
        from watchdog_app.dispatch_preview import classify
        snap = self.read()
        with self.assertRaises(RuntimeError):
            snap.selected({KEY})
        with self.assertRaises(RuntimeError):
            classify(snap, {KEY})
        with self.assertRaises(RuntimeError):
            long_run.save(snap, {KEY})
        self.assertFalse(long_run.path_for(self.repo).exists())

    def test_progress_counts_only_state_tasks(self):
        # #77 L41; spec #44 L56, L78: Progress uses only the four state sections.
        from watchdog_app.progress_ui import rows
        self.read()
        from types import SimpleNamespace
        progress = SimpleNamespace(poll=lambda: SimpleNamespace(state='unavailable', total=None))
        agents = SimpleNamespace(poll=lambda: [])
        rendered = [r[0] for r in rows(self.repo, progress=progress, agents=agents)]
        self.assertIn('Projeto · 0 de 1 concluída', rendered)
        self.assertFalse(any('Resolver o áudio' in r for r in rendered))

    def test_state_moves_preserve_triage_and_other_bytes(self):
        # #77 L42. Strip just the moved block and compare every remaining byte.
        snap = self.read()
        for kind in ('start', 'next', 'done'):
            before = snap.raw.decode().splitlines(keepends=True)
            task = snap.tasks[0]
            untouched = ''.join(before[:task.start] + before[task.end:])
            snap = change(snap, [{'kind': kind, 'id': OTHER}], self.repo / 'state')
            after = snap.raw.decode().splitlines(keepends=True)
            task = snap.tasks[0]
            self.assertEqual(''.join(after[:task.start] + after[task.end:]), untouched)
            self.assertEqual(snap.triage[0].id, KEY)

    def test_preparation_copies_triage_rule_and_skeleton(self):
        # #77 L44; spec #44 L70, L83: project preparation includes the new rule.
        from watchdog_app import project_instructions as pi
        plan = pi.preview(self.repo)
        pi.apply(self.repo, plan, confirmed=True)
        rule = (self.repo / 'docs/agents/todo.md').read_text()
        self.assertIn('## Triagem', rule)
        self.assertIn('Pedido claro do Vini que não será concluído nesta mesma resposta', rule)
        self.assertIn('an open defect issue', rule)
        self.assertIn('## Triagem', rule[rule.index('watchdog_todo: 1'):])


class TriageUITests(unittest.TestCase):
    def setUp(self):
        self.fixture = test_tasks_quit.QuitModeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.ui = self.fixture.ui
        # #94: partial Tasks views also read presence; keep their runtime isolated.
        runtime = patch.dict(os.environ, XDG_RUNTIME_DIR=str(self.ui.repo / 'runtime'))
        runtime.start(); self.addCleanup(runtime.stop)
        self.ui.result = None
        self.ui.next_deliveries = float("inf")
        self.ui.screen.height, self.ui.screen.width = 14, 60
        self.ui.snapshot = Snapshot.parse(self.ui.repo, TEXT.encode())
        self.patches = [patch.object(self.ui, 'run_rows', return_value=[])]
        for p in self.patches:
            p.start(); self.addCleanup(p.stop)

    def draw(self):
        self.ui.draw()
        return self.ui.screen.written

    def test_collapsed_header_keyboard_reload_and_summary(self):
        # #77 L28, L37-39, L43; spec #44 L78, L82.
        rows = self.draw()
        self.assertEqual(rows.count('▶ TRIAGEM (1)'), 1)
        self.assertLess(rows.index('▶ TRIAGEM (1)'), rows.index('IN PROGRESS (0)'))
        self.ui.handle('enter')
        self.assertIn('▼ TRIAGEM (1)', self.draw())
        self.assertTrue(any('Resolver o áudio (Vini)' in r for r in self.ui.screen.written))
        (self.ui.repo / 'TODO.md').write_text(TEXT.replace('Ready task', 'Reloaded'))
        self.ui.binding_file = None
        self.ui.session.successor_file = lambda: None
        self.ui.job.poll.return_value = None
        self.ui.job.running = False
        self.ui.refresh()
        self.assertIn('Reloaded', self.ui.snapshot.tasks[0].title)
        self.assertIn('▼ TRIAGEM (1)', self.draw())
        self.ui.cursor = self.ui.visible_identifiers.index(KEY)
        self.ui.handle('enter')
        self.assertTrue(any('Recuperar os áudios' in r for r in self.draw()))
        self.ui.cursor = 0
        self.ui.handle('left')
        self.assertIn('▶ TRIAGEM (1)', self.draw())
        self.ui.handle('right')
        self.assertIn('▼ TRIAGEM (1)', self.draw())

    def test_space_refuses_triage_with_notice(self):
        # #77 L40.
        self.draw(); self.ui.handle('enter'); self.draw()
        self.ui.cursor = self.ui.visible_identifiers.index(KEY)
        self.ui.handle(' ')
        self.assertFalse(self.ui.selected)
        self.assertIn('Triagem', self.ui.notice)
        self.assertNotIn('\n', self.ui.notice)

    def test_all_origins_and_file_order(self):
        # #77 L29, L39.
        blocks = []
        for i, (title, origin) in enumerate((('[Bug #2] Bug', 'pedido-humano'),
                                           ('Human', 'pedido-humano'),
                                           ('Agent', 'sugestao-agente'),
                                           ('Legacy', 'legado-nao-confirmado'))):
            blocks.append(BLOCK.replace(KEY, f'00000000-0000-4000-8000-{i:012d}')
                          .replace('Resolver o áudio', title).replace('pedido-humano', origin))
        self.ui.snapshot = Snapshot.parse(self.ui.repo, (HEADER + '## Triagem\n' + '\n'.join(blocks) + STATE).encode())
        self.draw(); self.ui.handle('enter')
        rows = [r[0] for r in self.ui.body() if r[2] in {t.id for t in self.ui.snapshot.triage}]
        self.assertEqual([r.rsplit(' ', 1)[1] for r in rows], ['(issue)', '(Vini)', '(agente)', '(legado)'])

    def test_mouse_header_and_wheel(self):
        # #77 L37, L43: click anywhere on the header, scroll in a 60x14 pane.
        self.draw()
        target = next(t for t in self.ui.targets if t[1] == 4)
        for x in (0, 10):
            with patch('curses.getmouse', return_value=(0, x, target[1], 0, curses.BUTTON1_CLICKED)):
                self.ui.handle(self.ui.mouse())
            self.draw()
        self.assertIn('▶ TRIAGEM (1)', self.ui.screen.written)
        with patch('curses.getmouse', return_value=(0, 1, 5, 0, curses.BUTTON5_PRESSED)):
            key = self.ui.mouse()
        self.assertEqual(key, 'pagedown')
        self.ui.handle(key); self.draw()
        self.assertGreater(self.ui.scroll, 0)

    def test_empty_or_absent_has_no_header(self):
        # #77 L38.
        for text in (HEADER + STATE, HEADER + '## Triagem\n' + STATE):
            self.ui.snapshot = Snapshot.parse(self.ui.repo, text.encode())
            self.assertFalse(any('TRIAGEM' in r for r in self.draw()))


class TriageTerminalTests(unittest.TestCase):
    def test_real_panel_header_click_summary_and_reload_at_60x14(self):
        # #77 L37, L39, L43; spec #44 L82: real curses panel in an isolated PTY.
        import fcntl
        import signal
        import struct
        import termios
        from test_artifacts_yazi import Terminal, SCRIPT
        with tempfile.TemporaryDirectory(prefix='t52-triage-') as folder:
            repo = Path(folder)
            (repo / 'TODO.md').write_text(TEXT)
            env = dict(os.environ, TERM='xterm-256color', WATCHDOG_STATE_DIR=str(repo / 'state'),
                       XDG_STATE_HOME=str(repo / 'xdg'))
            terminal = Terminal(['python3', str(SCRIPT), 'tasks', '--repo', str(repo)], env)
            self.addCleanup(terminal.close)
            self.assertTrue(terminal.wait_for('TRIAGEM (1)'), terminal.output.decode(errors='replace'))
            fcntl.ioctl(terminal.master, termios.TIOCSWINSZ, struct.pack('HHHH', 14, 60, 0, 0))
            os.kill(terminal.process.pid, signal.SIGWINCH)
            os.write(terminal.master, b'\x1b[<0;10;5M\x1b[<0;10;5m')
            self.assertTrue(terminal.wait_for('(Vini)'), terminal.output.decode(errors='replace'))
            os.write(terminal.master, b'j ')
            self.assertTrue(terminal.wait_for('Triagem: classifique'), terminal.output.decode(errors='replace'))
            os.write(terminal.master, b'\r')
            self.assertTrue(terminal.wait_for('Recuperar os'), terminal.output.decode(errors='replace'))
            terminal.output = b''
            (repo / 'TODO.md').write_text(TEXT.replace('Resolver o áudio', 'Updated entry'))
            self.assertTrue(terminal.wait_for('Updated entry'), terminal.output.decode(errors='replace'))
            self.assertIsNone(terminal.process.poll())
