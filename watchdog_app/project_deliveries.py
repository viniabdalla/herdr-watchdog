"""Resolve the panel's project panes before asking Entrega for its held view.

Registry knowledge stays in Despacho; Entrega only receives pane identifiers.
All lookups are read-only and unavailable evidence never admits a foreign pane.
"""
import json
import os
import time
from pathlib import Path

from .herdr import Herdr
from .git import repository_key
from .leader_kit import registry

_workspace_panes = {}


def workspace_panes(repo, api):
    # #94: only workspace discovery is slow. Binding, registry and delivery records
    # are still read each round, so new local notices never wait for this cache.
    scope = (repo, os.environ.get('HERDR_SOCKET_PATH'), os.environ.get('XDG_STATE_HOME'),
             tuple(api.prefix))
    now = time.monotonic()
    previous = _workspace_panes.get(scope)
    if previous is not None and now - previous[0] < 60:
        return previous[1]
    panes = set()
    try:
        workspaces = api.call('workspace', 'list')['workspaces']
        key = repository_key(repo)
        for workspace in workspaces:
            try:
                checkout = workspace.get('worktree', {}).get('checkout_path')
                if not checkout or repository_key(checkout) != key:
                    continue
                panes.update(p['pane_id'] for p in api.call('pane', 'list', '--workspace',
                             workspace['workspace_id'])['panes'] if p.get('pane_id'))
            except (OSError, RuntimeError, ValueError, KeyError, TypeError, AttributeError):
                continue
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, AttributeError):
        pass
    _workspace_panes[scope] = (now, panes)
    return panes


def project_panes(repo, binding_file=None, api=None):
    repo = Path(repo).resolve()
    panes = set()
    if binding_file:
        try:
            state = json.loads(Path(binding_file).read_text())
            if Path(state['repo']).resolve() == repo and state['binding'].get('pane'):
                panes.add(state['binding']['pane'])
        except (OSError, ValueError, KeyError, TypeError):
            pass
    try:
        panes.update(row['pane'] for row in registry(repo)['executors']
                     if isinstance(row, dict) and row.get('pane'))
    except (OSError, RuntimeError, ValueError, KeyError, TypeError):
        pass
    panes.update(workspace_panes(repo, api or Herdr()))
    return panes


def held_deliveries(repo, binding_file=None):
    from .pane_delivery import held_deliveries as held
    records = held()
    if not records:
        return []
    panes = project_panes(repo, binding_file)
    return [record for record in records if record['pane'] in panes]
