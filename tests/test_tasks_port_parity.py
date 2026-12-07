"""Tasks black-box PTY contract, spec #49 lines 50–52, 62, 78 and 91–95.

The same scenario drives Python and WATCHDOG_BIN. Terminal control bytes differ
between curses and ratatui; assert visible content, deliveries and persisted group.
"""
import fcntl
import hashlib
import json
import os
import pty
import re
import select
import struct
import subprocess
import termios
import time
import unittest
from pathlib import Path

from test_parity import Sandbox, SUBJECT


def terminal_text(raw):
    """Small VT screen reader for curses/ratatui: positions, erasure, plain text.

    Screen assertions must inspect cells, since a repaint can reuse letters
    already present instead of emitting the full word again.
    """
    cells = [[' '] * 180 for _ in range(40)]
    row = col = 0
    tokens = re.findall(r'\x1b\[[0-?]*[ -/]*[@-~]|\x1b[()][A-Z0-9]|\x1b.|[^\x1b]', raw.decode(errors='replace'))
    for token in tokens:
        if token.startswith('\x1b['):
            final, params = token[-1], token[2:-1]
            if '?' in params or '>' in params:
                continue
            values = [int(v or '0') for v in params.split(';')] if params else [0]
            n = values[0] or 1
            if final in ('H', 'f'):
                row, col = n-1, (values[1] or 1)-1 if len(values) > 1 else 0
            elif final == 'd': row = n-1
            elif final == 'G': col = n-1
            elif final == 'A': row -= n
            elif final == 'B': row += n
            elif final == 'C': col += n
            elif final == 'D': col -= n
            elif final == 'J' and values[0] == 2: cells = [[' '] * 180 for _ in range(40)]
            elif final == 'K':
                for c in range(col if values[0] == 0 else 0, 180 if values[0] != 1 else col+1):
                    cells[max(0, min(row, 39))][c] = ' '
        elif token.startswith('\x1b'): continue
        elif token == '\r': col = 0
        elif token == '\n': row += 1
        elif token == '\b': col -= 1
        elif token.isprintable():
            cells[max(0, min(row, 39))][max(0, min(col, 179))] = token
            col += 1
        row, col = max(0, min(row, 39)), max(0, min(col, 179))
    return '\n'.join(''.join(line).rstrip() for line in cells)


class Panel:
    def __init__(self, box, binary=SUBJECT, role='tasks', *, controlling=False):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 180, 0, 0))
        self.process = subprocess.Popen(
            [binary, 'panel', role, '--repo', str(box.repo), '--binding-file', str(box.root / 'binding.json')],
            stdin=slave, stdout=slave, stderr=subprocess.PIPE,
            env=dict(box.env, TERM='xterm-256color'), cwd=box.repo,
            start_new_session=controlling,
            preexec_fn=(lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0)) if controlling else None)
        os.close(slave)
        self.output = b''
        self.read(1.4)

    def read(self, seconds=.7):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            if select.select([self.master], [], [], .05)[0]:
                try:
                    self.output += os.read(self.master, 65536)
                except OSError:
                    break
        return terminal_text(self.output)

    def key(self, key, seconds=.7):
        os.write(self.master, key.encode())
        return self.read(seconds)

    def wait_text(self, text, timeout=8):
        until = time.monotonic() + timeout
        screen = terminal_text(self.output)
        while text not in screen and self.process.poll() is None and time.monotonic() < until:
            screen = self.read(.1)
        return screen

    def wait_effect(self, predicate, timeout=20):
        # #94: process discovery on input may outlast a fixed repaint delay.
        until = time.monotonic() + timeout
        while not predicate() and self.process.poll() is None and time.monotonic() < until:
            self.read(.1)

    def close(self):
        if self.process.poll() is None:
            self.process.terminate()
        self.process.communicate(timeout=5)
        self.process.stderr.close()
        os.close(self.master)


