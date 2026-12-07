"""Resolve the panel's project panes before asking Entrega for its held view.

Registry knowledge stays in Despacho; Entrega only receives pane identifiers.
All lookups are read-only and unavailable evidence never admits a foreign pane.
"""
import json
from pathlib import Path

from .herdr import Herdr
from .git import repository_key
from .leader_kit import registry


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
    api = api or Herdr()
    try:
        workspaces = api.call('workspace', 'list')['workspaces']
    except (OSError, RuntimeError, ValueError, KeyError, TypeError):
        return panes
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
    return panes


def held_deliveries(repo, binding_file=None):
    from .pane_delivery import held_deliveries as held
    return held(panes=project_panes(repo, binding_file))
