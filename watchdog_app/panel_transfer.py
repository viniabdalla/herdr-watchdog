"""Panel ownership transfers: what only Clean sessions and the Religar need (spec #66; ticket #72, criterion 4).

Frozen drawer. The link is the pane, so Tasks, Progress, Artifacts and the store never name an ownership
that was released or is being handed over, nor the file it redirects to: they call the functions below, and
with `WATCHDOG_FULL_CONTROLS` unset `successor_file` answers "no redirect" and `current_file` the file as given.
`tests/test_panel_transfer_boundary.py` keeps those words out of the normal path.
"""
from dataclasses import asdict
import copy
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path

from .store import atomic


def full_controls():
    return os.environ.get('WATCHDOG_FULL_CONTROLS') == '1'


FOLLOW_MESSAGE = 'Panel ownership was released; follow the verified successor in Tasks'
RELINQUISHED_MESSAGE = 'This leader relinquished its panels; open the successor binding'


def relinquished(state):
    return state.get('ownership') in ('released', 'transferring')


def assert_active(state, message):
    if relinquished(state):
        raise RuntimeError(message)


def correlated(source, successor):
    """Accept the current incoming hop or a verified hop retained on explicit return."""
    operation = source.get('outgoing_transfer_operation', source.get('transfer_operation'))
    receipts = [{'operation': successor.get('transfer_operation'),
                 'predecessor': successor.get('predecessor_binding')}]
    receipts += successor.get('accepted_incoming_transfers', [])
    return bool(operation) and any(
        receipt.get('operation') == operation and receipt.get('predecessor') == source.get('binding')
        for receipt in receipts)


def current_file(file, repo):
    """The link file the panels should read now: `file` itself, or the end of its correlated redirects."""
    current = Path(file)
    if not full_controls():
        return current
    for _ in range(16):
        data = json.loads(current.read_text())
        if Path(data['repo']).resolve() != Path(repo).resolve():
            raise RuntimeError('Panel redirect belongs to another project')
        if data.get('ownership') != 'released':
            return current
        target = Path(data['successor_binding_file'])
        if target.is_symlink() or target.parent.resolve() != current.parent.resolve():
            raise RuntimeError('Successor binding must stay in Watchdog state')
        value = json.loads(target.read_text())
        if not correlated(data, value):
            raise RuntimeError('Successor panel transfer correlation changed')
        current = target
    raise RuntimeError('Panel redirect chain is cyclic or too long')


def successor_file(session):
    """UI-only explicit redirect of a session whose panels were handed over (Clean sessions); else None.

    Existing dispatch jobs never retarget silently."""
    if not full_controls() or not session.file:
        return None
    data = json.loads(session.file.read_text())
    target = data.get('successor_binding_file')
    if data.get('ownership') != 'released' or not target:
        return None
    path = Path(target)
    if path.is_symlink() or path.parent.resolve() != session.file.parent.resolve():
        raise RuntimeError('Successor binding must stay in Watchdog state')
    value = json.loads(path.read_text())
    if (not correlated(data, value) or
            (data['binding'] != asdict(session.binding) and asdict(session.binding) not in data.get('reopened', []))):
        raise RuntimeError('Successor panel transfer correlation changed')
    return current_file(path, session.repo)


def retired_target(self, target, source_file, source, new, repo):
    """A return may reuse only a released ancestor of the active resource owner.

    Source and destination locks are held by transfer. Every valid change to
    this chain needs its active owner's lock, so the released hops stay fixed.
    """
    current, seen = target, set()
    retired = None
    for _ in range(16):
        if current.is_symlink() or current.parent.resolve() != self.root.resolve():
            raise RuntimeError('Successor binding must stay in Watchdog state')
        value = json.loads(current.read_text())
        if (value.get('repo') != str(repo.resolve()) or not source.get('yazi_client_id') or
                value.get('yazi_client_id') != source['yazi_client_id']):
            raise RuntimeError('Destination belongs to another project or panel group')
        if current == source_file:
            return retired
        if current in seen or value.get('ownership') != 'released':
            raise RuntimeError('Panel ownership already changed; destination is not a released ancestor')
        seen.add(current)
        if retired is None:
            retired = value
            if any(value.get('binding', {}).get(k) != getattr(new, k) for k in ('kind', 'account', 'session')):
                raise RuntimeError('Destination conversation identity differs')
        following = Path(value['successor_binding_file'])
        if following.is_symlink() or following.parent.resolve() != self.root.resolve():
            raise RuntimeError('Successor binding must stay in Watchdog state')
        successor = json.loads(following.read_text())
        if not correlated(value, successor):
            raise RuntimeError('Successor panel transfer correlation changed')
        current = following
    raise RuntimeError('Panel redirect chain is cyclic or too long')