class TasksPortParity(unittest.TestCase):
    def box(self):
        box = Sandbox('## Next\n- [ ] T1 (#2) First\n- [ ] T2 (#3) Second\n')
        self.addCleanup(box.close)
        subprocess.run(['git', 'init', '-q', str(box.repo)], check=True)
        subprocess.run(['git', '-C', str(box.repo), '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid',
                        'commit', '--allow-empty', '-qm', 'base'], check=True)
        binding = dict(kind='codex', session='s-1', account='', pane='w1:p1', terminal='T1',
                       workspace='w1', history='', pid=0, started='')
        (box.root / 'binding.json').write_text(json.dumps(dict(repo=str(box.repo), binding=binding)))
        return box

    def panel(self, box):
        p = Panel(box)
        self.addCleanup(p.close)
        return p

    def group(self, box):
        key = hashlib.sha256(str(box.repo).encode()).hexdigest()
        path = box.root / 'wstate' / 'long-runs' / (key + '.json')
        return json.loads(path.read_text()) if path.exists() else None

    def texts(self, box):
        return [call['args'][-1] for call in box.herdr.calls() if call['args'][:2] == ['pane', 'send-text']]

    def test_selection_preview_and_cancel_are_native_and_side_effect_free(self):
        # #49 lines 50–51: Space selection, exact text/pane; #62 criterion 5: cancel leaves group unchanged.
        box = self.box()
        if 'rust/target' in SUBJECT:
            box.env['WATCHDOG_PYTHON'] = '/bin/false'  # proves Tasks isn't silently forwarded
        p = self.panel(box)
        self.assertIn('First', p.output.decode())
        p.key(' ')
        screen = p.key('p')
        self.assertIn('Pane do l', screen)
        self.assertIn('w1:p1', screen)
        self.assertIn('/goal', screen)
        p.key('\x1b')
        self.assertIsNone(self.group(box))
        self.assertEqual(self.texts(box), [])
        p.key('\x11')
        p.key('y')
        self.assertEqual(p.process.wait(timeout=3), 0)
        self.assertEqual(p.process.stderr.read(), b'')

    def test_first_dispatch_then_addition_and_duplicate_keep_modes(self):
        # #49 line 52: initial goal, later additions; docs/dispatch.md lines 16–20: existing modes persist.
        box = self.box()
        p = self.panel(box)
        p.key(' ')
        p.key('h')
        p.key('\r', 2)
        first = self.group(box)
        self.assertIsNotNone(first)
        self.assertEqual(first['members'], ['ticket:T1#2'])
        self.assertEqual(first['modes'], {'ticket:T1#2': 'here'})
        p.key('j')
        p.key(' ')
        p.key('p')
        p.key('\r', 2)
        second = self.group(box)
        self.assertEqual(second['members'], ['ticket:T1#2', 'ticket:T2#3'])
        self.assertEqual(second['modes'], {'ticket:T1#2': 'here', 'ticket:T2#3': 'dispatch'})
        p.key('j')
        p.key(' ')
        p.key('h')
        p.key('\r', 2)
        self.assertEqual(self.group(box), second)
        self.assertEqual((box.repo / 'TODO.md').read_text(), '## Next\n- [ ] T1 (#2) First\n- [ ] T2 (#3) Second\n')
        texts = self.texts(box)
        self.assertEqual(len(texts), 3)
        group_path = box.root / 'wstate' / 'long-runs' / (hashlib.sha256(str(box.repo).encode()).hexdigest() + '.json')
        standard = Path(__file__).resolve().parents[1] / 'docs/dispatch.md'
        self.assertEqual(texts[0], '/goal Implementar nesta sessão somente as tarefas do grupo do Watchdog em ' + str(group_path) +
            ', acompanhadas no TODO.md de ' + str(box.repo) + '. Leia o padrão do dispatch ' + str(standard) +
            ' e a seção ## Dispatch do AGENTS.md do projeto. Implemente em worktree própria a partir da integração; '
            'integre com as mesmas checagens e avise "Tn concluído". Leia o modo por identidade no campo modes do grupo a cada atualização; '
            'siga os ponteiros de aceite e avise ao concluir ou bloquear o grupo.')
        key_calls = [call['args'] for call in box.herdr.calls() if call['args'][:2] == ['pane', 'send-keys']]
        self.assertEqual(key_calls, [['pane', 'send-keys', 'w1:p1', 'Enter']] * 3)
        self.assertEqual(texts[1:], ['Grupo atualizado: +T2 (#3) Second', 'Grupo atualizado: nenhuma tarefa nova.'])

    def test_verify_sends_to_linked_pane_without_native_session_identity(self):
        # Spec #66 lines 40–43: refusal only for missing pane or neither Claude nor Codex.
        box = self.box()
        box.herdr.update_pane('w1:p1', session='', session_kind='unknown')
        p = self.panel(box)
        p.key(' ')
        p.key('v')
        p.key('\r', 2)
        self.assertEqual(self.texts(box), ['Verifique se estas tarefas do TODO.md estão realmente prontas: T1 (#2) First. '
            'Para cada uma, confira o Resumo/Aceite contra as evidências (commits, testes, issue no GitHub) '
            'e responda: pronta (com evidência) ou não pronta (o que falta). Se confirmar, atualize o TODO.md e a issue.'])
        self.assertIsNone(self.group(box))

    def test_human_draft_waits_without_overwrite_then_consumes_once(self):
        # Spec #66 lines 31–34, 51–52: draft protection and visible waiting.
        box = self.box()
        box.herdr.update_pane('w1:p1', draft='human draft')
        p = self.panel(box)
        p.key(' ')
        p.key('p')
        screen = p.key('\r', 1.5)
        self.assertEqual(self.texts(box), [])
        self.assertEqual(box.herdr.pane('w1:p1')['draft'], 'human draft')
        self.assertNotIn('goal', self.group(box))
        records = list((box.root / 'state').rglob('*.pending.json'))
        self.assertEqual(len(records), 1)
        callback = json.loads(records[0].read_text())['on_confirm']
        self.assertEqual(callback['value']['goal']['kind'], 'codex')
        self.assertIn('aguard', screen.lower())
        box.herdr.update_pane('w1:p1', draft='')
        p.read(2)
        self.assertEqual(len(self.texts(box)), 1)
        self.assertEqual(self.group(box)['goal']['kind'], 'codex')

    def test_changed_todo_refuses_confirmation_without_sending_or_group(self):
        # #49 line 78: fresh snapshot; #62 criterion 6: UI delegates TODO decisions.
        box = self.box()
        p = self.panel(box)
        p.key(' ')
        p.key('p')
        (box.repo / 'TODO.md').write_text('## Next\n- [ ] Changed outside the panel\n')
        screen = p.key('\r', 1)
        self.assertIn('changed', screen.lower())
        self.assertEqual(self.texts(box), [])
        self.assertIsNone(self.group(box))

    def test_missing_agent_refuses_preview_without_mutation(self):
        # Spec #66 line 40 and story 21: only missing pane/no supported harness refuses.
        box = self.box()
        box.herdr.update_pane('w1:p1', agent='shell')
        p = self.panel(box)
        p.key(' ')
        p.key('v')
        screen = p.wait_text('Claude')
        self.assertIn('Claude', screen)
        self.assertIn('Codex', screen)
        self.assertEqual(self.texts(box), [])
        self.assertIsNone(self.group(box))

    def test_held_delivery_discard_does_not_type_or_change_todo(self):
        # Spec #66 lines 53, 58: show held delivery and discard without touching pane.
        box = self.box()
        # Build the same isolated lock pathname without consulting the real machine.
        import sys
        code = "from watchdog_app.pane_delivery import pending_path; print(pending_path('w1:p1'))"
        path = Path(subprocess.check_output([sys.executable, '-c', code], env=box.env, cwd=Path(__file__).resolve().parents[1], text=True).strip())
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(dict(version=2, delivery_id='held-example', pane='w1:p1', session=None,
                                       text='Saved delivery', phase='held', held_at=time.time()-200, created_at=time.time()-300)))
        p = self.panel(box)
        self.assertIn('parada', p.output.decode().lower())
        p.key('x')
        p.key('\r')
        self.assertFalse(path.exists())
        self.assertEqual(self.texts(box), [])
        self.assertIsNone(self.group(box))

    def test_verify_does_not_require_a_valid_group_or_git_repository(self):
        # Spec #66 line 40: only the live pane gates Verify Leader, not group or Git state.
        import shutil
        box = self.box()
        shutil.rmtree(box.repo / '.git')
        key = hashlib.sha256(str(box.repo).encode()).hexdigest()
        group_file = box.root / 'wstate' / 'long-runs' / (key + '.json')
        group_file.parent.mkdir(parents=True)
        group_file.write_text('not json')
        p = self.panel(box)
        p.key(' ')
        p.key('v')
        p.key('\r', 2)
        self.assertEqual(len(self.texts(box)), 1)
        self.assertTrue(self.texts(box)[0].startswith('Verifique se estas tarefas'))
        self.assertEqual(group_file.read_text(), 'not json')

    def test_enter_expands_human_summary_and_space_alone_marks_the_task(self):
        # #49 line 50, story 4: preserve the existing Tasks list/Space interaction.
        box = self.box()
        p = self.panel(box)
        p.key('\r')
        screen = p.wait_text('Resumo ainda não informado.')
        self.assertIn('Resumo ainda não informado.', screen)
        self.assertNotIn('1 task(s) selected', screen)
        screen = p.key(' ')
        self.assertIn('1 task(s) selected', screen)
        self.assertEqual(self.texts(box), [])
        self.assertIsNone(self.group(box))

