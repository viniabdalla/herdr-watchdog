"""T44 (#69): Tasks and Progress show a delivery waiting or held for two minutes, and Vini can discard it.

The panels read the saved delivery records, so these tests seed records with old timestamps (the parity
suite, `test_held_delivery_parity.py`, covers the commands and the notification against the Herdr double).
Each test names the line of spec #66 or of the ticket (docs/issues/69) that requires it."""
import json
import os
from pathlib import Path
from types import SimpleNamespace
import tempfile
import time
import unittest
from unittest.mock import patch

from test_artifacts_yazi import Terminal, SCRIPT
from support.herdr_double import HerdrDouble
from watchdog_app import pane_delivery

TEXT = 'Meta do grupo 3a24a036: implementar T44 e T45'
EXCERPT = TEXT
RELEASE = 'esvazie o compositor ou aperte Enter no pane w1:p1'


class Fixture(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.home = Path(self.temp.name)
        self.herdr = HerdrDouble(self.home / 'herdr')
        patcher = patch.dict(os.environ, self.herdr.env(dict(os.environ,
            XDG_RUNTIME_DIR=str(self.home / 'runtime'), XDG_STATE_HOME=str(self.home / 'state'), WATCHDOG_STATE_DIR=str(self.home / 'wstate'))))
        patcher.start()
        self.addCleanup(patcher.stop)
        self.repo = self.home / 'repo'
        self.repo.mkdir()
        (self.repo / '.watchdog').mkdir()
        (self.repo / '.watchdog/executors.json').write_text(json.dumps(
            dict(version=1, project=str(self.repo), executors=[dict(pane='w1:p1')])))
        (self.repo / 'TODO.md').write_text('## In progress\n\n## Next\n- [ ] Add task colors\n## Blocked\n## Done\n')

    def save(self, delivery_id, phase='held', age=300, queued=None, pane='w1:p1', text=TEXT):
        pending = pane_delivery.pending_path(pane)
        path = pending if queued is None else pending.with_name(pending.name.replace('.pending.json', '.queued.' + queued + '.json'))
        now = time.time()
        job = dict(version=2, delivery_id=delivery_id, pane=pane, session=None, text=text, phase=phase,
                   on_confirm=None, created_at=now - age, last_progress_at=now - age)
        if phase == 'held':
            job.update(held_at=now - age, keys=['Enter'] * 3, sent_at=now - age)
        path.write_text(json.dumps(job))
        return path


class HeldDeliveriesTests(Fixture):
    def test_a_delivery_waiting_or_held_for_two_minutes_is_listed_with_pane_text_and_release(self):
        # spec #66, "Entrega parada avisa o Vini": "Depois de dois minutos aguardando ou parada, a entrega aparece
        # no Tasks e no Progress"; ticket #69, criterion 1: "its pane, the beginning of its text and what releases it".
        self.save('h1', 'held')
        self.save('w2', 'waiting', queued='1.b', text='segunda')
        listed = pane_delivery.held_deliveries()
        self.assertEqual([(d['id'], d['pane'], d['phase'], d['excerpt']) for d in listed],
                         [('h1', 'w1:p1', 'held', EXCERPT), ('w2', 'w1:p1', 'waiting', 'segunda')])
        self.assertTrue(all(d['release'] == RELEASE for d in listed))

    def test_a_delivery_younger_than_two_minutes_is_not_listed(self):
        # spec #66: "Depois de dois minutos".
        self.save('h1', 'held', age=30)
        self.save('s1', 'sent', queued='1.b')
        self.assertEqual(pane_delivery.held_deliveries(), [])

    def test_a_long_text_shows_only_its_beginning_on_one_line(self):
        # ticket #69, criterion 1: "the beginning of its text".
        self.save('h1', 'held', text='linha um\nlinha dois ' + 'y' * 200)
        (item,) = pane_delivery.held_deliveries()
        self.assertEqual(item['excerpt'], 'linha um linha dois ' + 'y' * 40 + '…')

    def test_reading_never_changes_the_records(self):
        # spec #66, story 35 (reading the queue does not alter it).
        path = self.save('h1', 'held')
        before = path.read_text()
        pane_delivery.held_deliveries()
        self.assertEqual(path.read_text(), before)

    def test_progress_shows_the_delivery_and_the_line_leaves_when_it_closes(self):
        # ticket #69, criteria 1 and 6: "appears in Tasks and in Progress" / "its line leaves both panels without a restart".
        from watchdog_app import progress_ui
        agents = SimpleNamespace(poll=lambda: [])
        progress = SimpleNamespace(poll=lambda: SimpleNamespace(state='unavailable', total=None, detail='', done=0, current=None))
        store = SimpleNamespace(list=lambda repo: [])
        path = self.save('h1', 'held')

        def lines():
            return [text for text, color, meta in progress_ui.rows(self.repo, store, progress=progress, agents=agents)]
        shown = lines()
        self.assertIn('ENTREGAS PARADAS (1)', shown)
        self.assertTrue(any('w1:p1' in line and 'parada' in line and EXCERPT in line for line in shown), shown)
        self.assertIn('  libera: ' + RELEASE, shown)
        path.unlink()  # the composer emptied: the watcher closed the delivery
        self.assertNotIn('ENTREGAS PARADAS (1)', lines())
        self.assertFalse(any('w1:p1' in line for line in lines()))


class TasksPanelTests(Fixture):
    def ui(self):
        from watchdog_app import tasks_ui
        with patch.object(tasks_ui, 'colors', return_value={}):
            return tasks_ui.TasksUI(SimpleNamespace(), self.repo, None)

    def test_tasks_shows_the_delivery_and_the_line_leaves_when_it_closes(self):
        # ticket #69, criteria 1 and 6.
        ui = self.ui()
        path = self.save('h1', 'held')
        ui.refresh_deliveries(force=True)
        text = [row[0] for row in ui.body()]
        self.assertIn('ENTREGAS PARADAS (1)', text)
        self.assertTrue(any('w1:p1' in line and 'parada' in line and EXCERPT in line for line in text), text)
        self.assertIn('  libera: ' + RELEASE, text)
        path.unlink()
        ui.refresh_deliveries(force=True)
        self.assertFalse(any('ENTREGAS PARADAS' in row[0] for row in ui.body()))

    def test_x_asks_for_confirmation_then_discards_without_touching_the_pane(self):
        # spec #66, story 13 and "Descartar": "o Tasks ganha a ação de descartar uma entrega"; ticket #69,
        # criterion 4: "Discarding removes the record, never touches the pane".
        ui = self.ui()
        self.save('h1', 'held')
        second = self.save('w2', 'waiting', queued='1.b', text='segunda')
        ui.refresh_deliveries(force=True)
        with patch.object(ui, 'busy'), patch('watchdog_app.pane_delivery.Herdr') as herdr:
            ui.screen.getmaxyx = lambda: (40, 120)
            ui.handle('x')
            self.assertEqual(ui.mode, 'confirm')
            rows = [row[0] for row in ui.body()]
            self.assertIn('Descartar entrega', rows[0])
            self.assertTrue(any('w1:p1' in line and EXCERPT in line for line in rows), rows)
            self.assertTrue(any('não toca no pane' in line for line in rows), rows)
            ui.can_confirm = True
            ui.handle('y')
            self.assertEqual(herdr.mock_calls, [], 'the pane is never touched')
        self.assertEqual((ui.mode, ui.notice), ('tasks', 'Entrega descartada · w1:p1'))
        self.assertFalse(pane_delivery.pending_path('w1:p1').exists())
        self.assertTrue(second.exists())

    def test_escape_leaves_the_delivery_alone(self):
        # spec #66, story 16 (cancelling changes nothing).
        ui = self.ui()
        path = self.save('h1', 'held')
        ui.refresh_deliveries(force=True)
        ui.screen.getmaxyx = lambda: (40, 120)
        ui.handle('x')
        ui.handle('escape')
        self.assertEqual(ui.mode, 'tasks')
        self.assertTrue(path.exists())

    def test_pty_the_panel_shows_the_held_delivery_and_x_then_y_discards_it(self):
        # ticket #69, criteria 1 and 4, through the real screen.
        path = self.save('h1', 'held')
        env = dict(os.environ, WATCHDOG_FULL_CONTROLS='1', TERM='xterm-256color', WATCHDOG_STATE_DIR=str(self.home / 'wstate'))
        terminal = Terminal(['python3', str(SCRIPT), 'tasks', '--repo', str(self.repo)], env)
        self.addCleanup(terminal.close)
        self.assertTrue(terminal.wait_for('ENTREGAS PARADAS (1)'), terminal.output.decode(errors='replace'))
        self.assertTrue(terminal.wait_for('aperte Enter no pane w1:p1'), terminal.output.decode(errors='replace'))
        os.write(terminal.master, b'x')
        self.assertTrue(terminal.wait_for('Descartar entrega'), terminal.output.decode(errors='replace'))
        os.write(terminal.master, b'y')
        self.assertTrue(terminal.wait_for('Entrega descartada'), terminal.output.decode(errors='replace'))
        self.assertFalse(path.exists())


if __name__ == '__main__':
    unittest.main()
