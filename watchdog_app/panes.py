"""Open one Watchdog panel without rebuilding the conversation's layout."""
import argparse
import curses
import os
import shutil
import shlex
import re
from pathlib import Path
import sys

from . import bindings, pane_link
from .actions import Session
from .herdr import Herdr
from .picker import setup, text, choose_conversation
from .store import Store

ROLES = ('agents', 'tasks', 'progress', 'artifacts', 'files')


def open_versions(repo, *, api=None):
    api = api or Herdr(os.environ.get('WATCHDOG_SESSION'))
    anchor = os.environ.get('HERDR_PANE_ID')
    if not anchor: raise RuntimeError('No Tasks pane')
    pane = api.call('pane', 'split', anchor, '--direction', 'down', '--cwd', str(repo))['pane']
    from .installation import ROOT
    api.call('pane', 'run', pane['pane_id'], shlex.join([sys.executable, str(ROOT/'watchdog'), 'versions', 'manage']))
    return pane


def open_notes(binding_file, repo, *, api=None):
    """Open the watched worktree's notes, reusing an editor in this workspace."""
    session = Session.for_panel(binding_file, Path(repo).resolve(), link=True)
    api = api or Herdr()
    notes = session.repo / 'docs/notes/session-notes.md'
    with Store(session.file.parent).lock(pane_link.linked(session.binding, session.file.stem)):
        panes = api.call('pane', 'list', '--workspace', session.binding.workspace)['panes']
        for pane in panes:
            info = api.call('pane', 'process-info', '--pane', pane['pane_id'])['process_info']
            for process in info['foreground_processes']:
                argv = process.get('argv') or []
                if not argv or Path(argv[0]).name != 'nvim':
                    continue
                cwd = Path(process.get('cwd') or pane.get('foreground_cwd') or pane.get('cwd') or session.repo)
                if any((cwd / arg).resolve() == notes for arg in argv[1:] if not arg.startswith('-')):
                    api.request('pane.focus', {'pane_id': pane['pane_id']})
                    return pane
        if not notes.exists():
            template = (Path(__file__).resolve().parents[1] / 'docs/templates/session-notes.md').read_text(encoding='utf-8')
            template = re.sub(r'^<!--.*?-->\s*', '', template, flags=re.S)
            notes.parent.mkdir(parents=True, exist_ok=True)
            try:
                with notes.open('x', encoding='utf-8') as stream:
                    stream.write(template)
            except FileExistsError:
                pass
        anchor = next((p for p in panes if p['pane_id'] == os.environ.get('HERDR_PANE_ID')),
                      next((p for p in panes if p['pane_id'] == session.binding.pane), None))
        if anchor is None:
            raise RuntimeError('Nenhum pane no workspace do projeto')
        pane = api.call('pane', 'split', anchor['pane_id'], '--direction', 'down',
                        '--cwd', str(session.repo), '--no-focus')['pane']
        api.call('pane', 'rename', pane['pane_id'], 'Session Notes')
        api.call('pane', 'run', pane['pane_id'], shlex.join(['nvim', str(notes)]))
        api.request('pane.focus', {'pane_id': pane['pane_id']})
        return pane


def choose_panel(screen):
    setup(screen)
    selected = 0
    while True:
        screen.erase()
        text(screen, 0, 0, 'Watchdog / Escolher painel', curses.A_BOLD)
        for i, role in enumerate(ROLES):
            text(screen, i + 2, 0, role.title(), curses.A_REVERSE if i == selected else 0)
        text(screen, screen.getmaxyx()[0] - 2, 0, '↑ ↓ / j k: escolher · Enter: abrir · Esc: cancelar')
        screen.refresh()
        key = screen.getch()
        if key in (27, ord('q')):
            return None
        if key in (10, 13, curses.KEY_ENTER):
            return ROLES[selected]
        if key in (ord('j'), curses.KEY_DOWN):
            selected = (selected + 1) % len(ROLES)
        elif key in (ord('k'), curses.KEY_UP):
            selected = (selected - 1) % len(ROLES)


