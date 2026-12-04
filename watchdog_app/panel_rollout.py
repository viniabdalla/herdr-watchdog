"""Inventory and staged, in-place restarts of Watchdog panels on Linux."""
import argparse
import json
import os
from pathlib import Path
import shlex
import signal
import sys
import time
from types import SimpleNamespace

from .herdr import Herdr
from .installation import LoadedRevision
from .panel_presence import _directory, _started
from .store import Store, atomic

ROLES = ('tasks', 'progress', 'artifacts', 'agents')
ROLLOUT_LOCK = SimpleNamespace(key='panel-rollout')


def presence():
    records = {}
    for path in _directory().glob('*.json'):
        try:
            row = json.loads(path.read_text())
            if row['started'] and _started(row['pid']) == row['started']:
                records[row['pid']] = row
        except (OSError, ValueError, KeyError, TypeError):
            continue
    return records


def option(argv, name):
    for i, arg in enumerate(argv):
        if arg == name and i + 1 < len(argv): return argv[i + 1]
        if arg.startswith(name + '='): return arg.split('=', 1)[1]
    return None


def inventory(proc=Path('/proc')):
    records, rows = presence(), []
    for entry in proc.glob('[0-9]*'):
        try:
            argv = (entry/'cmdline').read_bytes().decode().rstrip('\0').split('\0')
            index = next((i for i, a in enumerate(argv)
                          if Path(a).name in ('watchdog', 'watchdog-preview.py')
                          and ((argv[i+1:i+2] == ['panel'] and argv[i+2:i+3] and argv[i+2] in ROLES)
                               or (Path(a).name == 'watchdog-preview.py' and argv[i+1:i+2] and argv[i+1] in ROLES))), None)
            if index is None: continue
            role = argv[index+2] if argv[index+1] == 'panel' else argv[index+1]
            started = _started(entry.name)
            if not started: continue
            env = dict(item.split('=', 1) for item in (entry/'environ').read_text().split('\0') if '=' in item)
            pane = env.get('HERDR_PANE_ID')
            if not pane: continue
            cwd = (entry/'cwd').resolve()
            resolve = lambda p: str((cwd/Path(p)).resolve())
            source = Path(resolve(argv[index]))
            root = source.parent.parent if source.name == 'watchdog-preview.py' else source.parent
            # Native executables live at rust/target/{debug,release}/watchdog.
            if root.name in ('debug', 'release') and root.parent.name == 'target': root = root.parents[2]
            record = records.get(int(entry.name), {})
            root = Path(record.get('root') or root)
            loaded = LoadedRevision.capture(root)
            revision = record.get('revision')
            status = None
            channel = ('main' if record['branch'] == 'refs/heads/main' else 'dev') if record.get('branch') else (loaded.channel if loaded else '?')
            if loaded and revision:
                status = LoadedRevision(root, record.get('branch', loaded.branch), revision, channel).status()
            rows.append(dict(pid=int(entry.name), started=started, argv=argv,
                             workspace=env.get('HERDR_WORKSPACE_ID') or pane.split(':')[0], pane=pane,
                             role=role, root=str(root), repo=resolve(option(argv, '--repo') or str(cwd)),
                             binding=resolve(option(argv, '--binding-file')) if option(argv, '--binding-file') else '',
                             revision=revision, channel=channel,
                             behind=status[1] if status else None))
        except (OSError, ValueError, UnicodeError, IndexError):
            continue
    return sorted(rows, key=lambda r: (r['workspace'], r['pane'], r['pid']))


def installed_root():
    launcher = Path.home()/'.local/bin/watchdog'
    if launcher.is_symlink():
        return launcher.resolve().parent
    for line in launcher.read_text().splitlines():
        if line.startswith('# watchdog-owned: '): return Path(line.split(': ', 1)[1])
    raise RuntimeError('Não foi possível identificar a instalação; use --target-root')


def target_command(target, row):
    native = next((target/'rust/target'/mode/'watchdog' for mode in ('release','debug')
                   if (target/'rust/target'/mode/'watchdog').is_file()), None)
    python = target/'.watchdog-runtime/bin/python'
    command = [str(native)] if native else [str(python if python.exists() else Path(sys.executable)), str(target/'watchdog')]
    # Preserve every panel option, including its original binding and project.
    argv = row['argv']
    index = next(i for i,a in enumerate(argv) if Path(a).name in ('watchdog','watchdog-preview.py'))
    command += argv[index+1:] if argv[index+1] == 'panel' else ['panel', *argv[index+1:]]
    return command


def check_panel(row, api):
    if _started(row['pid']) != row['started']:
        raise RuntimeError('Painel mudou; atualize a lista antes de tentar novamente')
    info = api.call('pane','process-info','--pane',row['pane'])['process_info']
    foreground = [p for p in info['foreground_processes'] if p['pid'] != info['shell_pid']]
    if not foreground or any(p['pid'] != row['pid'] or p.get('argv') != row['argv'] for p in foreground):
        raise RuntimeError('Pane ocupado por outro processo: ' + row['pane'])


