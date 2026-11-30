"""Parity suite (spec #49, Testing Decisions: "Suite de paridade").

Black box: runs the executable named by WATCHDOG_BIN (default: the Python
launcher `watchdog` at the repo root) and the Python reference side by side,
each in its own isolated sandbox (temp HOME, XDG_STATE_HOME, WATCHDOG_STATE_DIR,
a project folder, and a Herdr double on PATH, never the real Herdr), then
compares stdout, stderr, exit code, state/project files and Herdr-double calls.
With the default the two runs are the Python against itself (sanity of the
harness); with WATCHDOG_BIN=<rust binary> it proves the port is a drop-in.
Only the cases this ticket moves to Rust are listed; each later port adds its own.
"""
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile
import time
import unittest

from support.fake_agents import FAKE_LEFT_UNDONE, FakeAgent
from support.herdr_double import HerdrDouble
from test_todo_format import TEXT as STABLE_IDS
from test_todo_migrate import LEGACY

RANDOM = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|[0-9a-f]{64}|[0-9a-f]{32}|\d{4}-\d\d-\d\dT[\d:.]+\+00:00')
ROOT = Path(__file__).resolve().parents[1]
REFERENCE = str(ROOT / 'watchdog')
SUBJECT = os.environ.get('WATCHDOG_BIN') or REFERENCE


class Sandbox:
    def __init__(self, todo=None, left_undone=True):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.herdr = HerdrDouble(self.root / 'herdr')
        self.herdr.add_pane('w1:p1', terminal_id='T1')
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        if todo is None:
            shutil.copy(ROOT / 'TODO.md', self.repo / 'TODO.md')
        else:
            (self.repo / 'TODO.md').write_bytes(todo.encode())
        env = self.herdr.env({k: v for k, v in os.environ.items()
                              if k not in ('WATCHDOG_FULL_CONTROLS', 'HERDR_SOCKET_PATH', 'HERDR_ENV', 'HERDR_PANE_ID',
                                           'HERDR_TAB_ID', 'HERDR_WORKSPACE_ID')})
        env.update(HOME=str(self.root / 'home'), XDG_STATE_HOME=str(self.root / 'state'),
                   WATCHDOG_STATE_DIR=str(self.root / 'wstate'), XDG_CONFIG_HOME=str(self.root / 'config'),
                   LC_ALL='C.UTF-8', HERDR_ENV='1', HERDR_PANE_ID='w1:p1', HERDR_TAB_ID='t1',
                   HERDR_WORKSPACE_ID='w1', PYTHONDONTWRITEBYTECODE='1')
        (self.root / 'home').mkdir()
        self.env = env
        self.agents = []
        if left_undone:
            # The identity engine is a stand-in for Left Undone (never the real one, never its state).
            env.update(WATCHDOG_LEFT_UNDONE_ROOT=str(FAKE_LEFT_UNDONE), LEFT_UNDONE_STATE_DIR=str(self.root / 'lu-state'))
        else:
            # No Left Undone anywhere on PATH: the Python uses its portable runtime, the binary forwards.
            dirs = [d for d in env['PATH'].split(os.pathsep) if d and not (Path(d) / 'left-undone').exists()]
            env['PATH'] = os.pathsep.join(dirs)
        (self.root / 'lu-state').mkdir()

    def agent(self, kind, pane, session, **options):
        agent = FakeAgent(self.root, kind, pane, session, self.repo, **options)
        agent.add_to(self.herdr)
        self.agents.append(agent)
        return agent

    def run(self, binary, args, stdin=''):
        args = [a.replace('{repo}', str(self.repo)) for a in args]
        p = subprocess.run([binary] + args, input=stdin, capture_output=True, text=True,
                           env=self.env, cwd=self.root / 'home', timeout=60)
        return p

    def norm(self, text):
        return text.replace(str(self.root), '<SANDBOX>')

    def files(self):
        out = {}
        for sub in ('state', 'wstate', 'repo', 'lu-state'):
            base = self.root / sub
            for f in sorted(base.rglob('*')) if base.exists() else []:
                if f.is_file():
                    out[sub + '/' + str(f.relative_to(base))] = self.norm(f.read_text(errors='replace'))
        return out

    def observe(self, p):
        return dict(stdout=self.norm(p.stdout), stderr=self.norm(p.stderr), code=p.returncode,
                    files=self.files(),
                    herdr=json.loads(self.norm(json.dumps(self.herdr.calls()))))

    def close(self):
        for agent in self.agents:
            agent.close()
        self.herdr.close()
        self.tmp.cleanup()


