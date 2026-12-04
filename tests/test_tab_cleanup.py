"""Issue #92 L23: preserve 790b237 plan, confirmation and saved pane tails.

All Herdr and git boundaries use an isolated world; no live pane is touched.
"""
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from watchdog_app import tab_cleanup as core
from watchdog_app import tab_cleanup_ui as ui
from support.herdr_double import HerdrDouble
from test_artifacts_yazi import Terminal

BASE = '/repo/base'
WT = {'/repo/base/.worktrees/t1': ('spec/t1', True, 0), '/repo/base/.worktrees/t2': ('spec/t2', False, 0),
      '/repo/base/.worktrees/t3': ('spec/t3', True, 2), '/repo/base/.worktrees/r1': ('rev/r1', True, 0)}


class World:
    """Fake herdr session: w1 has leader tab t1 and worker tabs t2..t6."""

    def __init__(self):
        self.closed = []
        self.tabs = [('w1:t1', 'Líder'), ('w1:t2', 'Leva 1'), ('w1:t3', 'Leva 2'),
                     ('w1:t4', 'Sujo'), ('w1:t5', 'Ativa'), ('w1:t6', 'Review')]
        self.panes = [('w1:p1', 'w1:t1', BASE, 'idle'), ('w1:p2', 'w1:t1', BASE, None),
                      ('w1:p3', 'w1:t2', '/repo/base/.worktrees/t1', 'idle'),
                      ('w1:p4', 'w1:t3', '/repo/base/.worktrees/t2', 'done'),
                      ('w1:p5', 'w1:t4', '/repo/base/.worktrees/t3', 'idle'),
                      ('w1:p6', 'w1:t5', '/repo/base/.worktrees/t1', 'working'),
                      ('w1:p7', 'w1:t6', '/repo/base/.worktrees/r1', 'done')]

    def herdr(self, *args):
        live = [t for t in self.tabs if t[0] not in self.closed]
        if args[:2] == ('workspace', 'list'):
            return {'workspaces': [{'workspace_id': 'w1', 'label': 'run'}]}
        if args[:2] == ('tab', 'list'):
            return {'tabs': [{'tab_id': t, 'label': l, 'number': i} for i, (t, l) in enumerate(live)]}
        if args[:2] == ('pane', 'list'):
            return {'panes': [{'pane_id': p, 'tab_id': t, 'cwd': c} for p, t, c, _ in self.panes
                              if t not in self.closed]}
        if args[:2] == ('agent', 'list'):
            return {'agents': [{'pane_id': p, 'agent': 'codex', 'agent_status': s}
                               for p, _, _, s in self.panes if s]}
        if args[:2] == ('tab', 'close'):
            self.closed.append(args[2]);return {}
        raise AssertionError(args)

    def git(self, cwd, *args):
        if args[0] == 'rev-parse':
            return 0, cwd
        if cwd == BASE and args[0] == 'branch':
            return 0, 'feat/integ'
        branch, merged, dirty = WT[cwd]
        return {'branch': (0, branch), 'merge-base': (0 if merged else 1, ''), 'rev-list': (0, '3'),
                'status': (0, '\n'.join(' M f' for _ in range(dirty)))}[args[0]]


class Base(unittest.TestCase):
    def setUp(self):
        self.world = World()
        self.tmp = tempfile.TemporaryDirectory();self.addCleanup(self.tmp.cleanup)
        for target, fake in (('herdr', self.world.herdr), ('git', self.world.git),
                             ('leaders', lambda base: {'w1:p1'})):
            p = patch.object(core, target, side_effect=fake);p.start();self.addCleanup(p.stop)
        run = patch.object(core, 'read_tail', return_value='tail');self.read = run.start();self.addCleanup(run.stop)

    def actions(self, own=None):
        return {t['tab']: t['action'] for t in core.build_plan('w1', own_tab=own)['tabs']}


class PlanTests(Base):
    def test_rules(self):
        self.assertEqual(self.actions(), {'w1:t1': 'MANTER', 'w1:t2': 'FECHAR', 'w1:t3': 'REVISAR',
                                          'w1:t4': 'REVISAR', 'w1:t5': 'MANTER', 'w1:t6': 'FECHAR'})

    def test_callers_own_tab_is_kept(self):
        self.assertEqual(self.actions(own='w1:t2')['w1:t2'], 'MANTER')

    def test_failed_tail_read_preserves_the_tab(self):
        # Issue #92 L23: saved pane tails precede the destructive close.
        self.read.side_effect = RuntimeError('pane read failed')
        with self.assertRaisesRegex(RuntimeError, 'pane read failed'):
            core.apply('w1', ['w1:t2'], log_root=self.tmp.name)
        self.assertEqual(self.world.closed, [])

    def test_each_tab_is_revalidated_after_the_previous_close(self):
        # Issue #92 L23: the archived contract revalidates each tab at apply time.
        original = self.world.herdr
        def changing(*args):
            result = original(*args)
            if args[:2] == ('tab', 'close'):
                self.world.panes[-1] = ('w1:p7', 'w1:t6', '/repo/base/.worktrees/r1', 'working')
            return result
        with patch.object(core, 'herdr', side_effect=changing):
            closed, skipped, _ = core.apply('w1', ['w1:t2', 'w1:t6'], log_root=self.tmp.name)
        self.assertEqual(self.world.closed, ['w1:t2'])
        self.assertEqual([tab for tab, _ in skipped], ['w1:t6'])

    def test_apply_revalidates_and_never_closes_leader_review_or_active(self):
        self.world.panes[2] = ('w1:p3', 'w1:t2', '/repo/base/.worktrees/t1', 'working')  # woke up after the plan
        closed, skipped, log = core.apply('w1', ['w1:t1', 'w1:t2', 'w1:t3', 'w1:t5', 'w1:t6', 'w1:t9'],
                                          own_tab=None, log_root=self.tmp.name)
        self.assertEqual(self.world.closed, ['w1:t6'])
        self.assertEqual([t for t, _ in skipped], ['w1:t1', 'w1:t2', 'w1:t3', 'w1:t5', 'w1:t9'])
        self.assertEqual((log / 'w1_p7.txt').read_text(), 'tail')
        self.assertEqual(json.loads((log / 'resultado.json').read_text())['closed'], [['w1:t6', 'Review']])


