"""Live Progress processes and their immutable loaded revisions (shared with Rust)."""
import json
import os
from pathlib import Path
from . import store


def _directory():
    runtime = os.environ.get('XDG_RUNTIME_DIR')
    root = (Path(runtime) / 'herdr-watchdog' if runtime else
            Path(os.environ.get('TMPDIR') or '/tmp') / ('herdr-watchdog-' + str(os.getuid())))
    return root / 'panel-presence'


def _started(pid):
    try:
        fields = (Path('/proc') / str(pid) / 'stat').read_text().rsplit(') ', 1)[1].split()
        return fields[19] if fields[0] != 'Z' else None
    except (OSError, IndexError):
        return None


def register(repo, binding_file, loaded, role='progress'):
    pid = os.getpid()
    record = dict(role=role, root=str(loaded.root) if loaded else None,
                  branch=loaded.branch if loaded else None, pid=pid, started=_started(pid), repo=str(Path(repo).resolve()),
                  binding=str(Path(binding_file).resolve()) if binding_file else '',
                  revision=loaded.revision if loaded else None)
    try:
        store.atomic(_directory() / (str(pid) + '.json'), record)
    except OSError:
        pass


def progress_hint(repo, binding_file, loaded):
    repo = str(Path(repo).resolve())
    binding = str(Path(binding_file).resolve()) if binding_file else ''
    live = {}
    for path in _directory().glob('*.json'):
        try:
            record = json.loads(path.read_text())
            if record['started'] and _started(record['pid']) == record['started']:
                live[record['pid']] = record
        except (OSError, ValueError, KeyError, TypeError):
            continue
    revisions = [r.get('revision') for r in live.values()
                 if r.get('role', 'progress') == 'progress' and r.get('repo') == repo and r.get('binding') == binding]
    # Panels started before this protocol have no revision record. A live old
    # command still counts as open, but cannot claim the current loaded hash.
    for entry in Path('/proc').glob('[0-9]*'):
        try:
            if int(entry.name) in live: continue
            argv = (entry / 'cmdline').read_bytes().decode().strip('\0').split('\0')
            panel = any(argv[i:i+2] == ['panel', 'progress'] for i in range(len(argv)-1))
            preview = any(Path(argv[i]).name == 'watchdog-preview.py' and argv[i+1] == 'progress'
                          for i in range(len(argv)-1))
            if not (panel or preview): continue
            if not _started(entry.name): continue
            def option(name):
                for i, arg in enumerate(argv):
                    if arg == name and i+1 < len(argv): return argv[i+1]
                    if arg.startswith(name + '='): return arg.split('=', 1)[1]
                return None
            file = option('--binding-file')
            project = option('--repo')
            cwd = entry / 'cwd'
            def resolved(value):
                path = Path(value)
                return str((path if path.is_absolute() else cwd / path).resolve())
            if binding:
                matches = file is not None and resolved(file) == binding
            else:
                matches = file is None and project is not None and resolved(project) == repo
            if matches: revisions.append(None)
        except (OSError, ValueError, UnicodeError):
            continue
    if not revisions: return 'Progress fechado'
    if not loaded or any(revision != loaded.revision for revision in revisions):
        return 'Progress em outra versão'
    return ''