def transfer(self, source_file, old, new, repo, operation_id, *, api):
    """Relinquish first, then activate successor with the same panel resources.

    A crash between writes leaves panels unavailable, never two active owners.
    Tasks/Progress follow the explicit redirect; no terminal process is killed.
    Left Undone's files and companion panel are not transferred or written.
    """
    import copy
    from contextlib import ExitStack
    target = self.root / (new.key + '.json')
    source_file = Path(source_file)
    if source_file.resolve() != (self.root / (old.key + '.json')).resolve():
        raise RuntimeError('Panel transfer requires the canonical Watchdog binding file')
    with ExitStack() as stack:
        for binding in sorted({b.key: b for b in (old, new)}.values(), key=lambda b: b.key):
            stack.enter_context(self.lock(binding))
        state = json.loads(source_file.read_text())
        if (old.key == new.key and state.get('last_refresh_operation') == operation_id and
                state.get('binding') == asdict(new) and state.get('repo') == str(repo.resolve()) and
                state.get('ownership', 'active') == 'active'):
            return str(source_file)
        if state.get('binding') != asdict(old) or state.get('repo') != str(repo.resolve()):
            raise RuntimeError('Source panel ownership changed')
        journal = self.root / 'transfers' / (
            hashlib.sha256(operation_id.encode()).hexdigest() + '.json')
        if journal.exists():
            record = json.loads(journal.read_text())
            if (record.get('operation') != operation_id or record.get('source') != str(source_file) or
                    record.get('old') != asdict(old) or record.get('new') != asdict(new) or
                    record.get('repo') != str(repo.resolve())):
                raise RuntimeError('Transfer journal identity changed')
            successor = record['successor']
            if state.get('ownership') in ('released', 'transferring'):
                if state.get('outgoing_transfer_operation') != operation_id:
                    raise RuntimeError('Another operation owns this transfer')
                # The journal was durable before relinquishment. Only this exact
                # operation can repair the target or finish the released seal.
                if target.exists():
                    current = json.loads(target.read_text())
                    if current == record.get('previous_target'):
                        self.save(new, successor)
                    elif current != successor and not (
                            current.get('transfer_operation') == operation_id and
                            current.get('predecessor_binding') == asdict(old) and
                            current.get('binding') == asdict(new) and
                            current.get('repo') == str(repo.resolve()) and
                            current.get('ownership') == 'active'):
                        raise RuntimeError('Successor changed after interrupted transfer')
                else:
                    self.save(new, successor)
                state.update(ownership='released', successor_binding_file=str(target))
                atomic(source_file, state)
                return str(target)
        if state.get('ownership') in ('released', 'transferring'):
            raise RuntimeError('Panel ownership already changed; inspect transfer without retry')
        if state.get('operation') not in (None, 'ready'):
            raise RuntimeError('Panel layout operation is unfinished; transfer was withheld')
        retired = None
        if new.key != old.key and target.exists():
            retired = retired_target(self, target, source_file, state, new, repo)
        panes = {role: (pane if role == 'left_undone' else api.panel(pane, repo))
                 for role, pane in state.get('panes', {}).items()}
        conversation = api.checked({'pane_id':new.pane, 'terminal_id':new.terminal})
        if old.key == new.key:
            # Explicit Religar of the same conversation: refresh in place,
            # preserving incoming transfer correlation for older panels.
            state.setdefault('reopened', []).append(asdict(old))
            state['reopened'] = state['reopened'][-5:]
            state.update(binding=asdict(new), conversation=conversation, panes=panes,
                         last_refresh_operation=operation_id)
            atomic(source_file, state)
            return str(source_file)
        successor = copy.deepcopy(state)
        successor['panes'] = panes
        successor['conversation'] = conversation
        successor.update(binding=asdict(new), binding_file=str(target), ownership='active',
                         transfer_operation=operation_id, predecessor_binding=asdict(old))
        successor['panes'].pop('left_undone', None)
        successor.pop('accepted_incoming_transfers', None)
        successor.pop('reopened', None)
        if retired:
            receipts = list(retired.get('accepted_incoming_transfers', []))
            if retired.get('transfer_operation'):
                receipts.append({'operation':retired['transfer_operation'],
                                 'predecessor':retired['predecessor_binding']})
            successor['accepted_incoming_transfers'] = receipts
            successor['reopened'] = (retired.get('reopened', []) + [retired['binding']])[-5:]
            if retired.get('panes', {}).get('left_undone'):
                successor['panes']['left_undone'] = retired['panes']['left_undone']
        successor.pop('outgoing_transfer_operation', None)
        successor.pop('successor_binding_file', None)
        # Preserve all other resource/layout/client fields exactly. LU stays
        # with its original owner and is outside this product's write scope.
        # transfer_operation/predecessor_binding describe the immutable
        # incoming hop. A later transfer has a separate outgoing seal so
        # panels launched with any earlier binding can still verify it.
        atomic(journal, {'operation': operation_id, 'source': str(source_file),
                         'old': asdict(old), 'new': asdict(new), 'repo': str(repo.resolve()),
                         'successor': successor, 'previous_target': retired})
        state.update(ownership='transferring', outgoing_transfer_operation=operation_id)
        state['panes'] = {k:v for k,v in state['panes'].items() if k=='left_undone'}
        atomic(source_file, state)
        self.save(new, successor)
        state.update(ownership='released', successor_binding_file=str(target))
        atomic(source_file, state)
    return str(target)
