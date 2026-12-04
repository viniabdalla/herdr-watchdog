"""Clean finished tabs out of a Watchdog orchestration workspace.

A tab may close only when every agent in it is idle/done, every worktree it uses
is merged into the integration branch (the base repo's current branch) and has
no local changes. The leader's tab, the caller's own tab and any tab with a
working/blocked agent are never closed. Worktrees and branches are never touched.

    watchdog tab-cleanup abrir   [WS]               new tab with the interactive panel
    watchdog tab-cleanup painel  [WS]               interactive panel in this terminal
    watchdog tab-cleanup plano   [WS] [--json]      print the plan (read only)
    watchdog tab-cleanup aplicar  WS --tabs ID,...  close those tabs, revalidating each
"""
import argparse
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import time

from .herdr import Herdr

ROOT = Path(__file__).resolve().parent.parent
CLOSE, REVIEW, KEEP = 'FECHAR', 'REVISAR', 'MANTER'
ACTIVE = ('working', 'blocked')
LOG_ROOT = Path(os.environ.get('WATCHDOG_STATE_DIR') or Path.home() / '.local/state/herdr-watchdog') / 'tab-cleanups'
REASONS = {'ativo': 'agente trabalhando', 'base': 'painel do projeto', 'lider': 'tab do líder',
           'propria': 'esta tab', 'nao_mesclado': 'branch não mesclada', 'sujo': 'mudanças locais'}


def herdr(*args):
    return Herdr().call(*args)


def read_tail(pane):
    return Herdr().output('pane', 'read', pane, '--source', 'recent-unwrapped', '--lines', '200')


def git(cwd, *args):
    if not cwd or not os.path.isdir(cwd):
        return 1, ''
    r = subprocess.run(['git', '-C', str(cwd), *args], capture_output=True, text=True)
    return r.returncode, r.stdout.strip()


def toplevel(path):
    rc, out = git(path, 'rev-parse', '--show-toplevel')
    return out if rc == 0 else None


def leaders(base):
    try:
        data = json.loads((Path(base) / '.watchdog' / 'executors.json').read_text())
    except (OSError, ValueError, TypeError):
        return set()
    return {e['leader'] for e in data.get('executors', []) if isinstance(e, dict) and e.get('leader')}


def decide(reasons):
    if reasons & {'ativo', 'base', 'lider', 'propria'}:
        return KEEP
    if reasons & {'nao_mesclado', 'sujo'}:
        return REVIEW
    return CLOSE


def build_plan(ws_id, own_tab=None):
    own_tab = own_tab if own_tab is not None else os.environ.get('HERDR_TAB_ID')
    ws = next(w for w in herdr('workspace', 'list')['workspaces'] if w['workspace_id'] == ws_id)
    tabs = sorted(herdr('tab', 'list', '--workspace', ws_id)['tabs'], key=lambda t: t['number'])
    panes = herdr('pane', 'list', '--workspace', ws_id)['panes']
    agents = {a['pane_id']: a for a in herdr('agent', 'list')['agents']}
    first = [p for p in panes if tabs and p['tab_id'] == tabs[0]['tab_id']]
    base = toplevel(first[0]['cwd']) if first else None
    integ = git(base, 'branch', '--show-current')[1] if base else ''
    lead = leaders(base) if base else set()
    plan = []
    for t in tabs:
        rows, reasons = [], set()
        if t['tab_id'] == own_tab:
            reasons.add('propria')
        for p in (p for p in panes if p['tab_id'] == t['tab_id']):
            a = agents.get(p['pane_id'])
            st = a['agent_status'] if a else 'unknown'
            top = toplevel(p.get('foreground_cwd') or p.get('cwd'))
            branch, merge, dirty = '', '', 0
            if top and top != base and integ:
                branch = git(top, 'branch', '--show-current')[1] or '(detached)'
                merged = git(top, 'merge-base', '--is-ancestor', 'HEAD', integ)[0] == 0
                merge = 'mesclado' if merged else '+' + git(top, 'rev-list', '--count', integ + '..HEAD')[1]
                dirty = len(git(top, 'status', '--porcelain')[1].splitlines())
                if not merged:
                    reasons.add('nao_mesclado')
                if dirty:
                    reasons.add('sujo')
            else:
                reasons.add('base')  # panels, shells and file browsers of the base project stay
            if st in ACTIVE:
                reasons.add('ativo')
            if p['pane_id'] in lead:
                reasons.add('lider')
            kind = a['agent'] if a else ('yazi' if 'Yazi' in (p.get('terminal_title') or '') else 'shell')
            rows.append({'pane': p['pane_id'], 'kind': kind, 'status': st, 'branch': branch,
                         'merge': merge, 'dirty': dirty, 'leader': p['pane_id'] in lead,
                         'title': (p.get('terminal_title_stripped') or '').split(' | ')[0]})
        plan.append({'tab': t['tab_id'], 'label': t['label'], 'action': decide(reasons),
                     'reasons': sorted(reasons), 'rows': rows})
    return {'workspace': ws_id, 'label': ws['label'], 'base': base, 'integration': integ,
            'leaders': sorted(lead), 'panes': len(panes), 'tabs': plan}


