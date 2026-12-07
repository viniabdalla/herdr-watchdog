"""Ticket #71 (spec #66, "Identidade responde 'quem está neste pane agora?'"): Artifacts, the curator and
Progress follow whoever is in the leader's pane at every read, with no relink step.

Black box, as the spec asks: `watchdog artifacts` runs as the executable (the Python reference and
WATCHDOG_BIN, side by side) against the Herdr double; the panels run in a real terminal.
Each test names the line of spec #66 or of the ticket that it pins.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import unittest

from test_artifacts_yazi import Terminal, SCRIPT
from test_pane_link import older_link
from test_parity import Sandbox, REFERENCE, SUBJECT

PANE = 'wT46:x1'


def patch_rows(call_id, text):
    return [json.dumps({'type': 'response_item', 'payload': {'type': 'custom_tool_call', 'name': 'apply_patch',
                                                             'call_id': call_id, 'input': text}}),
            json.dumps({'type': 'response_item', 'payload': {'type': 'custom_tool_call_output', 'call_id': call_id,
                                                             'output': 'Success. Updated the following files:\n'}})]


def new_session(box, agent, session, lines=()):
    """A conversation that starts in the pane of `agent`: its transcript lands in the same account."""
    first = {'type': 'session_meta', 'payload': {'id': session, 'cwd': str(box.repo)}}
    history = agent.account / 'sessions/2026/11/30' / ('rollout-2026-11-30T10-00-00-' + session + '.jsonl')
    history.parent.mkdir(parents=True, exist_ok=True)
    history.write_text('\n'.join([json.dumps(first)] + list(lines)) + '\n')
    box.herdr.update_pane(agent.pane, session=session)
    return history


def reply(text):
    return json.dumps({'type': 'event_msg', 'payload': {'type': 'task_complete', 'turn_id': 't-' + text[:6],
                                                         'last_agent_message': text}})


def usage(total, window=258000):
    return json.dumps({'type': 'event_msg', 'payload': {'type': 'token_count', 'info': {
        'last_token_usage': {'total_tokens': total}, 'model_context_window': window,
        'total_token_usage': {'total_tokens': total}}}})


class ArtifactsFollowTests(unittest.TestCase):
    """Spec #66 stories 23-26; ticket #71 criteria 1, 3, 4, 5, 6, 7."""

    def setUp(self):
        self.box = box = Sandbox()
        self.addCleanup(box.close)
        box.herdr.state['panes'] = []
        box.herdr._write()
        self.leader = box.agent('codex', PANE, 'old-1111', transcript_lines=patch_rows('c1', '*** Add File: old.txt'))
        (box.repo / 'old.txt').write_text('old')
        (box.repo / 'new.txt').write_text('new')

    def both(self, args):
        seen = []
        for binary in (REFERENCE, SUBJECT):
            self.box.herdr.clear_calls()
            seen.append(self.box.observe(self.box.run(binary, args)))
        reference, subject = seen
        # #94: cached Python identity reads need not repeat Rust's process scans.
        # Compare each distinct read; outcomes, state and mutation calls remain exact.
        for observed in (subject, reference):
            reads = []
            for call in observed['herdr']:
                if call['args'][:2] in (['agent', 'get'], ['agent', 'list']) and call in reads:
                    continue
                reads.append(call)
            observed['herdr'] = reads
        self.assertEqual(subject, reference)
        return subject

    def paths(self, seen):
        return [a['path'] for a in json.loads(seen['stdout'])['artifacts']]

    def test_the_pane_lists_the_files_of_the_conversation_there_now(self):
        # Ticket #71 criteria 1 and 4; spec #66 story 25: after the session in the pane changes, with no relink.
        args = ['artifacts', '--repo', '{repo}', '--pane', PANE]
        self.assertEqual(self.paths(self.both(args)), ['old.txt'])
        new_session(self.box, self.leader, 'new-2222', patch_rows('c2', '*** Add File: new.txt'))
        seen = self.both(args)
        data = json.loads(seen['stdout'])
        self.assertEqual((seen['code'], seen['stderr']), (0, ''))
        self.assertEqual(self.paths(seen), ['new.txt'])
        self.assertEqual(data['session'], 'new-2222')

    def test_an_older_binding_file_follows_the_pane_without_a_relink_step(self):
        # Ticket #71 criteria 1 and 5; spec #66 story 25: the stored session is no condition for the read.
        status = self.box.run(REFERENCE, ['status', '--repo', '{repo}', '--pane', PANE])
        file = self.box.root / 'wstate' / 'panel.json'
        file.parent.mkdir(exist_ok=True)
        file.write_text(json.dumps({'version': 1, 'repo': str(self.box.repo.resolve()),
                                    'binding': json.loads(status.stdout)['binding']}))
        new_session(self.box, self.leader, 'new-2222', patch_rows('c2', '*** Add File: new.txt'))
        seen = self.both(['artifacts', '--repo', '{repo}', '--binding-file', str(file)])
        self.assertEqual((seen['code'], self.paths(seen)), (0, ['new.txt']))
        self.assertEqual(json.loads(file.read_text())['binding']['session'], 'old-1111')  # nothing stored

    def test_a_new_session_without_a_reply_lists_nothing_and_does_not_fail(self):
        # Ticket #71 criterion 2 (awaiting the first reply is no failure); bug #33.
        self.box.herdr.update_pane(PANE, session='fresh-3333')
        seen = self.both(['artifacts', '--repo', '{repo}', '--pane', PANE])
        self.assertEqual((seen['code'], seen['stderr'], self.paths(seen)), (0, '', []))

    def test_without_an_agent_in_the_pane_one_sentence_and_exit_one(self):
        # Ticket #71 criterion 3; spec #66 "Recusas de envio" (same two sentences).
        self.box.herdr.update_pane(PANE, agent='', session='')
        seen = self.both(['artifacts', '--repo', '{repo}', '--pane', PANE])
        self.assertEqual((seen['code'], seen['stdout']), (1, ''))
        self.assertEqual(seen['stderr'], 'Watchdog: O pane ' + PANE + ' não tem Claude nem Codex rodando.\n')
        self.box.herdr._edit(lambda s: s['panes'].__delitem__(slice(0, len(s['panes']))))
        seen = self.both(['artifacts', '--repo', '{repo}', '--pane', PANE])
        self.assertEqual((seen['code'], seen['stderr']), (1, 'Watchdog: O pane ' + PANE + ' não existe mais.\n'))

    def test_the_left_undone_state_is_only_read_and_the_transcript_is_never_executed(self):
        # Ticket #71 criterion 6: byte-identical state; a transcript is data (the marker file is never created).
        marker = self.box.root / 'executed'
        new_session(self.box, self.leader, 'new-2222',
                    patch_rows('c2', '*** Add File: new.txt') +
                    [json.dumps({'type': 'event_msg', 'payload': {'type': 'task_complete',
                                                                  'last_agent_message': '$(touch ' + str(marker) + ')'}})])
        before = {k: v for k, v in self.box.files().items() if k.startswith('lu-state/')}
        seen = self.both(['artifacts', '--repo', '{repo}', '--pane', PANE])
        self.assertEqual({k: v for k, v in seen['files'].items() if k.startswith('lu-state/')}, before)
        self.assertFalse(marker.exists())
        self.assertEqual(set(' '.join(c['args'][:2]) for c in seen['herdr'] if c['via'] == 'cli') - {'agent get', 'agent list', 'pane process-info', 'pane get'}, set())

    def test_the_binary_serves_the_pane_without_python(self):
        # Ticket #71 criterion 4: "the same output from Python and Rust" (T35: served from Rust, not forwarded).
        if SUBJECT == REFERENCE:
            self.skipTest('needs the Rust binary')
        args = ['artifacts', '--repo', '{repo}', '--pane', PANE]
        expected = self.box.run(REFERENCE, args)
        self.box.env['WATCHDOG_PYTHON'] = '/bin/false'
        got = self.box.run(SUBJECT, args)
        self.assertEqual((got.returncode, got.stdout, got.stderr), (0, expected.stdout, ''))
        self.assertIn('old.txt', got.stdout)


