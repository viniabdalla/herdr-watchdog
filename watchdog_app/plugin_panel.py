"""Native plugin pane entry: select and persist a binding before opening its UI."""
import argparse
import os
from pathlib import Path

from dataclasses import asdict

from . import bindings, pane_link
from .herdr import Herdr
from .store import Store


def launch(role, repo, file):
    if role == 'tasks':
        from .tasks_ui import run
    elif role == 'progress':
        from .progress_ui import run
    else:
        from .app import main
        return main(['panel',role,'--repo',str(repo),'--binding-file',str(file)])
    run(repo,file)


def main(argv=None):
    from .app import context, link_for
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('role',choices=('tasks','progress','artifacts'))
    parser.add_argument('--repo',type=Path,default=Path(os.environ.get('WATCHDOG_REPO') or context().get('focused_pane_cwd') or Path.cwd()))
    args=parser.parse_args(argv)
    repo=args.repo.expanduser().resolve()
    candidates,errors=bindings.discover(repo)
    binding=None
    # The link is the leader's pane (spec #66): the one named, else the one that was focused when the
    # entry was opened. A pane without Claude or Codex falls back to choosing the conversation.
    pane=os.environ.get('WATCHDOG_PANE') or (context().get('focused_pane_id') if not os.environ.get('WATCHDOG_SESSION') else None)
    if pane:
        try:
            binding=pane_link.leader_binding(bindings.engine(),Herdr(),pane,candidates)
        except pane_link.LeaderGone:
            binding=None
    if binding is None:
        try:
            binding=bindings.select(candidates,pane=os.environ.get('WATCHDOG_PANE'),session=os.environ.get('WATCHDOG_SESSION'),repo=repo,errors=errors)
        except bindings.ChoiceRequired as choice:
            import curses
            from .picker import choose_conversation
            binding=curses.wrapper(choose_conversation,choice.choices)
            if binding is None:return 0
    store=Store()
    binding=link_for(store,binding,repo)
    file=store.root/(binding.key+'.json')
    with store.lock(binding):
        state=store.load(binding,repo,link=True)
        state['binding']=asdict(binding)
        state['binding_file']=str(file)
        # Native context names this newly created plugin panel, not its leader.
        pane_id=os.environ.get('HERDR_PANE_ID')
        if pane_id:
            panel=Herdr().call('pane','get',pane_id)['pane']
            existing=state['panes'].get(args.role)
            if existing and existing['pane_id'] != pane_id:
                raise RuntimeError('A bound panel already exists; reopen it instead of replacing ownership')
            state['panes'][args.role]=panel
        store.save(binding,state)
    launch(args.role,repo,file)
    return 0
