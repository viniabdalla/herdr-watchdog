"""T37: CLI/pty boundary, isolated Herdr, TODO and executor registry.

Spec #49 L54-56 (stories 8-10), L102-105 (black-box parity and panels).
"""
import json
import os
from pathlib import Path
import unittest
import time
from support.terminal_screen import screen

from test_artifacts_yazi import Terminal
import test_parity as tp

def wait_screen(terminal, text, timeout=10):
    until = time.monotonic()+timeout
    while time.monotonic()<until:
        terminal.wait_for('not-a-real-marker',timeout=.1)
        if any(text in line for line in screen(terminal.output)): return True
    return False


TODO = '## Next\n- [ ] T1 Active (#1)\n- [ ] T2 Waiting (#2)\n## Done\n- [x] T3 Finished (#3)\n'


class ProgressPanelParityTests(unittest.TestCase):
    maxDiff = None
    def box(self):
        box = tp.Sandbox(todo=TODO)
        self.addCleanup(box.close)
        box.herdr.update_pane('w1:p1', agent_status='working')
        box.herdr.add_pane('w1:p2', terminal_id='T2', status='blocked', cwd=str(box.repo))
        target = box.repo / '.watchdog/executors.json'
        target.parent.mkdir()
        target.write_text(json.dumps(dict(version=1, project=str(box.repo), executors=[dict(
            id='one', ticket='T1', pane='w1:p2', terminal='T2', workspace='w1', tab='w1:t2',
            worktree=str(box.repo), group='g', leader='w1:p1', state='ready',
            blocked=dict(at=10**12, reason='Needs decision'), contract='/contract')])) )
        import hashlib
        group = box.root / 'wstate/long-runs' / (hashlib.sha256(str(box.repo).encode()).hexdigest()+'.json')
        group.parent.mkdir(parents=True)
        group.write_text(json.dumps(dict(members=['ticket:T1#1','ticket:T2#2','ticket:T3#3'],base='g')))
        return box

    def panel(self, box, binary, native=False):
        if native:
            stub = box.root / 'reject.py'
            stub.write_text('raise SystemExit(97)\n')
            box.env['WATCHDOG_PY_ENTRY'] = str(stub)
        terminal = Terminal([binary, 'panel', 'progress', '--repo', str(box.repo)], dict(box.env, TERM='xterm-256color'))
        self.addCleanup(terminal.close)
        self.assertTrue(terminal.wait_for('AGENTES'), terminal.output.decode(errors='replace'))
        return terminal

    def test_bars_blocked_queue_and_read_only_state(self):
        # #49 L54-55; DRAWERS.md L240-246: read only, no generation-1 or frozen controls.
        screens = []
        for binary in dict.fromkeys((tp.REFERENCE, tp.SUBJECT)):
            with self.subTest(binary=binary):
                box = self.box()
                before = box.files()
                terminal = self.panel(box, binary, native=binary != tp.REFERENCE)
                for text in ('Long run', '1 de 3 concluídas', 'Projeto · 1 de 3 concluídas',
                             'BLOQUEADOS', 'T1 · w1:p2 · Bloqueado', 'Needs decision', 'T2 Waiting (#2)', 'na fila', 'identidade indisponível'):
                    self.assertTrue(terminal.wait_for(text), terminal.output.decode(errors='replace'))
                screens.append(screen(terminal.output)[0:29])
                os.write(terminal.master, b'q')
                self.assertEqual(terminal.process.wait(timeout=8), 0)
                self.assertEqual(before, box.files())
                mutations = [c for c in box.herdr.calls() if c['args'][:2] in
                             (['pane','send-text'], ['pane','send-keys'], ['pane','close'], ['pane','run'])]
                self.assertEqual(mutations, [])
                self.assertNotIn(b'RUN ', terminal.output)
        self.assertEqual(screens[0], screens[-1])

    def test_failed_opening_rows_follow_arrival_and_pane_liveness(self):
        # #93 L24-27,36-39; spec #1 L153,167: observable Progress rows in a real pty.
        scenarios = [
            (True, True, 'Trabalhando', False),
            (False, True, None, False),
            (False, False, 'Bloqueado', False),
            (True, False, 'Bloqueado', True),
        ]
        for live, ready, label, actions in scenarios:
            screens = []
            for binary in dict.fromkeys((tp.REFERENCE, tp.SUBJECT)):
                box = self.box()
                path = box.repo / '.watchdog/executors.json'
                data = json.loads(path.read_text())
                record = data['executors'][0]
                record.pop('blocked')
                record.update(state='failed', error=json.dumps({'error': {
                    'code': 'harness_missing', 'message': 'Harness not confirmed'}}))
                if ready:
                    record['ready'] = {'commit': 'abc', 'at': 2}
                path.write_text(json.dumps(data))
                if live:
                    box.herdr.update_pane('w1:p2', agent_status='working')
                else:
                    box.herdr.remove_pane('w1:p2')
                terminal = self.panel(box, binary)
                self.assertTrue(terminal.wait_for('na fila'))
                if label:
                    self.assertTrue(terminal.wait_for('T1 · w1:p2 · ' + label))
                terminal.wait_for('frame-complete-marker', timeout=.2)
                lines = screen(terminal.output)
                row = next((line for line in lines if 'T1 · w1:p2' in line), '')
                if label is None:
                    self.assertEqual(row, '')
                else:
                    self.assertNotIn('harness_missing', row)
                    self.assertEqual('[unblock]' in row, actions)
                    self.assertEqual('[ir]' in row, live, (binary, live, ready, lines))
                screens.append(lines[:29])
                os.write(terminal.master, b'q')
                self.assertEqual(terminal.process.wait(timeout=8), 0)
            self.assertEqual(screens[0], screens[-1])

    def test_native_checklist_is_displayed_for_the_current_leader(self):
        # #49 L54; #66 L108-109: every read follows the conversation currently in the pane.
        for binary in dict.fromkeys((tp.REFERENCE, tp.SUBJECT)):
            box = self.box()
            plan = dict(type='response_item', payload=dict(type='function_call', name='update_plan',
                        call_id='plan-1', arguments=json.dumps(dict(plan=[dict(step='Native current step', status='in_progress')]))))
            result = dict(type='response_item', payload=dict(type='function_call_output', call_id='plan-1', output='Plan updated'))
            usage = dict(type='event_msg', payload=dict(type='token_count', info=dict(last_token_usage=dict(total_tokens=12000), model_context_window=100000)))
            agent = box.agent('codex', 'w1:p3', 'session-progress', transcript_lines=[json.dumps(plan),json.dumps(result),json.dumps(usage)])
            box.herdr.update_pane('w1:p3', agent_status='working')
            status = box.run(tp.REFERENCE, ['status','--repo','{repo}','--pane','w1:p3'])
            self.assertEqual(status.returncode, 0, status.stderr)
            binding = box.root / 'binding.json'
            binding.write_text(json.dumps(dict(repo=str(box.repo), binding=json.loads(status.stdout)['binding'])))
            box.env['WATCHDOG_BINDING_FILE'] = str(binding)
            terminal = self.panel(box,binary)
            self.assertTrue(terminal.wait_for('SESSION · Working'), terminal.output.decode(errors='replace'))
            self.assertTrue(terminal.wait_for('Native current step'), terminal.output.decode(errors='replace'))
            self.assertTrue(terminal.wait_for('12k/100k'),terminal.output.decode(errors='replace'))
            original = binding.read_bytes()
            from test_pane_follow import new_session
            plan['payload']['arguments'] = json.dumps(dict(plan=[dict(step='Fresh session step',status='in_progress')]))
            new_session(box,agent,'fresh-progress',[json.dumps(plan),json.dumps(result)])
            self.assertTrue(wait_screen(terminal,'Fresh session step'), terminal.output.decode(errors='replace'))
            self.assertFalse(any('Native current step' in line for line in screen(terminal.output)))
            self.assertEqual(binding.read_bytes(),original)
            os.write(terminal.master, b'q')
            self.assertEqual(terminal.process.wait(timeout=8), 0)
            box.close()

    def test_unblock_button_delivers_the_python_request_once(self):
        # #49 L56; docs/dispatch.md L100-110: Unblock requests go through Entrega.
        messages = []
        for binary in dict.fromkeys((tp.REFERENCE, tp.SUBJECT)):
            box = self.box()
            agent = box.agent('codex', 'w1:p3', 'leader-progress')
            status = box.run(tp.REFERENCE, ['status','--repo','{repo}','--pane','w1:p3'])
            self.assertEqual(status.returncode, 0, status.stderr)
            binding = box.root / 'binding.json'
            binding.write_text(json.dumps(dict(repo=str(box.repo), binding=json.loads(status.stdout)['binding'])))
            box.env['WATCHDOG_BINDING_FILE'] = str(binding)
            terminal = self.panel(box,binary)
            self.assertTrue(terminal.wait_for('Needs decision'))
            os.write(terminal.master, b'j'*10+b'u')
            self.assertTrue(terminal.wait_for('enviado ao líder'), terminal.output.decode(errors='replace'))
            os.write(terminal.master, b'u')
            terminal.wait_for('já enviad')
            self.assertIn('já enviado ao líder', screen(terminal.output)[-1])
            os.write(terminal.master, b'q')
            self.assertEqual(terminal.process.wait(timeout=8), 0)
            state = json.loads((box.herdr.root/'state.json').read_text())
            submitted = next(p for p in state['panes'] if p['pane_id']=='w1:p3')['submitted']
            self.assertEqual(len(submitted),1)
            messages.append(box.norm(submitted[0]))
            box.close()
        self.assertEqual(messages[0],messages[-1])

    def test_native_progress_does_not_launch_python(self):
        # #49 L85,96: a ported panel is served by Rust; full controls still forward.
        if tp.SUBJECT == tp.REFERENCE:
            self.skipTest('Rust native routing')
        box = self.box()
        terminal = self.panel(box, tp.SUBJECT, native=True)
        os.write(terminal.master, b'q')
        self.assertEqual(terminal.process.wait(timeout=8), 0)

    def test_waiting_and_held_deliveries_refresh_without_writing_or_notifying(self):
        # #66 L53-57, L104: waiting/held records appear after two minutes and vanish when closed.
        from test_held_delivery_parity import HeldDeliveryTests, job
        for binary in dict.fromkeys((tp.REFERENCE, tp.SUBJECT)):
            box = self.box()
            # #95 L23-24: an unbound panel needs workspace evidence to admit its project's deliveries.
            box.herdr._edit(lambda state: state.update(workspaces=[dict(
                workspace_id='w1', worktree=dict(checkout_path=str(box.repo)))]))
            seed = HeldDeliveryTests()
            pending = Path(seed.seed(box, dict(pending=job('wait','Waiting message','waiting'),
                                               second=job('held','Held message','held'))))
            before = box.files()
            terminal = self.panel(box,binary)
            for text in ('ENTREGAS PARADAS (2)', 'aguardando o compositor', 'Held message',
                         'esvazie o compositor ou aperte Enter no pane w1:p1'):
                self.assertTrue(terminal.wait_for(text), terminal.output.decode(errors='replace'))
            self.assertEqual(before,box.files())
            paths = list(pending.parent.glob('*.json'))
            for path in paths: path.unlink()
            deadline = time.monotonic()+8
            while time.monotonic()<deadline:
                terminal.wait_for('not-a-real-marker', timeout=.2)
                if not any('ENTREGAS PARADAS' in line for line in screen(terminal.output)): break
            self.assertFalse(any('ENTREGAS PARADAS' in line for line in screen(terminal.output)), (binary, screen(terminal.output)))
            os.write(terminal.master,b'q')
            self.assertEqual(terminal.process.wait(timeout=8),0)
            calls = [c['args'][:2] for c in box.herdr.calls()]
            self.assertNotIn(['pane','send-text'],calls)
            self.assertNotIn(['pane','send-keys'],calls)
            box.close()

    def test_idle_tab_expands_on_enter_and_tracks_running_state(self):
        # #49 L54; spec #21 L32-39: inactive groups collapse; Enter toggles the selected tab.
        for binary in dict.fromkeys((tp.REFERENCE,tp.SUBJECT)):
            box = self.box()
            box.herdr.update_pane('w1:p2',agent_status='idle')
            target=box.repo/'.watchdog/executors.json'
            data=json.loads(target.read_text()); data['executors'][0].pop('blocked');target.write_text(json.dumps(data))
            terminal=self.panel(box,binary)
            self.assertTrue(terminal.wait_for('t2 · 1 ocioso'),terminal.output.decode(errors='replace'))
            os.write(terminal.master,b'j'*14+b'\r')
            self.assertTrue(wait_screen(terminal,'T1 · w1:p2 · Ocioso'),terminal.output.decode(errors='replace'))
            os.write(terminal.master,b'q')
            self.assertEqual(terminal.process.wait(timeout=8),0)
            box.close()

    def test_versioned_todo_observation_has_the_python_state_files(self):
        # #49 L87,103: state files are a parity contract, including TODO observation history.
        histories = []
        for binary in dict.fromkeys((tp.REFERENCE,tp.SUBJECT)):
            box = self.box()
            (box.repo/'TODO.md').write_text(tp.STABLE_IDS)
            original = (box.repo/'TODO.md').read_bytes()
            terminal = self.panel(box,binary)
            self.assertTrue(terminal.wait_for('identidade indisponível'))
            history = list((box.root/'wstate/project-history').glob('*.json'))
            self.assertEqual(len(history),1, binary)
            histories.append(tp.RANDOM.sub('<ID>',box.norm(history[0].read_text())))
            self.assertEqual((box.repo/'TODO.md').read_bytes(),original)
            os.write(terminal.master,b'q')
            self.assertEqual(terminal.process.wait(timeout=8),0)
            box.close()
        self.assertEqual(histories[0],histories[-1])
