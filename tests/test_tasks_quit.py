"""Spec #45 (docs/issues/45-tasks-sai-so-com-ctrl-q.md): só Ctrl-Q sai do Tasks, com confirmação.

Pontos A (painel num pseudo-terminal, spec #1 L127-170) e dublês isolados para os modos.
"""
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import time
import unittest
from unittest.mock import Mock, patch

from test_artifacts_yazi import Terminal, SCRIPT
from watchdog_app.tasks_ui import TasksUI


class FakeScreen:
    def __init__(self, height, width):
        self.height, self.width, self.written = height, width, []

    def getmaxyx(self):
        return self.height, self.width

    def erase(self):
        self.written = []

    def refresh(self):
        pass

    def addnstr(self, y, x, text, n, attr=0):
        self.written.append(text)


class QuitModeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name)
        self.ui = TasksUI.__new__(TasksUI)
        self.ui.loaded_revision = None
        self.ui.revision_status = None
        self.ui.progress_hint = ''
        self.ui.screen = FakeScreen(30, 120)
        self.ui.repo = self.repo
        self.ui.session = SimpleNamespace(label='sessão', binding=None)
        self.ui.mode, self.ui.pending = 'tasks', None
        self.ui.notice, self.ui.cursor, self.ui.scroll = '', 0, 0
        self.ui.follow_cursor = True
        self.ui.job = Mock()
        self.ui.actions_visible = False
        self.ui.review_status = ''
        self.ui.quit_return = ('tasks', None)
        self.ui.clean = SimpleNamespace(rows=lambda: [], stuck=None, operation=None)
        self.ui.snapshot = None
        self.ui.visible_identifiers = []
        self.ui.expanded = set()
        self.ui.selected = set()
        self.ui.proposal_selected = set()
        self.ui.targets = []
        self.ui.can_confirm = False
        self.ui.palette = {}
        self.ui.relink_ref = 'a' * 32
        self.ui.deliveries = []

    def test_escape_on_main_list_does_not_leave(self):
        # Spec #45 L45 (Esc ignorado na lista) e L55.
        self.assertTrue(self.ui.handle('escape'))
        self.assertEqual(self.ui.mode, 'tasks')

    def test_q_does_not_leave_main_list(self):
        # Spec #45 L46 (q deixa de sair) e L56.
        self.assertTrue(self.ui.handle('q'))
        self.assertEqual(self.ui.mode, 'tasks')

    def test_q_does_not_leave_while_relinking(self):
        # Spec #45 L46 e L56: relink_wait incluso.
        self.ui.mode = 'relink_wait'
        self.assertTrue(self.ui.handle('q'))
        self.assertEqual(self.ui.mode, 'relink_wait')

    def test_q_does_not_leave_on_small_screen(self):
        # Spec #45 L46 e L56: tela pequena (h < 10 or w < 24) incluída.
        self.ui.screen = FakeScreen(9, 120)
        self.assertTrue(self.ui.handle('q'))
        self.assertEqual(self.ui.mode, 'tasks')

    def test_ctrl_q_asks_from_every_mode(self):
        # Spec #45 L47 (Ctrl-Q abre confirmação em qualquer modo) e L57.
        for mode in ('tasks', 'relink_wait', 'relink', 'confirm', 'skill_preview'):
            with self.subTest(mode=mode):
                self.ui.mode, self.ui.pending = mode, {'kind': 'x'}
                self.assertTrue(self.ui.handle('\x11'))
                self.assertEqual(self.ui.mode, 'quit_confirm')

    def test_ctrl_q_asks_on_small_screen_and_draws_one_line_question(self):
        # Spec #45 L47 (tela pequena) e L58: a pergunta cabe em uma linha.
        self.ui.screen = FakeScreen(9, 60)
        self.assertTrue(self.ui.handle('\x11'))
        self.assertEqual(self.ui.mode, 'quit_confirm')
        self.ui.draw()
        self.assertTrue(any('Sair do Tasks?' in text for text in self.ui.screen.written))

    def test_no_restores_mode_pending_cursor_and_scroll(self):
        # Spec #45 L48 (n volta ao estado anterior) e L57.
        self.ui.mode, self.ui.pending = 'relink_wait', {'kept': 1}
        self.ui.cursor, self.ui.scroll, self.ui.notice = 3, 2, 'Aguardando'
        self.ui.handle('\x11')
        self.assertTrue(self.ui.handle('n'))
        self.assertEqual((self.ui.mode, self.ui.pending, self.ui.cursor, self.ui.scroll),
                         ('relink_wait', {'kept': 1}, 3, 2))
        self.assertEqual(self.ui.notice, 'Aguardando')

    def test_escape_in_question_is_no_and_does_not_cancel_relink(self):
        # Spec #45 L48 (Esc na pergunta = não) e L57: não cancela a tentativa de religar.
        self.ui.mode, self.ui.relink_ref = 'relink_wait', 'b' * 32
        with patch('watchdog_app.relink.cancel') as cancel:
            self.ui.handle('\x11')
            self.assertTrue(self.ui.handle('escape'))
        cancel.assert_not_called()
        self.assertEqual(self.ui.mode, 'relink_wait')

    def test_yes_leaves_the_panel(self):
        # Spec #45 L48 (y fecha) e L57.
        self.ui.handle('\x11')
        self.assertFalse(self.ui.handle('y'))

    def test_other_keys_are_ignored_while_asking(self):
        # Spec #45 L48: outras teclas ignoradas enquanto a pergunta está aberta.
        self.ui.handle('\x11')
        for key in ('x', 'enter', ' ', 'j', 'q'):
            with self.subTest(key=key):
                self.assertTrue(self.ui.handle(key))
                self.assertEqual(self.ui.mode, 'quit_confirm')

    def test_button_labels_point_to_quit_and_answers(self):
        # Spec #45 L49: rótulo [Quit Ctrl-Q] e botões [Sim y] [Não n].
        self.ui.actions_visible = True
        self.ui.screen = FakeScreen(30, 200)
        self.ui.draw()
        screen = ' '.join(self.ui.screen.written)
        self.assertIn('Quit Ctrl-Q', screen)
        self.assertNotIn('Quit q', screen)
        self.assertIn(('key', '\x11'), [target[3] for target in self.ui.targets])
        self.ui.mode = 'quit_confirm'
        self.ui.draw()
        screen = ' '.join(self.ui.screen.written)
        self.assertIn('Sair do Tasks?', screen)
        self.assertIn('Sim y', screen)
        self.assertIn('Não n', screen)
        actions = [target[3] for target in self.ui.targets]
        self.assertIn(('key', 'y'), actions)
        self.assertIn(('key', 'n'), actions)

    def test_task_change_keeps_the_question_open_and_resets_what_it_would_resume(self):
        # Spec #45 L48: a pergunta não some quando o TODO muda; o modo a retomar é que volta para tasks.
        self.ui.mode, self.ui.pending = 'quit_confirm', None
        self.ui.quit_return = ('confirm', {'kind': 'done'})
        self.ui.drop_to_tasks()
        self.assertEqual(self.ui.mode, 'quit_confirm')
        self.assertEqual(self.ui.quit_return, ('tasks', None))
        self.ui.mode, self.ui.pending = 'confirm', {'kind': 'done'}
        self.ui.drop_to_tasks()
        self.assertEqual((self.ui.mode, self.ui.pending), ('tasks', None))