class TasksActionsParity(unittest.TestCase):
    box = TasksPortParity.box
    panel = TasksPortParity.panel
    group = TasksPortParity.group
    texts = TasksPortParity.texts
    # #63; #49 story 32: actions are a separate view, policy belongs below UI.
    def test_skill_cancel_edit_send_preserves_selection_and_todo(self):
        box = self.box()
        skill = box.root / 'home/.agents/skills/retro/SKILL.md'
        skill.parent.mkdir(parents=True)
        skill.write_text('test skill')
        p = self.panel(box)
        before = (box.repo / 'TODO.md').read_bytes()
        p.key(' ')
        screen = p.key('4')
        self.assertIn('$retro', screen)
        self.assertIn('Tarefas marcadas em', screen)
        self.assertIn('T1 (#2) First', screen)
        p.key('\x1b')
        self.assertEqual(self.texts(box), [])
        p.key('4')
        p.key('\x15')  # Ctrl-U edits the command rather than mutating TODO.
        p.key('$retro custom')
        p.key('\r', 2)
        p.wait_effect(lambda: bool(self.texts(box)))
        self.assertEqual(self.texts(box), ['$retro custom'])
        self.assertEqual((box.repo / 'TODO.md').read_bytes(), before)
        self.assertIsNone(self.group(box))

    def test_swap_leader_lists_only_workspace_agents_and_persists_choice(self):
        # Spec #66 story 20 (line 69): panes with agents, link is the chosen pane.
        box = self.box()
        box.herdr.add_pane('w1:p2', terminal_id='T2', agent='claude')
        box.herdr.add_pane('w2:p3', terminal_id='T3', agent='codex', workspace_id='w2')
        box.herdr.add_pane('w1:p4', terminal_id='T4', agent='shell')
        p = self.panel(box)
        screen = p.key('L')
        self.assertIn('Trocar l', screen)
        self.assertIn('w1:p2', screen)
        self.assertNotIn('w2:p3', screen)
        self.assertNotIn('w1:p4', screen)
        p.key('j')
        p.key('\r')
        # #66 story 20: assert the persisted choice after the operation finishes,
        # rather than assuming Herdr/identity calls finish within Panel.key's .7s.
        deadline = time.monotonic() + 8
        while True:
            saved = json.loads((box.root / 'binding.json').read_text())
            if saved['binding']['pane'] == 'w1:p2' or time.monotonic() >= deadline:
                break
            p.read(.1)
        self.assertEqual(saved['binding']['pane'], 'w1:p2')
        self.assertEqual(self.texts(box), [])

