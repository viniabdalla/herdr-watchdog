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
import sys
import tempfile
import threading
import time
import unittest

from support.fake_agents import FAKE_LEFT_UNDONE, FAKE_PSUTIL, FakeAgent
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
                   XDG_RUNTIME_DIR=str(self.root / 'xdg-runtime'),
                   LC_ALL='C.UTF-8', HERDR_ENV='1', HERDR_PANE_ID='w1:p1', HERDR_TAB_ID='t1',
                   HERDR_WORKSPACE_ID='w1', PYTHONDONTWRITEBYTECODE='1')
        (self.root / 'home').mkdir()
        (self.root / 'xdg-runtime').mkdir(mode=0o700)
        self.env = env
        self.agents = []
        # #97 L25,29: no optional installation is available to either implementation.
        dirs = [d for d in env['PATH'].split(os.pathsep) if d and not (Path(d) / 'left-undone').exists()]
        env['PATH'] = os.pathsep.join(dirs)
        env.pop('WATCHDOG_LEFT_UNDONE_ROOT', None)
        env.pop('LEFT_UNDONE_STATE_DIR', None)
        (self.root / 'lu-state').mkdir()

    def agent(self, kind, pane, session, **options):
        agent = FakeAgent(self.root, kind, pane, session, self.repo, **options)
        agent.add_to(self.herdr)
        self.agents.append(agent)
        return agent

    def run(self, binary, args, stdin='', cwd=None, timeout=60):
        args = [a.replace('{repo}', str(self.repo)) for a in args]
        p = subprocess.run([binary] + args, input=stdin, capture_output=True, text=True,
                           env=self.env, cwd=cwd or self.root / 'home', timeout=timeout)
        return p

    def start(self, binary, args, cwd=None):
        return subprocess.Popen([binary] + args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, text=True, env=self.env, cwd=cwd or self.root / 'home')

    def reap(self):
        """Kill background delivery watchers of this sandbox (they would outlive an uncertain record)."""
        mine = str(self.root).encode()
        for entry in Path('/proc').iterdir():
            if entry.name.isdigit() and int(entry.name) != os.getpid():
                try:
                    if mine in (entry / 'cmdline').read_bytes():
                        os.kill(int(entry.name), 9)
                except OSError:
                    pass

    def norm(self, text):
        return text.replace(str(self.root), '<SANDBOX>')

    def files(self):
        out = {}
        for sub in ('state', 'wstate', 'repo', 'lu-state'):
            base = self.root / sub
            for f in sorted(base.rglob('*')) if base.exists() else []:
                if f.is_file():
                    key = re.sub(r'todo-[0-9a-f]{64}\.lock', 'todo-<PROJECT>.lock', str(f.relative_to(base)))
                    out[sub + '/' + key] = self.norm(f.read_text(errors='replace'))
        return out

    def observe(self, p):
        return dict(stdout=self.norm(p.stdout), stderr=self.norm(p.stderr), code=p.returncode,
                    files=self.files(),
                    herdr=json.loads(self.norm(json.dumps(self.herdr.calls()))))

    def close(self):
        self.reap()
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

    def test_external_record_cannot_override_transcript_project(self):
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
        # #97 L26: only the initial transcript cwd determines project membership.
        self.assertEqual([s['pane'] for s in json.loads(seen['stdout'])['sessions']], [])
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

    def test_no_candidate_names_the_compared_project_paths(self):
        # #96 lines 18-19: explain the project comparison, not Left Undone commands.
        box = self.box()
        other = box.root / 'elsewhere'
        other.mkdir()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa', cwd_in_transcript=other)
        seen = self.both(box, ['status', '--repo', '{repo}', '--pane', 'wT29:c1'])
        self.assertEqual(seen['code'], 1)
        self.assertIn('No verified conversation matches', seen['stderr'])
        self.assertIn('<SANDBOX>/repo', seen['stderr'])
        self.assertIn('<SANDBOX>/elsewhere', seen['stderr'])
        self.assertNotIn('left-undone list', seen['stderr'])

    def test_bind_mount_alias_finds_the_verified_leader_from_either_path(self):
        # #96 lines 18, 23, 29: real same-device/inode alias, still verify the pane.
        if not shutil.which('unshare') or not shutil.which('mount'):
            self.skipTest('bind mount test requires unshare and mount')
        if not os.environ.get('WATCHDOG_TEST_BIND_NAMESPACE'):
            probe = subprocess.run(['unshare', '-Urnm', 'true'], capture_output=True)
            if probe.returncode:
                self.skipTest('user/mount namespaces unavailable')
            child_env = dict(os.environ, WATCHDOG_TEST_BIND_NAMESPACE='1')
            result = subprocess.run(
                ['unshare', '-Urnm', sys.executable, '-m', 'unittest', 'discover',
                 '-s', 'tests', '-p', 'test_parity.py', '-k',
                 'test_bind_mount_alias_finds_the_verified_leader_from_either_path'],
                capture_output=True, text=True, env=child_env, cwd=ROOT, timeout=120)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            return
        box = self.box()
        subprocess.run(['git', 'init', '-q', str(box.repo)], check=True)
        alias = box.root / 'alias'
        alias.mkdir()
        subprocess.run(['mount', '--bind', str(box.repo), str(alias)], check=True)
        self.addCleanup(lambda: subprocess.run(['umount', str(alias)], check=True))
        other = box.root / 'elsewhere'
        other.mkdir()
        agent = box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.agent('codex', 'wT29:x1', 'x2222222-bbbb', cwd_in_transcript=other)
        for cwd, requested, registry in ((box.repo, alias, False), (alias, box.repo, False),
                                         (box.repo, alias, True), (alias, box.repo, True)):
            agent.history.write_text(json.dumps({'sessionId': agent.session, 'cwd': str(cwd)}) + '\n')
            db = box.root / 'lu-state' / 'state.db'
            if registry:
                # #97 L26: a conflicting external registry is ignored.
                key = hashlib.sha256(('claude\0' + str(agent.account.resolve()) + '\0' + agent.session).encode()).hexdigest()
                with sqlite3.connect(db) as connection:
                    connection.execute('CREATE TABLE IF NOT EXISTS project_sessions (session TEXT PRIMARY KEY, project TEXT)')
                    connection.execute('INSERT OR REPLACE INTO project_sessions VALUES (?, ?)', (key, str(other)))
                before = db.read_bytes()
            for command in ('list', 'status'):
                observed = []
                for binary in (REFERENCE, SUBJECT):
                    box.herdr.clear_calls()
                    result = box.run(binary, [command, '--repo', str(requested)]
                                     + (['--pane', 'wT29:c1'] if command == 'status' else []))
                    observed.append(box.observe(result))
                self.assertEqual(observed[0], observed[1])
                seen = observed[0]
                self.assertEqual(seen['code'], 0, seen['stderr'])
                data = json.loads(seen['stdout'])
                if command == 'list':
                    self.assertEqual([b['pane'] for b in data['sessions']], ['wT29:c1'])
                else:
                    self.assertEqual(data['binding']['pane'], 'wT29:c1')
                    self.assertIn('pane process-info', self.verbs(seen))
                if registry:
                    self.assertEqual(db.read_bytes(), before)

    def test_status_refuses_when_the_verified_process_left_the_pane(self):
        box = self.box()
        box.agent('claude', 'wT29:c1', 'c1111111-aaaa')
        box.herdr.update_pane('wT29:c1', pids=[])
        seen = self.both(box, ['status', '--repo', '{repo}', '--pane', 'wT29:c1'])
        self.assertEqual(seen['code'], 1)
        self.assertIn('Conversation identity changed or is unavailable. Reopen Watchdog and select the conversation '
                      'again. Watchdog identity detail: The verified process no longer occupies the pane', seen['stderr'])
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

    def test_triage_validate_status_and_invalid_files(self):
        # #77 L33-36: both readers agree, including the new status command.
        from test_triage import TEXT, KEY, OTHER
        for action in ('validate', 'status'):
            seen = self.both(['todo', action, '--repo', '{repo}'], todo=TEXT)
            self.assertEqual(seen['code'], 0)
            result = json.loads(seen['stdout'])
            self.assertEqual((result['tasks'], result['open'], result['done'], result['triage']), (1, 1, 0, 1))
        for text in (TEXT.replace('- [ ] Resolver', '- [x] Resolver'),
                     TEXT.replace('  Origem: pedido-humano\n', '', 1), TEXT.replace(OTHER, KEY)):
            seen = self.both(['todo', 'validate', '--repo', '{repo}'], todo=text)
            self.assertEqual(seen['code'], 1)
            self.assertRegex(seen['stderr'], r'linha \d+')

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


PLAN_A = '9f4cdfb9-3b30-4d69-a178-aa3ff61301a6'
PLAN_B = '182fac66-323d-468e-b333-a21d2f039c2e'
PLAN_TODO = ('---\nwatchdog_todo: 1\n---\n## Next\n'
             f'- [ ] Primeira\n  ID: {PLAN_A}\n  Resumo: Resumo A.\n  Origem: pedido-humano\n  Execução:\n    Detalhe.\n  Aceite:\n    Checar.\n'
             f'- [ ] Segunda\n  ID: {PLAN_B}\n  Resumo: Resumo B.\n  Origem: pedido-humano\n  Execução:\n    Detalhe.\n  Aceite:\n    Checar.\n'
             '## Done\n')
PLAN_FORMAT = 'watchdog-plan-v1'


def plan_task(task_id=PLAN_A, **update):
    task = dict(id=task_id, allowed_files=['src/app.py'], acceptance=['comportamento visível'],
                tests=['echo não executa'], dependencies=[])
    task.update(update)
    return task


def plan_file(plan, name='plan.json', raw=None):
    def prepare(box):
        data = raw if raw is not None else json.dumps(plan, ensure_ascii=False).encode()
        (box.repo / name).write_bytes(data if isinstance(data, bytes) else data.encode())
    return prepare


def plan_of(*tasks):
    return dict(format=PLAN_FORMAT, tasks=list(tasks))


AGENTS_OLD = ('# Projeto\n\n## Agent skills\n\n### Issue tracker\n\nAqui.\n\n### Domain docs\n\nLá.\n\n## Outro\n\ntexto\n')
TRACKER_OLD = ('# Tracker\n\n## When a skill says "publish to the issue tracker"\n\nPublique.\n\n## Outra\n\nx\n')


def instruction_files(box, **files):
    for name, data in files.items():
        path = box.repo / name.replace('__', '/')
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data if isinstance(data, bytes) else data.encode())


def with_files(**files):
    return lambda box: instruction_files(box, **files)


class ProjectInstructionsParityTests(unittest.TestCase):
    """`watchdog project-instructions` (ticket T28): preview, check and apply match the Python reference.

    Spec #49, Further Notes: every existing subcommand keeps argv, stdout, stderr, exit code and state files.
    """
    def both(self, *args, **kwargs):
        return ParityTests.both(self, *args, **kwargs)

    RICH = dict(AGENTS__md=AGENTS_OLD, CLAUDE__md='# Claude\r\ntexto\r\n', docs__agents__issue_tracker__md=TRACKER_OLD)

    def rich(self, box):
        instruction_files(box, **{'AGENTS.md': AGENTS_OLD, 'CLAUDE.md': '# Claude\r\ntexto\r\n',
                                  'docs/agents/issue-tracker.md': TRACKER_OLD})

    def files(self, **named):
        return lambda box: instruction_files(box, **{k.replace('_dot_', '.'): v for k, v in named.items()})

    def args(self, action, *extra):
        return ['project-instructions', action, '--repo', '{repo}', *extra]

    def test_preview_of_a_bare_project_proposes_every_file_and_warns_about_the_tracker(self):
        seen = self.both(self.args('preview'))
        data = json.loads(seen['stdout'])
        # An absent CLAUDE.md is created by `watchdog setup`, not here (F2, 2026-12-02).
        self.assertEqual([f['path'] for f in data['files']], ['AGENTS.md', 'docs/agents/todo.md'])
        self.assertEqual([f['status'] for f in data['files']], ['absent'] * 2)
        self.assertEqual(data['agent_reading'], 'manual-unobserved')
        self.assertEqual(list(seen['files']), ['repo/TODO.md'])

    def test_preview_check_and_human_with_existing_files(self):
        for action in ('preview', 'check'):
            seen = self.both(self.args(action), prepare=self.rich)
            self.assertEqual(seen['code'], 0)
            # CLAUDE.md without a managed block is already what the setup wants (F2, 2026-12-02).
            self.assertEqual([f['status'] for f in json.loads(seen['stdout'])['files']][:2], ['outdated', 'current'])
        seen = self.both(self.args('check', '--human'), prepare=self.rich)
        self.assertIn('AGENTS.md: outdated', seen['stdout'])
        self.assertIn('@@', seen['stdout'])
        self.both(self.args('preview', '--human'))

    def test_preview_diff_of_long_files_uses_the_same_hunks(self):
        # >200 lines exercise difflib's autojunk heuristic.
        lines = ''.join(f'linha {i % 7}\n' if i % 5 else f'unica {i}\n' for i in range(450))
        seen = self.both(self.args('preview'), prepare=with_files(**{'AGENTS.md': '## Agent skills\n\n' + lines}))
        self.assertIn('@@', seen['stdout'])

    def test_unrecognised_text_and_line_endings_survive(self):
        text = '\ufeff# Título\n\n```py\n# ## Agent skills\n```\n\n#  \nFim sem quebra'
        self.both(self.args('preview'), prepare=with_files(**{'AGENTS.md': text, 'CLAUDE.md': 'a\rb\x0bc\x1d\n'}))

    def test_current_project_reports_current_and_writes_nothing(self):
        def settle(box):
            self.rich(box)
            out = box.run(REFERENCE, self.args('preview'))
            plan = box.repo / 'preview.json'
            plan.write_text(out.stdout)
            applied = box.run(REFERENCE, self.args('apply', '--preview-file', '{repo}/preview.json', '--confirm'))
            assert applied.returncode == 0, applied.stderr
            plan.unlink()
        seen = self.both(self.args('check'), prepare=settle)
        self.assertEqual(json.loads(seen['stdout'])['status'], 'current')

    def prepared_apply(self, mutate=None, after=None, setup=None):
        def prepare(box):
            (setup or self.rich)(box)
            out = box.run(REFERENCE, self.args('preview'))
            assert out.returncode == 0, out.stderr
            data = json.loads(out.stdout)
            if mutate:
                mutate(data)
            (box.repo / 'preview.json').write_text(json.dumps(data))
            if after:
                after(box)
        return prepare

    APPLY = ['apply', '--preview-file', '{repo}/preview.json']

    def test_apply_installs_exactly_the_displayed_preview_when_confirmed(self):
        seen = self.both(self.args(*self.APPLY, '--confirm'), prepare=self.prepared_apply())
        self.assertEqual(seen['code'], 0)
        self.assertEqual(json.loads(seen['stdout'])['status'], 'current')
        self.assertIn('watchdog-todo:begin', seen['files']['repo/AGENTS.md'])
        # setup-fix-brief.md F2 (2026-12-02): CLAUDE.md only imports AGENTS.md; the rules are not copied there.
        self.assertNotIn('Watchdog TODO instructions', seen['files']['repo/CLAUDE.md'])
        self.assertIn('docs/agents/todo.md'.split('/')[-1], ''.join(seen['files']))
        self.assertIn('@@', seen['stderr'])

    def test_apply_on_a_bare_project_creates_missing_files_and_never_the_tracker(self):
        seen = self.both(self.args(*self.APPLY, '--confirm'), prepare=self.prepared_apply(setup=lambda box: None))
        self.assertEqual(seen['code'], 0)
        self.assertNotIn('repo/docs/agents/issue-tracker.md', seen['files'])
        self.assertIn('repo/docs/agents/todo.md', seen['files'])

    def test_apply_without_confirm_changes_nothing(self):
        # Spec #49 (instructions: installation only after explicit confirmation of the displayed preview).
        seen = self.both(self.args(*self.APPLY), prepare=self.prepared_apply())
        self.assertEqual(seen['code'], 1)
        self.assertIn('Explicit confirmation', seen['stderr'])
        self.assertEqual(seen['files']['repo/AGENTS.md'], AGENTS_OLD)

    def test_apply_refuses_when_a_file_changed_after_the_preview(self):
        # Hash mismatch: the displayed preview no longer matches the project.
        def edit(box):
            (box.repo / 'AGENTS.md').write_text(AGENTS_OLD + '\nmexido por fora\n')
        seen = self.both(self.args(*self.APPLY, '--confirm'), prepare=self.prepared_apply(after=edit))
        self.assertEqual(seen['code'], 1)
        self.assertIn('Stale or modified preview', seen['stderr'])
        self.assertEqual(seen['files']['repo/AGENTS.md'], AGENTS_OLD + '\nmexido por fora\n')
        self.assertNotIn('repo/docs/agents/todo.md', seen['files'])

    def test_apply_refuses_a_tampered_preview(self):
        def tamper(data):
            data['files'][0]['after'] = 'sobrescrever tudo\n'
        seen = self.both(self.args(*self.APPLY, '--confirm'), prepare=self.prepared_apply(mutate=tamper))
        self.assertEqual(seen['code'], 1)
        self.assertEqual(seen['files']['repo/AGENTS.md'], AGENTS_OLD)

    def test_apply_refuses_a_preview_whose_hash_no_longer_matches(self):
        def tamper(data):
            data['files'][0]['before_hash'] = '0' * 64
        seen = self.both(self.args(*self.APPLY, '--confirm'), prepare=self.prepared_apply(mutate=tamper))
        self.assertEqual(seen['code'], 1)
        self.assertEqual(seen['files']['repo/AGENTS.md'], AGENTS_OLD)

    def test_apply_with_numbers_equal_in_python(self):
        def tamper(data):
            data['version'] = 1.0
        self.both(self.args(*self.APPLY, '--confirm'), prepare=self.prepared_apply(mutate=tamper))

    def test_apply_needs_a_valid_preview_file(self):
        self.assertEqual(self.both(self.args('apply', '--confirm'))['code'], 1)
        self.assertIn('No such file', self.both(self.args(*self.APPLY, '--confirm'))['stderr'])
        for raw in ('not json', '[]', '{}', '{"files": {}}', '{"files": [1]}', '{"files": [{"diff": 3}]}',
                    '{"files": [{"diff": "x\\n"}, 7]}', '\ufeff{"files": []}'):
            def prep(box, raw=raw):
                (box.repo / 'preview.json').write_text(raw)
            seen = self.both(self.args(*self.APPLY, '--confirm'), prepare=prep)
            self.assertEqual(seen['code'], 1, raw)
            self.assertNotIn('Traceback', seen['stderr'])

    def test_preview_file_that_is_a_symlink_or_not_regular_is_refused(self):
        def link(box):
            (box.repo / 'real.json').write_text('{"files": []}')
            (box.repo / 'preview.json').symlink_to(box.repo / 'real.json')
        self.assertIn('Unsafe file', self.both(self.args(*self.APPLY, '--confirm'), prepare=link)['stderr'])
        def folder(box):
            (box.repo / 'preview.json').mkdir()
        self.assertIn('Is a directory', self.both(self.args(*self.APPLY, '--confirm'), prepare=folder)['stderr'])
        def big(box):
            (box.repo / 'preview.json').write_bytes(b' ' * (2 * 1024 * 1024 + 1))
        self.assertIn('exceeds byte limit', self.both(self.args(*self.APPLY, '--confirm'), prepare=big)['stderr'])

    def test_symlink_and_non_regular_instruction_files_are_refused_by_the_base_read(self):
        # Ticket T28 criterion 3: refusal comes from the shared bounded read, for every caller.
        def link(box):
            (box.repo / 'outside.md').write_text('x')
            (box.repo / 'AGENTS.md').symlink_to(box.repo / 'outside.md')
        seen = self.both(self.args('preview'), prepare=link)
        self.assertEqual(seen['code'], 1)
        self.assertIn('Unsafe file', seen['stderr'])
        def folder(box):
            (box.repo / 'CLAUDE.md').mkdir()
        self.assertIn('Is a directory', self.both(self.args('check'), prepare=folder)['stderr'])
        def fifo(box):
            os.mkfifo(box.repo / 'AGENTS.md')
        self.assertIn('single link required', self.both(self.args('preview'), prepare=fifo)['stderr'])
        def hardlink(box):
            (box.repo / 'other.md').write_text('x')
            os.link(box.repo / 'other.md', box.repo / 'AGENTS.md')
        self.assertIn('single link required', self.both(self.args('preview'), prepare=hardlink)['stderr'])
        def big(box):
            (box.repo / 'AGENTS.md').write_bytes(b'a' * (256 * 1024 + 1))
        self.assertIn('exceeds byte limit', self.both(self.args('preview'), prepare=big)['stderr'])
        def bad_utf8(box):
            (box.repo / 'AGENTS.md').write_bytes(b'ab\xff')
        self.assertEqual(self.both(self.args('preview'), prepare=bad_utf8)['code'], 1)

    def test_symlinked_instruction_directory_is_refused_but_project_alias_is_accepted(self):
        def dirlink(box):
            (box.repo / 'elsewhere').mkdir()
            (box.repo / 'docs').symlink_to(box.repo / 'elsewhere')
        self.assertIn('Symlink instruction directory refused', self.both(self.args('preview'), prepare=dirlink)['stderr'])
        def apply_dirlink(box):
            self.rich(box)
            out = box.run(REFERENCE, self.args('preview'))
            (box.repo / 'preview.json').write_text(out.stdout)
            (box.repo / 'elsewhere').mkdir()
            shutil.rmtree(box.repo / 'docs')
            (box.repo / 'docs').symlink_to(box.repo / 'elsewhere')
        seen = self.both(self.args(*self.APPLY, '--confirm'), prepare=apply_dirlink)
        self.assertEqual(seen['code'], 1)
        def projlink(box):
            (box.root / 'alias').symlink_to(box.repo)
        seen = self.both(['project-instructions', 'preview', '--repo', '{repo}/../alias'], prepare=projlink)
        # Spec #78 L62: root aliases work; instruction-directory aliases stay refused.
        self.assertEqual(seen['code'], 0)
        self.assertEqual(json.loads(seen['stdout'])['project'], '<SANDBOX>/repo')
        self.assertEqual(seen, self.both(self.args('preview')))
        def agentslink(box):
            (box.repo/'docs').mkdir()
            (box.repo/'elsewhere').mkdir()
            (box.repo/'docs/agents').symlink_to(box.repo/'elsewhere')
        self.assertIn('Symlink instruction directory refused',
                      self.both(self.args('preview'), prepare=agentslink)['stderr'])
        self.assertEqual(self.both(['project-instructions', 'preview', '--repo', '{repo}/nope'])['stderr'].strip(),
                         'Watchdog: Select an existing project')

    def test_managed_block_conflicts_are_refused_without_writing(self):
        blocks = {
            'ambiguous': 'x\n<!-- watchdog-todo:begin -->\nx\n',
            'twice': '<!-- watchdog-todo:begin -->\n<!-- watchdog-todo:end -->\n<!-- watchdog-todo:begin -->\n<!-- watchdog-todo:end -->\n',
            'reversed': '<!-- watchdog-todo:end -->\n<!-- watchdog-todo:begin -->\n',
            'fence': '```\n<!-- watchdog-todo:begin -->\n```\n',
            'unclosed': '```\ncodigo\n',
            'unmanaged': 'Watchdog TODO instructions copiadas à mão\n',
            'outside': '<!-- watchdog-todo:begin -->\n<!-- watchdog-todo:end -->\nWatchdog TODO instructions\n',
        }
        for name, text in blocks.items():
            seen = self.both(self.args('preview'), prepare=with_files(**{'AGENTS.md': text}))
            self.assertEqual(seen['code'], 1, name)

    def test_managed_block_is_replaced_in_place(self):
        block = '<!-- watchdog-todo:begin -->\nvelha\n<!-- watchdog-todo:end -->'
        seen = self.both(self.args('preview'), prepare=with_files(**{'AGENTS.md': 'antes\n' + block + '\ndepois\n'}))
        self.assertEqual(seen['code'], 0)

    def test_usage_errors_help_and_unusual_spellings_keep_python_output(self):
        for args in (['project-instructions'], ['project-instructions', '-h'], ['project-instructions', 'bogus', '--repo', '{repo}'],
                     ['project-instructions', 'preview'], ['project-instructions', 'preview', '--repo'],
                     ['project-instructions', 'preview', '--repo={repo}'], ['project-instructions', 'preview', '--re', '{repo}'],
                     ['project-instructions', '--repo', '{repo}', 'check', '--human'],
                     ['project-instructions', 'preview', '--repo', '{repo}', '--repo', '{repo}']):
            self.both(args)

    def test_relative_repo_and_option_order(self):
        seen = self.both(['project-instructions', '--repo', '../repo', '--human', 'preview'])
        self.assertEqual(seen['code'], 0)

    def test_rust_paths_never_touch_generation_one_state_or_the_herdr_double(self):
        # DRAWERS.md TODO "Nunca faz": conhecer panes, conversas ou agentes.
        seen = self.both(self.args('check'), prepare=self.rich)
        self.assertEqual(seen['herdr'], [])


