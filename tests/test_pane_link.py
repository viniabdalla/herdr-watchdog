"""Ticket #70 (spec #66, "Vínculo pelo pane"): the link is the leader's pane.

Black box, as the spec asks: Tasks runs in a real terminal against the Herdr double, and the
launcher is the `watchdog` executable (the Python reference and WATCHDOG_BIN, side by side).
Each test names the line of spec #66 or of the ticket that it pins.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import unittest

from test_artifacts_yazi import Terminal, SCRIPT
import test_parity
from test_parity import Sandbox, REFERENCE, SUBJECT

ROOT = Path(__file__).resolve().parents[1]


def older_link(box, listed):
    """A state file as an older version wrote it: keyed by the conversation, with the full proof."""
    key = hashlib.sha256((listed['kind'] + '\0' + listed['account'] + '\0' + listed['session']).encode()).hexdigest()
    file = box.root / 'wstate' / (key + '.json')
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(json.dumps({'version': 1, 'repo': str(box.repo.resolve()), 'binding': listed, 'panes': {},
                                'yazi_client_id': '1', 'layout': 2, 'binding_file': str(file)}))
    return file


class TasksLinkTests(unittest.TestCase):
    """Spec #66 stories 17-22, 15-16; ticket #70 criteria 1-5, 8-9."""

    def setUp(self):
        self.box = box = Sandbox(todo='## Next\n- [ ] A\n- [ ] B\n- [ ] C\n')
        self.addCleanup(box.close)
        box.herdr.state['panes'] = []
        box.herdr._write()
        git = lambda *a: subprocess.run(['git', '-C', str(box.repo), *a], check=True, capture_output=True)
        git('init', '-q', '-b', 'integration')
        git('config', 'user.name', 'Fixture')
        git('config', 'user.email', 'fixture@example.invalid')
        (box.repo / 'AGENTS.md').write_text('## Dispatch\nBranch de integração: `integration`\n')
        git('add', '.')
        git('commit', '-qm', 'base')
        self.leader = box.agent('codex', 'w1:p9', 'sess-1')
        self.other = box.agent('claude', 'w1:p8', 'sess-9')
        listed = json.loads(box.run(REFERENCE, ['list', '--repo', '{repo}']).stdout)['sessions']
        self.file = older_link(box, next(s for s in listed if s['pane'] == 'w1:p9'))

    def open(self):
        self.box.env.pop('WATCHDOG_FULL_CONTROLS', None)
        terminal = Terminal(['python3', '-B', str(SCRIPT), 'tasks', '--repo', str(self.box.repo),
                             '--binding-file', str(self.file)], dict(self.box.env, TERM='xterm-256color'))
        self.addCleanup(terminal.close)
        self.wait(terminal, 'Space: selecionar')
        return terminal

    def wait(self, terminal, text):
        self.assertTrue(terminal.wait_for(text), terminal.output.decode(errors='replace')[-1500:])

    def sent(self):
        return [c['args'] for c in self.box.herdr.calls() if c['args'][:2] in (['pane', 'send-text'], ['pane', 'send-keys'])]

    def preview(self, terminal, keys=b' p'):  # the cursor goes back to the first task after each send
        terminal.output = b''
        os.write(terminal.master, keys)
        self.wait(terminal, 'Confirmar despacho')

    def confirm(self, terminal):
        terminal.output = b''
        os.write(terminal.master, b'y')
        self.wait(terminal, 'Despacho enviado')

    def test_cleared_session_reopened_conversation_and_harness_swap_keep_the_link(self):
        # Ticket #70 criterion 1; spec #66 stories 17, 18, 19.
        terminal = self.open()
        self.box.herdr.update_pane('w1:p9', session='sess-2')  # /clear: a new session in the same pane
        self.preview(terminal)
        self.wait(terminal, 'Pane do líder: w1:p9')
        self.wait(terminal, 'Harness: codex')
        self.confirm(terminal)
        self.assertEqual(self.sent()[0][:3], ['pane', 'send-text', 'w1:p9'])
        self.assertEqual(self.sent()[1], ['pane', 'send-keys', 'w1:p9', 'Enter'])
        self.box.herdr.update_pane('w1:p9', session='sess-1')  # the old conversation reopened there
        self.preview(terminal, b'j p')
        self.confirm(terminal)
        self.box.herdr.update_pane('w1:p9', agent='claude', session='sess-3')  # Claude instead of Codex
        self.preview(terminal, b'jj p')
        self.wait(terminal, 'Harness: claude')
        self.confirm(terminal)
        self.assertEqual([c[2] for c in self.sent() if c[1] == 'send-text'], ['w1:p9'] * 3)
        self.assertNotIn(b'Religar', terminal.output)

    def test_the_preview_shows_pane_harness_folder_and_the_exact_text_and_cancel_sends_nothing(self):
        # Ticket #70 criterion 3; spec #66 stories 15, 16, 21.
        self.box.herdr.update_pane('w1:p9', cwd=str(self.box.repo))
        terminal = self.open()
        self.preview(terminal)
        for text in ('Pane do líder: w1:p9', 'Harness: codex', 'Pasta: ' + str(self.box.repo)[:30], 'docs/dispatch.md'):
            self.wait(terminal, text)
        before = self.box.herdr.calls()
        os.write(terminal.master, b'\x1b')
        self.wait(terminal, 'Cancelled')
        # #94: a key rechecks identity; cancelling still performs no mutation.
        self.assertTrue(all(c['args'][:2] in (['agent', 'get'], ['agent', 'list'])
                            for c in self.box.herdr.calls()[len(before):]))
        self.assertEqual(self.sent(), [])
        self.assertFalse(list((self.box.root / 'wstate').rglob('long-run*')) or list((self.box.root / 'state').rglob('*group*')))

    def test_a_send_is_refused_only_when_the_pane_is_gone_or_hosts_no_agent(self):
        # Ticket #70 criteria 2 and 9; spec #66 story 22 and "Recusas de envio".
        terminal = self.open()
        self.box.herdr.update_pane('w1:p9', agent='', session='')
        terminal.output = b''
        os.write(terminal.master, b' p')
        self.wait(terminal, 'O pane w1:p9 não tem Claude nem Codex rodando.')
        self.wait(terminal, 'Trocar líder')
        self.box.herdr.update_pane('w1:p9', agent='codex', session='sess-4')
        self.preview(terminal, b'j p')  # recovered by itself: nothing to relink
        os.write(terminal.master, b'\x1b')
        self.box.herdr._edit(lambda s: s['panes'].__delitem__(slice(0, len(s['panes']))))
        terminal.output = b''
        os.write(terminal.master, b'p')
        self.wait(terminal, 'O pane w1:p9 não existe mais.')
        self.wait(terminal, 'Trocar líder')
        self.assertEqual(self.sent(), [])

    def test_no_session_account_process_or_folder_check_gates_a_send(self):
        # Ticket #70 criterion 2: the process left, the account changed, the pane is in another folder.
        self.leader.close()
        self.box.herdr.update_pane('w1:p9', cwd='/tmp', session='another', pids=[])
        terminal = self.open()
        self.preview(terminal)
        self.confirm(terminal)
        self.assertEqual(self.sent()[0][:3], ['pane', 'send-text', 'w1:p9'])

    def test_the_meta_goes_once_per_conversation_and_again_after_the_session_changes(self):
        # Ticket #70 criterion 4; spec #49 story 6.
        terminal = self.open()
        text = lambda: [c[3] for c in self.sent() if c[1] == 'send-text']
        self.preview(terminal)
        self.confirm(terminal)
        self.preview(terminal, b'j p')
        self.confirm(terminal)
        self.preview(terminal, b'jj p')
        self.confirm(terminal)
        first, second, third = text()
        self.assertTrue(first.startswith('/goal '))
        self.assertEqual(second, 'Grupo atualizado: +B')
        self.assertEqual(third, 'Grupo atualizado: +C')
        self.box.herdr.update_pane('w1:p9', session='sess-2')
        self.preview(terminal, b' p')
        self.confirm(terminal)
        self.assertTrue(text()[3].startswith('/goal '), text()[3])

    def test_trocar_lider_lists_the_panes_with_an_agent_and_stores_the_choice(self):
        # Ticket #70 criteria 5 and 9; spec #66 story 20. Panels opened together share the stored link.
        self.box.herdr.add_pane('w1:p7', terminal_id='T7', agent='', session='')  # a pane with no agent
        self.box.herdr.add_pane('w2:p1', terminal_id='T21', workspace_id='w2', agent='codex', session='x')  # another workspace
        terminal = self.open()
        os.write(terminal.master, b'?')
        self.wait(terminal, 'Trocar líder L')
        self.assertNotIn(b'Religar L', terminal.output)
        terminal.output = b''
        os.write(terminal.master, b'L')
        self.wait(terminal, 'Trocar líder · escolher o pane')
        self.wait(terminal, 'w1:p8 · claude')
        self.wait(terminal, 'w1:p9 · codex')
        screen = terminal.output.decode(errors='replace')
        self.assertNotIn('w1:p7', screen)
        self.assertNotIn('w2:p1', screen)
        os.write(terminal.master, b'jj\r' if screen.index('w1:p9') < screen.index('w1:p8') else b'j\r')
        self.wait(terminal, 'Líder ligado · w1:p8')
        stored = json.loads(self.file.read_text())
        self.assertEqual(stored['binding']['pane'], 'w1:p8')
        self.assertEqual(stored['repo'], str(self.box.repo.resolve()))
        self.preview(terminal)
        self.confirm(terminal)
        self.assertEqual(self.sent()[0][2], 'w1:p8')