class Screen:
    def getmaxyx(self):
        return 40, 140


class PanelTests(Base):
    def setUp(self):
        super().setUp()
        self.calls = []
        self.panel = ui.CleanupUI(Screen(), 'w1', attrs={},
                                  apply=lambda ws, tabs: (self.calls.append(list(tabs)) or ([(t, '') for t in tabs], [], Path('/log'))))

    def test_click_on_unselected_tab_offers_only_that_tab(self):
        self.panel.handle(('toggle', 'w1:t2'))
        self.panel.handle(('close', 'w1:t6'))
        self.assertEqual((self.panel.mode, self.panel.pending), ('confirm', ['w1:t6']))

    def test_click_on_selected_tab_offers_whole_selection_and_confirm_applies(self):
        self.panel.handle('a')
        self.panel.handle(('close', 'w1:t6'))
        self.assertEqual(self.panel.pending, ['w1:t2', 'w1:t6'])
        self.panel.handle('confirm')
        self.assertEqual(self.calls, [['w1:t2', 'w1:t6']])
        self.assertEqual(self.panel.mode, 'list')

    def test_cancel_closes_nothing_and_only_closable_tabs_are_buttons(self):
        self.panel.handle(('close', 'w1:t2'));self.panel.handle('cancel')
        self.assertEqual((self.calls, self.panel.mode), ([], 'list'))
        targets = [seg[2] for line in self.panel.lines(140) for seg in line if seg[2]]
        self.assertEqual(sorted(v for k, v in targets if k == 'close'), ['w1:t2', 'w1:t6'])


class HerdrBoundaryTests(unittest.TestCase):
    def test_cleanup_uses_the_configured_herdr_and_saves_raw_tail(self):
        # Issue #92 L23: use today's Base transport; never contact live Herdr.
        world = HerdrDouble()
        self.addCleanup(world.close)
        world.add_pane('w1:p1', screen='saved screen')
        with patch.dict(os.environ, world.env()):
            panes = core.herdr('pane', 'list')['panes']
            self.assertEqual(panes[0]['pane_id'], 'w1:p1')
            self.assertIn('saved screen', core.read_tail('w1:p1'))


class CleanupTerminalTests(unittest.TestCase):
    def test_cancel_and_confirm_in_a_real_terminal(self):
        # Issue #92 L23; spec #1 L151-153: observable keys and saved state at A.
        with tempfile.TemporaryDirectory() as folder:
            saved = Path(folder) / 'closed.json'
            script = """
import curses, json, sys
from pathlib import Path
from test_tab_cleanup import World
from watchdog_app import tab_cleanup as core
from watchdog_app.tab_cleanup_ui import CleanupUI
world = World()
core.herdr, core.git, core.leaders = world.herdr, world.git, lambda base: {'w1:p1'}
core.read_tail = lambda pane: 'saved terminal tail'
core.LOG_ROOT = Path(sys.argv[1]) / 'tails'
curses.wrapper(lambda screen: CleanupUI(screen, 'w1').loop())
(Path(sys.argv[1]) / 'closed.json').write_text(json.dumps(world.closed))
"""
            root = Path(__file__).resolve().parents[1]
            env = dict(os.environ, TERM='xterm-256color', HOME=folder,
                       WATCHDOG_STATE_DIR=folder, HERDR_TAB_ID='w1:t1',
                       PYTHONPATH=os.pathsep.join([str(root), str(root / 'tests')]))
            terminal = Terminal([sys.executable, '-c', script, folder], env)
            self.addCleanup(terminal.close)
            self.assertTrue(terminal.wait_for('FECHAR'), terminal.output)
            os.write(terminal.master, b'c')  # no selection: no confirmation
            os.write(terminal.master, b'a' + b'c')
            self.assertTrue(terminal.wait_for('Fechar 2 tab(s)?'), terminal.output)
            os.write(terminal.master, b'nq')
            self.assertEqual(terminal.process.wait(timeout=5), 0)
            self.assertEqual(json.loads(saved.read_text()), [])
            terminal.close()

            terminal = Terminal([sys.executable, '-c', script, folder], env)
            self.addCleanup(terminal.close)
            self.assertTrue(terminal.wait_for('FECHAR'), terminal.output)
            os.write(terminal.master, b'a' + b'c')
            self.assertTrue(terminal.wait_for('Fechar 2 tab(s)?'), terminal.output)
            os.write(terminal.master, b'y')
            self.assertTrue(terminal.wait_for('fechada(s)'), terminal.output)
            os.write(terminal.master, b'q')
            self.assertEqual(terminal.process.wait(timeout=5), 0)
            self.assertEqual(json.loads(saved.read_text()), ['w1:t2', 'w1:t6'])
            tails = list((Path(folder) / 'tails').rglob('w1_p*.txt'))
            self.assertEqual(len(tails), 2)
            self.assertTrue(all(p.read_text() == 'saved terminal tail' for p in tails))


if __name__ == '__main__':
    unittest.main()