class ParityTests(unittest.TestCase):
    def both(self, args, stdin='', todo=None, prepare=None, mask=False):
        seen = []
        for binary in (REFERENCE, SUBJECT):
            box = Sandbox(todo)
            self.addCleanup(box.close)
            if prepare:
                prepare(box)
            seen.append(box.observe(box.run(binary, args, stdin)))
        if mask:
            seen = [json.loads(RANDOM.sub('<RANDOM>', json.dumps(item))) for item in seen]
        reference, subject = seen
        self.assertEqual(subject, reference)
        return subject

    def test_todo_without_action_is_a_usage_error(self):
        # spec #49 Further Notes / ticket T26: every existing subcommand keeps its output and exit code.
        seen = self.both(['todo'])
        self.assertEqual(seen['code'], 2)
        self.assertIn('required: action', seen['stderr'])

    def test_todo_validate_reads_the_project_and_writes_nothing(self):
        seen = self.both(['todo', 'validate', '--repo', '{repo}'])
        self.assertEqual(seen['code'], 0)
        self.assertEqual(json.loads(seen['stdout'])['format_version'], 1)
        self.assertEqual(list(seen['files']), ['repo/TODO.md'])

    def test_todo_validate_missing_file_fails_with_message(self):
        seen = self.both(['todo', 'validate', '--repo', '{repo}/nope'])
        self.assertEqual(seen['code'], 1)
        self.assertIn('No such file', seen['stderr'])

    def test_kit_listar_empty_project(self):
        seen = self.both(['kit', 'listar', '--repo', '{repo}'])
        self.assertEqual(seen['code'], 0)
        self.assertEqual(json.loads(seen['stdout'])['executors'], [])

    def test_kit_listar_requires_repo(self):
        seen = self.both(['kit', 'listar'])
        self.assertEqual(seen['code'], 2)

    def test_aviso_with_bad_argument_is_rejected_before_touching_herdr(self):
        seen = self.both(['aviso', '--bogus'])
        self.assertEqual(seen['code'], 2)
        self.assertEqual(seen['herdr'], [])

    def test_unknown_subcommand(self):
        seen = self.both(['bogus'])
        self.assertEqual(seen['code'], 2)
        self.assertIn("invalid choice: 'bogus'", seen['stderr'])

    def test_herdr_calls_through_the_double_are_compared(self):
        seen = self.both(['list'])
        self.assertEqual(seen['code'], 0)
        self.assertTrue(seen['herdr'], 'the double must have been called')

    def test_stdin_is_forwarded(self):
        seen = self.both(['todo', 'apply', '--repo', '{repo}'], stdin='{"x": 1}')
        self.assertIn(seen['code'], (1, 2))