class ProjectPlanParityTests(unittest.TestCase):
    """`watchdog project-plan` (ticket T28): same contracts, same refusals, never authorizes anything."""
    def both(self, *args, **kwargs):
        return ParityTests.both(self, *args, **kwargs)

    def args(self, *extra, source='plan.json', fmt=PLAN_FORMAT):
        return ['project-plan', '--repo', '{repo}', '--source', source, '--format', fmt, *extra]

    def test_valid_plan_yields_data_only_contracts_and_authorizes_nothing(self):
        # docs/project-plans.md: output has authorized false; commands in tests are data.
        seen = self.both(self.args(), todo=PLAN_TODO, prepare=plan_file(plan_of(plan_task())))
        data = json.loads(seen['stdout'])
        self.assertIs(data['authorized'], False)
        self.assertEqual(data['contracts'][0]['tests'], ['echo não executa'])
        self.assertEqual(seen['herdr'], [])
        self.assertEqual(sorted(seen['files']), ['repo/TODO.md', 'repo/plan.json'])
        self.assertEqual(seen['files']['repo/TODO.md'], PLAN_TODO)

    def test_human_preview_and_dependencies(self):
        plan = plan_of(plan_task(PLAN_A), plan_task(PLAN_B, dependencies=[PLAN_A]))
        seen = self.both(self.args('--human'), todo=PLAN_TODO, prepare=plan_file(plan))
        self.assertIn('Dependencies: ' + PLAN_A, seen['stdout'])
        self.both(self.args(), todo=PLAN_TODO, prepare=plan_file(plan))

    def test_expected_digest(self):
        seen = self.both(self.args(), todo=PLAN_TODO, prepare=plan_file(plan_of(plan_task())))
        digest = json.loads(seen['stdout'])['source_digest']
        self.assertEqual(self.both(self.args('--expected-digest', digest), todo=PLAN_TODO,
                                   prepare=plan_file(plan_of(plan_task())))['code'], 0)
        stale = self.both(self.args('--expected-digest', '0' * 64), todo=PLAN_TODO, prepare=plan_file(plan_of(plan_task())))
        self.assertEqual(stale['code'], 1)
        self.assertIn('Stale plan source', stale['stderr'])

    def test_invalid_plans_are_refused_with_the_same_message(self):
        # Every refusal named in docs/project-plans.md.
        cases = {
            'unknown id': plan_of(plan_task('unknown')),
            'closed/absent id': plan_of(plan_task('11111111-1111-4111-8111-111111111111')),
            'duplicate id': plan_of(plan_task(), plan_task()),
            'no files': plan_of(plan_task(allowed_files=[])),
            'blank file': plan_of(plan_task(allowed_files=['  '])),
            'file not text': plan_of(plan_task(allowed_files=[3])),
            'escape': plan_of(plan_task(allowed_files=['../oops'])),
            'absolute': plan_of(plan_task(allowed_files=['/tmp/oops'])),
            'backslash': plan_of(plan_task(allowed_files=['a\\b'])),
            'dot': plan_of(plan_task(allowed_files=['.'])),
            'self cycle': plan_of(plan_task(dependencies=[PLAN_A])),
            'unknown dep': plan_of(plan_task(dependencies=['nada'])),
            'duplicate dep': plan_of(plan_task(PLAN_A, dependencies=[PLAN_B, PLAN_B]), plan_task(PLAN_B)),
            'dep not in plan': plan_of(plan_task(PLAN_A, dependencies=[PLAN_B])),
            'cycle': plan_of(plan_task(PLAN_A, dependencies=[PLAN_B]), plan_task(PLAN_B, dependencies=[PLAN_A])),
            'dep number': plan_of(plan_task(dependencies=[1])),
            'dep nested': plan_of(plan_task(dependencies=[[1]])),
            'deps not list': plan_of(plan_task(dependencies='x')),
            'no acceptance': plan_of(plan_task(acceptance=[])),
            'no tests': plan_of(plan_task(tests=[])),
            'extra key': plan_of({**plan_task(), 'extra': 1}),
            'missing key': plan_of({k: v for k, v in plan_task().items() if k != 'tests'}),
            'no tasks': plan_of(),
            'tasks not list': dict(format=PLAN_FORMAT, tasks={}),
            'task not object': plan_of(7),
            'too many tasks': plan_of(*[plan_task() for _ in range(101)]),
            'wrong format value': dict(format='other', tasks=[plan_task()]),
            'extra top key': dict(format=PLAN_FORMAT, tasks=[plan_task()], more=1),
            'list plan': [],
            'long text': plan_of(plan_task(acceptance=['x' * 501])),
            'control char': plan_of(plan_task(tests=['a\nb'])),
        }
        for name, plan in cases.items():
            seen = self.both(self.args(), todo=PLAN_TODO, prepare=plan_file(plan))
            self.assertEqual(seen['code'], 1, name)
            self.assertNotIn('Traceback', seen['stderr'], name)
            self.assertEqual(seen['stdout'], '', name)

    def test_unparseable_and_duplicate_field_documents(self):
        raws = ['not json', '', '{"format": "watchdog-plan-v1", "format": "watchdog-plan-v1", "tasks": []}',
                '{"format": "watchdog-plan-v1", "tasks": [{"id": "' + PLAN_A + '", "id": "' + PLAN_A + '"}]}',
                '\ufeff{}', '{"format": NaN}', '[1, 2',
                '{"format": "watchdog-plan-v1", "tasks": [], "\\u0066ormat": 1}']
        for raw in raws:
            seen = self.both(self.args(), todo=PLAN_TODO, prepare=plan_file(None, raw=raw))
            self.assertEqual(seen['code'], 1, raw)

    def test_wrong_format_and_todo_problems(self):
        ok = plan_file(plan_of(plan_task()))
        self.assertIn('watchdog-plan-v1', self.both(self.args(fmt='markdown'), todo=PLAN_TODO, prepare=ok)['stderr'])
        for todo in ('## Next\n- [ ] sem id\n', '---\nwatchdog_todo: 99\n---\n'):
            self.assertEqual(self.both(self.args(), todo=todo, prepare=ok)['code'], 1)
        done = PLAN_TODO.replace('- [ ] Primeira', '- [x] Primeira').replace('## Next', '## Done', 1)
        self.assertEqual(self.both(self.args(), todo=done, prepare=ok)['code'], 1)

    def test_symlink_and_non_regular_sources_are_refused_by_the_base_read(self):
        # Ticket T28 criterion 3.
        def link(box):
            (box.repo / 'real.json').write_text(json.dumps(plan_of(plan_task())))
            (box.repo / 'plan.json').symlink_to(box.repo / 'real.json')
        seen = self.both(self.args(), todo=PLAN_TODO, prepare=link)
        self.assertEqual(seen['code'], 1)
        self.assertIn('Symlink path refused', seen['stderr'])
        def dirlink(box):
            (box.repo / 'real').mkdir()
            (box.repo / 'real' / 'plan.json').write_text(json.dumps(plan_of(plan_task())))
            (box.repo / 'linked').symlink_to(box.repo / 'real')
        self.assertIn('Symlink path refused', self.both(self.args(source='linked/plan.json'), todo=PLAN_TODO, prepare=dirlink)['stderr'])
        def folder(box):
            (box.repo / 'plan.json').mkdir()
        self.assertIn('Is a directory', self.both(self.args(), todo=PLAN_TODO, prepare=folder)['stderr'])
        def fifo(box):
            os.mkfifo(box.repo / 'plan.json')
        self.assertIn('single link required', self.both(self.args(), todo=PLAN_TODO, prepare=fifo)['stderr'])
        def hardlink(box):
            (box.repo / 'a.json').write_text(json.dumps(plan_of(plan_task())))
            os.link(box.repo / 'a.json', box.repo / 'plan.json')
        self.assertIn('single link required', self.both(self.args(), todo=PLAN_TODO, prepare=hardlink)['stderr'])
        def big(box):
            (box.repo / 'plan.json').write_bytes(b' ' * (256 * 1024 + 1))
        self.assertIn('exceeds byte limit', self.both(self.args(), todo=PLAN_TODO, prepare=big)['stderr'])
        self.assertIn('No such file', self.both(self.args(source='missing.json'), todo=PLAN_TODO)['stderr'])

    def test_source_path_shapes(self):
        ok = plan_file(plan_of(plan_task()))
        for source in ('./plan.json', 'sub/../plan.json', '', '.', './', '//plan.json', 'a\x01b', 'plan.json/'):
            self.both(self.args(source=source), todo=PLAN_TODO, prepare=ok)
        self.both(['project-plan', '--repo', '{repo}/../repo', '--source', 'plan.json', '--format', PLAN_FORMAT],
                  todo=PLAN_TODO, prepare=ok)

    def test_scoped_files_must_stay_inside_and_unlinked(self):
        def link(box):
            (box.repo / 'src').symlink_to(box.root)
            (box.repo / 'plan.json').write_text(json.dumps(plan_of(plan_task(allowed_files=['src/app.py']))))
        self.assertIn('Symlink path refused', self.both(self.args(), todo=PLAN_TODO, prepare=link)['stderr'])

    def test_oversized_output_is_refused(self):
        todo = PLAN_TODO.replace('Resumo A.', 'x' * 500)
        plan = plan_of(*[plan_task(allowed_files=['f' * 480 + str(i) for i in range(100)],
                                   acceptance=['a' * 480] * 100, tests=['t' * 480] * 100) for _ in range(1)])
        self.both(self.args(), todo=todo, prepare=plan_file(plan))

    def test_usage_errors_and_unusual_spellings_keep_python_output(self):
        for args in (['project-plan'], ['project-plan', '-h'], ['project-plan', '--repo', '{repo}'],
                     ['project-plan', '--repo', '{repo}', '--source', 'plan.json'],
                     ['project-plan', '--repo={repo}', '--source', 'plan.json', '--format', PLAN_FORMAT],
                     ['project-plan', '--re', '{repo}', '--source', 'plan.json', '--format', PLAN_FORMAT],
                     ['project-plan', 'extra'], ['project-plan', '--human']):
            self.both(args, todo=PLAN_TODO)


# -- `watchdog aviso` (T30) -----------------------------------------------------------------------
# Times, nanosecond ids and background PIDs differ between two runs of the same behavior.
VOLATILE = ((re.compile(r'\b\d{10}\.\d+'), '0.0'), (re.compile(r'\.(queued|failed)\.\d{15,}\.'), r'.\1.<NS>.'),
            (re.compile(r'PID \d+'), 'PID <N>'))
READY = ['aviso', '--lider', 'w1:p1', '--pane', 'w1:p9', '--ticket', 'T30', 'pronto', '--commit', 'abc1234',
         '--testes', '12 OK', '--resumo', 'Feito']
BLOCKED = ['aviso', '--lider', 'w1:p1', '--pane', 'w1:p9', '--ticket', 'T30', 'BLOQUEIO', '--duvida', 'Qual aceite?']
READY_TEXT = '[T30 · painel w1:p9] T30 pronto: commit abc1234, testes 12 OK. Feito'
BLOCKED_TEXT = '[T30 · painel w1:p9] BLOQUEIO: Qual aceite?'
HOLD = ('import sys\nfrom watchdog_app.pane_delivery import pane_lock\n'
        'with pane_lock(sys.argv[1]):\n    print("held", flush=True)\n    sys.stdin.read()\n')
PROBE = ('import sys,time\nfrom watchdog_app.pane_delivery import pane_lock, send, DeliveryPending\n'
         'try:\n    with pane_lock(sys.argv[1], deadline=time.monotonic()+1): print("free")\n'
         'except DeliveryPending: print("busy")\n'
         'try:\n    send(sys.argv[1], "outro", timeout=1, background=False); print("sent")\n'
         'except DeliveryPending: print("queued")\n')
PYTHON_PATH = dict(PYTHONPATH=str(ROOT))


def observe_aviso(box, p=None, **extra):
    """Everything observable, except what is not deterministic: Herdr reads (polling) and clocks."""
    calls = [c['args'] for c in box.herdr.calls()
             if c['via'] == 'cli' and c['args'][:2] not in (['agent', 'get'], ['agent', 'read'])]
    pane = box.herdr.pane('w1:p1')
    seen = dict(stdout=box.norm(p.stdout) if p else '', stderr=box.norm(p.stderr) if p else '',
                code=p.returncode if p else None, files=box.files(), calls=calls,
                submitted=pane['submitted'], draft=pane['draft'], keys=pane.get('keys', []), **extra)
    text = RANDOM.sub('<RANDOM>', json.dumps(seen))
    for pattern, replacement in VOLATILE:
        text = pattern.sub(replacement, text)
    return json.loads(text)


