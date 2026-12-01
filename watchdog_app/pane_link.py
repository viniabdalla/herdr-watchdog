"""The Vínculo is the leader's pane (spec #66, "Vínculo pelo pane"; ticket #70).

A link stores the project and the ID of the leader's pane. Whoever runs in that pane is the leader:
a cleared session, a reopened conversation or Claude swapped for Codex leave the link as it is.
Nothing here proves a session, an account, a process or a folder; those are read when asked
("who is in this pane now?") and never gate a send.

The state file keeps the shape older versions wrote (`repo`, `binding`, `panes`, ...), so a link
written by an older version keeps working: its pane is used.
"""
from contextlib import contextmanager
from .compat import fcntl
from dataclasses import asdict, fields, replace
import hashlib
import json
from pathlib import Path
import re

HARNESSES = ('claude', 'codex')
NO_AGENT_KEY = ('kind', 'session', 'account', 'pane', 'terminal', 'workspace', 'history', 'pid', 'started')


class LeaderGone(RuntimeError):
    """The leader's pane no longer exists or hosts neither Claude nor Codex (one sentence)."""


def gone_text(pane):
    return 'O pane ' + pane + ' não existe mais.'


def no_agent_text(pane):
    return 'O pane ' + pane + ' não tem Claude nem Codex rodando.'


def key(repo, pane):
    """The link of a project and a pane: one file, whatever conversation runs in the pane."""
    return hashlib.sha256(('pane\0' + str(Path(repo).resolve()) + '\0' + pane).encode()).hexdigest()


def file_for(root, repo, pane):
    return Path(root) / ('pane-' + key(repo, pane) + '.json')


def agent_in(api, pane):
    """The agent in the pane now, or `LeaderGone` with the sentence that says why."""
    try:
        agent = api.call('agent', 'get', pane)['agent']
    except RuntimeError as error:
        if re.search(r'unknown pane|not found|no such|not exist', str(error), re.I):
            raise LeaderGone(gone_text(pane)) from error
        raise
    if agent.get('pane_id', pane) != pane or agent.get('agent') not in HARNESSES:
        raise LeaderGone(no_agent_text(pane))
    return agent


def folder_of(api, pane):
    """The current folder of the pane, for the preview; `None` when Herdr does not say."""
    try:
        live = api.call('pane', 'get', pane)['pane']
    except (RuntimeError, KeyError, TypeError, ValueError):
        return None
    return live.get('foreground_cwd') or live.get('cwd') or None


def session_of(agent):
    value = (agent.get('agent_session') or {}).get('value')
    return value if isinstance(value, str) else ''


def live_binding(binding, agent):
    """The stored binding refreshed from the agent now in the pane (same pane, whoever runs there).

    A different conversation does not carry the previous one's transcript: it stays unknown until the
    engine advertises it (spec #66, "Identidade responde ... agora"; ticket #71)."""
    kind, session, terminal = agent['agent'], session_of(agent), agent.get('terminal_id', binding.terminal)
    if (kind, session, terminal) == (binding.kind, binding.session, binding.terminal):
        return binding
    if (kind, session) == (binding.kind, binding.session):
        return replace(binding, terminal=terminal)
    return replace(binding, kind=kind, session=session, terminal=terminal, history='',
                   account=binding.account if kind == binding.kind else '')


def synthesized(runtime, api, pane, agent):
    """A binding for a pane the engine does not advertise: only what Herdr says about the pane."""
    live = api.call('pane', 'get', pane)['pane']
    return runtime.Binding(kind=agent['agent'], session=session_of(agent), account='', pane=pane,
                           terminal=agent.get('terminal_id') or live.get('terminal_id', ''),
                           workspace=live.get('workspace_id') or agent.get('workspace_id', ''),
                           history='', pid=0, started='')


def link_files(root, repo):
    """Every state file of this project that holds a link (older versions keyed them by session)."""
    result = []
    for path in sorted(Path(root).glob('*.json')):
        try:
            data = json.loads(path.read_text())
        except (OSError, ValueError):
            continue
        if (isinstance(data, dict) and isinstance(data.get('binding'), dict) and data.get('repo') == str(Path(repo).resolve())
                and data.get('ownership', 'active') == 'active' and data['binding'].get('pane')):
            result.append((path, data))
    return result


def find(root, repo, pane):
    """The link file of this project and pane: the canonical one, else one an older version wrote."""
    canonical = file_for(root, repo, pane)
    candidates = link_files(root, repo)
    for path, data in candidates:
        if path == canonical:
            return path, data
    for path, data in candidates:
        if data['binding']['pane'] == pane:
            return path, data
    return None, None


@contextmanager
def lock(file):
    file = Path(file)
    file.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    with file.with_suffix('.lock').open('a') as stream:
        fcntl.flock(stream, fcntl.LOCK_EX)
        yield


def fresh(store, repo, binding):
    """A new link: the panel state older versions started from, keyed by the pane."""
    return {'version': 1, 'repo': str(Path(repo).resolve()), 'binding': asdict(binding), 'panes': {},
            'yazi_client_id': str(__import__('time').time_ns()), 'layout': store.preference()}


def stored_fields(binding):
    """The binding as the state file records it: only its own fields (the key is not stored)."""
    return {f.name: getattr(binding, f.name) for f in fields(binding)}


def choices(api, workspace):
    """The panes of the workspace with Claude or Codex in them: what "Trocar líder" offers."""
    return [agent for agent in api.call('agent', 'list')['agents']
            if agent.get('workspace_id') == workspace and agent.get('agent') in HARNESSES]


def linked(binding, stem):
    """The binding filed under the link's name (the pane, or the name an older version gave the file)."""
    cls = type(binding)

    class Linked(cls):
        key = property(lambda self: stem)
    return Linked(**{f.name: getattr(binding, f.name) for f in fields(binding)})


def leader_binding(runtime, api, pane, candidates):
    """The binding of the pane now: the engine's full one when it advertises exactly one, else what Herdr says.

    Raises `LeaderGone` (one sentence) when the pane is gone or hosts neither Claude nor Codex."""
    agent = agent_in(api, pane)
    same = [b for b in candidates if b.pane == pane and (b.kind, b.session) == (agent['agent'], session_of(agent))]
    return same[0] if len(same) == 1 else synthesized(runtime, api, pane, agent)