def open_pane(binding_file, repo, role, *, api=None):
    if role not in ROLES:
        raise ValueError('Painel desconhecido: ' + role)
    if role == 'files' and not shutil.which('yazi'):
        raise RuntimeError('O painel Files precisa do Yazi. Execute install.py para instalá-lo.')
    session = Session.for_panel(binding_file, Path(repo).resolve(), link=True)
    binding, repo = pane_link.linked(session.binding, session.file.stem), session.repo
    api, store = api or Herdr(), Store(session.file.parent)
    from .app import ensure_panels
    with store.lock(binding):
        session.verify()
        state = store.load(binding, repo, link=True)
        if state.get('operation') not in (None, 'ready'):
            raise RuntimeError('O layout ainda está sendo alterado; aguarde antes de abrir o painel')
        state['binding_file'] = str(session.file)
        # A confirmed absence can be recreated. A recycled terminal is refused.
        live = {p['pane_id']: p for p in api.call('pane', 'list', '--workspace', binding.workspace)['panes']}
        existing = state['panes'].get(role)
        if existing:
            current = live.get(existing['pane_id'])
            if current is None:
                del state['panes'][role]
            elif current['terminal_id'] != existing['terminal_id']:
                raise RuntimeError('Pane terminal substituído; não será reutilizado')
        target = state['panes'].get('progress') or state['panes'].get('tasks')
        if not target or target['pane_id'] not in live:
            target = {'pane_id': binding.pane, 'terminal_id': binding.terminal}
        save = lambda: store.save(binding, state)
        ensure_panels(api, state, save, roles=(role,), split_target=target)
        pane = state['panes'][role]
        api.checked(pane)
        api.request('pane.focus', {'pane_id': pane['pane_id']})
        return pane


def main(argv=None):
    from .app import context
    parser = argparse.ArgumentParser(description='Abrir um painel do Watchdog')
    parser.add_argument('role', nargs='?', choices=ROLES)
    parser.add_argument('--repo', type=Path, default=Path(os.environ.get('WATCHDOG_REPO') or
                        context().get('focused_pane_cwd') or Path.cwd()))
    parser.add_argument('--pane', default=os.environ.get('WATCHDOG_PANE'))
    parser.add_argument('--session', default=os.environ.get('WATCHDOG_SESSION'))
    parser.add_argument('--binding-file', type=Path, default=os.environ.get('WATCHDOG_BINDING_FILE'))
    args = parser.parse_args(argv)
    try:
        repo = args.repo.expanduser().resolve()
        tty = sys.stdin.isatty() and sys.stdout.isatty()
        role = args.role
        if role is None:
            if not tty:
                raise RuntimeError('Execute watchdog pane em um terminal para escolher, ou use watchdog pane agents')
            role = curses.wrapper(choose_panel)
            if role is None:
                return 0
        file = args.binding_file
        if file is None:
            candidates, errors = bindings.discover(repo)
            binding = None
            # The link is the leader's pane (spec #66): `--pane`, else the pane this command runs in.
            pane = args.pane or (None if args.session else os.environ.get('HERDR_PANE_ID'))
            if pane:
                try:
                    binding = pane_link.leader_binding(bindings.engine(), Herdr(), pane, candidates)
                except pane_link.LeaderGone as error:
                    if args.pane:
                        raise RuntimeError(str(error)) from error
            if binding is None:
                try:
                    binding = bindings.select(candidates, pane=args.pane, session=args.session,
                                              thread=os.environ.get('CODEX_THREAD_ID'), repo=repo, errors=errors)
                except bindings.ChoiceRequired as choice:
                    if not tty:
                        raise RuntimeError('Informe --pane e --session para escolher a conversa')
                    binding = curses.wrapper(choose_conversation, choice.choices)
                    if binding is None:
                        return 0
            store = Store()
            from .app import link_for
            binding = link_for(store, binding, repo)
            file = store.root / (binding.key + '.json')
            if not file.exists():
                with store.lock(binding):
                    state = store.load(binding, repo, link=True)
                    state['binding_file'] = str(file)
                    store.save(binding, state)
        pane = open_pane(file, repo, role)
        print('Watchdog / ' + role.title() + ' / ' + pane['pane_id'])
        return 0
    except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
        print('Watchdog: ' + str(error), file=sys.stderr)
        return 1