def replace_panel(row, target, api):
    check_panel(row, api)
    command = target_command(target, row)
    os.kill(row['pid'], signal.SIGINT)
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        if _started(row['pid']) != row['started']: break
        time.sleep(.05)
    else: raise RuntimeError('Painel não encerrou: ' + row['pane'])
    info = api.call('pane','process-info','--pane',row['pane'])['process_info']
    if any(p['pid'] != info['shell_pid'] for p in info['foreground_processes']):
        raise RuntimeError('Pane ocupado após encerrar: ' + row['pane'])
    python = target/'.watchdog-runtime/bin/python'
    launch = ['env', 'WATCHDOG_PY_ENTRY=' + str(target/'watchdog'),
              'WATCHDOG_PYTHON=' + str(python if python.exists() else Path(sys.executable)), *command]
    api.call('pane','run',row['pane'],shlex.join(launch))
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        info = api.call('pane','process-info','--pane',row['pane'])['process_info']
        for process in info['foreground_processes']:
            argv = process.get('argv') or []
            entry = next((i for i,a in enumerate(argv) if a in (str(target/'watchdog'), str(target/'tools/watchdog-preview.py'))), None)
            expected = (entry is not None and argv[entry+1:entry+3] == ['panel',row['role']]) or (entry is not None and argv[entry+1:entry+2] == [row['role']])
            if argv == command or expected:
                return
        time.sleep(.05)
    raise RuntimeError('Reinício não confirmado; confira ' + row['pane'])


def restart(rows, workspaces, target, api):
    selected = [r for r in rows if r['workspace'] in workspaces]
    if not selected: raise RuntimeError('Nenhum painel nos workspaces escolhidos')
    for row in selected: replace_panel(row, target, api)


def show(rows, out):
    for row in rows:
        behind = '?' if row['behind'] is None else str(row['behind'])
        print(f"{row['workspace']} · {row['repo']} · {row['pane']} {row['role']} · {row['channel']} ↓{behind} · {row['root']} · vínculo {row['binding']}", file=out)


def promote(rows, state, target, api, ask=input, out=sys.stdout):
    loaded = LoadedRevision.capture(target)
    if not state.get('test_workspace') or state.get('target') != str(target) or not loaded or state.get('revision') != loaded.revision:
        raise RuntimeError('Execute update-test nesta versão antes de promover; teste mudou ou não existe')
    workspaces = sorted({r['workspace'] for r in rows} - set(state.get('excluded', [])) - {state['test_workspace']})
    show([r for r in rows if r['workspace'] in workspaces], out)
    print('Excluídos: ' + ', '.join(state.get('excluded', [])), file=out)
    if workspaces and ask('Digite PROMOVER para confirmar: ') == 'PROMOVER':
        restart(rows, workspaces, target, api)
        return True
    return False


def main(argv=None):
    parser = argparse.ArgumentParser(description='Versões dos painéis: teste um workspace antes de promover')
    parser.add_argument('action', nargs='?', choices=('list','manage','update-test','promote'), default='list')
    parser.add_argument('--workspace')
    parser.add_argument('--exclude', action='append', default=[])
    parser.add_argument('--target-root', type=Path, help='Checkout instalado, ou anterior para rollback')
    parser.add_argument('--session', default=os.environ.get('WATCHDOG_SESSION'))
    parser.add_argument('--json', action='store_true')
    args = parser.parse_args(argv)
    try:
        rows = inventory()
        if args.action == 'manage':
            return manage(args)
        if args.action == 'list':
            print(json.dumps(rows, indent=2)) if args.json else show(rows, sys.stdout)
            return 0
        target = (args.target_root or installed_root()).expanduser().resolve()
        loaded = LoadedRevision.capture(target)
        if not loaded or not (target/'watchdog').is_file(): raise RuntimeError('Checkout Watchdog inválido')
        api = Herdr(args.session)
        store = Store()
        with store.lock(ROLLOUT_LOCK):
            file = store.root/'panel-rollout.json'
            state = json.loads(file.read_text()) if file.exists() else {}
            state['excluded'] = sorted(set(state.get('excluded', [])) | set(args.exclude) |
                                       {r['workspace'] for r in rows if r['channel'] == 'dev'})
            if args.action == 'update-test':
                if not args.workspace: raise RuntimeError('Informe --workspace para update-test')
                if args.workspace in state['excluded']: raise RuntimeError('Workspace excluído')
                state.pop('test_workspace', None)
                atomic(file, state)
                show([r for r in rows if r['workspace'] == args.workspace], sys.stdout)
                restart(rows, [args.workspace], target, api)
                state.update(test_workspace=args.workspace, target=str(target), revision=loaded.revision)
                atomic(file, state)
                print('Teste atualizado. Confira os painéis; depois use versions promote.')
            else:
                atomic(file, state)
                if promote(rows, state, target, api): print('Promoção concluída')
        return 0
    except (OSError, ValueError, RuntimeError, KeyError, StopIteration, EOFError) as error:
        print('Watchdog: ' + str(error), file=sys.stderr)
        return 1


def manage(args):
    while True:
        show(inventory(), sys.stdout)
        print('test WORKSPACE: atualizar teste · exclude WORKSPACE: excluir · promote: promover · q: sair')
        try: command = input('Versões> ').split()
        except EOFError: return 0
        if not command or command == ['q']: return 0
        common = (['--target-root', str(args.target_root)] if args.target_root else []) + (['--session', args.session] if args.session else [])
        if command[0] == 'test' and len(command) == 2:
            main(['update-test', '--workspace', command[1], *common])
        elif command == ['promote']:
            main(['promote', *common])
        elif command[0] == 'exclude' and len(command) == 2:
            store = Store()
            with store.lock(ROLLOUT_LOCK):
                file = store.root/'panel-rollout.json'
                state = json.loads(file.read_text()) if file.exists() else {}
                state['excluded'] = sorted(set(state.get('excluded', [])) | {command[1]})
                atomic(file, state)
            print('Workspace excluído: ' + command[1])