class FlowControlTests(unittest.TestCase):
    def test_flow_control_is_released_during_the_panel_and_restored_after(self):
        # Spec #45 L50 (IXON desligado durante o painel, estado restaurado) e L59.
        import termios
        from watchdog_app.tasks_ui import release_flow_control
        master, slave = os.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        before = termios.tcgetattr(slave)
        self.assertTrue(before[0] & termios.IXON, 'pty starts with flow control on')
        restore = release_flow_control(slave)
        self.assertFalse(termios.tcgetattr(slave)[0] & termios.IXON)
        restore()
        self.assertEqual(termios.tcgetattr(slave), before)

    def test_release_is_a_no_op_outside_a_terminal(self):
        # Spec #45 L50: sem terminal não há o que liberar.
        from watchdog_app.tasks_ui import release_flow_control
        read_end, write_end = os.pipe()
        self.addCleanup(os.close, read_end)
        self.addCleanup(os.close, write_end)
        release_flow_control(write_end)()


class QuitTerminalTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name)
        (self.repo / 'TODO.md').write_text('## Next\n- [ ] Add task colors\n')
        env = {key: value for key, value in os.environ.items() if key != 'WATCHDOG_FULL_CONTROLS'}
        env.update(TERM='xterm-256color', WATCHDOG_STATE_DIR=str(self.repo / 'state'))
        self.env = env

    def open(self, *args):
        terminal = Terminal(['python3', str(SCRIPT), *args], self.env)
        self.addCleanup(terminal.close)
        return terminal

    def test_esc_and_q_keep_the_panel_while_ctrl_q_asks_before_leaving(self):
        # Spec #45 L55-56 e pontos A: pane real. IXON precisa estar liberado para o Ctrl-Q chegar.
        terminal = self.open('tasks', '--repo', str(self.repo))
        self.assertTrue(terminal.wait_for('Mostrar ações'), terminal.output.decode(errors='replace'))
        os.write(terminal.master, b'\x1b')
        time.sleep(1.5)
        os.write(terminal.master, b'q')
        time.sleep(0.5)
        self.assertIsNone(terminal.process.poll(), 'Esc or q must not close the panel')
        os.write(terminal.master, b'\x11')
        self.assertTrue(terminal.wait_for('Sair do Tasks?'), terminal.output.decode(errors='replace'))
        self.assertIsNone(terminal.process.poll())

    def test_no_keeps_panel_and_yes_leaves_it(self):
        # Spec #45 L48, L57: n volta; y sai. Pontos A.
        terminal = self.open('tasks', '--repo', str(self.repo))
        self.assertTrue(terminal.wait_for('Mostrar ações'))
        os.write(terminal.master, b'\x11')
        self.assertTrue(terminal.wait_for('Sair do Tasks?'), terminal.output.decode(errors='replace'))
        os.write(terminal.master, b'n')
        time.sleep(0.5)
        self.assertIsNone(terminal.process.poll())
        os.write(terminal.master, b'\x11')
        time.sleep(0.5)
        os.write(terminal.master, b'y')
        self.assertEqual(terminal.process.wait(timeout=5), 0)

    def test_quit_button_is_labelled_ctrl_q(self):
        # Spec #45 L49: [Quit Ctrl-Q] aparece nos controles padrão.
        terminal = self.open('tasks', '--repo', str(self.repo))
        self.assertTrue(terminal.wait_for('Mostrar ações'))
        os.write(terminal.master, b'?')
        self.assertTrue(terminal.wait_for('Quit Ctrl-Q'), terminal.output.decode(errors='replace'))

    def test_progress_panel_still_leaves_with_q(self):
        # Spec #45 escopo e L60: outros painéis continuam saindo com q.
        progress = self.open('progress', '--repo', str(self.repo),
                             '--binding-file', str(self.repo / 'offline-session.json'))
        self.assertTrue(progress.wait_for('WATCHDOG / PROGRESS'), progress.output.decode(errors='replace'))
        os.write(progress.master, b'q')
        self.assertEqual(progress.process.wait(timeout=5), 0)


if __name__ == '__main__':
    unittest.main()