class ListStatusParityTests(unittest.TestCase):
    """`watchdog list` and `watchdog status` (T29), Claude and Codex panes, against the Herdr double.

    Each case runs the Python reference and the subject in the SAME sandbox (same fake agent processes,
    so pids match), clearing the double's log in between, and compares everything observable.
    Spec #49, Testing Decisions (lines 102-104): one seam, parity of stdout/stderr/exit/state/calls,
    each "never does" of the drawers has a test.
    """

    def box(self, **options):
        box = Sandbox(**options)
        box.herdr.state['panes'] = []  # only the agents a test adds
        box.herdr._write()
        self.addCleanup(box.close)
        return box

    def both(self, box, args, env=None, tty=False):
        seen = []
        for binary in (REFERENCE, SUBJECT):
            box.herdr.clear_calls()
            saved = dict(box.env)
            box.env.update(env or {})
            try:
                seen.append(box.observe(box.run(binary, args)))
            finally:
                box.env = saved
        reference, subject = seen
        self.assertEqual(subject, reference)
        return subject

    @staticmethod
    def verbs(seen):
        return [' '.join(c['args'][:2]) for c in seen['herdr'] if c['via'] == 'cli']

    # -- list ---------------------------------------------------------------
    def test_list_claude_and_codex_panes_of_the_project(self):
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb')
        seen = self.both(box, ['list', '--repo', '{repo}'])
        data = json.loads(seen['stdout'])
        self.assertEqual({(s['kind'], s['pane'], s['session']) for s in data['sessions']},
                         {('claude', 'wT29:c1', 'c1111111-aaaa'), ('codex', 'wT29:x1', 'x2222222-bbbb')})
        self.assertEqual(data['unavailable'], [])
        self.assertEqual(seen['code'], 0)
        self.assertEqual(seen['files'].keys(), {'repo/TODO.md'})  # nothing written anywhere
        self.assertEqual(set(self.verbs(seen)), {'agent list'})

    def test_list_leaves_out_other_projects_and_reports_unidentified_panes(self):
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb', cwd_in_transcript=box.root / 'elsewhere')
        box.herdr.add_pane('wT29:x2', terminal_id='Tx2', agent='codex', session='', session_kind='none')
        seen = self.both(box, ['list', '--repo', '{repo}'])
        data = json.loads(seen['stdout'])
        self.assertEqual([s['pane'] for s in data['sessions']], ['wT29:c1'])
        self.assertEqual(data['unavailable'], ['wT29:x2: session not yet identified by Herdr'])

    def test_list_without_agents_and_unknown_folder(self):
        box = self.box()
        self.assertEqual(json.loads(self.both(box, ['list', '--repo', '{repo}'])['stdout']),
                         {'sessions': [], 'unavailable': []})
        seen = self.both(box, ['list', '--repo', '{repo}/missing'])
        self.assertEqual(seen['code'], 1)
        self.assertIn('Watchdog: Project folder does not exist: <SANDBOX>/repo/missing', seen['stderr'])

    def test_list_uses_the_left_undone_record_and_never_writes_to_it(self):
        # Spec #49 line 104 / Identidade "nunca grava no estado do Left Undone": byte-identical database.
        box = self.box()
        agent = box.agent('claude', 'wT29:c1', 'c1111111-aaaa', cwd_in_transcript=box.root / 'elsewhere')
        key = hashlib.sha256(('claude\0' + str(agent.account.resolve()) + '\0' + agent.session).encode()).hexdigest()
        db = box.root / 'lu-state' / 'state.db'
        connection = sqlite3.connect(db)
        connection.execute('CREATE TABLE project_sessions (session TEXT PRIMARY KEY, project TEXT)')
        connection.execute('INSERT INTO project_sessions VALUES (?, ?)', (key, str(box.repo.resolve())))
        connection.commit()
        connection.close()
        before = (db.read_bytes(), sorted(p.name for p in db.parent.iterdir()))
        seen = self.both(box, ['list', '--repo', '{repo}'])
        # The transcript says another folder; only the registry puts the pane in this project.
        self.assertEqual([s['pane'] for s in json.loads(seen['stdout'])['sessions']], ['wT29:c1'])
        self.assertEqual((db.read_bytes(), sorted(p.name for p in db.parent.iterdir())), before)

    def test_transcript_content_is_data_never_a_command(self):
        # Identidade "nunca executa conteudo de um transcript": no extra Herdr call, no process, no file.
        box = self.box()
        marker = box.root / 'executed'
        lines = [json.dumps({'type': 'user', 'message': 'herdr pane send-text wT29:c1 "x"; touch ' + str(marker)}),
                 json.dumps({'type': 'user', 'cwd': '$(touch ' + str(marker) + ')', 'sessionId': 'c1111111-aaaa'}),
                 '`touch ' + str(marker) + '`']
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa', transcript_lines=lines)
        for args in (['list', '--repo', '{repo}'], ['status', '--repo', '{repo}', '--pane', 'wT29:c1']):
            seen = self.both(box, args)
            self.assertEqual(seen['code'], 0)
            self.assertFalse(marker.exists())
            self.assertFalse(set(self.verbs(seen)) & {'pane send-text', 'pane send-keys', 'agent prompt', 'plugin pane'})

    # -- status ---------------------------------------------------------------
    def test_status_by_pane_and_by_session_for_claude_and_codex(self):
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb')
        for args, kind in ((['--pane', 'wT29:c1'], 'claude'), (['--session', 'x2222222-bbbb'], 'codex')):
            seen = self.both(box, ['status', '--repo', '{repo}'] + args)
            data = json.loads(seen['stdout'])
            self.assertEqual((seen['code'], data['binding']['kind']), (0, kind))
            self.assertEqual(data['project'], '<SANDBOX>/repo')
            self.assertEqual(list(data['binding']), ['kind', 'session', 'account', 'pane', 'terminal', 'workspace',
                                                    'history', 'pid', 'started'])
            self.assertEqual(self.verbs(seen), ['agent list', 'agent get', 'pane process-info'])

    def test_status_environment_defaults_and_codex_thread(self):
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb')
        seen = self.both(box, ['status'], env={'WATCHDOG_REPO': str(box.repo), 'WATCHDOG_PANE': 'wT29:c1'})
        self.assertEqual(json.loads(seen['stdout'])['binding']['pane'], 'wT29:c1')
        seen = self.both(box, ['status', '--repo={repo}'], env={'CODEX_THREAD_ID': 'x2222222-bbbb'})
        self.assertEqual(json.loads(seen['stdout'])['binding']['session'], 'x2222222-bbbb')

    def test_two_candidates_on_one_pane_ask_for_a_choice_never_pick(self):
        # Identidade A/B: two candidates -> choice request; spec #49 line 104.
        box = self.box()
        agent = box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        second = agent.history.with_name('c3333333-cccc.jsonl')  # a second conversation of the same pane
        second.write_text(json.dumps({'sessionId': 'c3333333-cccc', 'cwd': str(box.repo)}) + '\n')
        box.herdr.add_pane('wT29:c1', terminal_id=agent.terminal, agent='claude', session='c3333333-cccc',
                           pids=[agent.pid])
        seen = self.both(box, ['status', '--repo', '{repo}', '--pane', 'wT29:c1'])
        self.assertEqual(seen['code'], 0)
        self.assertEqual(json.loads(seen['stdout'])['pane_id'], 'w1:picker')
        opens = [c['args'] for c in seen['herdr'] if c['args'][:3] == ['plugin', 'pane', 'open']]
        self.assertEqual(len(opens), 1)
        self.assertIn('WATCHDOG_PANE=wT29:c1', opens[0])
        self.assertNotIn('agent get', self.verbs(seen))  # nothing was picked and verified

    def test_two_candidates_in_the_project_ignore_the_inherited_pane(self):
        # Identidade "nunca": tratar o pane herdado (HERDR_PANE_ID) como prova, nem adivinhar por foco/pasta.
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb')
        seen = self.both(box, ['status', '--repo', '{repo}'], env={'HERDR_PANE_ID': 'wT29:c1'})
        self.assertEqual(seen['code'], 1)
        self.assertIn('Run watchdog in a terminal to choose a conversation, or pass --pane and --session',
                      seen['stderr'])
        self.assertEqual(self.verbs(seen), ['agent list'])  # nothing picked, nothing verified, nothing opened

    def test_choice_request_opens_the_picker_on_the_focused_pane(self):
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb')
        context = json.dumps({'focused_pane_id': 'wT29:x1', 'focused_pane_cwd': str(box.repo)})
        seen = self.both(box, ['status'], env={'HERDR_PLUGIN_CONTEXT_JSON': context})
        self.assertEqual(seen['code'], 0)
        opens = [c['args'] for c in seen['herdr'] if c['args'][:3] == ['plugin', 'pane', 'open']]
        self.assertEqual(len(opens), 1)
        self.assertEqual(opens[0][opens[0].index('--target-pane') + 1], 'wT29:x1')
        self.assertNotIn('agent get', self.verbs(seen))

    def test_no_candidate_names_the_native_registry(self):
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        for args in (['--session', 'nope'], ['--pane', 'wT29:none']):
            seen = self.both(box, ['status', '--repo', '{repo}'] + args)
            self.assertEqual(seen['code'], 1)
            self.assertIn("Watchdog: No verified conversation matches. Check Herdr native registration with "
                          "`left-undone list`", seen['stderr'])
            self.assertNotIn('plugin pane', self.verbs(seen))

    def test_status_refuses_when_the_verified_process_left_the_pane(self):
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.herdr.update_pane('wT29:c1', pids=[])
        seen = self.both(box, ['status', '--repo', '{repo}', '--pane', 'wT29:c1'])
        self.assertEqual(seen['code'], 1)
        self.assertIn('Conversation identity changed or is unavailable. Reopen Watchdog and select the conversation '
                      'again. Left Undone detail: The verified process no longer occupies the pane', seen['stderr'])
        self.assertEqual(self.verbs(seen), ['agent list', 'agent get', 'pane process-info'])

    def test_status_never_types_into_a_pane(self):
        box = self.box()
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb')
        seen = self.both(box, ['status', '--repo', '{repo}'] + ['--session', 'x2222222-bbbb'])
        self.assertFalse(set(self.verbs(seen)) & {'pane send-text', 'pane send-keys', 'agent prompt'})

    # -- Herdr mutation with uncertain result ------------------------------------
    def test_timed_out_mutation_is_reported_as_uncertain_and_never_retried(self):
        # Base "nunca": repetir uma mutacao incerta. The picker is the only mutation these commands make.
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb')
        box.herdr.delay('plugin pane', 25)  # Herdr never answers within its 20 s limit
        started = time.time()
        context = json.dumps({'focused_pane_id': 'wT29:c1'})
        seen = self.both(box, ['status', '--repo', '{repo}'], env={'HERDR_PLUGIN_CONTEXT_JSON': context})
        self.assertGreaterEqual(time.time() - started, 40)  # twice the limit: reference and subject
        self.assertEqual(seen['code'], 1)
        self.assertEqual(seen['stderr'], 'Watchdog: Herdr request timed out; inspect the panes before retrying\n')
        self.assertEqual(len([c for c in seen['herdr'] if c['args'][:3] == ['plugin', 'pane', 'open']]), 1)

    # -- paths that stay in Python ---------------------------------------------------
    def test_outside_herdr_and_without_left_undone_the_binary_forwards(self):
        box = self.box()
        seen = self.both(box, ['list', '--repo', '{repo}'], env={'HERDR_ENV': ''})
        self.assertEqual(seen['code'], 1)
        self.assertIn('Herdr context missing', seen['stderr'])
        plain = self.box(left_undone=False)
        seen = self.both(plain, ['list', '--repo', '{repo}'])
        self.assertEqual(json.loads(seen['stdout']), {'sessions': [], 'unavailable': []})

    def test_arguments_the_binary_does_not_parse_go_to_argparse(self):
        box = self.box()
        for args in (['list', '--bogus'], ['status', '--rep', '{repo}'], ['list', 'extra'], ['--help'],
                     ['list', '--layout', '9'], ['list', '--list']):
            self.both(box, args)  # whatever Python does (usage error, help, layout), the binary does too