def verbs(seen):
    return [' '.join(call[:2]) for call in seen['calls']]


class AvisoParityTests(unittest.TestCase):
    """`watchdog aviso … pronto|BLOQUEIO` against the Herdr double (spec #49 stories 22 to 25; docs/dispatch.md).

    Each case runs the Python reference and the subject, side by side and each in its own sandbox,
    and compares stdout, stderr, exit code, state files and the Herdr mutations (`pane send-text`,
    `pane send-keys`). The polling reads (`agent get`, `agent read`) are left out because their count
    depends on timing. The cases with a 30 s wait are slow (about 35 s each).
    """

    def twin(self, scenario, **options):
        boxes = {}
        for name, binary in (('reference', REFERENCE), ('subject', SUBJECT)):
            box = Sandbox(**options)
            self.addCleanup(box.close)
            boxes[name] = (box, binary)
        seen, failures = {}, []

        def work(name):
            try:
                seen[name] = scenario(*boxes[name])
            except BaseException as error:  # reported on the main thread
                failures.append(error)
        threads = [threading.Thread(target=work, args=(name,)) for name in boxes]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        if failures:
            raise failures[0]
        self.assertEqual(seen['subject'], seen['reference'])
        return seen['subject']

    @staticmethod
    def plain(args):
        def scenario(box, binary):
            p = box.run(binary, args)
            box.reap()
            return observe_aviso(box, p)
        return scenario

    # -- story 22: wait for an empty composer, paste, check, Enter, confirm consumption ----------
    def test_ready_notice_is_pasted_whole_submitted_and_consumed(self):
        # docs/dispatch.md (aviso): one message, pasted and confirmed before Enter; spec #49 story 22.
        seen = self.twin(self.plain(READY))
        self.assertEqual((seen['code'], seen['stdout'], seen['stderr']), (0, '', ''))
        self.assertEqual(seen['submitted'], [READY_TEXT])
        self.assertEqual(seen['calls'], [['pane', 'send-text', 'w1:p1', READY_TEXT], ['pane', 'send-keys', 'w1:p1', 'Enter']])
        self.assertEqual([f for f in seen['files'] if f.endswith('.pending.json') or '.queued.' in f], [],
                         'a consumed delivery leaves no record behind')

    def test_blocker_notice_text(self):
        seen = self.twin(self.plain(BLOCKED))
        self.assertEqual(seen['submitted'], [BLOCKED_TEXT])
        self.assertEqual(seen['code'], 0)

    def test_notice_goes_to_the_named_session(self):
        seen = self.twin(self.plain(['aviso', '--session', 'alpha'] + READY[1:]))
        self.assertEqual(seen['code'], 0)
        self.assertEqual(seen['submitted'], [READY_TEXT])

    def test_human_draft_is_kept_until_it_is_cleared_and_then_the_notice_goes(self):
        # Entrega "never does": overwrite a person's draft; spec #49 story 22 (waits for an empty composer).
        def scenario(box, binary):
            box.herdr.set_draft('w1:p1', 'rascunho humano\nsegunda linha')
            p = box.start(binary, READY)
            time.sleep(1.5)
            self.assertIsNone(p.poll(), 'still waiting for the person')
            self.assertEqual(box.herdr.pane('w1:p1')['draft'], 'rascunho humano\nsegunda linha')
            self.assertFalse([c for c in box.herdr.calls() if c['args'][:2] == ['pane', 'send-text']])
            box.herdr.set_draft('w1:p1', '')
            out, err = p.communicate(timeout=30)
            p.stdout, p.stderr = None, None
            done = subprocess.CompletedProcess(p.args, p.returncode, out, err)
            box.reap()
            return observe_aviso(box, done)
        seen = self.twin(scenario)
        self.assertEqual((seen['code'], seen['submitted']), (0, [READY_TEXT]))

    # -- registry mark ------------------------------------------------------------------------
    def registry_scenario(self, box, binary):
        (box.repo / 'sub').mkdir()
        registry = box.repo / '.watchdog/executors.json'
        registry.parent.mkdir()
        project = str(box.repo.resolve())
        registry.write_text(json.dumps(dict(version=1, project=project, executors=[
            dict(group='g', ticket='T30', pane='w1:p9', blocked=dict(reason='antigo', at=1.5), notes='mantido',
                 state='failed', operation='contract', error='old opening'),
            dict(group='g', ticket='T31', pane='w1:p8')]), indent=2))
        marks = []
        for args in (BLOCKED, READY, ['aviso', '--lider', 'w1:p1', '--pane', 'w1:p7', '--ticket', 'T99'] + READY[7:]):
            p = box.run(binary, args, cwd=box.repo / 'sub')
            marks.append(json.loads(registry.read_text()))
            self.assertEqual(p.returncode, 0, p.stderr)
        box.reap()
        done = subprocess.CompletedProcess([], 0, '', '')
        return observe_aviso(box, done, marks=json.loads(box.norm(json.dumps(marks))))

    def test_executor_registry_is_marked_blocked_by_bloqueio_and_ready_by_pronto(self):
        # spec #21 L33 (via leader_kit.mark_notice): BLOQUEIO marks blocked, `pronto` clears it and marks ready;
        # an executor that is not in the registry changes nothing. Spec #49 story 22.
        seen = self.twin(self.registry_scenario)
        blocked, ready, unknown = seen['marks']
        first = blocked['executors'][0]
        self.assertEqual(first['blocked']['reason'], 'Qual aceite?')
        self.assertEqual(first['notes'], 'mantido')
        # #93 L24,35: either notice proves arrival and archives the opening error.
        self.assertEqual(first['state'], 'ready')
        self.assertNotIn('error', first)
        self.assertEqual(first['error_history'], ['old opening'])
        self.assertNotIn('ready', first)
        self.assertEqual(blocked['executors'][1], dict(group='g', ticket='T31', pane='w1:p8'))
        self.assertNotIn('blocked', ready['executors'][0])
        self.assertEqual(ready['executors'][0]['ready']['commit'], 'abc1234')
        self.assertEqual(unknown, ready)

    def test_registry_of_another_project_is_left_alone_and_the_notice_still_goes(self):
        def scenario(box, binary):
            registry = box.repo / '.watchdog/executors.json'
            registry.parent.mkdir()
            before = json.dumps(dict(version=1, project='/outro', executors=[dict(ticket='T30', pane='w1:p9')]))
            registry.write_text(before)
            p = box.run(binary, BLOCKED, cwd=box.repo)
            self.assertEqual(registry.read_text(), before)
            box.reap()
            return observe_aviso(box, p)
        seen = self.twin(scenario)
        self.assertEqual((seen['code'], seen['submitted']), (0, [BLOCKED_TEXT]))

    # -- no Tab: the key is Enter for every harness (docs/composer-captures.md, T43) ------------------

    def test_idle_codex_and_busy_claude_never_get_tab(self):
        for agent, status in (('codex', 'idle'), ('claude', 'working')):
            with self.subTest(agent=agent, status=status):
                def scenario(box, binary):
                    box.herdr.update_pane('w1:p1', agent=agent, agent_status=status)
                    p = box.run(binary, READY)
                    box.reap()
                    return observe_aviso(box, p)
                seen = self.twin(scenario)
                self.assertEqual((seen['code'], seen['keys']), (0, ['Enter']))

    # -- argument shapes only the Python decides -----------------------------------------------------
    def test_usage_errors_help_and_unusual_spellings_keep_python_output(self):
        for args in (['aviso'], ['aviso', '--lider', 'a'], READY[:7], READY[:-2],
                     ['aviso', '--lider', 'w1:p1', '--pane', 'w1:p9', '--ticket', ' ', 'BLOQUEIO', '--duvida', 'x'],
                     READY + ['extra'], ['aviso', 'bogus']):
            with self.subTest(args=args):
                seen = self.twin(self.plain(args))
                self.assertEqual(seen['code'], 2)
                self.assertEqual(verbs(seen), [], 'a rejected invocation never touches Herdr')
        seen = self.twin(self.plain(['aviso', '-h']))
        self.assertEqual((seen['code'], seen['stdout'].startswith('usage: ')), (0, True))

    def test_spellings_only_argparse_accepts_still_deliver_the_same_way(self):
        # `--opcao=valor` and abbreviations are valid for argparse: the binary leaves them to the Python.
        for args in (['aviso', '--lider=w1:p1'] + READY[3:], ['aviso', '--lid', 'w1:p1'] + READY[3:]):
            with self.subTest(args=args):
                seen = self.twin(self.plain(args))
                self.assertEqual((seen['code'], seen['submitted']), (0, [READY_TEXT]))

    # -- story 23: after 30 s the command exits 2 and exactly one copy arrives later -------------------
    @unittest.skipIf(os.environ.get('WATCHDOG_SKIP_SLOW'), 'slow: waits the 30 s of the contract')
    def test_draft_still_there_after_30_seconds_exits_2_and_exactly_one_copy_arrives_later(self):
        # spec #49 story 23; DRAWERS.md Entrega, test A/B: "após 30 s sai com código 2 e uma única cópia chega depois".
        def scenario(box, binary):
            box.herdr.set_draft('w1:p1', 'rascunho humano')
            started = time.monotonic()
            p = box.run(binary, READY, timeout=90)
            self.assertGreaterEqual(time.monotonic() - started, 29)
            self.assertEqual(p.returncode, 2, p.stderr)
            self.assertEqual(box.herdr.pane('w1:p1')['draft'], 'rascunho humano')
            self.assertFalse([c for c in box.herdr.calls() if c['args'][:2] == ['pane', 'send-text']])
            box.herdr.set_draft('w1:p1', '')  # the person is done: the background copy goes now
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline and not (
                    box.herdr.pane('w1:p1')['submitted'] and not list((box.root / 'state').rglob('*.pending.json'))):
                time.sleep(.1)
            time.sleep(1.5)  # nothing may arrive twice
            box.reap()
            return observe_aviso(box, p)
        seen = self.twin(scenario)
        self.assertEqual(seen['code'], 2)
        self.assertIn('Entrega guardada, aguardando confirmação em', seen['stderr'])
        self.assertIn('espera em segundo plano PID', seen['stderr'])
        self.assertTrue(seen['stderr'].rstrip().endswith('; não reenvie o aviso.'))
        self.assertEqual(seen['submitted'], [READY_TEXT])
        self.assertEqual(verbs(seen), ['pane send-text', 'pane send-keys'])

    @unittest.skipIf(os.environ.get('WATCHDOG_SKIP_SLOW'), 'slow: waits the 30 s of the contract')
    def test_a_record_left_by_one_implementation_is_finished_by_the_other(self):
        # spec #49 story 23 + Testing Decisions (interop): the saved `*.pending.json` is the same record in both.
        def leave(binary):
            box = Sandbox()
            self.addCleanup(box.close)
            box.herdr.set_draft('w1:p1', 'rascunho humano')
            p = box.run(binary, READY, timeout=90)
            self.assertEqual(p.returncode, 2, p.stderr)
            box.reap()  # the writer's own watcher goes away; the other implementation takes over
            record, = (box.root / 'state/herdr-watchdog/pane-locks').glob('*.pending.json')
            box.herdr.set_draft('w1:p1', '')
            return box, record

        def finish(box, argv, label):
            p = subprocess.run(argv, capture_output=True, text=True, env=dict(box.env, **PYTHON_PATH), cwd=ROOT, timeout=60)
            self.assertEqual(p.returncode, 0, label + p.stderr)
            self.assertEqual(box.herdr.pane('w1:p1')['submitted'], [READY_TEXT], label)
            self.assertEqual([c['args'][:2] for c in box.herdr.calls() if c['args'][:1] == ['pane']],
                             [['pane', 'send-text'], ['pane', 'send-keys']], label)

        failures = []

        def rust_record_python_resumes():
            try:
                box, record = leave(SUBJECT)
                finish(box, [sys.executable, '-m', 'watchdog_app.pane_delivery', 'resume', str(record)], 'python resume: ')
            except BaseException as error:
                failures.append(error)

        def python_record_rust_watches():
            try:
                box, record = leave(REFERENCE)
                if SUBJECT == REFERENCE:
                    return  # the hidden watcher command only exists in the binary
                finish(box, [SUBJECT, '__entrega-watch', str(record)], 'rust watch: ')
            except BaseException as error:
                failures.append(error)
        threads = [threading.Thread(target=f) for f in (rust_record_python_resumes, python_record_rust_watches)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        if failures:
            raise failures[0]

    # -- story 25: lock interop ---------------------------------------------------------------------
    def test_a_lock_held_by_python_makes_the_subject_wait(self):
        # spec #49 story 25 + DRAWERS.md Base, test A/B: a lock held by Python makes Rust wait.
        box = Sandbox()
        self.addCleanup(box.close)
        holder = subprocess.Popen([sys.executable, '-c', HOLD, 'w1:p1'], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  text=True, env=dict(box.env, **PYTHON_PATH), cwd=ROOT)
        self.addCleanup(holder.kill)
        self.assertEqual(holder.stdout.readline().strip(), 'held')
        p = box.start(SUBJECT, READY)
        time.sleep(1.5)
        self.assertIsNone(p.poll(), 'waiting for the lock')
        self.assertFalse([c for c in box.herdr.calls() if c['args'][:1] == ['pane']], 'no input while the lock is held')
        self.assertTrue(list((box.root / 'state/herdr-watchdog/pane-locks').glob('*.queued.*.json')), 'saved before waiting')
        holder.stdin.close()
        holder.wait(timeout=10)
        out, err = p.communicate(timeout=30)
        self.assertEqual((p.returncode, err), (0, ''))
        self.assertEqual(box.herdr.pane('w1:p1')['submitted'], [READY_TEXT])

    def test_a_lock_held_by_the_subject_makes_python_wait(self):
        # spec #49 story 25: the reverse. The subject holds the pane lock while it waits for a person's draft.
        box = Sandbox()
        self.addCleanup(box.close)
        box.herdr.set_draft('w1:p1', 'rascunho humano')
        p = box.start(SUBJECT, READY)
        self.addCleanup(p.kill)
        locks = box.root / 'state/herdr-watchdog/pane-locks'
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and not list(locks.glob('*.pending.json')):
            time.sleep(.05)
        self.assertTrue(list(locks.glob('*.pending.json')), 'the subject claimed the pane')
        probe = subprocess.run([sys.executable, '-c', PROBE, 'w1:p1'], capture_output=True, text=True,
                               env=dict(box.env, **PYTHON_PATH), cwd=ROOT, timeout=30)
        self.assertEqual(probe.stdout.split(), ['busy', 'queued'], probe.stderr)
        self.assertEqual([c['args'][:2] for c in box.herdr.calls() if c['args'][:1] == ['pane']], [])
        p.kill()
        p.wait()
        box.reap()
        again = subprocess.run([sys.executable, '-c', PROBE.split('try:\n    send')[0], 'w1:p1'], capture_output=True,
                               text=True, env=dict(box.env, **PYTHON_PATH), cwd=ROOT, timeout=30)
        self.assertEqual(again.stdout.split(), ['free'], again.stderr)


BEGIN_RELINK = """
import sys
from pathlib import Path
from types import SimpleNamespace
from watchdog_app import bindings, relink
from watchdog_app.store import Store
repo, pane = Path(sys.argv[1]).resolve(), sys.argv[2]
found = bindings.discover(repo)
old = next((b for b in found[0] if b.pane == pane), None)
if old is None:
    raise SystemExit("no candidate: %r" % (found,))
store = Store()
store.save(old, store.load(old, repo))
session = SimpleNamespace(binding=old, file=store.root / (old.key + '.json'), repo=repo, runtime=bindings.engine())
print(relink.begin(session, old))
"""
TIME = re.compile(r'\b1\d{9}\.\d+\b')
NANOS = re.compile(r'\b\d{19}\b')


class ReligarParityTests(unittest.TestCase):
    """`watchdog religar <ref>` (T34; spec #49 story 27): same outcome, files and Herdr calls as the Python.

    The request is opened by the Python (`relink.begin`), which is the Identity side of the split;
    the marker comes back from the pane and the transcript. Each case runs the reference and the
    subject, each in its own sandbox with its own fake Codex process, and compares everything.
    """
    OLD = '0aaaaaaa-0000-4000-8000-000000000001'
    NEW = '12345678-1234-4234-8234-123456789abc'
    PANE = 'wR:x1'

    def build(self, *, history_marker=True, screen_marker=True, stuck=False, other_pane_with_marker=False, starter=None,
              transcript_lines=()):
        box = Sandbox()
        self.addCleanup(box.close)
        box.herdr.state['panes'] = []
        box.herdr._write()
        agent = box.agent('codex', self.PANE, self.OLD)
        env = dict(box.env, PYTHONPATH=os.pathsep.join([str(ROOT), str(FAKE_PSUTIL)]))
        (agent.account / 'skills/religar').mkdir(parents=True)
        (agent.account / 'skills/religar/SKILL.md').write_text('religar')
        if starter:  # the Rust side opens the request (Despacho `start`, which asks the Identity for it)
            begun = subprocess.run([starter, str(box.repo), self.PANE], env=box.env, cwd=ROOT, capture_output=True,
                                   text=True, timeout=60)
        else:
            begun = subprocess.run([sys.executable, '-c', BEGIN_RELINK, str(box.repo), self.PANE], env=env, cwd=ROOT,
                                   capture_output=True, text=True, timeout=60)
        self.assertEqual(begun.returncode, 0, begun.stderr)
        ref = begun.stdout.strip()
        history = agent.account / 'sessions/2026/11/30' / ('rollout-2026-11-30T10-00-00-' + self.NEW + '.jsonl')
        history.parent.mkdir(parents=True, exist_ok=True)
        from datetime import datetime, timezone
        rows = [{'type': 'session_meta', 'payload': {'id': self.NEW, 'cwd': str(box.repo)}},
                {'type': 'response_item', 'timestamp': datetime.now(timezone.utc).isoformat(),
                 'payload': {'type': 'message', 'role': 'assistant', 'phase': 'commentary',
                             'content': [{'type': 'output_text',
                                          'text': 'LU-' + ref if history_marker else 'sem marcador'}]}}]
        history.write_text(''.join(json.dumps(r) + '\n' for r in rows) + ''.join(l + '\n' for l in transcript_lines))
        if screen_marker:
            box.herdr.set_screen(self.PANE, 'LU-' + ref)
        if other_pane_with_marker:
            box.herdr.add_pane('wR:x2', terminal_id='T-x2', agent='codex', session='other', screen='LU-' + ref)
        if stuck:
            box.herdr.ignore_session_report()
        box.herdr.clear_calls()
        box.env.update(PYTHONPATH=env['PYTHONPATH'], CODEX_THREAD_ID=self.NEW)
        return box, agent, ref

    def normalized(self, box, agent, p, ref):
        started = (Path('/proc') / str(agent.pid) / 'stat').read_text().split(') ', 1)[1].split()[19]

        def clean(text):
            text = box.norm(text).replace(ref, '<REF>')
            text = re.sub(r'\b%d\b' % agent.pid, '999999', text)
            text = text.replace('"started": "%s"' % started, '"started": "<STARTED>"')
            text = TIME.sub('0.0', NANOS.sub('0', text))
            return RANDOM.sub('<RANDOM>', text)
        files = sorted((clean(name), clean(content)) for name, content in box.files().items())
        calls = [clean(json.dumps(c['args'])) for c in box.herdr.calls() if c['via'] == 'cli']
        return dict(stdout=clean(p.stdout), stderr=clean(p.stderr), code=p.returncode, files=files, calls=calls)

    def both(self, args=None, **options):
        seen = []
        for binary in (REFERENCE, SUBJECT):
            box, agent, ref = self.build(**options)
            if binary != REFERENCE:
                box.env['WATCHDOG_PY_ENTRY'] = '/nonexistent'  # served by the binary itself, never forwarded
            argv = [a.replace('<REF>', ref) for a in (args or ['religar', '<REF>'])]
            p = box.run(binary, argv, cwd=ROOT)
            seen.append((self.normalized(box, agent, p, ref), box, ref))
            agent.close()  # the next sandbox reuses the pane id; two live processes would be ambiguous
        (reference, _, _), (subject, box, ref) = seen
        self.assertEqual(subject, reference)
        return subject

    @staticmethod
    def verbs(seen):
        return [' '.join(json.loads(c)[:2]) for c in seen['calls']]

    def test_confirmed_when_the_marker_comes_back_and_the_leader_follows_to_the_new_session(self):
        # spec #49 story 27; docs: the link follows the leader to the new conversation in the same pane.
        seen = self.both()
        self.assertEqual((seen['code'], seen['stderr']), (0, ''))
        self.assertEqual(seen['stdout'], 'Líder ligado · wR:x1 · 12345678\n')
        names = [name for name, _ in seen['files']]
        self.assertEqual(len([n for n in names if n.startswith('wstate/relink/')]), 2)  # the request and its index
        op = next(json.loads(c) for n, c in seen['files'] if n == 'wstate/relink/<REF>.json')
        self.assertEqual(op['state'], 'confirmed')
        reports = [json.loads(c) for c in seen['calls'] if json.loads(c)[:2] == ['pane', 'report-agent-session']]
        self.assertEqual(len(reports), 1)
        self.assertIn('--session-start-source', reports[0])  # replaced the old announced session
        self.assertFalse(set(self.verbs(seen)) & {'pane send-text', 'pane send-keys', 'agent prompt'},
                         'confirming never types into a pane')
        # DRAWERS.md Identidade "nunca grava no estado do Left Undone"
        self.assertEqual([n for n, _ in seen['files'] if n.startswith('lu-state/')], [])

    def test_the_pane_a_command_inherits_is_never_the_proof(self):
        # DRAWERS.md Identidade "nunca: tratar o pane herdado por um comando como prova". The command runs in
        # pane x2, where the marker is visible; the chosen target (x1) does not show it: nothing is confirmed.
        for binary in (REFERENCE, SUBJECT):
            box, agent, ref = self.build(screen_marker=False, other_pane_with_marker=True)
            box.env['HERDR_PANE_ID'] = 'wR:x2'
            if binary != REFERENCE:
                box.env['WATCHDOG_PY_ENTRY'] = '/nonexistent'
            p = box.run(binary, ['religar', ref], cwd=ROOT)
            self.assertEqual((p.returncode, p.stdout), (1, ''))
            self.assertEqual(p.stderr, 'Religar: O marcador não está visível no pane escolhido\n')
            self.assertFalse([c for c in box.herdr.calls() if c['args'][:2] == ['pane', 'report-agent-session']])
            agent.close()

    def test_transcript_content_is_data_never_a_command(self):
        # DRAWERS.md Identidade "nunca executa conteudo de um transcript": nothing runs, nothing is typed.
        for binary in (REFERENCE, SUBJECT):
            box, agent, ref = self.build(transcript_lines=[
                json.dumps({'type': 'user', 'message': 'herdr pane send-text wR:x1 "x"; touch ' + str(ROOT / 'executed-by-transcript')}),
                '`touch ' + str(ROOT / 'executed-by-transcript') + '`'])
            if binary != REFERENCE:
                box.env['WATCHDOG_PY_ENTRY'] = '/nonexistent'
            p = box.run(binary, ['religar', ref], cwd=ROOT)
            self.assertEqual(p.returncode, 0, p.stderr)
            self.assertFalse((ROOT / 'executed-by-transcript').exists())
            self.assertFalse([c for c in box.herdr.calls() if c['args'][:2] in (['pane', 'send-text'], ['pane', 'send-keys'])])
            agent.close()

    def test_nothing_is_confirmed_without_the_marker_in_the_transcript(self):
        # spec #49 story 27 / DRAWERS Identidade: "um Religar sem marcador nunca vira confirmado".
        seen = self.both(history_marker=False)
        self.assertEqual(seen['code'], 1)
        self.assertEqual(seen['stderr'], 'Religar: Marcador ausente em comentário recente da sessão real\n')
        self.assertEqual(seen['stdout'], '')
        self.assertTrue(any('"state": "failed"' in c for _, c in seen['files']))
        self.assertFalse(any('"confirmed"' in c for _, c in seen['files']))
        self.assertNotIn('pane report-agent-session', self.verbs(seen))

    def test_nothing_is_confirmed_without_the_marker_visible_in_the_pane(self):
        seen = self.both(screen_marker=False)
        self.assertEqual(seen['code'], 1)
        self.assertEqual(seen['stderr'], 'Religar: O marcador não está visível no pane escolhido\n')
        self.assertNotIn('pane report-agent-session', self.verbs(seen))

    def test_a_marker_visible_in_two_codex_panes_is_ambiguous(self):
        seen = self.both(other_pane_with_marker=True)
        self.assertEqual(seen['code'], 1)
        self.assertIn('Marcador ambíguo', seen['stderr'])
        self.assertNotIn('pane report-agent-session', self.verbs(seen))

    def test_failed_when_the_native_registry_keeps_announcing_the_old_session(self):
        seen = self.both(stuck=True)
        self.assertEqual(seen['code'], 1)
        self.assertEqual(seen['stderr'], 'Religar: O registro nativo ainda não anuncia a sessão comprovada\n')
        self.assertTrue(any('"state": "failed"' in c for _, c in seen['files']))
        self.assertFalse(any('ownership' in c for n, c in seen['files'] if n.startswith('state/')))

    def test_cancelled_and_repeated_commands(self):
        # A cancelled attempt rejects the late proof; a confirmed one answers again without touching anything.
        seen = []
        for binary in (REFERENCE, SUBJECT):
            box, agent, ref = self.build()
            if binary != REFERENCE:
                box.env['WATCHDOG_PY_ENTRY'] = '/nonexistent'
            cancel = subprocess.run([sys.executable, '-c', 'import sys\nfrom watchdog_app import relink\nrelink.cancel(sys.argv[1])', ref],
                                    env=box.env, cwd=ROOT, capture_output=True, text=True)
            self.assertEqual(cancel.returncode, 0, cancel.stderr)
            box.herdr.clear_calls()
            seen.append(self.normalized(box, agent, box.run(binary, ['religar', ref], cwd=ROOT), ref))
            agent.close()
        self.assertEqual(seen[1], seen[0])
        self.assertEqual((seen[1]['code'], seen[1]['stderr']), (1, 'Religar: Tentativa de Religar encerrada ou substituída\n'))
        self.assertEqual(seen[1]['calls'], [])

    def test_a_confirmed_religar_answers_again_without_new_calls(self):
        for binary in (REFERENCE, SUBJECT):
            box, agent, ref = self.build()
            if binary != REFERENCE:
                box.env['WATCHDOG_PY_ENTRY'] = '/nonexistent'
            first = box.run(binary, ['religar', ref], cwd=ROOT)
            self.assertEqual(first.returncode, 0, first.stderr)
            before = (box.files(), len(box.herdr.calls()))
            again = box.run(binary, ['religar', ref], cwd=ROOT)
            self.assertEqual((again.returncode, again.stdout), (0, first.stdout))
            self.assertEqual((box.files(), len(box.herdr.calls())), before)
            agent.close()

    def test_invalid_and_unknown_references_are_refused(self):
        seen = self.both(['religar', 'not-a-reference'])
        self.assertEqual((seen['code'], seen['stderr']), (1, 'Religar: Referência de Religar inválida\n'))
        self.assertEqual(seen['calls'], [])
        seen = self.both(['religar', 'f' * 32])
        self.assertEqual(seen['code'], 1)
        self.assertEqual(seen['stderr'], "Religar: [Errno 2] No such file or directory: '<SANDBOX>/wstate/relink/<RANDOM>.json'\n")
        self.assertEqual(seen['calls'], [])

    def test_a_religar_started_by_rust_is_confirmed_by_python_and_the_reverse_is_the_default_case(self):
        # issue #58: "A Religar started by Python can be confirmed by Rust, and the reverse". Every other case
        # here is the first direction (Python begins, SUBJECT confirms); this one is Rust begins, Python confirms.
        helper = Path(SUBJECT).parent / 'examples' / 'relink_begin'
        if SUBJECT == REFERENCE or not helper.exists():
            self.skipTest('needs the Rust binary and its examples (cargo test builds them)')
        box, agent, ref = self.build(starter=str(helper))
        record = json.loads((box.root / 'wstate/relink' / (ref + '.json')).read_text())
        self.assertEqual(record['state'], 'pending')
        self.assertEqual(json.loads((box.root / 'wstate/relink-deliveries' / (ref + '.json')).read_text())['state'], 'waiting')
        self.assertEqual([c['args'][:2] for c in box.herdr.calls() if c['args'][:2] in (['pane', 'send-text'], ['pane', 'send-keys'])], [])
        p = box.run(REFERENCE, ['religar', ref], cwd=ROOT)
        self.assertEqual((p.returncode, p.stderr, p.stdout), (0, '', 'Líder ligado · wR:x1 · 12345678\n'))
        confirmed = json.loads((box.root / 'wstate/relink' / (ref + '.json')).read_text())
        self.assertEqual(confirmed['state'], 'confirmed')
        agent.close()  # the next sandbox reuses the pane id
        # the record the Rust side wrote has the same fields, in the same order, as the one the Python writes
        other, other_agent, other_ref = self.build()
        python_record = json.loads((other.root / 'wstate/relink' / (other_ref + '.json')).read_text())
        self.assertEqual(list(record), list(python_record))
        self.assertEqual(list(record['candidate']), list(python_record['candidate']))
        self.assertEqual(list(record['sources']), list(python_record['sources']))

    def test_arguments_the_binary_does_not_parse_go_to_argparse(self):
        box, agent, ref = self.build()
        for args in (['religar'], ['religar', '--help'], ['religar', 'a', 'b'], ['religar', '--bogus']):
            seen = []
            for binary in (REFERENCE, SUBJECT):
                p = box.run(binary, args, cwd=ROOT)
                seen.append((p.stdout, p.stderr, p.returncode))
            self.assertEqual(seen[1], seen[0], args)


class ArtifactsParityTests(unittest.TestCase):
    """`watchdog artifacts` (T35): the Curador lists files created by successful tools of the verified conversation.

    Spec #49 line 57 (story 11: Artifacts keeps listing files created by successful tools of the linked
    conversation) and line 95 (Curador: `artifacts` receives the conversation verified by the Identidade and
    returns the list). Each case runs the Python reference and the subject in the SAME sandbox.
    """

    def box(self, lines=(), **options):
        box = Sandbox(**options)
        box.herdr.state['panes'] = []
        box.herdr._write()
        self.addCleanup(box.close)
        box.codex = box.agent('codex', 'wT35:x1', 'x3535353-cccc', transcript_lines=list(lines))
        return box

    @staticmethod
    def patch(call_id, text, ok=True):
        return [json.dumps({'type': 'response_item', 'payload': {'type': 'custom_tool_call', 'name': 'apply_patch',
                                                                 'call_id': call_id, 'input': text}}),
                json.dumps({'type': 'response_item', 'payload': {'type': 'custom_tool_call_output', 'call_id': call_id,
                                                                 'output': 'Success. Updated the following files:\n' if ok
                                                                 else 'Failed to apply patch'}})]

    def binding_file(self, box, **changes):
        out = box.run(REFERENCE, ['status', '--repo', '{repo}', '--pane', 'wT35:x1'])
        data = {'version': 1, 'repo': str(box.repo.resolve()), 'binding': json.loads(out.stdout)['binding']}
        data.update(changes)
        file = box.root / 'wstate' / 'panel.json'
        file.parent.mkdir(exist_ok=True)
        file.write_text(json.dumps(data))
        return file

    def both(self, box, args=None, file=None):
        file = file or self.binding_file(box)
        args = ['artifacts', '--repo', '{repo}', '--binding-file', str(file)] if args is None else args
        seen = []
        for binary in (REFERENCE, SUBJECT):
            box.herdr.clear_calls()
            seen.append(box.observe(box.run(binary, args)))
        reference, subject = seen
        self.assertEqual(subject, reference)
        return subject

    def test_lists_files_of_successful_patches_with_digest_and_evidence(self):
        box = self.box(self.patch('c1', '*** Begin Patch\n*** Add File: a.txt\n+hello\n*** End Patch'))
        (box.repo / 'a.txt').write_text('hello\n')
        seen = self.both(box)
        data = json.loads(seen['stdout'])
        self.assertEqual(seen['code'], 0)
        entry = data['artifacts'][0]
        self.assertEqual((entry['path'], entry['state'], entry['summary']), ('a.txt', 'present', 'add file · present'))
        self.assertEqual(entry['digest'], hashlib.sha256(b'hello\n').hexdigest())
        self.assertEqual(entry['provenance'], 'successful-tool-path; current-bytes-unproven')
        self.assertTrue(all(r.startswith('byte:') for r in entry['evidence']))

    def test_the_binary_serves_it_without_python(self):
        # With Python made unavailable, a Rust binary still answers (T35: served from Rust, not forwarded).
        if SUBJECT == REFERENCE:
            self.skipTest('needs the Rust binary')
        box = self.box(self.patch('c1', '*** Add File: a.txt'))
        (box.repo / 'a.txt').write_text('a')
        file = self.binding_file(box)
        args = ['artifacts', '--repo', '{repo}', '--binding-file', str(file)]
        expected = box.run(REFERENCE, args)
        box.env['WATCHDOG_PYTHON'] = '/bin/false'
        got = box.run(SUBJECT, args)
        self.assertEqual((got.returncode, got.stdout, got.stderr), (0, expected.stdout, ''))
        self.assertIn('a.txt', got.stdout)

    def test_a_file_touched_by_a_failed_tool_is_not_listed(self):
        # T35 acceptance; DRAWERS.md Curador "nunca atribui arquivo a ferramenta que falhou".
        box = self.box(self.patch('c1', '*** Add File: failed.txt', ok=False) + self.patch('c2', '*** Add File: ok.txt'))
        (box.repo / 'failed.txt').write_text('x')
        (box.repo / 'ok.txt').write_text('y')
        seen = self.both(box)
        self.assertEqual([a['path'] for a in json.loads(seen['stdout'])['artifacts']], ['ok.txt'])

    def test_paths_outside_the_project_symlinks_and_git_only_changes_are_not_attributed(self):
        box = self.box()
        (box.repo / 'real').write_text('a')
        (box.repo / 'link').symlink_to('/etc/passwd')
        (box.repo / 'human').write_text('edited by a person')
        text = '\n'.join(['*** Add File: ../out', '*** Add File: link', '*** Add File: ' + str(box.root / 'elsewhere'),
                          '*** Add File: sub/../x', '*** Add File: real'])
        box.codex.history.write_text(box.codex.history.read_text() + '\n'.join(self.patch('c1', text)) + '\n')
        seen = self.both(box)
        self.assertEqual([a['path'] for a in json.loads(seen['stdout'])['artifacts']], ['real'])

    def test_rename_delete_missing_and_directory_states(self):
        box = self.box(self.patch('c1', '*** Update File: old\n*** Move to: new\n*** Delete File: gone\n*** Add File: dir\n'
                                  '*** Add File: ./dot//slash.txt\n*** Add File: /' + 'x' * 1))
        (box.repo / 'new').write_text('renamed')
        (box.repo / 'dir').mkdir()
        (box.repo / 'dot').mkdir()
        (box.repo / 'dot' / 'slash.txt').write_text('s')
        data = json.loads(self.both(box)['stdout'])
        states = {a['path']: a['state'] for a in data['artifacts']}
        self.assertEqual(states, {'old': 'missing', 'new': 'present', 'gone': 'missing', 'dir': 'unavailable',
                                  'dot/slash.txt': 'present'})

    def test_exact_exec_wrapper_is_attributed_and_arbitrary_javascript_is_not(self):
        code = 'text(await tools.apply_patch(' + json.dumps('*** Add File: wrapped.txt') + '));'
        def rows(source):
            return [json.dumps({'type': 'response_item', 'payload': {'type': 'custom_tool_call', 'name': 'exec', 'call_id': 'e', 'input': source}}),
                    json.dumps({'type': 'response_item', 'payload': {'type': 'custom_tool_call_output', 'call_id': 'e', 'output': 'Script completed\nOutput:\n{}'}})]
        box = self.box(rows(code) + rows(code.replace('wrapped', 'other') + 'text("fabricated success");'))
        (box.repo / 'wrapped.txt').write_text('w')
        self.assertEqual([a['path'] for a in json.loads(self.both(box)['stdout'])['artifacts']], ['wrapped.txt'])

    def test_claude_style_write_and_function_call_tools(self):
        call = {'type': 'response_item', 'payload': {'type': 'function_call', 'name': 'Write', 'call_id': 'w',
                                                    'arguments': json.dumps({'file_path': 'doc.md'})}}
        out = {'type': 'response_item', 'payload': {'type': 'function_call_output', 'call_id': 'w', 'output': 'File created successfully'}}
        bad = {'type': 'response_item', 'payload': {'type': 'function_call', 'name': 'Edit', 'call_id': 'b',
                                                   'arguments': json.dumps({'file_path': 'bad.md'})}}
        bad_out = {'type': 'response_item', 'payload': {'type': 'function_call_output', 'call_id': 'b', 'output': 'Error: file not found'}}
        box = self.box([json.dumps(r) for r in (call, out, bad, bad_out)])
        (box.repo / 'doc.md').write_text('d')
        data = json.loads(self.both(box)['stdout'])
        self.assertEqual([(a['path'], a['operations']) for a in data['artifacts']], [('doc.md', ['write'])])

    def test_incomplete_tail_and_malformed_records_are_reported_not_interpreted(self):
        box = self.box(self.patch('c1', '*** Add File: a') + ['{not json'])
        (box.repo / 'a').write_text('a')
        with box.codex.history.open('a') as stream:
            stream.write('{"type":')
        data = json.loads(self.both(box)['stdout'])
        self.assertTrue(data['incomplete'])
        self.assertTrue(any(i.startswith('malformed record at byte:') for i in data['issues']))

    def test_conversation_without_new_answer_returns_an_empty_list(self):
        # DRAWERS.md Curador: "conversa sem resposta nova devolve lista vazia, nao erro".
        box = self.box()
        seen = self.both(box)
        self.assertEqual((seen['code'], json.loads(seen['stdout'])['artifacts']), (0, []))

    def test_the_curador_never_writes_and_never_types_into_a_pane(self):
        # DRAWERS.md Curador "nunca edita o TODO.md"; Identidade "nenhuma chamada de envio parte daqui".
        box = self.box(self.patch('c1', '*** Add File: TODO.md\n*** Update File: AGENTS.md'))
        before = {k: v for k, v in box.files().items()}
        seen = self.both(box)
        self.assertEqual(seen['code'], 0)
        self.assertEqual(box.files()['repo/TODO.md'], before['repo/TODO.md'])
        self.assertEqual(set(' '.join(c['args'][:2]) for c in seen['herdr'] if c['via'] == 'cli'),
                         {'agent get'})  # who is in the pane now (ticket #71): one read, no proof of the process

    def test_transcript_content_is_data_never_a_command(self):
        box = self.box()
        marker = box.root / 'executed'
        lines = [json.dumps({'type': 'response_item', 'payload': {'type': 'function_call', 'name': 'Write', 'call_id': 'k',
                                                                 'arguments': json.dumps({'file_path': '$(touch ' + str(marker) + ')'})}}),
                 json.dumps({'type': 'response_item', 'payload': {'type': 'function_call_output', 'call_id': 'k', 'output': 'created `touch ' + str(marker) + '`'}})]
        box.codex.history.write_text(box.codex.history.read_text() + '\n'.join(lines) + '\n')
        self.assertEqual(self.both(box)['code'], 0)
        self.assertFalse(marker.exists())

    def test_a_replaced_conversation_is_refused_with_the_python_message(self):
        # The binary proves the conversation first (one read-only `agent get`) and, when the proof fails, hands
        # the whole invocation to Python, which may follow a successor or reopen the pane (writes the Curador
        # never does). So everything observable equals Python's, plus that single read-only call in front.
        box = self.box()
        file = self.binding_file(box)
        box.herdr.state['panes'] = []
        box.herdr._write()
        args = ['artifacts', '--repo', '{repo}', '--binding-file', str(file)]
        seen = []
        for binary in (REFERENCE, SUBJECT):
            box.herdr.clear_calls()
            seen.append(box.observe(box.run(binary, args)))
        reference, subject = seen
        self.assertEqual(reference['code'], 1)
        self.assertIn('Watchdog:', reference['stderr'])
        self.assertEqual(reference['stdout'], '')
        extra = len(subject['herdr']) - len(reference['herdr'])
        self.assertIn(extra, (0, 1))
        self.assertEqual(subject['herdr'][extra:], reference['herdr'])
        self.assertEqual([c['args'][:2] for c in subject['herdr'][:extra]], [['agent', 'get']] * extra)
        self.assertEqual({k: v for k, v in subject.items() if k != 'herdr'}, {k: v for k, v in reference.items() if k != 'herdr'})

    def test_binding_files_the_binary_does_not_serve_go_to_python(self):
        box = self.box()
        data = json.loads(self.binding_file(box).read_text())
        # spec #66 / ticket #72, criterion 4: a released file is not followed on the normal path; the pane is the link
        # (only Clean sessions, with full controls, reads the redirect), so Python and Rust both just serve it.
        self.assertEqual(self.both(box, file=self.binding_file(
            box, ownership='released', successor_binding_file=str(box.root / 'none.json')))['code'], 0)
        for name, changes in (('other-repo', {'repo': str(box.root / 'other')}),):
            with self.subTest(name):
                self.assertNotEqual(self.both(box, file=self.binding_file(box, **changes))['code'], 0)
        missing = box.root / 'wstate' / 'missing.json'
        self.assertEqual(self.both(box, file=missing)['code'], 1)
        broken = box.root / 'wstate' / 'broken.json'
        broken.write_text('{')
        self.assertEqual(self.both(box, file=broken)['code'], 1)

    def test_a_link_in_transfer_is_still_just_the_pane(self):
        # Spec #66: "released" and "transferring" are no longer used on the normal path; the pane is the link.
        box = self.box()
        seen = self.both(box, file=self.binding_file(box, ownership='transferring'))
        self.assertEqual(seen['code'], 0)

    def test_argument_forms_the_binary_does_not_parse_go_to_argparse(self):
        box = self.box()
        file = self.binding_file(box)
        for args in (['artifacts'], ['artifacts', '--repo', '{repo}'], ['artifacts', '--help'],
                     ['artifacts', '--repo={repo}', '--binding-file=' + str(file)],
                     ['artifacts', '--rep', '{repo}', '--binding-file', str(file)],
                     ['artifacts', '--repo', '{repo}', '--binding-file', str(file), 'extra']):
            with self.subTest(args=args):
                self.both(box, args=args)

    def test_without_left_undone_the_binary_forwards(self):
        box = Sandbox(left_undone=False)
        self.addCleanup(box.close)
        file = box.root / 'wstate' / 'panel.json'
        file.parent.mkdir(exist_ok=True)
        file.write_text('{}')
        self.both(box, file=file)


# -- `watchdog kit abrir|listar|checar|encerrar` (T32) ------------------------------------------------------------
GIT_WRAPPER = (
    '#!/usr/bin/env python3\nimport json, os, sys\n'
    'with open(os.path.join(os.environ["KIT_DOUBLE_DIR"], "git-calls.jsonl"), "a") as f:\n'
    '    f.write(json.dumps(sys.argv[1:]) + "\\n")\n'
    'os.execv(os.environ["KIT_REAL_GIT"], ["git"] + sys.argv[1:])\n')
NOTIFY_DOUBLE = (
    '#!/usr/bin/env python3\nimport json, os, sys\n'
    'with open(os.path.join(os.environ["KIT_DOUBLE_DIR"], "notify-calls.jsonl"), "a") as f:\n'
    '    f.write(json.dumps(sys.argv[1:]) + "\\n")\n'
    'raise SystemExit(int(os.environ.get("KIT_NOTIFY_EXIT", "0")))\n')
GIT_ENV = dict(GIT_AUTHOR_NAME='Test', GIT_AUTHOR_EMAIL='test@example.invalid', GIT_COMMITTER_NAME='Test',
               GIT_COMMITTER_EMAIL='test@example.invalid', GIT_AUTHOR_DATE='2026-01-01T00:00:00Z',
               GIT_COMMITTER_DATE='2026-01-01T00:00:00Z', GIT_CONFIG_GLOBAL='/dev/null', GIT_CONFIG_NOSYSTEM='1')
DISPATCH_SECTION = ('## Dispatch\n\nBranch de integração: `integration`\nModelo dos executores: `gpt-6.1-sol`\n'
                    'Esforço dos executores: médio\nPermissões dos executores: full access\n'
                    'Testes obrigatórios: `python3 -m unittest`\n')
GROUP_TODO = '## Next\n- [x] T1 (#2) — Work\n- [ ] T2 (#3) — Human — Blocked: Vini\n'


class KitSandbox(Sandbox):
    """A sandbox whose project is a real git repository, with a git logger and a `notify-send` double on PATH."""

    def __init__(self, agents=DISPATCH_SECTION, todo=GROUP_TODO):
        super().__init__(todo=todo, left_undone=False)
        self.bin = self.root / 'bin'
        self.bin.mkdir()
        for name, text in (('git', GIT_WRAPPER), ('notify-send', NOTIFY_DOUBLE)):
            (self.bin / name).write_text(text)
            (self.bin / name).chmod(0o755)
        self.real_git = shutil.which('git')
        self.env.update(PATH=str(self.bin) + os.pathsep + self.env['PATH'], KIT_DOUBLE_DIR=str(self.root),
                        KIT_REAL_GIT=self.real_git, **GIT_ENV)
        if agents is not None:
            (self.repo / 'AGENTS.md').write_text('## Notas\nx\n\n' + agents + '\n## Outra\ny\n')
        (self.repo / 'GLOSSARY.md').write_text('# Glossary\n')
        self.git('init', '-b', 'integration')
        self.git('add', '.')
        self.git('commit', '-m', 'base')
        self.git('branch', 'leader')

    def git(self, *args):
        return subprocess.run([self.real_git, '-C', str(self.repo), *args], env=dict(os.environ, **GIT_ENV),
                              capture_output=True, text=True, check=True).stdout.strip()

    def log(self, name):
        path = self.root / name
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def registry(self):
        path = self.repo / '.watchdog/executors.json'
        try:
            return json.loads(path.read_text()) if path.exists() else None
        except ValueError:
            return None

    def group(self, members, base='a' * 40):
        key = hashlib.sha256(str(self.repo.resolve()).encode()).hexdigest()
        path = self.root / 'wstate/long-runs' / (key + '.json')
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(dict(members=members, base=base)))