class TasksCuratorParity(unittest.TestCase):
    panel = TasksPortParity.panel
    texts = TasksPortParity.texts
    # #49 story 12, lines 58, 82: evidence only, explicit human confirmation.
    def box(self):
        box = TasksPortParity.box(self)
        box.herdr.remove_pane('w1:p1')
        agent = box.agent('codex', 'w1:p1', 's-1', terminal='T1', transcript_lines=[json.dumps({
            'type': 'event_msg', 'payload': {'type': 'task_complete', 'turn_id': 'turn-1',
                                         'last_agent_message': 'T1 (#2) First is complete.'}})])
        data = json.loads((box.root / 'binding.json').read_text())
        data['binding'] = dict(kind=agent.kind, session=agent.session, account=str(agent.account),
            pane=agent.pane, terminal='T1', workspace='w1', history=str(agent.history),
            pid=agent.pid, started=(Path('/proc') / str(agent.pid) / 'stat').read_text().rsplit(') ', 1)[1].split()[19])
        (box.root / 'binding.json').write_text(json.dumps(data))
        # The fake runtime normally has no Analyzer. Add a deterministic process double
        # in this sandbox only; neither implementation can reach a real model/account.
        import shutil
        from test_parity import FAKE_LEFT_UNDONE
        runtime = box.root / 'runtime'
        shutil.copytree(FAKE_LEFT_UNDONE, runtime)
        with (runtime / 'left_undone/runtime.py').open('a') as f:
            f.write('''\nclass Analyzer:
    def __init__(self, binding, **kwargs): self.binding = binding
    def command(self, cwd, schema, answer):
        return ['codex', 'exec', '--output-last-message', str(answer), '-'], dict(os.environ)
''')
        box.env['WATCHDOG_LEFT_UNDONE_ROOT'] = str(runtime)
        bin_dir = box.root / 'model-bin'
        bin_dir.mkdir(exist_ok=True)
        model = bin_dir / 'codex'
        model.write_text('''#!/usr/bin/env python3
import sys,json,os
from pathlib import Path
payload=json.load(sys.stdin)
Path(os.environ['MODEL_INPUT']).write_text(json.dumps(payload))
if os.environ.get('MODEL_WAIT'):
    import time
    Path(os.environ['MODEL_INPUT'] + '.pid').write_text(str(os.getpid()))
    time.sleep(60)
Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(Path(os.environ['MODEL_OUTPUT']).read_text())
''')
        model.chmod(0o755)
        box.env['PATH'] = str(bin_dir) + os.pathsep + box.env['PATH']
        box.env['MODEL_INPUT'] = str(box.root / 'model-input.json')
        box.env['MODEL_OUTPUT'] = str(box.root / 'model-output.json')
        ident = hashlib.sha256(b'1\0- [ ] T1 (#2) First\n').hexdigest()
        (box.root / 'model-output.json').write_text(json.dumps(dict(done=[dict(id=ident, evidence='T1 (#2) First is complete.')], blocked=[], add=[])))
        return box

    def test_review_shows_quote_applies_only_after_confirmation(self):
        box = self.box()
        before = (box.repo / 'TODO.md').read_bytes()
        p = self.panel(box)
        p.key('r')
        screen = p.wait_text('Quote:')
        self.assertIn('T1 (#2) First is complete.', screen)
        self.assertEqual((box.repo / 'TODO.md').read_bytes(), before)
        p.key('a')
        self.assertEqual((box.repo / 'TODO.md').read_bytes(), before)
        p.key('y')
        p.wait_effect(lambda: '[x]' in (box.repo / 'TODO.md').read_text())
        self.assertIn('[x]', (box.repo / 'TODO.md').read_text())
        self.assertEqual(self.texts(box), [])

    def test_review_stale_snapshot_refuses_and_tests_only_never_completes(self):
        box = self.box()
        p = self.panel(box)
        p.key('r')
        self.assertIn('Quote:', p.wait_text('Quote:'))
        p.key('a')
        changed = '## Next\n- [ ] Human change\n'
        (box.repo / 'TODO.md').write_text(changed)
        p.key('y')
        self.assertEqual((box.repo / 'TODO.md').read_text(), changed)

    def test_tests_passed_alone_is_withheld_and_review_is_automatic(self):
        # #63 criterion 2 and #49 story 12: test success alone never marks work done.
        box = self.box()
        history = Path(json.loads((box.root / 'binding.json').read_text())['binding']['history'])
        text = 'Tests passed.'
        with history.open('a') as f:
            f.write(json.dumps({'type': 'event_msg', 'payload': {'type': 'task_complete',
                'turn_id': 'turn-2', 'last_agent_message': text}}) + '\n')
        output = json.loads((box.root / 'model-output.json').read_text())
        output['done'][0]['evidence'] = text
        (box.root / 'model-output.json').write_text(json.dumps(output))
        before = (box.repo / 'TODO.md').read_bytes()
        p = self.panel(box)
        self.assertIn('suggestions', p.wait_text('suggestions'))
        p.key('r')
        screen = p.wait_text('Withheld:')
        self.assertIn('No task changes are supported', screen)
        self.assertIn('Withheld:', screen)
        self.assertEqual((box.repo / 'TODO.md').read_bytes(), before)


    def test_quit_reaps_the_isolated_curator_process(self):
        # docs/dispatch.md line 52: isolated resources; never leave a reviewer behind.
        box = self.box()
        box.env['MODEL_WAIT'] = '1'
        p = self.panel(box)
        pidfile = Path(box.env['MODEL_INPUT'] + '.pid')
        deadline = time.monotonic() + 5
        while not pidfile.exists() and time.monotonic() < deadline:
            p.read(.1)
        self.assertTrue(pidfile.exists())
        pid = int(pidfile.read_text())
        p.key('\x11')
        p.key('y', .1)
        self.assertEqual(p.process.wait(timeout=5), 0)
        with self.assertRaises(ProcessLookupError):
            os.kill(pid, 0)


    def test_model_evidence_with_newline_is_withheld(self):
        # #49 lines 58, 95; #63 criterion 1: evidence must remain an exact printable quote.
        box = self.box()
        path = box.root / 'model-output.json'
        output = json.loads(path.read_text())
        output['done'][0]['evidence'] += '\n'
        path.write_text(json.dumps(output))
        p = self.panel(box)
        p.key('r')
        screen = p.wait_text('Withheld:')
        self.assertIn('Withheld:', screen)
        self.assertIn('No task changes are supported', screen)
        self.assertNotIn('[x]', (box.repo / 'TODO.md').read_text())


