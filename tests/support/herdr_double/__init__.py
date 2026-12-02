"""Scripting API for the Herdr double (see ./herdr for the protocol)."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent


class HerdrDouble:
    """Owns a temp dir; `env()` gives an environment with the double first on PATH."""

    def __init__(self, root=None):
        self._tmp = None if root else tempfile.TemporaryDirectory()
        self.root = Path(root or self._tmp.name)
        self.root.mkdir(parents=True, exist_ok=True)
        self.socket_path = self.root / 'herdr.sock'
        self._server = None
        self.state = dict(panes=[], consume_on_enter=True, layout={})
        self._write()
        (self.root / 'calls.jsonl').touch()

    def _write(self):
        (self.root / 'state.json').write_text(json.dumps(self.state))

    def _edit(self, fn):
        self.state = json.loads((self.root / 'state.json').read_text())
        fn(self.state)
        self._write()

    def env(self, base=None):
        env = dict(os.environ if base is None else base)
        env['PATH'] = str(HERE) + os.pathsep + env.get('PATH', '')
        env['HERDR_BIN_PATH'] = str(HERE / 'herdr')
        env['HERDR_DOUBLE_DIR'] = str(self.root)
        env['HERDR_SOCKET_PATH'] = str(self.socket_path)
        return env

    # scripting -------------------------------------------------------
    def add_pane(self, pane_id, terminal_id='term1', workspace_id='w1', tab_id='t1', agent='codex',
                 status='idle', session='s-1', draft='', screen='', cwd=None, pids=(), session_kind='id'):
        pane = dict(pane_id=pane_id, terminal_id=terminal_id, workspace_id=workspace_id, tab_id=tab_id,
                    agent=agent, agent_status=status, session=session, draft=draft, screen=screen,
                    cwd=cwd, submitted=[], pids=list(pids), session_kind=session_kind)
        self._edit(lambda s: s['panes'].append(pane))

    def update_pane(self, pane_id, **fields):
        def f(s):
            for p in s['panes']:
                if p['pane_id'] == pane_id:
                    p.update(fields)
        self._edit(f)

    def remove_pane(self, pane_id):
        # Vini closed the pane by hand: Herdr answers "not found" from now on.
        self._edit(lambda s: s.__setitem__('panes', [p for p in s['panes'] if p['pane_id'] != pane_id]))

    def set_draft(self, pane_id, text):
        self.update_pane(pane_id, draft=text)

    def set_screen(self, pane_id, text):
        self.update_pane(pane_id, screen=text)

    def set_raw_screen(self, pane_id, text=None, ansi=None):
        """Serve a captured real screen verbatim to `pane read` (text and/or ANSI); None keeps the synthetic one."""
        self.update_pane(pane_id, raw_text=text, raw_ansi=ansi)

    def consume_on_enter(self, value=True):
        self._edit(lambda s: s.update(consume_on_enter=value))

    def needs_tab(self, value=True):
        """Enter leaves the draft in place; only Tab submits it (a busy Codex queueing a message)."""
        self._edit(lambda s: s.update(needs_tab=value))

    def start_as(self, kind):
        """`agent start` brings up this harness instead of the one asked for (a launch that cannot be confirmed)."""
        self._edit(lambda s: s.update(start_as=kind))

    def change_identity(self, pane_id, terminal_id):
        self.update_pane(pane_id, terminal_id=terminal_id)

    def change_identity_on_send(self, terminal_id):
        self._edit(lambda s: s.update(change_identity_on_send=terminal_id))

    def ignore_session_report(self, value=True):
        """`pane report-agent-session` succeeds but the pane keeps announcing its old session."""
        self._edit(lambda s: s.update(ignore_session_report=value))

    def delay(self, group_verb, seconds):
        """Answer `<group> <verb>` only after `seconds` (the call is logged first)."""
        self._edit(lambda s: s.setdefault('delay', {}).update({group_verb: seconds}))

    def fail(self, group_verb, message):
        self._edit(lambda s: s.setdefault('fail', {}).update({group_verb: message}))

    # observation -----------------------------------------------------
    def calls(self):
        lines = (self.root / 'calls.jsonl').read_text().splitlines()
        return [json.loads(x) for x in lines]

    def clear_calls(self):
        (self.root / 'calls.jsonl').write_text('')

    def state_now(self):
        return json.loads((self.root / 'state.json').read_text())

    def pane(self, pane_id):
        return next(p for p in json.loads((self.root / 'state.json').read_text())['panes']
                    if p['pane_id'] == pane_id)

    # socket ----------------------------------------------------------
    def start_socket(self):
        self._server = subprocess.Popen([str(HERE / 'herdr'), '--serve-socket', str(self.socket_path)],
                                        env=self.env())
        for _ in range(100):
            if self.socket_path.exists():
                return
            time.sleep(0.05)
        raise RuntimeError('socket did not start')

    def close(self):
        if self._server:
            self._server.terminate()
            self._server.wait()
        if self._tmp:
            self._tmp.cleanup()
