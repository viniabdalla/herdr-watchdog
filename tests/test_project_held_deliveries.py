"""T68: observable project scoping and bounded held blocks (#95 lines 23–35)."""
from contextlib import closing
import json
import os
import subprocess
import time
import unittest
from unittest.mock import patch, Mock

from test_parity import REFERENCE, SUBJECT
import test_tasks_port_parity as tasks_parity
from test_tasks_port_parity import Panel
from watchdog_app import pane_delivery


class ProjectHeldPanels(unittest.TestCase):
    box = tasks_parity.TasksPortParity.box

    def test_no_records_never_queries_project_panes(self):
        # #94 L39: passive delivery reads must not add discovery work while idle.
        from watchdog_app.project_deliveries import held_deliveries
        box = self.box()
        with patch.dict(os.environ, box.env), patch('watchdog_app.project_deliveries.Herdr') as api:
            self.assertEqual(held_deliveries(box.repo), [])
            api.assert_not_called()

    def test_workspace_scan_is_cached_but_delivery_records_stay_fresh(self):
        # #94 L34,39 and #95 L23-25: one scan in 20 rounds; new local records still appear.
        from watchdog_app.project_deliveries import held_deliveries
        box = self.box()
        self.seed(box, 'w1:p1', 'FIRST')
        api = Mock()
        api.prefix = ['herdr']
        api.call.return_value = {'workspaces': []}
        with patch.dict(os.environ, box.env), patch('watchdog_app.project_deliveries.Herdr', return_value=api), \
                patch('watchdog_app.project_deliveries.time.monotonic', return_value=100):
            for _ in range(20):
                self.assertEqual(len(held_deliveries(box.repo, box.root/'binding.json')), 1)
            api.call.assert_called_once_with('workspace', 'list')
            self.seed(box, 'w1:p1', 'SECOND')
            self.assertEqual(held_deliveries(box.repo, box.root/'binding.json')[0]['excerpt'], 'SECOND')
        with patch.dict(os.environ, box.env), patch('watchdog_app.project_deliveries.Herdr', return_value=api), \
                patch('watchdog_app.project_deliveries.time.monotonic', return_value=161):
            held_deliveries(box.repo, box.root/'binding.json')
        self.assertEqual(api.call.call_count, 2)

    def test_unavailable_workspace_lookup_keeps_known_local_deliveries(self):
        # #95 L23-24: unavailable workspace evidence does not hide the linked leader's delivery.
        from watchdog_app.project_deliveries import held_deliveries
        box = self.prepare()
        api = Mock()
        api.prefix = ['herdr']
        api.call.side_effect = RuntimeError('Herdr unavailable')
        with patch.dict(os.environ, box.env), patch('watchdog_app.project_deliveries.Herdr', return_value=api):
            self.assertEqual([row['excerpt'] for row in held_deliveries(box.repo, box.root/'binding.json')], ['LOCAL'])

    def seed(self, box, pane, delivery, phase='held', age=300):
        with patch.dict(os.environ, box.env):
            path = pane_delivery.pending_path(pane)
        path.write_text(json.dumps(dict(version=2, delivery_id=delivery, pane=pane, text=delivery,
            phase=phase, created_at=time.time()-age, last_progress_at=time.time()-age,
            held_at=time.time()-age)))
        return path

    def prepare(self):
        box = self.box()
        box.herdr.add_pane('w9:p1', workspace_id='w9')
        self.seed(box, 'w9:p1', 'FOREIGN', age=600)
        self.seed(box, 'w1:p1', 'LOCAL', 'uncertain')
        return box

    def test_both_panels_only_list_the_project_with_uncertain_state_and_release(self):
        # #95 lines 23–26, 31–32, 35: identical Python/Rust lines; no foreign count.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            for role in ('tasks', 'progress'):
                with self.subTest(binary=binary, role=role):
                    box = self.prepare()
                    with closing(Panel(box, binary, role)) as panel:
                        screen = panel.wait_text('LOCAL')
                        self.assertIn('ENTREGAS PARADAS (1)', screen)
                        self.assertIn('w1:p1 · incerta · LOCAL', screen)
                        self.assertIn('esvazie o compositor ou aperte Enter no pane w1:p1', screen)
                        self.assertNotIn('FOREIGN', screen)
                        lines = screen.splitlines()
                        start = lines.index('ENTREGAS PARADAS (1)')
                        self.assertEqual(lines[start:start+3], [
                            'ENTREGAS PARADAS (1)', 'w1:p1 · incerta · LOCAL',
                            '  libera: esvazie o compositor ou aperte Enter no pane w1:p1'])

    def test_x_discards_only_the_oldest_local_delivery(self):
        # #95 lines 24, 34: another project's older record must survive x.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            box = self.box()
            foreign = self.seed(box, 'w9:p1', 'FOREIGN', age=600)
            local = self.seed(box, 'w1:p1', 'LOCAL')
            with closing(Panel(box, binary)) as panel:
                panel.key('x')
                panel.key('y' if binary == REFERENCE else '\r')
                panel.wait_text('Entrega descartada')
                self.assertTrue(foreign.exists())
                self.assertFalse(local.exists())

    def test_eight_deliveries_keep_the_tasks_visible_and_show_overflow(self):
        # #95 lines 27, 33: only three deliveries, then +N more.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            box = self.box()
            (box.repo / '.watchdog').mkdir()
            records = []
            for n in range(8):
                pane = f'w1:p{n+1}'
                self.seed(box, pane, f'LOCAL-{n}')
                records.append(dict(pane=pane))
            (box.repo / '.watchdog/executors.json').write_text(json.dumps(
                dict(version=1, project=str(box.repo), executors=records)))
            with closing(Panel(box, binary)) as panel:
                screen = panel.wait_text('+5 more')
                self.assertIn('ENTREGAS PARADAS (8)', screen)
                self.assertIn('+5 more', screen)
                self.assertIn('First', screen)
                self.assertNotIn('LOCAL-3', screen)

    def test_workspace_membership_includes_another_worktree_but_not_another_repo(self):
        # #95 line 23: all panes in a workspace of any worktree of this repo count.
        from watchdog_app.project_deliveries import project_panes
        box = self.box()
        checkout = box.root / 'linked'
        subprocess.run(['git', '-C', str(box.repo), 'worktree', 'add', '-qb', 'other', str(checkout)], check=True)
        box.herdr._edit(lambda s: s.update(workspaces=[
            dict(workspace_id='w2', worktree=dict(checkout_path=str(checkout))),
            dict(workspace_id='w9', worktree=dict(checkout_path=str(box.root))) ]))
        box.herdr.add_pane('w2:p1', workspace_id='w2', cwd='/tmp')
        box.herdr.add_pane('w9:p1', workspace_id='w9', cwd=str(box.repo))
        with patch.dict(os.environ, box.env):
            panes = project_panes(box.repo, box.root / 'binding.json')
        self.assertEqual(panes, {'w1:p1', 'w2:p1'})
        self.seed(box, 'w2:p1', 'WORKTREE')
        self.seed(box, 'w9:p1', 'FOREIGN')
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            for role in ('tasks', 'progress'):
                with closing(Panel(box, binary, role)) as panel:
                    screen = panel.wait_text('WORKTREE')
                    self.assertIn('ENTREGAS PARADAS (1)', screen)
                    self.assertIn('w2:p1 · parada · WORKTREE', screen)
                    self.assertNotIn('FOREIGN', screen)


if __name__ == '__main__':
    unittest.main()