CURATOR_SCRIPT = '''import json, sys, time
from pathlib import Path
sys.path.insert(0, sys.argv[3])
from watchdog_app import curate
repo = Path(sys.argv[1])
mode = sys.argv[4]
def ask(payload, cancel):
    asked = repo.parent / 'asked.jsonl'
    with asked.open('a') as stream:
        stream.write(json.dumps({'reply': payload['reply'], 'tasks': [t['text'] for t in payload['tasks']]}) + '\\n')
    if mode == 'fail':
        raise RuntimeError('model exploded')
    if mode == 'edit-once' and len(asked.read_text().splitlines()) == 1:
        todo = repo / 'TODO.md'
        todo.write_text(todo.read_text() + '- [ ] Added during review\\n')
        time.sleep(.3)
    return {'done': [], 'blocked': [], 'add': []}
curate.ask_codex = ask
from watchdog_app.tasks_ui import run
run(repo, Path(sys.argv[2]))
'''


class PanelsFollowTests(unittest.TestCase):
    """The curator line and Progress follow the pane (spec #66 stories 23, 24, 26; ticket #71 criteria 1-3, 5)."""

    def setUp(self):
        self.box = box = Sandbox(todo='## Next\n- [ ] A\n- [ ] B\n')
        self.addCleanup(box.close)
        box.herdr.state['panes'] = []
        box.herdr._write()
        self.leader = box.agent('codex', PANE, 'old-1111', transcript_lines=[usage(5000), reply('Primeira conversa')])
        listed = json.loads(box.run(REFERENCE, ['list', '--repo', '{repo}']).stdout)['sessions']
        self.file = older_link(box, next(s for s in listed if s['pane'] == PANE))
        self.asked = box.root / 'asked.jsonl'
        box.env.pop('WATCHDOG_FULL_CONTROLS', None)

    def asks(self):
        return [json.loads(line) for line in self.asked.read_text().splitlines()] if self.asked.exists() else []

    def wait(self, terminal, text, timeout=25):
        self.assertTrue(terminal.wait_for(text, timeout), terminal.output.decode(errors='replace')[-1800:])

    def wait_asks(self, count, timeout=25):
        import time
        end = time.monotonic() + timeout
        while len(self.asks()) < count and time.monotonic() < end:
            time.sleep(.1)
        self.assertGreaterEqual(len(self.asks()), count)

    def tasks(self, mode='ok'):
        terminal = Terminal(['python3', '-B', '-c', CURATOR_SCRIPT, str(self.box.repo), str(self.file),
                             str(Path(__file__).parent.parent), mode], dict(self.box.env, TERM='xterm-256color'))
        self.addCleanup(terminal.close)
        return terminal

    def progress(self):
        terminal = Terminal(['python3', '-B', str(SCRIPT), 'progress', '--repo', str(self.box.repo),
                             '--binding-file', str(self.file)], dict(self.box.env, TERM='xterm-256color'))
        self.addCleanup(terminal.close)
        return terminal

    def test_the_curator_follows_the_new_session_and_awaits_its_first_reply(self):
        # Ticket #71 criteria 1 and 2; spec #66 stories 23 and 24: no relink step, and waiting is not a failure.
        terminal = self.tasks()
        self.wait(terminal, '0 suggestions')
        self.assertEqual([a['reply'] for a in self.asks()], ['Primeira conversa'])
        terminal.output = b''
        self.box.herdr.update_pane(PANE, session='fresh-3333')  # /clear: a session with no transcript yet
        self.wait(terminal, 'aguardando a primeira resposta da sessão nova')
        self.assertNotIn(b'review failed', terminal.output)
        self.assertNotIn(b'unavailable', terminal.output)
        terminal.output = b''
        new_session(self.box, self.leader, 'fresh-3333', [reply('Segunda conversa')])  # its first reply lands
        os.write(terminal.master, b'j')  # #94: interaction bypasses the 60 s transcript retry.
        self.wait_asks(2)
        self.assertEqual([a['reply'] for a in self.asks()], ['Primeira conversa', 'Segunda conversa'])
        self.assertEqual(json.loads(self.file.read_text())['binding']['session'], 'old-1111')  # nothing re-stored

    def test_a_todo_change_during_a_review_starts_a_new_attempt_not_a_failure(self):
        # Ticket #71 criterion 2; bug #33: "Evidence source changed during review" is not shown as a failure.
        terminal = self.tasks('edit-once')
        self.wait(terminal, '0 suggestions')
        self.assertNotIn(b'review failed', terminal.output)
        asks = self.asks()
        self.assertEqual(len(asks), 2)
        self.assertNotIn('Added during review', asks[0]['tasks'])
        self.assertIn('Added during review', asks[1]['tasks'])

    def test_a_real_failure_still_shows_as_a_failure(self):
        # Ticket #71 criterion 2; bug #33 ("Falhas reais continuam aparecendo como falha").
        terminal = self.tasks('fail')
        self.wait(terminal, 'review failed: model exploded')

    def test_the_curator_line_says_so_when_there_is_no_agent_in_the_pane(self):
        # Ticket #71 criterion 3; spec #66 "Recusas de envio": one sentence, and the panel keeps running.
        self.box.herdr.update_pane(PANE, agent='', session='')
        terminal = self.tasks()
        self.wait(terminal, 'O pane ' + PANE + ' não tem Claude nem Codex rodando.')
        self.box.herdr.update_pane(PANE, agent='codex', session='old-1111')
        self.wait(terminal, '0 suggestions')

    def test_progress_shows_usage_and_state_of_whoever_is_in_the_pane_now(self):
        # Ticket #71 criteria 1 and 5; spec #66 story 26.
        terminal = self.progress()
        self.wait(terminal, 'Líder · ' + PANE)
        self.wait(terminal, '5k/258k')
        terminal.output = b''
        new_session(self.box, self.leader, 'new-2222', [usage(12400), reply('Nova')])
        self.wait(terminal, '12,4k/258k')
        self.assertNotIn('Sessão alterada'.encode(), terminal.output)
        self.assertEqual(json.loads(self.file.read_text())['binding']['session'], 'old-1111')

    def test_progress_says_so_in_one_sentence_when_the_pane_has_no_agent_and_keeps_running(self):
        # Ticket #71 criterion 3.
        terminal = self.progress()
        self.wait(terminal, '5k/258k')
        terminal.output = b''
        self.box.herdr.update_pane(PANE, agent='', session='')
        self.wait(terminal, '— · O pane ' + PANE + ' não tem Claude nem Codex rodando.')
        terminal.output = b''
        self.box.herdr.update_pane(PANE, agent='codex', session='old-1111')
        self.wait(terminal, '5k/258k')


if __name__ == '__main__':
    unittest.main()