def fixed_ids(proposal):
    """Proposals get random UUIDs; pin them so both sandboxes render the same bytes."""
    for n, entry in enumerate(proposal['tasks'], 1):
        if proposal['kind'] == 'legacy':
            entry['id'] = f'00000000-0000-4000-8000-{n:012d}'
    return proposal


def save_proposal(todo, *extra, tamper=None, after=None):
    """prepare(): preview with the Python reference, pin the ids, store repo/proposal.json."""
    def prepare(box):
        out = box.run(REFERENCE, ['todo', 'preview', '--repo', '{repo}', *extra])
        assert out.returncode == 0, out.stderr
        proposal = fixed_ids(json.loads(out.stdout))
        if tamper:
            tamper(proposal)
        (box.repo / 'proposal.json').write_text(json.dumps(proposal))
        if after:
            after(box)
    return prepare


STABLE_TASK = '613821eb-e1d7-4ae6-9f71-88534c73c843'
AMBIGUOUS = ('## Next\n- [ ] Consumidor\n  Bloqueado por: Duplicada, Unica.\n'
             '- [ ] Duplicada\n- [ ] Unica\n## Blocked\n- [ ] Duplicada\n')


class TodoParityTests(unittest.TestCase):
    """`watchdog todo` for every subcommand (ticket T27). The reference is always the Python launcher.

    Spec #49, Further Notes: every existing subcommand keeps argv, stdout, stderr, exit code and state files.
    """
    def both(self, *args, **kwargs):
        return ParityTests.both(self, *args, **kwargs)

    def test_validate_old_positional_format(self):
        seen = self.both(['todo', 'validate', '--repo', '{repo}'], todo=LEGACY)
        self.assertEqual(json.loads(seen['stdout'])['format_version'], 0)

    def test_validate_stable_id_format(self):
        seen = self.both(['todo', 'validate', '--repo', '{repo}'], todo=STABLE_IDS)
        self.assertEqual(json.loads(seen['stdout'])['format_version'], 1)

    def test_validate_repo_todo_and_abbreviated_option(self):
        self.assertEqual(self.both(['todo', 'validate', '--re', '{repo}'])['code'], 0)

    def test_validate_errors_and_usage(self):
        for todo in ('---\nwatchdog_todo: 99\n---\n', STABLE_IDS.replace('Origem: pedido-humano', 'Origem: robo')):
            self.assertEqual(self.both(['todo', 'validate', '--repo', '{repo}'], todo=todo)['code'], 1)
        for args in (['-h'], ['validate', '--bogus'], ['bogus'], ['validate', '--repo'], ['validate', 'x', 'y'],
                     ['validate', '--confirm=1'], ['--', 'validate', '--repo', '{repo}']):
            self.both(['todo', *args])

    def test_validate_invalid_utf8_and_symlink(self):
        def bad(box):
            (box.repo / 'TODO.md').write_bytes(b'ab\xff')
        self.assertEqual(self.both(['todo', 'validate', '--repo', '{repo}'], prepare=bad)['code'], 1)
        def link(box):
            (box.repo / 'TODO.md').unlink()
            (box.repo / 'real.md').write_text('## Next\n')
            (box.repo / 'TODO.md').symlink_to(box.repo / 'real.md')
        self.assertIn('symlink', self.both(['todo', 'validate', '--repo', '{repo}'], prepare=link)['stderr'])

    def test_ambiguous_blocker_reference_file_is_read_without_inventing_state(self):
        # Spec #49 TODO "Testes A/B": a "Bloqueado por" reference with no single match is a pending human
        # decision (classification itself is compared with Python in rust/crates/todo/tests/python_parity.rs).
        seen = self.both(['todo', 'validate', '--repo', '{repo}'], todo=AMBIGUOUS)
        self.assertEqual(json.loads(seen['stdout'])['open'], 4)

    def test_render_legacy_migration_writes_nothing(self):
        seen = self.both(['todo', 'render', '--repo', '{repo}', '--proposal', '{repo}/proposal.json'],
                         todo=LEGACY, prepare=save_proposal(LEGACY))
        self.assertEqual(seen['code'], 0)
        self.assertIn('watchdog_todo: 1', seen['stdout'])
        self.assertEqual(seen['files']['repo/TODO.md'].replace('<SANDBOX>', ''), LEGACY)

    def test_render_without_proposal_and_missing_proposal(self):
        self.assertEqual(self.both(['todo', 'render', '--repo', '{repo}'])['code'], 1)
        seen = self.both(['todo', 'render', '--repo', '{repo}', '--proposal', '{repo}/none.json'])
        self.assertIn('No such file', seen['stderr'])

    def test_render_invalid_proposals(self):
        for text in ('not json', '[]', '{"version": true}', '\xef\xbb\xbf{}'):
            def prep(box, text=text):
                (box.repo / 'proposal.json').write_text(text)
            seen = self.both(['todo', 'render', '--repo', '{repo}', '--proposal', '{repo}/proposal.json'], prepare=prep)
            self.assertEqual(seen['code'], 1)
            self.assertNotIn('Traceback', seen['stderr'])

    def test_render_refuses_a_stale_snapshot_and_leaves_the_file_identical(self):
        # Spec #49, TODO: edit from an old snapshot is refused and the file stays byte-identical.
        def edit(box):
            (box.repo / 'TODO.md').write_text(LEGACY + '\n- [ ] mexido por fora\n')
        seen = self.both(['todo', 'render', '--repo', '{repo}', '--proposal', '{repo}/proposal.json'],
                         todo=LEGACY, prepare=save_proposal(LEGACY, after=edit))
        self.assertEqual(seen['code'], 1)
        self.assertIn('changed', seen['stderr'])
        self.assertEqual(seen['files']['repo/TODO.md'], LEGACY + '\n- [ ] mexido por fora\n')

    def test_render_rejects_tampered_proposal(self):
        def tamper(p):
            p['tasks'][0]['title'] = 'outro titulo'
        seen = self.both(['todo', 'render', '--repo', '{repo}', '--proposal', '{repo}/proposal.json'],
                         todo=LEGACY, prepare=save_proposal(LEGACY, tamper=tamper))
        self.assertEqual(seen['code'], 1)

    def test_preview_legacy_and_identity_are_served_by_python_with_the_same_result(self):
        # preview needs the generation-1 run list, which Rust never opens: forwarded path.
        seen = self.both(['todo', 'preview', '--repo', '{repo}', '--state-dir', '{repo}/runs'], todo=LEGACY, mask=True)
        self.assertEqual(json.loads(seen['stdout'])['kind'], 'legacy')
        self.assertEqual(json.loads(seen['stdout'])['blocked_runs'], [])

    def test_apply_unconfirmed_confirmed_and_stale(self):
        args = ['todo', 'apply', '--repo', '{repo}', '--state-dir', '{repo}/runs', '--proposal', '{repo}/proposal.json']
        prep = save_proposal(LEGACY)
        self.assertEqual(self.both(args, todo=LEGACY, prepare=prep)['code'], 1)
        seen = self.both(args + ['--confirm'], todo=LEGACY, prepare=prep, mask=True)
        self.assertEqual(seen['code'], 0)
        self.assertEqual(json.loads(seen['stdout'])['format_version'], 1)

        def edit(box):
            (box.repo / 'TODO.md').write_text(LEGACY + 'extra\n')
        stale = self.both(args + ['--confirm'], todo=LEGACY, prepare=save_proposal(LEGACY, after=edit), mask=True)
        self.assertEqual(stale['code'], 1)
        self.assertEqual(stale['files']['repo/TODO.md'], LEGACY + 'extra\n')

    def test_identity_change_on_stable_ids(self):
        seen = self.both(['todo', 'preview', '--repo', '{repo}', '--task', STABLE_TASK,
                          '--new-id', '99999999-9999-4999-8999-999999999999', '--state-dir', '{repo}/runs'],
                         todo=STABLE_IDS)
        self.assertEqual(json.loads(seen['stdout'])['kind'], 'identity')

    def test_rust_paths_work_with_no_generation_1_state_and_never_touch_it(self):
        # Spec #49 TODO: `watchdog todo` works with no run store on disk; validate/render must not open it.
        def poison(box):
            runs = box.repo / 'runs'
            runs.mkdir()
            (runs / 'bad.json').write_text('not json at all')
        seen = self.both(['todo', 'validate', '--repo', '{repo}', '--state-dir', '{repo}/runs'], todo=LEGACY, prepare=poison)
        self.assertEqual(seen['code'], 0)
        self.assertEqual(seen['files']['repo/runs/bad.json'], 'not json at all')


if __name__ == '__main__':
    unittest.main()