def apply(ws_id, wanted, *, own_tab=None, log_root=None):
    """Close the wanted tabs that are still CLOSE right now. Returns (closed, skipped, log)."""
    log = Path(log_root or LOG_ROOT) / f'limpeza-{ws_id}-{time.strftime("%Y%m%d-%H%M%S")}'
    log.mkdir(parents=True, exist_ok=True)
    closed, skipped = [], []
    for tab in wanted:
        current = {t['tab']: t for t in build_plan(ws_id, own_tab)['tabs']}
        t = current.get(tab)
        if t is None:
            skipped.append((tab, 'não existe mais'));continue
        if t['action'] != CLOSE:
            skipped.append((tab, ', '.join(REASONS.get(r, r) for r in t['reasons'])));continue
        for r in t['rows']:
            text = read_tail(r['pane'])
            (log / (r['pane'].replace(':', '_') + '.txt')).write_text(text)
        try:
            herdr('tab', 'close', tab)
            closed.append((tab, t['label']))
        except (RuntimeError, subprocess.CalledProcessError, ValueError, KeyError) as error:
            skipped.append((tab, 'herdr recusou: ' + str(error)))
    (log / 'resultado.json').write_text(json.dumps({'closed': closed, 'skipped': skipped}, ensure_ascii=False, indent=1))
    return closed, skipped, log


def open_tab(ws_id, host_ws=None):
    """Open the panel in a new tab of the caller's workspace and focus it."""
    host_ws = host_ws or os.environ.get('HERDR_WORKSPACE_ID') or ws_id
    made = herdr('tab', 'create', '--workspace', host_ws, '--label', 'Limpeza de tabs',
                 '--cwd', str(ROOT), '--focus')
    pane = made['root_pane']['pane_id']
    cmd = ' '.join(map(shlex.quote, [sys.executable, str(ROOT / 'watchdog'), 'tab-cleanup', 'painel', ws_id]))
    herdr('pane', 'run', pane, 'exec ' + cmd)
    return made['tab']['tab_id'], pane


def default_workspace():
    ws = os.environ.get('HERDR_WORKSPACE_ID')
    if not ws:
        raise RuntimeError('Informe o workspace (ex.: w11) ou rode dentro do herdr')
    return ws


def main(argv=None):
    parser = argparse.ArgumentParser(prog='watchdog tab-cleanup', description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('command', choices=('abrir', 'painel', 'plano', 'aplicar'))
    parser.add_argument('workspace', nargs='?')
    parser.add_argument('--tabs', default='')
    parser.add_argument('--json', action='store_true')
    args = parser.parse_args(argv)
    try:
        ws = args.workspace or default_workspace()
        if args.command == 'abrir':
            tab, pane = open_tab(ws)
            print(f'Watchdog / Limpeza de tabs / {ws} aberto em {tab} ({pane})')
        elif args.command == 'painel':
            import curses
            from .tab_cleanup_ui import CleanupUI
            curses.wrapper(lambda screen: CleanupUI(screen, ws).loop())
        elif args.command == 'plano':
            plan = build_plan(ws)
            if args.json:
                print(json.dumps(plan, ensure_ascii=False, indent=1))
            else:
                print(f"{plan['label']} ({ws}) · integração {plan['integration']}")
                for t in plan['tabs']:
                    why = ', '.join(REASONS.get(r, r) for r in t['reasons'])
                    print(f"{t['action']:<8}{t['tab']:<8}{t['label']}" + (f'  [{why}]' if why else ''))
        else:
            tabs = [t for t in args.tabs.split(',') if t]
            if not tabs:
                parser.error('aplicar exige --tabs ID,ID (as tabs aprovadas)')
            closed, skipped, log = apply(ws, tabs)
            for tab, label in closed:
                print(f'fechada {tab}  {label}')
            for tab, why in skipped:
                print(f'pulei   {tab}  {why}')
            print(f'log: {log}')
        return 0
    except (RuntimeError, OSError, ValueError, KeyError, StopIteration, subprocess.CalledProcessError) as error:
        print('Watchdog: ' + (str(error) or type(error).__name__), file=sys.stderr)
        return 1
