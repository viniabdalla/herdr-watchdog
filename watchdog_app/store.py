"""Watchdog-owned state and locks."""
from contextlib import contextmanager
from dataclasses import asdict
from .compat import fcntl, fsync_directory
import hashlib
import json
import os
from pathlib import Path
import time


def state_root():
    return Path(os.environ.get('WATCHDOG_STATE_DIR', str(
        Path(os.environ.get('XDG_STATE_HOME', str(Path.home() / '.local/state'))) /
        'herdr-watchdog')))


def file_stamp(path, *, follow_symlinks=False):
    """Cheap identity/version of a local input; never reads its contents."""
    try:
        value = Path(path).stat() if follow_symlinks else Path(path).lstat()
        return value.st_dev, value.st_ino, value.st_mtime_ns, value.st_size, value.st_mode
    except (FileNotFoundError, NotADirectoryError):
        return None


def atomic(path, value):
    path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    temporary = path.with_suffix('.tmp.' + str(os.getpid()))
    try:
        with temporary.open("w") as stream:
            stream.write(json.dumps(value, indent=2))
            stream.flush()
            os.fsync(stream.fileno())
        temporary.chmod(0o600)
        temporary.replace(path)
        fsync_directory(path.parent)
    finally:
        temporary.unlink(missing_ok=True)


PANEL_ROLES = frozenset(('tasks', 'progress', 'artifacts', 'files', 'agents'))


def owned_panels(panes):
    return {role: pane for role, pane in panes.items() if role in PANEL_ROLES}


class Store:
    def __init__(self, root=None):
        self.root = Path(root) if root is not None else state_root()

    @contextmanager
    def lock(self, binding):
        self.root.mkdir(parents=True, exist_ok=True, mode=0o700)
        with (self.root / (binding.key + '.lock')).open('a') as stream:
            fcntl.flock(stream, fcntl.LOCK_EX)
            yield

    def load(self, binding, repo, *, link=False):
        file = self.root / (binding.key + '.json')
        if file.exists():
            state = json.loads(file.read_text())
            from .panel_transfer import RELINQUISHED_MESSAGE, assert_active
            assert_active(state, RELINQUISHED_MESSAGE)
            if state['repo'] != str(repo.resolve()):
                raise RuntimeError('This conversation already watches another project; use that project folder')
            # A link is the pane (spec #66): the conversation in it changes without changing the link.
            if not link and any(state['binding'][k] != getattr(binding, k) for k in ('kind', 'session', 'account')):
                raise RuntimeError('Stored conversation identity differs; state was not reused')
            state['panes'] = owned_panels(state.get('panes', {}))
            state['binding'] = asdict(binding)
            return state
        state = {'version': 1, 'repo': str(repo.resolve()), 'binding': asdict(binding),
                 'panes': {}, 'yazi_client_id': str(time.time_ns()), 'layout': self.preference()}
        legacy = self.root / 'preview.json'
        if legacy.exists():
            old = json.loads(legacy.read_text())
            conversation = old.get('conversation', {})
            if (old.get('repo') == state['repo'] and conversation.get('pane_id') == binding.pane
                    and conversation.get('terminal_id') == binding.terminal):
                state['panes'] = owned_panels(old.get('panes', {}))
                state['yazi_client_id'] = old.get('yazi_client_id', state['yazi_client_id'])
                state['adopted_preview'] = True
        return state

    def save(self, binding, state):
        atomic(self.root / (binding.key + '.json'), state)

    def preference(self):
        try:
            value = json.loads((self.root / 'preferences.json').read_text())['layout']
            return value if type(value) is int and value in (1, 2, 3, 4) else 2
        except (OSError, ValueError, KeyError, TypeError):
            return 2

    def remember(self, preset):
        if preset not in (1, 2, 3, 4):
            raise ValueError('Unknown layout')
        atomic(self.root / 'preferences.json', {'layout': preset})

    def transfer(self, source_file, old, new, repo, operation_id, *, api):
        """Hand the panels to another leader. Only Clean sessions and the Religar do; the rules live in panel_transfer."""
        from .panel_transfer import transfer
        return transfer(self, source_file, old, new, repo, operation_id, api=api)
