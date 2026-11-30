"""Real processes that look like an interactive agent to the Left Undone engine.

The engine only trusts a process named `codex` or `claude` that is the foreground
group of a terminal and carries HERDR_PANE_ID and the account variable in its
environment, so each fake agent is a copy of `sleep` under that name, started as
the session leader of a pty. Nothing here touches the real Herdr or accounts.
"""
import json
import os
from pathlib import Path
import pty
import shutil
import signal
import time

FAKE_LEFT_UNDONE = Path(__file__).resolve().parent / 'fake_left_undone'
FAKE_PSUTIL = Path(__file__).resolve().parent / 'fake_psutil'


class FakeAgent:
    def __init__(self, root, kind, pane, session, repo, *, terminal=None, account=None, cwd_in_transcript=None,
                 transcript_lines=()):
        root = Path(root)
        self.kind, self.pane, self.session = kind, pane, session
        self.account = Path(account) if account else root / 'accounts' / (kind + '-' + session)
        cwd = str(cwd_in_transcript or repo)
        if kind == 'codex':
            history = self.account / 'sessions/2026/11/29' / ('rollout-2026-11-29T10-00-00-' + session + '.jsonl')
            first = {'type': 'session_meta', 'payload': {'id': session, 'cwd': cwd}}
            variable = 'CODEX_HOME'
        else:
            history = self.account / 'projects/-p' / (session + '.jsonl')
            first = {'sessionId': session, 'cwd': cwd, 'type': 'user', 'message': 'hello'}
            variable = 'CLAUDE_CONFIG_DIR'
        history.parent.mkdir(parents=True, exist_ok=True)
        history.write_text('\n'.join([json.dumps(first)] + list(transcript_lines)) + '\n')
        self.history = history
        bindir = root / 'bin'
        bindir.mkdir(exist_ok=True)
        exe = bindir / kind
        if not exe.exists():
            shutil.copy(shutil.which('sleep'), exe)
        env = {'PATH': '/usr/bin:/bin', 'HERDR_ENV': '1', 'HERDR_PANE_ID': pane, variable: str(self.account)}
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(str(repo))  # a real agent runs inside its project
            os.execve(str(exe), [kind, '600'], env)
        for _ in range(200):
            try:
                if (Path('/proc') / str(self.pid) / 'comm').read_text().strip() == kind and \
                        (Path('/proc') / str(self.pid) / 'environ').read_bytes():
                    break
            except OSError:
                pass
            time.sleep(0.01)
        self.terminal = terminal or 'T-' + pane

    def add_to(self, herdr, **fields):
        herdr.add_pane(self.pane, terminal_id=self.terminal, agent=self.kind, session=self.session,
                       pids=[self.pid], **fields)

    def close(self):
        try:
            os.kill(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
        except OSError:
            pass
        try:
            os.close(self.fd)
        except OSError:
            pass