class TasksActionsReference(TasksActionsParity):
    def panel(self, box):
        from test_parity import REFERENCE
        p = Panel(box, REFERENCE)
        self.addCleanup(p.close)
        return p


class TasksCuratorReference(TasksCuratorParity):
    panel = TasksActionsReference.panel


class SessionNotesTasksTests(unittest.TestCase):
    def box(self):
        box = TasksPortParity.box(self)
        box.repo = box.repo.rename(box.root / "project with 'quotes' $notes")
        file = box.root / 'binding.json'
        data = json.loads(file.read_text())
        data['repo'] = str(box.repo)
        file.write_text(json.dumps(data))
        return box
    panel = TasksPortParity.panel
    # #91 lines 13–17, 21–23: the Tasks action opens/creates notes in this
    # workspace and focuses the existing editor on the second press.
    def test_versions_key_opens_separate_rollout_controls(self):
        # #90 L15,23: reachable from Tasks; original Tasks pane stays intact.
        import shlex
        box = self.box()
        box.herdr.start_socket()
        panel = self.panel(box)
        self.assertIn('Versões V', panel.key('?'))
        panel.key('V')
        self.assertIn('Versões aberto', panel.wait_text('Versões aberto'))
        runs = [c['args'] for c in box.herdr.calls() if c.get('args', [])[:2] == ['pane', 'run']]
        self.assertEqual(len(runs), 1)
        self.assertEqual(shlex.split(runs[0][3])[-2:], ['versions', 'manage'])
        self.assertNotEqual(runs[0][2], 'w1:tasks')
        self.assertFalse(any(c.get('args', [])[:2] == ['pane', 'close'] for c in box.herdr.calls()))

    def test_notes_key_creates_template_and_reuses_editor(self):
        import shlex
        box = self.box()
        box.herdr.start_socket()
        notes = box.repo / 'docs/notes/session-notes.md'
        panel = self.panel(box)
        self.assertIn('Session Notes N', panel.key('?'))
        panel.key('N')
        self.assertIn('Session Notes aberto', panel.wait_text('Session Notes aberto'))
        from watchdog_app.project_setup import model
        self.assertEqual(notes.read_text(), model('session-notes.md'))
        runs = [c['args'] for c in box.herdr.calls() if c.get('args', [])[:2] == ['pane', 'run']]
        self.assertEqual(len(runs), 1)
        self.assertEqual(shlex.split(runs[0][3]), ['nvim', str(notes)])
        target = runs[0][2]
        self.assertEqual(box.herdr.pane(target)['workspace_id'], 'w1')
        notes.write_text('Keep my notes\n')
        panel.key('N')
        self.assertEqual(notes.read_text(), 'Keep my notes\n')
        self.assertEqual(sum(c.get('args', [])[:2] == ['pane', 'split'] for c in box.herdr.calls()), 1)
        self.assertEqual(sum(c.get('args', [])[:2] == ['pane', 'run'] for c in box.herdr.calls()), 1)
        focuses = [c for c in box.herdr.calls() if c.get('method') == 'pane.focus']
        self.assertEqual([c['params']['pane_id'] for c in focuses], [target, target])

    def test_notes_already_open_in_workspace_is_focused_without_launch(self):
        box = self.box()
        box.herdr.start_socket()
        notes = box.repo / 'docs/notes/session-notes.md'
        notes.parent.mkdir(parents=True)
        notes.write_text('Existing notes\n')
        box.herdr.add_pane('w1:notes', agent=None, cwd=str(box.repo))
        box.herdr.update_pane('w1:notes', foreground=[dict(pid=2, name='nvim', argv=['nvim', 'docs/notes/session-notes.md'])])
        panel = self.panel(box)
        panel.key('N')
        self.assertIn('Session Notes aberto', panel.wait_text('Session Notes aberto'))
        self.assertFalse(any(c.get('args', [])[:2] in (['pane', 'run'], ['pane', 'split']) for c in box.herdr.calls()))
        self.assertIn('w1:notes', [c['params']['pane_id'] for c in box.herdr.calls() if c.get('method') == 'pane.focus'])
        self.assertEqual(notes.read_text(), 'Existing notes\n')

    def test_notes_in_another_workspace_are_not_reused(self):
        box = self.box()
        box.herdr.start_socket()
        notes = box.repo / 'docs/notes/session-notes.md'
        box.herdr.add_pane('w2:notes', workspace_id='w2', agent=None)
        box.herdr.update_pane('w2:notes', foreground=[dict(pid=2, name='nvim', argv=['nvim', str(notes)])])
        panel = self.panel(box)
        panel.key('N')
        self.assertIn('Session Notes aberto', panel.wait_text('Session Notes aberto'))
        runs = [c['args'] for c in box.herdr.calls() if c.get('args', [])[:2] == ['pane', 'run']]
        self.assertEqual(len(runs), 1)
        self.assertEqual(box.herdr.pane(runs[0][2])['workspace_id'], 'w1')