class PluginEntryTests(unittest.TestCase):
    """Ticket #70 criterion 7: the plugin panel entry stores the pane as the link before opening the screen."""

    def test_the_entry_stores_the_leader_pane_and_keeps_the_same_file_after_a_clear(self):
        box = Sandbox(todo='## Next\n- [ ] A\n')
        self.addCleanup(box.close)
        box.herdr.state['panes'] = []
        box.herdr._write()
        box.agent('codex', 'w1:p9', 'sess-1')
        box.herdr.add_pane('w1:p6', terminal_id='T6', agent='', session='')  # the new plugin pane itself
        code = ('import sys; sys.path.insert(0, %r)\nfrom watchdog_app import plugin_panel\n'
                'plugin_panel.launch = lambda role, repo, file: print(file)\nplugin_panel.main(["tasks", "--repo", %r])'
                % (str(ROOT), str(box.repo)))
        files = []
        for session in ('sess-1', 'sess-2'):
            box.herdr.update_pane('w1:p9', session=session)
            box.env.update(WATCHDOG_PANE='w1:p9', HERDR_PANE_ID='w1:p6')
            run = subprocess.run([sys.executable, '-B', '-c', code], env=box.env, capture_output=True, text=True)
            self.assertEqual(run.returncode, 0, run.stderr)
            files.append(Path(run.stdout.strip()))
            box.env.pop('WATCHDOG_PANE')
            if session == 'sess-1':
                box.herdr.update_pane('w1:p6', agent='')
        self.assertEqual(files[0], files[1])
        stored = json.loads(files[0].read_text())
        self.assertEqual(stored['binding']['pane'], 'w1:p9')
        self.assertEqual(stored['binding_file'], str(files[0]))
        self.assertEqual(stored['panes']['tasks']['pane_id'], 'w1:p6')
        self.assertRegex(files[0].name, r'^pane-[0-9a-f]{64}\.json$')