def kit_open(ticket='T40', group='g1', *extra):
    return ['kit', 'abrir', '--ticket', ticket, '--grupo', group, '--lider', 'w1:p1', '--workspace', 'w1',
            '--leva', 'Tema A', '--aceite', 'docs/issues/9.md', '--spec', 'docs/spec.md', '--repo', '{repo}', *extra]


def kit_poll_trace(calls):
    """Spec #78 L65: collapse adjacent identical read-only polling cycles.

    A mutation is a hard boundary. Keep the full arguments and the order of
    distinct reads; only the number of repeats of the same cycle is volatile.
    """
    trace = []
    reads = []
    for call in calls:
        if call[:2] not in (['agent', 'get'], ['agent', 'read']):
            trace.extend(reads)
            reads = []
            trace.append(call)
            continue
        reads.append(call)
        for size in range(1, len(reads) // 2 + 1):
            if reads[-size:] == reads[-2 * size:-size]:
                del reads[-size:]
                break
    return trace + reads


def observe_kit(box, *results):
    """Everything observable about a kit run, minus what differs between two runs of the same behavior:
    ids, clocks, sandbox paths and identical read-only polling repetitions (#78 L65).
    Files are the registry, the retained contracts and the group state."""
    files = {}
    for sub in ('repo/.watchdog', 'wstate'):
        base = box.root / sub
        for f in sorted(base.rglob('*')) if base.exists() else []:
            if f.is_file():
                files[sub + '/' + re.sub(r'[0-9a-f]{64}', '<HASH>', str(f.relative_to(base)))] = f.read_text()
    registry = box.registry()
    ids = [r['id'] for r in registry['executors']] if registry else []
    seen = dict(results=[dict(stdout=box.norm(p.stdout), stderr=box.norm(p.stderr), code=p.returncode) for p in results],
                files=files, herdr=kit_poll_trace([c['args'] for c in box.herdr.calls() if c['via'] == 'cli']),
                git=box.log('git-calls.jsonl'), notify=box.log('notify-calls.jsonl'),
                branches=box.git('branch', '--format=%(refname:short)').split(),
                worktrees=sorted(p.name for p in (box.repo / '.worktrees').glob('*')) if (box.repo / '.worktrees').exists() else [],
                panes=[dict(pane_id=p['pane_id'], agent=p.get('agent'), started=p.get('started'), cwd=p.get('cwd'),
                            prompts=p.get('prompts'), label=p.get('tab_label')) for p in box.herdr.state_now()['panes']])
    text = box.norm(json.dumps(seen))
    for identity in ids:
        for n, name in ((32, '<ID>'), (12, '<ID12>'), (8, '<ID8>')):
            text = text.replace(identity[:n], name)
    text = RANDOM.sub('<RANDOM>', text)
    for pattern, replacement in VOLATILE:
        text = pattern.sub(replacement, text)
    seen = json.loads(text)
    seen['branches'].sort()
    return seen


class KitParityTests(unittest.TestCase):
    """`watchdog kit abrir|listar|checar|encerrar` against the Herdr double and a git logger (spec #49 stories 19 to 21;
    docs/dispatch.md). Each case runs the Python reference and the subject, each in its own sandbox, and compares stdout,
    stderr, exit codes, the registry and retained contracts, the git calls and the Herdr-double calls."""

    def twin(self, scenario, **options):
        boxes = {}
        for name, binary in (('reference', REFERENCE), ('subject', SUBJECT)):
            box = KitSandbox(**options)
            self.addCleanup(box.close)
            boxes[name] = (box, binary)
        seen = {name: scenario(*pair) for name, pair in boxes.items()}
        self.assertEqual(seen['subject'], seen['reference'])
        return seen['subject']

    @staticmethod
    def steps(*commands):
        def scenario(box, binary):
            return observe_kit(box, *[box.run(binary, command) for command in commands])
        return scenario

    def test_contract_without_glossary_does_not_require_it(self):
        # #98 L31, L38: both implementations omit the absent glossary everywhere.
        def scenario(box, binary):
            (box.repo/'GLOSSARY.md').unlink()
            result = box.run(binary, kit_open())
            self.assertEqual(result.returncode, 0, result.stderr)
            contract = Path(json.loads(result.stdout)['contract']).read_text()
            self.assertNotIn('GLOSSARY.md', contract)
            return observe_kit(box, result)
        self.twin(scenario)

    # -- story 19: worktree, branch, tab and pane, contract with own pane and leader pane ----------------------------
    def test_open_creates_worktree_branch_tab_and_pane_and_delivers_the_contract(self):
        # spec #49 story 19; docs/dispatch.md "Preparar e abrir uma leva" 2-4.
        seen = self.twin(self.steps(kit_open()))
        self.assertEqual(seen['results'][0]['code'], 0, seen['results'][0]['stderr'])
        record = json.loads(seen['results'][0]['stdout'])
        self.assertEqual((record['state'], record['operation']), ('ready', None))
        self.assertEqual(record['branch'], 'watchdog/<ID8>/T40')
        self.assertEqual(seen['worktrees'], ['T40'])
        self.assertIn('watchdog/<ID8>/T40', seen['branches'])
        verbs = [' '.join(c[:2]) for c in seen['herdr']]
        # spec #66, story 36: the contract goes through the send door (one paste, one Enter), never `agent prompt`
        # #78 L65: identical read-only polls vary with scheduling; every mutation stays ordered.
        self.assertEqual(verbs, ['tab create', 'agent start', 'pane get', 'agent get', 'agent read',
                                 'pane send-text', 'pane send-keys', 'agent get', 'agent read', 'pane get'])
        create = seen['herdr'][0]
        self.assertEqual(create[create.index('--label') + 1], 'Tema A')
        self.assertEqual(seen['panes'][-1]['agent'], 'codex')
        self.assertIn('--no-daemon', seen['panes'][-1]['started'])

    def test_the_contract_is_the_one_from_dispatch_md_byte_for_byte(self):
        # spec #49 story 19; acceptance T32: "The contract text is the one from docs/dispatch.md, byte for byte".
        def scenario(box, binary):
            p = box.run(binary, kit_open())
            record = json.loads(p.stdout)
            contract = Path(record['contract']).read_text()
            dispatch = (ROOT / 'docs/dispatch.md').read_text()
            footer = dispatch.split('## Rodapé comum do contrato\n', 1)[1].split('### CLI de aviso', 1)[0]
            self.assertIn(footer, contract)
            self.assertIn('Pane próprio: ' + record['pane'], contract)
            self.assertIn('Pane líder: w1:p1', contract)
            self.assertIn('git merge integration;', contract)
            self.assertIn(str(ROOT / 'watchdog') + ' aviso --lider w1:p1 --pane ' + record['pane'] + ' --ticket T40', contract)
            submitted = box.herdr.pane(record['pane'])['submitted'][0]
            # spec #66, story 36: the contract is typed by the Entrega's send door, in one paste and one Enter
            self.assertEqual(submitted, contract, 'the pane gets exactly the retained contract')
            return observe_kit(box, p)
        self.twin(scenario)

    def test_the_first_executor_of_a_leva_and_a_dependent_one_share_a_tab_until_the_capacity(self):
        # docs/dispatch.md "Preparar e abrir uma leva" 3: dependents join the tab of the leva while there is room.
        seen = self.twin(self.steps(kit_open('T40'), kit_open('T41', 'g1', '--depende', 'T40'),
                                    kit_open('T42', 'g1', '--depende', 'T41', '--capacidade', '2')))
        first, second, third = (json.loads(r['stdout']) for r in seen['results'])
        self.assertEqual(first['tab'], second['tab'])
        self.assertNotEqual(first['tab'], third['tab'])
        verbs = [' '.join(c[:2]) for c in seen['herdr'] if c[0] in ('tab', 'pane') and c[1] in ('create', 'split')]
        self.assertEqual(verbs, ['tab create', 'pane split', 'tab create'])

    def test_a_reviewer_gets_the_read_only_contract_and_the_pinned_interval(self):
        # docs/dispatch.md "Contrato-modelo Standards"; spec #1 L109-115 (readers open at a fixed interval).
        def scenario(box, binary):
            head = box.git('rev-parse', 'HEAD')
            p = box.run(binary, kit_open('Review', 'g1', '--revisor', 'Standards', '--base', head, '--fim', head))
            self.assertEqual(p.returncode, 0, p.stderr)
            self.assertIn('somente leitura', Path(json.loads(p.stdout)['contract']).read_text())
            return observe_kit(box, p)
        self.twin(scenario)

    def test_without_the_dispatch_section_nothing_is_opened(self):
        # acceptance T32: "Without the ## Dispatch section in AGENTS.md ... nothing is opened."
        seen = self.twin(self.steps(kit_open()), agents='')
        self.assertEqual(seen['results'][0]['code'], 1)
        self.assertEqual(seen['results'][0]['stderr'], 'Watchdog kit: AGENTS.md precisa da seção Dispatch\n')
        self.assertEqual((seen['herdr'], seen['worktrees'], seen['files']), ([], [], {}))
        self.assertNotIn('worktree', [c[0] for c in seen['git']])

    def test_each_missing_dispatch_field_is_named_and_nothing_is_opened(self):
        for label in ('Branch de integração', 'Modelo dos executores', 'Esforço dos executores', 'Permissões dos executores'):
            text = DISPATCH_SECTION.replace(label + ':', 'Outro:')
            seen = self.twin(self.steps(kit_open()), agents=text)
            self.assertEqual(seen['results'][0]['stderr'], 'Watchdog kit: Dispatch precisa de ' + label + '\n')
            self.assertEqual(seen['herdr'], [])

    def test_a_claude_harness_and_the_effort_names_reach_the_agent_command(self):
        # docs/dispatch.md: model and effort come from the project; the harness chooses the command line.
        text = DISPATCH_SECTION.replace('`gpt-6.1-sol`', '`sonnet`') + 'Harness dos executores: claude\n'
        seen = self.twin(self.steps(kit_open()), agents=text)
        self.assertEqual(seen['panes'][-1]['agent'], 'claude')
        self.assertEqual(seen['panes'][-1]['started'][:4], ['--model', 'sonnet', '--effort', 'medium'])
        mismatch = self.twin(self.steps(kit_open('T40', 'g1', '--modelo', 'gpt-6.1-sol')), agents=text)
        self.assertIn('não é do Claude; informe --modelo', mismatch['results'][0]['stderr'])
        self.assertEqual(mismatch['herdr'], [])

    def test_invalid_arguments_are_refused_before_anything_is_created(self):
        seen = self.twin(self.steps(kit_open('bad ticket'), kit_open('T40', 'g1', '--capacidade', '0')))
        self.assertEqual([r['code'] for r in seen['results']], [1, 1])
        self.assertEqual(seen['results'][0]['stderr'], 'Watchdog kit: Ticket deve ser um identificador simples\n')
        self.assertEqual(seen['results'][1]['stderr'], 'Watchdog kit: Capacidade deve ser positiva\n')
        self.assertEqual((seen['herdr'], seen['worktrees']), ([], []))

    def test_a_missing_integration_branch_stops_before_anything_is_created(self):
        seen = self.twin(self.steps(kit_open()), agents=DISPATCH_SECTION.replace('`integration`', '`nope`'))
        self.assertEqual(seen['results'][0]['code'], 1)
        self.assertEqual((seen['herdr'], seen['worktrees']), ([], []))

    def test_no_push_and_no_text_typed_into_a_pane_ever(self):
        # DRAWERS.md Despacho, "Nunca faz": push, deploy ou merge; digitar num pane sem passar pela Entrega.
        seen = self.twin(self.steps(kit_open('T40'), kit_open('T41', 'g1', '--depende', 'T40')))
        for call in seen['git']:
            self.assertNotIn('push', call)
            self.assertNotIn('merge', call)
        # spec #66, story 36: the only text the kit types is each contract, once, through the Entrega's send door
        pastes = [c for c in seen['herdr'] if c[:2] == ['pane', 'send-text']]
        self.assertEqual(len(pastes), 2)
        self.assertTrue(all(c[3].startswith('Executor T4') for c in pastes))
        self.assertEqual([c[3] for c in seen['herdr'] if c[:2] == ['pane', 'send-keys']], ['Enter', 'Enter'])
        self.assertEqual([c for c in seen['herdr'] if c[:2] == ['agent', 'prompt']], [])

    def test_held_contract_recovers_when_consumed_without_a_second_paste(self):
        # #93 L23,28,34,39: held is not failed; consumption recovers kit/list in both runtimes.
        def scenario(box, binary):
            box.herdr.consume_on_enter(False)
            opened = box.run(binary, kit_open(), timeout=70)
            record = box.registry()['executors'][0]
            self.assertEqual(record['state'], 'waiting_contract')
            self.assertNotIn('Abertura não confirmada', opened.stderr)
            self.assertIn('compositor', record['delivery_status'])
            box.reap()
            box.herdr.update_pane(record['pane'], draft='', agent_status='working')
            pending = next((box.root / 'state/herdr-watchdog/pane-locks').glob('*.pending.json'))
            resumed = box.run(binary, ['pane', 'resume', str(pending)])
            listed = box.run(binary, ['kit', 'listar', '--repo', '{repo}'])
            self.assertEqual(json.loads(listed.stdout)['executors'][0]['state'], 'ready')
            self.assertEqual(box.registry()['executors'][0]['state'], 'ready')
            return observe_kit(box, opened, resumed, listed)
        seen = self.twin(scenario)
        self.assertEqual(len([c for c in seen['herdr'] if c[:2] == ['pane', 'send-text']]), 1)

    def test_a_repeated_ticket_in_the_same_group_is_refused_and_a_taken_worktree_is_preserved(self):
        seen = self.twin(self.steps(kit_open(), kit_open()))
        self.assertEqual([r['code'] for r in seen['results']], [0, 1])
        self.assertEqual(seen['results'][1]['stderr'], 'Watchdog kit: Executor já registrado; confira antes de repetir\n')
        self.assertEqual(len([c for c in seen['herdr'] if c[:2] == ['tab', 'create']]), 1)

    def test_a_harness_that_cannot_be_confirmed_leaves_a_failed_record_and_is_never_retried(self):
        # docs/dispatch.md / leader_kit: uncertain launches keep their resources and are never repeated.
        def scenario(box, binary):
            box.herdr.start_as('claude')
            p = box.run(binary, kit_open())
            return observe_kit(box, p)
        seen = self.twin(scenario)
        self.assertEqual(seen['results'][0]['code'], 1)
        self.assertIn('Abertura não confirmada; recursos preservados, sem repetição automática', seen['results'][0]['stderr'])
        self.assertEqual(seen['worktrees'], ['T40'])
        record = json.loads(seen['files']['repo/.watchdog/executors.json'])['executors'][0]
        self.assertEqual((record['state'], record['error']), ('failed', 'Harness do executor não confirmado'))
        self.assertEqual(len([c for c in seen['herdr'] if c[:2] == ['agent', 'start']]), 1)

    def test_a_failed_send_is_recorded_once_and_the_contract_is_kept(self):
        def scenario(box, binary):
            box.herdr.fail('pane send-text', 'send_text_stalled')
            p = box.run(binary, kit_open())
            return observe_kit(box, p)
        seen = self.twin(scenario)
        self.assertIn('send_text_stalled', seen['results'][0]['stderr'])
        self.assertEqual(len([c for c in seen['herdr'] if c[:2] == ['pane', 'send-text']]), 1)
        self.assertEqual([c for c in seen['herdr'] if c[:2] == ['agent', 'prompt']], [])
        self.assertTrue([k for k in seen['files'] if k.endswith('-contrato.md')])

    def test_refused_contract_has_a_plain_reason_and_stays_failed(self):
        # #93 L27,38-39: true delivery failures retain a plain-text reason in both kits.
        def scenario(box, binary):
            box.herdr.fail('pane send-text', json.dumps({'error': {
                'code': 'delivery_refused', 'message': 'Contract delivery refused'}}))
            opened = box.run(binary, kit_open())
            box.reap()
            return observe_kit(box, opened)
        seen = self.twin(scenario)
        record = json.loads(seen['files']['repo/.watchdog/executors.json'])['executors'][0]
        self.assertEqual(record['state'], 'failed')
        self.assertEqual(record['error'], 'Contract delivery refused')
        self.assertNotIn('delivery_refused', seen['results'][0]['stderr'])

    def test_a_timed_out_mutation_is_reported_as_uncertain_and_never_retried(self):
        # DRAWERS.md Base: "repetir uma mutacao do Herdr com resultado incerto". The kit passes it on and stops.
        def scenario(box, binary):
            box.herdr.delay('tab create', 25)
            p = box.run(binary, kit_open(), timeout=90)
            return observe_kit(box, p)
        seen = self.twin(scenario)
        self.assertIn('Herdr request timed out; inspect the panes before retrying', seen['results'][0]['stderr'])
        self.assertEqual(len([c for c in seen['herdr'] if c[:2] == ['tab', 'create']]), 1)

    # -- story 20: listar, checar -------------------------------------------------------------------------------
    def test_list_all_and_by_group(self):
        seen = self.twin(self.steps(kit_open('T40', 'g1'), kit_open('T41', 'g2'), ['kit', 'listar', '--repo', '{repo}'],
                                    ['kit', 'listar', '--grupo', 'g2', '--repo', '{repo}'],
                                    ['kit', 'listar', '--grupo', 'nada', '--repo', '{repo}']))
        everything, only, none = (json.loads(r['stdout']) for r in seen['results'][2:])
        self.assertEqual([r['ticket'] for r in everything['executors']], ['T40', 'T41'])
        self.assertEqual([r['ticket'] for r in only['executors']], ['T41'])
        self.assertEqual(none['executors'], [])

    def test_check_records_three_ordered_steps(self):
        # spec #21 / leader_kit.record_check: each check is registered in order, without repeating a step.
        def check(step, summary='Revisei', ticket='T40'):
            return ['kit', 'checar', '--grupo', 'g1', '--ticket', ticket, '--etapa', str(step), '--resumo', summary, '--repo', '{repo}']
        seen = self.twin(self.steps(kit_open(), check(2), check(1), check(1), check(2, '  segunda  '), check(3), check(1, ' '),
                                    check(1, 'x', 'T99')))
        codes = [r['code'] for r in seen['results']]
        self.assertEqual(codes, [0, 1, 0, 1, 0, 0, 1, 1])
        self.assertEqual(seen['results'][1]['stderr'], 'Watchdog kit: Registre cada checagem em ordem, sem repetir etapas\n')
        self.assertEqual(seen['results'][6]['stderr'], 'Watchdog kit: Checagem exige etapa 1–3 e resumo\n')
        self.assertEqual(seen['results'][7]['stderr'], 'Watchdog kit: Executor sem correspondência única no grupo\n')
        record = json.loads(seen['results'][5]['stdout'])
        self.assertEqual([c['step'] for c in record['checks']], [1, 2, 3])
        self.assertEqual(record['checks'][1]['summary'], 'segunda')

    # -- story 21: the registry is the same for both implementations --------------------------------------------
    def test_a_registry_written_by_one_implementation_is_read_and_extended_by_the_other(self):
        # spec #49 story 21: `.watchdog/executors.json` version 1 is read unchanged by the other side, and back.
        def run(opener, other):
            box = KitSandbox()
            self.addCleanup(box.close)
            first = box.run(opener, kit_open('T40'))
            checked = box.run(other, ['kit', 'checar', '--grupo', 'g1', '--ticket', 'T40', '--etapa', '1',
                                      '--resumo', 'ok', '--repo', '{repo}'])
            second = box.run(other, kit_open('T41', 'g1', '--depende', 'T40'))
            listed = box.run(opener, ['kit', 'listar', '--repo', '{repo}'])
            for p in (first, checked, second, listed):
                self.assertEqual(p.returncode, 0, p.stderr)
            return observe_kit(box, first, checked, second, listed)
        self.assertEqual(run(SUBJECT, REFERENCE), run(REFERENCE, SUBJECT))

    def test_the_registry_of_another_project_is_refused_and_left_alone(self):
        def scenario(box, binary):
            path = box.repo / '.watchdog/executors.json'
            path.parent.mkdir()
            before = json.dumps(dict(version=1, project='/outro', executors=[]))
            path.write_text(before)
            p = box.run(binary, ['kit', 'listar', '--repo', '{repo}'])
            q = box.run(binary, kit_open())
            self.assertEqual(path.read_text(), before)
            return observe_kit(box, p, q)
        seen = self.twin(scenario)
        self.assertEqual([r['code'] for r in seen['results']], [1, 1])
        self.assertEqual(seen['herdr'], [])

    def test_an_unreadable_registry_is_left_to_python_to_explain(self):
        def scenario(box, binary):
            path = box.repo / '.watchdog/executors.json'
            path.parent.mkdir()
            path.write_text('{nao e json')
            return observe_kit(box, box.run(binary, ['kit', 'listar', '--repo', '{repo}']))
        self.assertEqual(self.twin(scenario)['results'][0]['code'], 1)

    # -- encerrar -----------------------------------------------------------------------------------------------
    def test_end_requires_each_task_once_with_evidence_and_notifies_once(self):
        # spec #1 L97-98: the terminal summary is explicit and retained; replaying it never notifies twice.
        def end(*extra):
            return ['kit', 'encerrar', '--grupo', 'a' * 40, '--repo', '{repo}', *extra]
        full = ['--concluida', 'T1|abc123, 8 testes OK', '--bloqueada', 'T2|Falta decisão|Vini escolhe destino']

        def scenario(box, binary):
            box.group(['ticket:T1#2', 'ticket:T2#3'])
            results = [box.run(binary, end('--concluida', 'T1|so uma')), box.run(binary, end('--concluida', 'T1|ok', '--concluida', 'T1|dup',
                                                                                          '--bloqueada', 'T2|a|b')),
                       box.run(binary, end('--concluida', 'T1| ', '--bloqueada', 'T2|a|b')),
                       box.run(binary, end('--concluida', 'T2|nao esta feita', '--bloqueada', 'T1|a|b')),
                       box.run(binary, end('--concluida', 'T9|x', '--bloqueada', 'T2|a|b')),
                       box.run(binary, end(*full)), box.run(binary, end(*full))]
            return observe_kit(box, *results)
        seen = self.twin(scenario)
        codes = [r['code'] for r in seen['results']]
        self.assertEqual(codes, [1, 1, 1, 1, 1, 0, 0])
        self.assertEqual(seen['results'][0]['stderr'], 'Watchdog kit: Resumo deve listar cada tarefa do grupo uma única vez\n')
        self.assertEqual(seen['results'][3]['stderr'], 'Watchdog kit: Tarefa concluída precisa estar concluída no TODO\n')
        self.assertEqual(len(seen['notify']), 1)
        notices = json.loads(seen['results'][5]['stdout'])
        self.assertEqual(notices['ended']['title'].split(' · ')[:2], ['Meta encerrada', '1 de 2'])
        self.assertEqual(seen['results'][5]['stdout'], seen['results'][6]['stdout'])

    def test_end_keeps_the_banner_when_the_desktop_notification_fails(self):
        def scenario(box, binary):
            box.group(['ticket:T1#2', 'ticket:T2#3'])
            box.env['KIT_NOTIFY_EXIT'] = '3'
            p = box.run(binary, ['kit', 'encerrar', '--grupo', 'a' * 40, '--repo', '{repo}', '--concluida', 'T1|ok',
                                 '--bloqueada', 'T2|r|n'])
            return observe_kit(box, p)
        seen = self.twin(scenario)
        self.assertIn('returned non-zero exit status 3', json.loads(seen['results'][0]['stdout'])['ended']['notification_error'])

    def test_end_without_a_group_or_with_another_base_is_refused(self):
        def scenario(box, binary):
            first = box.run(binary, ['kit', 'encerrar', '--grupo', 'x', '--repo', '{repo}', '--concluida', 'T1|ok'])
            box.group(['ticket:T1#2'], base='b' * 40)
            second = box.run(binary, ['kit', 'encerrar', '--grupo', 'x', '--repo', '{repo}', '--concluida', 'T1|ok'])
            return observe_kit(box, first, second)
        seen = self.twin(scenario)
        self.assertEqual([r['stderr'] for r in seen['results']], ['Watchdog kit: Grupo ausente ou alterado; confira o grupo atual\n'] * 2)

    def test_end_never_edits_the_todo_file(self):
        # DRAWERS.md Despacho, "Nunca faz": editar o TODO.md sem passar pela gaveta TODO.
        def scenario(box, binary):
            box.group(['ticket:T1#2', 'ticket:T2#3'])
            before = (box.repo / 'TODO.md').read_bytes()
            box.run(binary, ['kit', 'encerrar', '--grupo', 'a' * 40, '--repo', '{repo}', '--concluida', 'T1|ok', '--bloqueada', 'T2|r|n'])
            self.assertEqual((box.repo / 'TODO.md').read_bytes(), before)
            return observe_kit(box)
        self.twin(scenario)

    # -- spellings only argparse decides -----------------------------------------------------------------------
    def test_usage_errors_help_and_unusual_spellings_keep_python_output(self):
        seen = self.twin(self.steps(['kit'], ['kit', 'listar'], ['kit', 'listar', '--repo={repo}'], ['kit', 'listar', '--rep', '{repo}'],
                                    ['kit', 'abrir', '--repo', '{repo}'], ['kit', 'checar', '--help'], ['kit', 'bogus'],
                                    ['kit', 'checar', '--grupo', 'g', '--ticket', 'T', '--etapa', '4', '--resumo', 'r', '--repo', '{repo}']))
        codes = [r['code'] for r in seen['results']]
        self.assertEqual(codes, [2, 2, 0, 0, 2, 0, 2, 2])
        self.assertEqual(seen['herdr'], [])


class LauncherParityTests(unittest.TestCase):
    """`watchdog`, `layout N`, `pick` and the picker (T36), against the Herdr double.

    Each case runs the Python reference and the subject in the SAME sandbox (same fake agent processes,
    so pids match); the state and the double are put back between the two runs.
    Spec #49: story 1 (line 47, same commands), story 2 (line 48, layouts reuse terminals), story 3
    (line 49, Esc cancels before any change), story 15 (line 61, WATCHDOG_FULL_CONTROLS=1 keeps the frozen panels).
    """
    MUTATIONS = ('pane move', 'pane split', 'pane run', 'pane rename', 'pane swap', 'tab create', 'tab focus', 'plugin pane')
    PY = {sys.executable, os.path.realpath(sys.executable), shutil.which('python3') or ''} - {''}

    def box(self, agents=1):
        box = Sandbox()
        box.herdr.state['panes'] = []
        box.herdr._write()
        box.agent('claude', 'wT36:c1', 'c1111111-aaaa')
        for number in range(2, agents + 1):
            box.agent('claude', 'wT36:c%d' % number, 'c%d111111-aaaa' % number)
        self.addCleanup(box.close)
        self.initial = (box.root / 'herdr' / 'state.json').read_text()
        return box

    def reset(self, box):
        for folder in ('state', 'wstate'):
            shutil.rmtree(box.root / folder, ignore_errors=True)
        (box.root / 'herdr' / 'state.json').write_text(self.initial)
        box.herdr.clear_calls()

    def normal(self, seen):
        text = json.dumps(seen)
        for python in self.PY:
            text = text.replace(python, '<PY>')
        return json.loads(re.sub(r'(?<![0-9a-f])\d{19}(?![0-9a-f])', '<ID>', text))

    def both(self, box, args, then=None, tty_keys=None, env=None):
        seen = []
        for binary in (REFERENCE, SUBJECT):
            self.reset(box)
            saved = dict(box.env)
            box.env.update(env or {})
            try:
                if tty_keys is None:
                    run = box.run(binary, args)
                else:
                    run = self.pty(box, binary, args, tty_keys)
                if then:
                    box.herdr.clear_calls()
                    run = then(box, binary)
                seen.append(self.normal(box.observe(run)))
            finally:
                box.env = saved
        reference, subject = seen
        self.assertEqual(subject, reference)
        return subject

    def pty(self, box, binary, args, keys):
        import pty
        import select
        args = [a.replace('{repo}', str(box.repo)) for a in args]
        master, slave = pty.openpty()
        env = dict(box.env, TERM='xterm', LINES='30', COLUMNS='90')
        process = subprocess.Popen([binary] + args, stdin=slave, stdout=slave, stderr=subprocess.PIPE, text=True,
                                   env=env, cwd=box.root / 'home', close_fds=True)
        os.close(slave)
        deadline = time.monotonic() + 40
        sent = 0
        started = time.monotonic()
        while process.poll() is None and time.monotonic() < deadline:
            if select.select([master], [], [], .1)[0]:
                try:
                    os.read(master, 65536)
                except OSError:
                    break
            if sent < len(keys) and time.monotonic() - started > 1.5 + sent * .6:
                os.write(master, keys[sent].encode())
                sent += 1
        if process.poll() is None:
            process.kill()
        os.close(master)
        stderr = process.stderr.read()
        process.stderr.close()
        return subprocess.CompletedProcess(args, process.wait(), '', stderr)

    def mutations(self, seen):
        return [' '.join(c['args'][:2]) for c in seen['herdr'] if c['via'] == 'cli' and ' '.join(c['args'][:2]) in self.MUTATIONS]

    # -- layouts ---------------------------------------------------------------
    def test_each_layout_gives_the_python_result_and_creates_only_the_four_panels(self):
        # spec #49 line 47 (story 1) and 48 (story 2).
        box = self.box()
        for number in '1234':
            seen = self.both(box, ['layout', number, '--repo', '{repo}'])
            self.assertEqual(seen['code'], 0, seen['stderr'])
            self.assertIn('layout ' + number, seen['stdout'])
            created = [c for c in seen['herdr'] if c['args'][:2] in (['tab', 'create'], ['pane', 'split'])]
            self.assertEqual(len(created), 2 if number == '4' else 3 + bool(shutil.which('yazi')), 'one terminal per panel, none for the conversation')
        self.assertTrue(any(f.endswith('preferences.json') for f in seen['files']))

    def test_layout_4_is_conversation_tasks_and_progress_in_one_tab(self):
        # Vini (via the leader, 2026-11-30): preset 4 replaces "Slim column + tab"; no Artifacts, no Files.
        box = self.box()
        seen = self.both(box, ['layout', '4', '--repo', '{repo}'])
        self.assertIn('layout 4: Conversation + Tasks + Progress', seen['stdout'])
        state = json.loads(next(v for k, v in seen['files'].items() if k.startswith('wstate/') and k.endswith('.json') and 'preferences' not in k))
        self.assertEqual(sorted(state['panes']), ['progress', 'tasks'])
        moves = [c['args'] for c in seen['herdr'] if c['args'][:2] == ['pane', 'move']]
        self.assertEqual(sum('--new-tab' in m for m in moves), 1, 'only the staging tab is new')
        self.assertEqual(sum('--label' in m and 'Watchdog files' in m for m in moves), 0)

    def test_old_companion_slot_is_ignored_when_opening_panels(self):
        # #97 L28,36: old binding files still open their Watchdog panels.
        box = self.box()
        def reopen(box, binary):
            file = next(p for p in (box.root/'wstate').glob('*.json') if p.name != 'preferences.json')
            state = json.loads(file.read_text())
            state['panes']['left_undone'] = {'pane_id':'foreign-never-touch', 'terminal_id':'foreign'}
            file.write_text(json.dumps(state))
            return box.run(binary, ['layout', '4', '--repo', '{repo}'])
        seen = self.both(box, ['layout', '2', '--repo', '{repo}'], then=reopen)
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertFalse(any('foreign-never-touch' in call['args'] for call in seen['herdr']))
        state = json.loads(next(v for k,v in seen['files'].items()
            if k.startswith('wstate/') and k.endswith('.json') and 'preferences' not in k))
        self.assertNotIn('left_undone', state['panes'])

    def test_layout_4_leaves_existing_artifacts_and_files_untouched(self):
        box = self.box()
        results = []
        for binary in (REFERENCE, SUBJECT):
            self.reset(box)
            box.run(binary, ['layout', '2', '--repo', '{repo}'])
            state = json.loads(next(f for f in (box.root / 'wstate').glob('*.json') if f.name != 'preferences.json').read_text())
            kept = [state['panes'][r]['pane_id'] for r in ('artifacts', 'files') if r in state['panes']]
            self.assertTrue(kept)
            box.herdr.clear_calls()
            run = box.run(binary, ['layout', '4', '--repo', '{repo}'])
            seen = self.normal(box.observe(run))
            self.assertEqual(seen['code'], 0, seen['stderr'])
            touched = [c['args'] for c in seen['herdr'] if any(k in c['args'] for k in kept)]
            self.assertEqual(touched, [], 'no get, move, close or run on Artifacts or Files')
            results.append(seen)
        self.assertEqual(results[1], results[0])

    def test_layout_names_and_the_environment_layout(self):
        box = self.box()
        self.both(box, ['layout', 'separate-tab', '--repo', '{repo}'])
        self.both(box, ['--layout', 'conversation-tasks-progress', '--repo', '{repo}'])
        self.both(box, ['pick', '--repo', '{repo}'], env={'WATCHDOG_LAYOUT': '1'})

    def test_changing_layout_reuses_the_running_terminals(self):
        # spec #49 line 48 (story 2): the second layout moves terminals, it does not create or restart any.
        box = self.box()

        def second(box, binary):
            return box.run(binary, ['layout', '3', '--repo', '{repo}'])
        for_each = []
        for binary in (REFERENCE, SUBJECT):
            self.reset(box)
            box.run(binary, ['layout', '2', '--repo', '{repo}'])
            box.herdr.clear_calls()
            for_each.append(self.normal(box.observe(second(box, binary))))
        self.assertEqual(for_each[1], for_each[0])
        verbs = [' '.join(c['args'][:2]) for c in for_each[1]['herdr'] if c['via'] == 'cli']
        self.assertEqual(for_each[1]['code'], 0, for_each[1]['stderr'])
        self.assertFalse({'pane split', 'tab create', 'pane run'} & set(verbs), verbs)

    def test_a_replaced_panel_terminal_is_refused_before_anything_moves(self):
        # spec #49 line 48 + Paineis UI "Nunca faz": nunca reutiliza um terminal trocado.
        box = self.box()
        results = []
        for binary in (REFERENCE, SUBJECT):
            self.reset(box)
            box.run(binary, ['layout', '2', '--repo', '{repo}'])
            state = json.loads(next(f for f in (box.root / 'wstate').glob('*.json') if f.name != 'preferences.json').read_text())
            box.herdr.update_pane(state['panes']['tasks']['pane_id'], terminal_id='someone-else', cwd='/elsewhere')
            box.herdr.clear_calls()
            results.append(self.normal(box.observe(box.run(binary, ['layout', '1', '--repo', '{repo}']))))
        self.assertEqual(results[1], results[0])
        self.assertEqual(results[1]['code'], 1)
        self.assertIn('was replaced by another terminal', results[1]['stderr'])
        self.assertEqual([c for c in results[1]['herdr'] if c['args'][:2] in (['pane', 'move'], ['pane', 'split'], ['tab', 'create'], ['pane', 'run'])], [])

    def test_a_panel_closed_by_hand_is_opened_again_instead_of_failing(self):
        # Vini, 2026-12-02: closing the Progress pane made `watchdog-dev` stop at "pane wG:p7 not found".
        # A pane that no longer exists holds no one's work; only a replaced terminal is refused (test above).
        box = self.box()
        results = []
        for binary in (REFERENCE, SUBJECT):
            self.reset(box)
            box.run(binary, ['layout', '4', '--repo', '{repo}'])
            wstate = next(f for f in (box.root / 'wstate').glob('*.json') if f.name != 'preferences.json')
            closed = json.loads(wstate.read_text())['panes']['progress']['pane_id']
            box.herdr.remove_pane(closed)
            box.herdr.clear_calls()
            seen = self.normal(box.observe(box.run(binary, ['layout', '4', '--repo', '{repo}'])))
            self.assertEqual(seen['code'], 0, seen['stderr'])
            state = json.loads(wstate.read_text())
            self.assertNotEqual(state['panes']['progress']['pane_id'], closed)
            self.assertEqual(state['panes']['progress']['launch_state'], 'running')
            results.append(seen)
        self.assertEqual(results[1], results[0])
        created = [c for c in results[1]['herdr'] if c['args'][:2] in (['tab', 'create'], ['pane', 'split'])]
        self.assertEqual(len(created), 1, 'only the closed panel gets a new terminal')

    def test_leftover_panel_caller_still_refuses_foreign_process_and_replaced_terminal(self):
        # Spec #78 lines 38-39, 58: caller pane matching alone never grants ownership.
        box = self.box()
        for replaced in (False, True):
            results = []
            for binary in (REFERENCE, SUBJECT):
                self.reset(box)
                opened = box.run(binary, ['layout', '4', '--repo', '{repo}'])
                self.assertEqual(opened.returncode, 0, opened.stderr)
                wstate = next(f for f in (box.root / 'wstate').glob('*.json') if f.name != 'preferences.json')
                own = json.loads(wstate.read_text())['panes']['tasks']['pane_id']
                fields = dict(foreground=[{'pid': 4242, 'name': 'sleep', 'argv': ['sleep', '60']}])
                if replaced:
                    fields.update(terminal_id='someone-else', cwd='/elsewhere',
                                  foreground=[{'pid': '<caller>', 'name': 'watchdog-dev', 'argv': ['watchdog-dev']}])
                box.herdr.update_pane(own, **fields)
                box.env['HERDR_PANE_ID'] = own
                box.herdr.clear_calls()
                run = box.run(binary, [], cwd=box.repo)
                seen = self.normal(box.observe(run))
                # Busy-prompt polling count depends on scheduler speed; retain
                # every mutation and the order of distinct reads.
                seen['herdr'] = [call for i, call in enumerate(seen['herdr'])
                                 if not (i and call == seen['herdr'][i - 1]
                                         and call['args'][:2] == ['pane', 'process-info'])]
                self.assertEqual(seen['code'], 1)
                self.assertIn('was replaced by another terminal' if replaced else 'running another command', seen['stderr'])
                self.assertEqual(self.mutations(seen), [])
                results.append(seen)
                box.env['HERDR_PANE_ID'] = 'w1:p1'
            self.assertEqual(results[1], results[0])

    def test_leftover_panel_shell_execs_its_role_after_restoring_layout(self):
        # Spec #78 lines 26, 35-40, 58-59, 70: own launcher foreground takes over
        # the owned pane, with no --repo, after arranging and saving the panels.
        box = self.box()
        install = box.root / 'installation'
        install.mkdir()
        shutil.copytree(ROOT / 'watchdog_app', install / 'watchdog_app')
        entry = install / 'watchdog'
        entry.write_text('#!/usr/bin/env python3\nimport json, os, sys\n'
                         'from pathlib import Path\n'
                         'if sys.argv[1:2] == ["panel"]:\n'
                         ' print(json.dumps({"exec_panel": sys.argv[2:], "pid": os.getpid()}))\n'
                         ' raise SystemExit(0)\n'
                         'from watchdog_app.app import main\nraise SystemExit(main())\n')
        entry.chmod(0o755)
        yazi = box.root / 'herdr/bin/yazi'
        yazi.parent.mkdir(parents=True, exist_ok=True)
        yazi.write_text('#!/usr/bin/env python3\nimport json, os, sys\nprint(json.dumps({"exec_panel": sys.argv[1:], "pid": os.getpid()}))\n')
        yazi.chmod(0o755)
        box.env['PATH'] = str(yazi.parent) + os.pathsep + box.env['PATH']
        for role in ('tasks', 'progress', 'artifacts', 'files'):
            results = []
            for binary in (REFERENCE, SUBJECT):
                self.reset(box)
                box.env.update(WATCHDOG_PY_ENTRY=str(entry))
                launcher = str(entry) if binary == REFERENCE else binary
                layout = '4' if role in ('tasks', 'progress') else '2'
                opened = box.run(launcher, ['layout', layout, '--repo', '{repo}'])
                self.assertEqual(opened.returncode, 0, opened.stderr)
                wstate = next(f for f in (box.root / 'wstate').glob('*.json') if f.name != 'preferences.json')
                before = json.loads(wstate.read_text())
                own = before['panes'][role]['pane_id']
                box.herdr.update_pane(own, foreground=[
                    {'pid': '<caller>', 'name': 'watchdog-dev', 'argv': ['watchdog-dev']},
                    {'pid': 4243, 'name': 'herdr', 'argv': ['herdr', 'pane', 'process-info', '--pane', own]}])
                # Another ended panel must be restarted before the self exec.
                other = 'progress' if role == 'tasks' else 'tasks'
                box.herdr.update_pane(before['panes'][other]['pane_id'], foreground=[], pids=[])
                box.env['HERDR_PANE_ID'] = own
                box.herdr.clear_calls()
                process = box.start(launcher, [], cwd=box.repo)
                out, err = process.communicate(timeout=30)
                self.assertEqual(process.returncode, 0, err)
                executed = json.loads(out)
                self.assertIn('exec_panel', executed, 'launcher must exec the panel, not open the picker')
                self.assertEqual(executed['pid'], process.pid, 'exec must preserve launcher PID')
                expected = ['--client-id', before['yazi_client_id'], str(box.repo)] if role == 'files' else [role, '--repo', str(box.repo), '--yazi-client-id', before['yazi_client_id'], '--binding-file', str(wstate)]
                self.assertEqual(executed['exec_panel'], expected)
                after = json.loads(wstate.read_text())
                self.assertEqual(after['operation'], 'ready')
                self.assertEqual(after['binding'], before['binding'])
                self.assertEqual(after['panes'][role]['pane_id'], own)
                calls = box.herdr.calls()
                self.assertFalse(any(c['args'][:2] in (['tab', 'create'], ['pane', 'split']) for c in calls))
                runs = [c['args'][2] for c in calls if c['args'][:2] == ['pane', 'run']]
                self.assertEqual(runs, [before['panes'][other]['pane_id']])
                results.append(self.normal(box.observe(subprocess.CompletedProcess([], 0, '', err))))
                box.env['HERDR_PANE_ID'] = 'w1:p1'
            if results:
                self.assertEqual(results[1], results[0])

    def test_list_option_prints_the_presets(self):
        seen = self.both(self.box(), ['--list'])
        self.assertIn('4. Conversation + Tasks + Progress', seen['stdout'])

    def test_a_layout_that_does_not_exist_keeps_the_python_usage_error(self):
        seen = self.both(self.box(), ['layout', '9', '--repo', '{repo}'])
        self.assertEqual(seen['code'], 2)

    # -- no terminal: open the picker pane -------------------------------------
    def test_without_a_terminal_the_picker_pane_is_opened_for_the_one_conversation(self):
        seen = self.both(self.box(), ['--repo', '{repo}'])
        self.assertEqual(seen['code'], 0)
        self.assertIn('--entrypoint', json.dumps(seen['herdr']))
        self.assertEqual(self.mutations(seen), ['plugin pane'])

    def test_without_a_terminal_two_conversations_are_never_picked_for_the_user(self):
        seen = self.both(self.box(agents=2), ['layout', '2', '--repo', '{repo}'], env={'HERDR_PLUGIN_CONTEXT_JSON': '{"focused_pane_id": "wT36:c1"}'})
        self.assertEqual(self.mutations(seen), ['plugin pane'])

    # -- the picker, in a terminal ---------------------------------------------
    def test_escape_in_the_layout_picker_makes_no_mutation_call(self):
        # spec #49 line 49 (story 3).
        seen = self.both(self.box(), ['--repo', '{repo}'], tty_keys=['\x1b'])
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertEqual(self.mutations(seen), [])
        self.assertEqual(sorted(seen['files']), ['repo/TODO.md'], 'nothing written')

    def test_q_in_the_layout_picker_also_cancels(self):
        seen = self.both(self.box(), ['--repo', '{repo}'], tty_keys=['q'])
        self.assertEqual(self.mutations(seen), [])

    def test_picker_option_4_applies_conversation_tasks_progress(self):
        seen = self.both(self.box(), ['--repo', '{repo}'], tty_keys=['4', '\r'])
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertEqual(json.loads([v for k, v in seen['files'].items() if k.endswith('preferences.json')][0]), {'layout': 4})

    def test_enter_in_the_layout_picker_applies_the_chosen_layout(self):
        seen = self.both(self.box(), ['--repo', '{repo}'], tty_keys=['3', '\r'])
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertIn('pane move', self.mutations(seen))
        self.assertEqual(json.loads([v for k, v in seen['files'].items() if k.endswith('preferences.json')][0]), {'layout': 3})

    def test_escape_in_the_conversation_picker_makes_no_mutation_call(self):
        # spec #49 line 49 (story 3): also the first picker, before the layout one.
        seen = self.both(self.box(agents=2), ['--repo', '{repo}'], tty_keys=['\x1b'])
        self.assertEqual(seen['code'], 0, seen['stderr'])
        self.assertEqual(self.mutations(seen), [])
        self.assertNotIn('pane get', ' '.join(' '.join(c['args'][:2]) for c in seen['herdr']))

    # -- the panels not yet ported ---------------------------------------------
    def stub(self, box, name='stub'):
        record = box.root / (name + '.json')
        script = box.root / (name + '.py')
        script.write_text('import json, os, sys\njson.dump({"argv": sys.argv[1:], "full": os.environ.get("WATCHDOG_FULL_CONTROLS")}, open(%r, "w"))\nraise SystemExit(7)\n' % str(record))
        return script, record

    @unittest.skipIf(SUBJECT == REFERENCE, 'forwarding is a property of the Rust binary')
    def test_full_controls_forwards_tasks_and_progress_whole_to_python(self):
        # spec #49 line 61 (story 15): same arguments, same exit code.
        box = self.box()
        script, record = self.stub(box)
        for role in ('tasks', 'progress'):
            args = ['panel', role, '--repo', str(box.repo), '--yazi-client-id', '123', '--binding-file', '/x/b.json']
            box.env.update(WATCHDOG_FULL_CONTROLS='1', WATCHDOG_PY_ENTRY=str(script))
            run = box.run(SUBJECT, args)
            self.assertEqual(run.returncode, 7, run.stderr)
            seen = json.loads(record.read_text())
            self.assertEqual(seen, {'argv': args, 'full': '1'})
            self.assertEqual([c for c in box.herdr.calls()], [], 'the binary did not touch Herdr')

    @unittest.skipIf(SUBJECT == REFERENCE, 'forwarding is a property of the Rust binary')
    def test_panels_not_yet_ported_are_still_opened_from_python(self):
        box = self.box()
        script, record = self.stub(box)
        box.env.update(WATCHDOG_PY_ENTRY=str(script))
        for args in (['panel', 'artifacts', '--repo', str(box.repo)], ['pane', 'agents', '--repo', str(box.repo)],
                     ['plugin-panel', 'tasks']):
            run = box.run(SUBJECT, args)
            self.assertEqual((run.returncode, json.loads(record.read_text())['argv']), (7, args))

    @unittest.skipIf(SUBJECT == REFERENCE, 'forwarding is a property of the Rust binary')
    def test_external_panel_state_cannot_redirect_the_native_launcher(self):
        # #97 L28: external companion files cannot change the Watchdog launch path.
        box = self.box()
        script, record = self.stub(box)
        box.env.update(WATCHDOG_PY_ENTRY=str(script))
        key = None
        listed = json.loads(box.run(SUBJECT, ['list', '--repo', '{repo}']).stdout)['sessions'][0]
        import hashlib
        key = hashlib.sha256('\0'.join((listed['kind'], listed['account'], listed['session'])).encode()).hexdigest()
        (box.root / 'lu-state' / (key + '.binding.json')).write_text('{}')
        (box.root / 'lu-state' / (key + '.pane.json')).write_text('{}')
        box.herdr.clear_calls()
        run = box.run(SUBJECT, ['layout', '2', '--repo', '{repo}'])
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertFalse(record.exists(), 'native launch does not use an external companion check')
        self.assertTrue(list((box.root / 'wstate').glob('*.json')))


if __name__ == '__main__':
    unittest.main()


# -- `watchdog pane resume|watch|reconcile|queue-snapshot|resolve-queue|recover-notice` (T31) -------------
# Spec #49 story 26: the leader unsticks a queue the same way as before, on records made by either
# implementation. Each case builds the same saved records in two sandboxes (the Python reference and the
# subject), runs the command, and compares stdout, stderr, exit code, state files and Herdr mutations.
VOLATILE_RECOVERY = VOLATILE + ((re.compile(r'\.reconciled\.\d{15,}\.'), '.reconciled.<NS>.'),)
IDENT = ['w1:p1', 'T1', 'codex', 's-1']
OTHER = ['w1:p1', 'T9', 'codex', 's-1']
WAITING = ['pane', 'resume']


def lock_dir(box):
    return box.root / 'state/herdr-watchdog/pane-locks'


def pane_key(box, pane='w1:p1'):
    return hashlib.sha256((str(box.herdr.socket_path) + '\0' + pane).encode()).hexdigest()


def pending_of(box, pane='w1:p1'):
    return lock_dir(box) / (pane_key(box, pane) + '.pending.json')


def sidecar(box, suffix, pane='w1:p1'):
    return lock_dir(box) / (pane_key(box, pane) + suffix)


def make_job(text='Olá, líder', delivery_id=None, **fields):
    job = dict(version=1, delivery_id=delivery_id or hashlib.md5(text.encode()).hexdigest(), pane='w1:p1',
               session=None, identity=IDENT, text=text, phase='waiting', on_confirm=None, enter='Enter',
               last_progress_at=time.time())
    job.update(fields)
    return job


def save_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    path.write_text(json.dumps(value, indent=2))
    path.chmod(0o600)


def observe_recovery(box, p=None, **extra):
    calls = [c['args'] for c in box.herdr.calls()
             if c['via'] == 'cli' and c['args'][:2] not in (['agent', 'get'], ['agent', 'read'])]
    pane = box.herdr.pane('w1:p1')
    seen = dict(stdout=box.norm(p.stdout) if p else '', stderr=box.norm(p.stderr) if p else '',
                code=p.returncode if p else None, files=box.files(), calls=calls,
                submitted=pane['submitted'], draft=pane['draft'], keys=pane.get('keys', []), **extra)
    text = RANDOM.sub('<RANDOM>', json.dumps(seen))
    for pattern, replacement in VOLATILE_RECOVERY:
        text = pattern.sub(replacement, text)
    return json.loads(text)


class RecoveryParityTests(unittest.TestCase):
    """The six recovery commands over saved delivery records (spec #49 story 26; docs/dispatch.md, R1 and "Fila travada")."""

    def twin(self, scenario):
        boxes = []
        for binary in (REFERENCE, SUBJECT):
            box = Sandbox()
            self.addCleanup(box.close)
            boxes.append((box, binary))
        seen, failures = [None, None], []

        def work(index):
            try:
                seen[index] = scenario(*boxes[index])
            except BaseException as error:  # reported on the main thread
                failures.append(error)
        threads = [threading.Thread(target=work, args=(i,)) for i in (0, 1)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        if failures:
            raise failures[0]
        self.assertEqual(seen[1], seen[0])
        return seen[1]

    def run_case(self, prepare, args):
        """`prepare(box)` saves the records and returns the substitutions for `{name}` in `args`."""
        def scenario(box, binary):
            names = prepare(box) or {}
            argv = []
            for arg in args:
                for key, value in names.items():
                    arg = arg.replace('{' + key + '}', str(value))
                argv.append(arg)
            p = box.run(binary, argv, timeout=90)
            box.reap()
            return observe_recovery(box, p)
        return self.twin(scenario)

    # -- resume ---------------------------------------------------------------------------------
    def test_resume_of_an_already_consumed_delivery_reports_consumed_and_sends_nothing(self):
        # spec #49 story 26 + DRAWERS.md Entrega ("retomar uma entrega ja consumida devolve consumida sem tocar no pane").
        def prepare(box):
            callback = box.root / 'state/callback.json'
            save_json(callback, {'status': 'awaiting'})
            save_json(pending_of(box), make_job(phase='submitting', keys=['Enter'], confirmation_started_at=time.time(),
                                                on_confirm=dict(path=str(callback), expected={'status': 'awaiting'},
                                                                value={'status': 'confirmed'})))
            return dict(record=pending_of(box))
        seen = self.run_case(prepare, ['pane', 'resume', '{record}'])
        self.assertEqual((seen['code'], seen['stdout'], seen['stderr']), (0, '', ''))
        self.assertEqual((seen['calls'], seen['submitted'], seen['keys']), ([], [], []))
        self.assertEqual([f for f in seen['files'] if f.endswith('.pending.json')], [])
        self.assertEqual(json.loads(seen['files']['state/callback.json']), {'status': 'confirmed'})

    def test_resume_continues_from_the_saved_step_and_never_pastes_again(self):
        # spec #49 story 26 + docs/dispatch.md R1 ("resume continua a etapa salva, sem repetir o paste").
        def prepare(box):
            box.herdr.set_draft('w1:p1', 'Olá, líder')
            save_json(pending_of(box), make_job(phase='materialized', confirmation_started_at=time.time()))
            return dict(record=pending_of(box))
        seen = self.run_case(prepare, ['pane', 'resume', '{record}'])
        self.assertEqual((seen['code'], seen['stderr']), (0, ''))
        self.assertEqual(seen['calls'], [['pane', 'send-keys', 'w1:p1', 'Enter']], 'only the saved next step')
        self.assertEqual(seen['submitted'], ['Olá, líder'])





    def test_resume_of_the_oldest_queued_record_claims_the_pane_and_delivers_it(self):
        def prepare(box):
            queued = sidecar(box, '.queued.1700000000000000000.aaaa.json')
            save_json(queued, make_job())
            return dict(record=queued)
        seen = self.run_case(prepare, ['pane', 'resume', '{record}'])
        self.assertEqual((seen['code'], seen['stderr']), (0, ''))
        self.assertEqual(seen['submitted'], ['Olá, líder'])
        self.assertEqual([c[1] for c in seen['calls']], ['send-text', 'send-keys'])

    def test_resume_refuses_a_record_outside_the_pane_lock(self):
        def prepare(box):
            stray = box.root / 'state/elsewhere.json'
            save_json(stray, make_job())
            return dict(record=stray)
        seen = self.run_case(prepare, ['pane', 'resume', '{record}'])
        self.assertEqual((seen['code'], seen['calls']), (1, []))
        self.assertIn('Watchdog: Registro fora da trava do pane', seen['stderr'])

    def test_resume_of_a_missing_record_is_an_error_with_the_same_message(self):
        seen = self.run_case(lambda box: dict(record=box.root / 'state/none.json'), ['pane', 'resume', '{record}'])
        self.assertEqual(seen['code'], 1)
        self.assertIn('[Errno 2] No such file or directory', seen['stderr'])

    def test_resume_waits_behind_a_pending_delivery_without_holding_the_lock(self):
        # docs/dispatch.md: queued items wait their turn; the lease is not held while waiting. Pending first, then queued.
        def scenario(box, binary):
            first = sidecar(box, '.queued.1700000000000000000.aaaa.json')
            save_json(pending_of(box), make_job('primeira'))
            save_json(first, make_job('segunda'))
            p = box.start(binary, ['pane', 'resume', str(first)])
            time.sleep(1.5)
            waiting = p.poll() is None
            # the lease is free meanwhile: another writer can take it
            probe = subprocess.run([sys.executable, '-c', PROBE.split('try:\n    send')[0], 'w1:p1'], capture_output=True,
                                   text=True, env=dict(box.env, **PYTHON_PATH), cwd=ROOT, timeout=30)
            p.kill()
            p.wait()
            box.reap()
            return dict(waiting=waiting, probe=probe.stdout.split(), calls=[c for c in box.herdr.calls() if c['args'][:1] == ['pane']])
        seen = self.twin(scenario)
        self.assertEqual(seen, dict(waiting=True, probe=['free'], calls=[]))

    # -- reconcile ------------------------------------------------------------------------------
    def uncertain(self, **fields):
        return make_job(phase='uncertain', uncertain_phase='pasting', error='Confirmação ausente', observed_composer=[],
                        suspended_at=time.time(), **fields)








    # -- queue-snapshot -------------------------------------------------------------------------
    def waiting(self, box):
        """A delivery waiting at the front and one saved behind it."""
        save_json(pending_of(box), make_job('frente', 'id-frente'))
        save_json(sidecar(box, '.queued.1700000000000000001.bbbb.json'), make_job('segunda', 'id-segunda'))

    def test_queue_snapshot_lists_the_front_and_the_queue_with_their_ids(self):
        # spec #66, story 35: "ver com `watchdog pane queue-snapshot` o que espera no meu pane, sem alterá-la".
        seen = self.run_case(lambda box: self.waiting(box) and None, ['pane', 'queue-snapshot', '--pane', 'w1:p1'])
        self.assertEqual((seen['code'], seen['stderr'], seen['calls']), (0, '', []))
        listed = json.loads(seen['stdout'])
        self.assertEqual([item['id'] for item in listed], ['id-frente', 'id-segunda'])

    def test_queue_snapshot_of_a_pane_with_nothing_waiting_is_an_empty_list(self):
        seen = self.run_case(lambda box: None, ['pane', 'queue-snapshot', '--pane', 'w1:p1'])
        self.assertEqual((seen['code'], seen['stdout']), (0, '[]\n'))

    @unittest.skipIf(os.environ.get('WATCHDOG_SKIP_SLOW'), 'slow: waits the 30 s of the contract')
    def test_a_record_saved_by_one_implementation_is_resumed_by_the_other(self):
        # spec #49 story 26 + Testing Decisions (interop): recovery over records created by Python AND by Rust.
        failures = []

        def cross(writer, finisher):
            try:
                box = Sandbox()
                self.addCleanup(box.close)
                box.herdr.set_draft('w1:p1', 'rascunho humano')
                p = box.run(writer, READY, timeout=90)
                self.assertEqual(p.returncode, 2, p.stderr)
                box.reap()  # the writer's own watcher goes away; the other implementation takes over
                record, = lock_dir(box).glob('*.pending.json')
                box.herdr.set_draft('w1:p1', '')
                done = box.run(finisher, ['pane', 'resume', str(record)], timeout=60)
                self.assertEqual((done.returncode, done.stderr), (0, ''), writer + ' -> ' + finisher)
                self.assertEqual(box.herdr.pane('w1:p1')['submitted'], [READY_TEXT])
                self.assertEqual([c['args'][:2] for c in box.herdr.calls() if c['args'][:1] == ['pane']],
                                 [['pane', 'send-text'], ['pane', 'send-keys']], 'one paste in total, never a second')
                self.assertEqual(list(lock_dir(box).glob('*.pending.json')), [])
            except BaseException as error:
                failures.append(error)
        threads = [threading.Thread(target=cross, args=pair) for pair in ((SUBJECT, REFERENCE), (REFERENCE, SUBJECT))]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        if failures:
            raise failures[0]

    # -- watch + argument handling --------------------------------------------------------------
    def test_watch_finishes_a_saved_queue_and_exits(self):
        def scenario(box, binary):
            save_json(pending_of(box), make_job())
            p = box.run(binary, ['pane', 'watch', str(pending_of(box))], timeout=60)
            box.reap()
            return observe_recovery(box, p)
        seen = self.twin(scenario)
        self.assertEqual((seen['code'], seen['stderr']), (0, ''))
        self.assertEqual(seen['submitted'], ['Olá, líder'])
        self.assertEqual([c[1] for c in seen['calls']], ['send-text', 'send-keys'])

    def test_watch_of_a_missing_record_ends_quietly(self):
        seen = self.run_case(lambda box: dict(record=box.root / 'state/none.json'), ['pane', 'watch', '{record}'])
        self.assertEqual((seen['code'], seen['stdout'], seen['stderr']), (0, '', ''))

    def test_argument_errors_and_spellings_only_argparse_decides_have_the_same_output(self):
        for args in (['pane', 'resume'], ['pane', 'queue-snapshot'], ['pane', 'queue-snapshot', '--pane=w1:p1'],
                     ['pane', 'queue-snapshot', '--help']):
            seen = self.run_case(lambda box: None, args)
            self.assertNotEqual(seen['code'], None)
            self.assertEqual(seen['calls'], [], args)

    def test_the_commands_of_the_uncertain_state_are_gone_with_the_same_usage_error(self):
        # spec #66, "Comandos de recuperação": `reconcile`, `resolve-queue` e `recover-notice` saem.
        for args in (['pane', 'reconcile', 'x', '--resolution', 'retired', '--evidence', 'e'],
                     ['pane', 'resolve-queue', '--pane', 'w1:p1', '--evidence', 'e'],
                     ['pane', 'recover-notice', '--pane', 'w1:p1']):
            seen = self.run_case(lambda box: None, args)
            self.assertEqual(seen['code'], 2, args)
            self.assertIn('invalid choice', seen['stderr'])
            self.assertEqual(seen['calls'], [])


class PluginPanelParityTests(unittest.TestCase):
    """T40, spec #49 L57/L63 and #66 pane link: identical state and Herdr startup.

    As in the Tasks PTY contract, compare rendered content rather than curses vs
    ratatui terminal control sequences. Noninteractive forms compare every byte.
    """
    def test_plugin_artifacts_persists_the_same_link_before_opening_the_screen(self):
        from test_artifacts_yazi import Terminal
        box = Sandbox()
        self.addCleanup(box.close)
        box.herdr.state['panes'] = []
        box.herdr._write()
        box.agent('codex', 'w1:p1', 't40-parity', transcript_lines=ArtifactsParityTests.patch(
            'ok', '*** Add File: parity-evidence.txt'))
        (box.repo / 'parity-evidence.txt').write_text('same bytes\n')
        box.herdr.add_pane('w1:panel', terminal_id='panel-terminal')
        env = dict(box.env, TERM='xterm-256color', HERDR_PANE_ID='w1:panel',
                   HERDR_PLUGIN_CONTEXT_JSON=json.dumps(dict(focused_pane_id='w1:p1')))
        seen = []
        for binary in (REFERENCE, SUBJECT):
            shutil.rmtree(box.root / 'wstate', ignore_errors=True)
            box.herdr.clear_calls()
            terminal = Terminal([binary, 'plugin-panel', 'artifacts', '--repo', str(box.repo)], env)
            try:
                self.assertTrue(terminal.wait_for('parity-evidence.txt'), terminal.output.decode(errors='replace'))
                file, = (box.root / 'wstate').glob('pane-*.json')
                state = json.loads(file.read_text())
                state['yazi_client_id'] = '<TIME_NS>'
                calls = box.herdr.calls()
                os.write(terminal.master, b'q')
                code = terminal.process.wait(timeout=5)
                seen.append(dict(state=state, file=file.name, calls=calls, code=code))
            finally:
                terminal.close()
        self.assertEqual(seen[1], seen[0])

    def test_unserved_argument_forms_keep_stdout_stderr_exit_state_and_calls(self):
        # #49 L78: coexistence keeps argparse behavior; no pane mutation for usage.
        for args in (['plugin-panel', '--help'], ['plugin-panel', 'unknown'], ['panel', 'artifacts', '--help']):
            box = Sandbox()
            self.addCleanup(box.close)
            seen = []
            for binary in (REFERENCE, SUBJECT):
                box.herdr.clear_calls()
                seen.append(box.observe(box.run(binary, args)))
            self.assertEqual(seen[1], seen[0])
            self.doCleanups()


class TabCleanupParityTests(unittest.TestCase):
    both = ParityTests.both

    def test_cleanup_help_and_usage_are_forwarded(self):
        # Issue #92 L23: installed binary preserves the Python command interface.
        for args in (['tab-cleanup', '--help'], ['tab-cleanup'],
                     ['tab-cleanup', 'aplicar', 'w1']):
            with self.subTest(args=args):
                seen = self.both(args)
                self.assertEqual(seen['code'], 0 if '--help' in args else 2)
                self.assertEqual(seen['herdr'], [])

    @unittest.skipIf(SUBJECT == REFERENCE, 'requires the Rust binary')
    def test_cleanup_reaches_python_with_identical_args_and_exit_code(self):
        # T65 leader ruling: normal path forwards all four verbs, without full controls.
        box = Sandbox()
        self.addCleanup(box.close)
        script = box.root / 'forward.py'
        script.write_text('import json, sys\nprint(json.dumps(sys.argv[1:]))\nraise SystemExit(37)\n')
        box.env.update(WATCHDOG_PY_ENTRY=str(script), WATCHDOG_PYTHON=sys.executable)
        for command in ('abrir', 'painel', 'plano', 'aplicar'):
            args = ['tab-cleanup', command, 'w1', '--tabs', 'w1:t2,w1:t3']
            result = box.run(SUBJECT, args)
            self.assertEqual((result.returncode, json.loads(result.stdout)), (37, args))
            self.assertEqual(result.stderr, '')
