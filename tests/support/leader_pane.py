"""A stand-in for "who is in the leader's pane now" (spec #66), for tests that script the identity engine.

Those tests fake the native engine and have no Herdr at all; the link asks Herdr which agent is in the
pane, so they answer that one question from the bindings they already hold. Never used for the new
link tests, which run against the Herdr double."""
from dataclasses import asdict, is_dataclass
from unittest.mock import patch

from watchdog_app import pane_link


def agent_of(binding):
    value = asdict(binding) if is_dataclass(binding) else dict(binding)
    return dict(pane_id=value['pane'], terminal_id=value['terminal'], workspace_id=value['workspace'],
                agent=value['kind'], agent_status='idle', agent_session=dict(kind='id', value=value['session']))


def pane_agents(*bindings):
    """A patcher: the pane of each binding hosts its agent; any other pane is gone."""
    agents = {(asdict(b) if is_dataclass(b) else b)['pane']: agent_of(b) for b in bindings}

    def agent_in(api, pane):
        if pane not in agents:
            raise pane_link.LeaderGone(pane_link.gone_text(pane))
        return dict(agents[pane])
    return patch.object(pane_link, 'agent_in', side_effect=agent_in)


# For scripts run in a pty: read the binding file the panel was given and answer for its pane.
SCRIPT_PATCH = '''
import json as _json
from pathlib import Path as _Path
from watchdog_app import pane_link as _pane_link
def _agent_in(api, pane):
    _b = _json.loads(_Path(sys.argv[2]).read_text())['binding']
    if pane != _b['pane']:
        raise _pane_link.LeaderGone(_pane_link.gone_text(pane))
    return dict(pane_id=_b['pane'], terminal_id=_b['terminal'], workspace_id=_b['workspace'], agent=_b['kind'],
                agent_status='idle', agent_session=dict(kind='id', value=_b['session']))
_pane_link.agent_in = _agent_in
'''