class LauncherLinkTests(unittest.TestCase):
    """The launcher, in the Python reference and in WATCHDOG_BIN (ticket #70 criteria 6, 8, 10, 11)."""
    _parity = test_parity.LauncherParityTests
    PY, MUTATIONS = _parity.PY, _parity.MUTATIONS
    box, reset, normal, both, pty, mutations = (_parity.box, _parity.reset, _parity.normal, _parity.both,
                                                _parity.pty, _parity.mutations)

    def links(self, seen):
        return {name: json.loads(text) for name, text in seen['files'].items()
                if name.startswith('wstate/') and name.endswith('.json') and '"binding"' in text}

    def test_inside_a_pane_with_an_agent_the_launcher_links_to_it_without_asking(self):
        # Ticket #70 criterion 6; spec #66 story 27. Two conversations, no picker, no --pane.
        seen = self.both(self.box(agents=2), ['layout', '2', '--repo', '{repo}'], env={'HERDR_PANE_ID': 'wT36:c2'})
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertIn('claude wT36:c2', seen['stdout'])
        self.assertNotIn('plugin pane', ' '.join(' '.join(c['args'][:2]) for c in seen['herdr']))
        links = self.links(seen)
        self.assertEqual([v['binding']['pane'] for v in links.values()], ['wT36:c2'])
        self.assertTrue(all(re.fullmatch(r'wstate/pane-[0-9a-f]{64}\.json', name) for name in links), list(links))

    def test_pane_option_still_selects_the_leader_and_session_is_accepted_not_required(self):
        # Ticket #70 criterion 6; spec #66 story 28.
        box = self.box(agents=2)
        seen = self.both(box, ['layout', '2', '--repo', '{repo}', '--pane', 'wT36:c1'], env={'HERDR_PANE_ID': 'wT36:c2'})
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertEqual([v['binding']['pane'] for v in self.links(seen).values()], ['wT36:c1'])
        seen = self.both(box, ['layout', '2', '--repo', '{repo}', '--pane', 'wT36:c2', '--session', 'c2111111-aaaa'])
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertEqual([v['binding']['pane'] for v in self.links(seen).values()], ['wT36:c2'])

    def test_after_the_session_changes_the_same_link_and_panels_are_reused(self):
        # Ticket #70 criteria 1 and 6: no second state file, no second set of panels.
        box = self.box()
        args = ['layout', '2', '--repo', '{repo}']
        def again(box, binary):
            box.herdr.update_pane('wT36:c1', session='after-clear')
            box.herdr.clear_calls()
            return box.run(binary, args)
        seen = self.both(box, args, then=again, env={'HERDR_PANE_ID': 'wT36:c1'})
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertEqual(len(self.links(seen)), 1)
        created = [c for c in seen['herdr'] if c['args'][:2] in (['tab', 'create'], ['pane', 'split'])]
        self.assertEqual(created, [])
        self.assertEqual(list(self.links(seen).values())[0]['binding']['session'], 'after-clear')

    def test_a_link_written_by_an_older_version_is_reused_by_its_pane(self):
        # Ticket #70 criterion 8.
        box = self.box()
        listed = json.loads(box.run(REFERENCE, ['list', '--repo', '{repo}']).stdout)['sessions'][0]
        def seeded(box, binary):
            older = older_link(box, listed)
            box.herdr.update_pane('wT36:c1', session='after-clear')
            box.herdr.clear_calls()
            self.assertEqual(box.run(binary, ['layout', '2', '--repo', '{repo}'], ).returncode, 0)
            return box.run(binary, ['layout', '2', '--repo', '{repo}'])
        seen = self.both(box, ['status', '--repo', '{repo}'], then=seeded, env={'HERDR_PANE_ID': 'wT36:c1'})
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertEqual(len(self.links(seen)), 1, list(self.links(seen)))
        self.assertFalse([name for name in self.links(seen) if 'pane-' in name])


if __name__ == '__main__':
    unittest.main()
