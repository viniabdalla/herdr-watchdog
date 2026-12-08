"""Prepare a project's local files for Watchdog in one preview and one apply.

Writes TODO.md, CLAUDE.md (only `@AGENTS.md`), AGENTS.md (## Watchdog, ## Session Notes,
the managed TODO rules, ## Dispatch), .gitignore, docs/agents/todo.md, the issue tracker's
local-copy rule, docs/issues/ and docs/notes/session-notes.md. Only creates missing files or adds missing parts.
The managed TODO rules are the ones of `watchdog project-instructions`, computed on
the text this setup is about to write, so one ok covers both. Stdlib only.
"""
import argparse
from datetime import date
import difflib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

from . import project_instructions
from .project_paths import canonical_project

TEMPLATES = Path(__file__).resolve().parents[1]/'docs/templates'
IGNORED = ('/.worktrees/', '/.watchdog/')
NOTES = 'docs/notes/session-notes.md'
DISPATCH_FIELDS = (('branch', 'Branch de integração'), ('checkout', 'Checkout de integração'),
                   ('harness', 'Harness dos executores'), ('model', 'Modelo dos executores'),
                   ('effort', 'Esforço dos executores'), ('permissions', 'Permissões dos executores'),
                   ('executor-tests', 'Testes do executor'), ('integration-tests', 'Testes da integração'),
                   ('limits', 'Limites'), ('task-ledger', 'Registro de tarefas'),
                   ('always-ask', 'Sempre porta única'))


def read(path):
    if not path.exists():
        return None
    with path.open(encoding='utf-8', newline='') as stream:
        return stream.read()


def todo_text(repo, area, priority, summary, today):
    text = read(TEMPLATES/'todo.md')
    for placeholder, value in (('<área>', area), ('<alta|média|baixa>', priority),
                               ('<uma linha sobre o projeto>', summary),
                               ('<AAAA-MM-DD>', today), ('<projeto>', repo.name)):
        if value:
            text = text.replace(placeholder, value)
    return text


def dispatch_section(values):
    template = read(TEMPLATES/'dispatch-agents.md')
    section = re.search(r'```markdown\n(.*?)```', template, re.S)[1]
    section = section.replace('<watchdog-root>', str(TEMPLATES.parent.parent))
    for key, label in DISPATCH_FIELDS:
        if values.get(key):
            section = re.sub(r'^('+re.escape(label)+r':).*$', lambda m: m[1]+' `'+values[key]+'`',
                             section, count=1, flags=re.M)
    if values.get('task-ledger'):
        section += '\nRegistro de tarefas: `'+values['task-ledger']+'`\n'
    return section


def refresh_delegation(text):
    """Own only the opening delegation paragraph; retain project instructions verbatim."""
    heading = re.search(r'^## Dispatch[^\S\n]*\n', text, re.M)
    end = re.search(r'^## ', text[heading.end():], re.M)
    stop = heading.end()+end.start() if end else len(text)
    newline = '\r\n' if '\r\n' in text else '\n'
    rule = dispatch_section({}).split('\n\n', 2)[1]
    section = text[heading.end():stop]
    existing = re.search(r'^Delegation rule:[^\r\n]*', section, re.M)
    if existing:
        section = section[:existing.start()]+rule+section[existing.end():]
    else:
        section = newline+rule+newline+section if section.startswith(newline) else newline+rule+newline+newline+section
    return text[:heading.end()]+section+text[stop:]


def split_tests(text):
    """An old single `Testes obrigatórios` field becomes executor and integration tests.

    The old command is kept as the integration tests; the executor tests get the template marker,
    so `setup check` asks for them (QA test policy, .watchdog/run/2026-12-03/qa-testes-relatorio.md)."""
    match = re.search(r'^## Dispatch\s*\n(.*?)(?=^## |\Z)', text, re.M | re.S)
    section = match[1]
    if re.search(r'^Testes do executor:', section, re.M):
        return text
    template = dispatch_section({})
    executor = re.search(r'^Testes do executor:.*$', template, re.M)[0]
    old = re.search(r'^Testes obrigatórios:\s*(.*)$', section, re.M)
    if not old:
        return text
    split = executor+'\nTestes da integração: '+old[1]
    section = section[:old.start()]+split+section[old.end():]
    return text[:match.start(1)]+section+text[match.end(1):]


def model(name):
    """A template without its leading `<!-- ... -->` note."""
    return re.sub(r'^<!--.*?-->\s*', '', read(TEMPLATES/name), flags=re.S)


def before_dispatch(text, section):
    """Insert `section` right before ## Dispatch, or at the end when there is none."""
    match = re.search(r'^## Dispatch\s*$', text, re.M)
    if not match:
        return append(text, section)
    left = text[:match.start()].rstrip('\n')
    return (left+'\n\n' if left else '')+section.rstrip('\n')+'\n\n'+text[match.start():]


def append(text, block):
    if not text:
        return block
    return text+('' if text.endswith('\n') else '\n')+('' if text.endswith('\n\n') else '\n')+block


def proposals(repo, *, area=None, priority=None, summary=None, dispatch=None, today=None):
    repo = canonical_project(repo)
    if not repo.is_dir():
        raise RuntimeError('Escolha uma pasta de projeto existente')
    dispatch = {'branch': 'main', 'checkout': str(repo), **(dispatch or {})}
    result = []

    todo = read(repo/'TODO.md')
    if todo is None:
        result.append(('TODO.md', None, todo_text(repo, area, priority, summary,
                                                  today or date.today().isoformat())))

    claude = read(repo/'CLAUDE.md')
    if claude is None or not re.search(r'^@AGENTS\.md\s*$', claude, re.M):
        result.append(('CLAUDE.md', claude, append(claude, '@AGENTS.md\n')))

    agents = read(repo/'AGENTS.md')
    text = agents if agents is not None else '# '+repo.name+'\n'
    if not re.search(r'^## Watchdog\s*$', text, re.M):
        text = before_dispatch(text, model('watchdog-agents.md'))
    if not re.search(r'^## Session Notes\s*$', text, re.M):
        text = before_dispatch(text, model('session-notes-agents.md'))
    if not re.search(r'^## Dispatch\s*$', text, re.M):
        text = append(text, dispatch_section(dispatch))
    else:
        text = refresh_delegation(split_tests(text))
        if dispatch.get('task-ledger'):
            match = re.search(r'^## Dispatch\s*\n(.*?)(?=^## |\Z)', text, re.M | re.S)
            if not re.search(r'^Registro de tarefas:', match[1], re.M):
                at = match.end(1)
                text = text[:at].rstrip('\n')+'\nRegistro de tarefas: `'+dispatch['task-ledger']+'`\n\n'+text[at:]
    if text != agents:
        result.append(('AGENTS.md', agents, text))

    ignore = read(repo/'.gitignore')
    lines = (ignore or '').splitlines()
    missing = [p for p in IGNORED if p not in lines and p.strip('/') not in lines
               and p.lstrip('/') not in lines]
    if missing:
        result.append(('.gitignore', ignore, append(ignore, '\n'.join(missing)+'\n')))
    return repo, instructions(repo, result)


def instructions(repo, result):
    """Add the managed instruction files, computed on the text the setup is about to write."""
    planned = {name: after for name, _, after in result}
    tracker = read(repo/project_instructions.TRACKER)
    if tracker is not None and not re.search(r'^#+ .*docs/issues/', tracker, re.M):
        planned[project_instructions.TRACKER] = append(tracker, model('issue-tracker-local-copy.md'))
    names = ('CLAUDE.md', 'AGENTS.md', project_instructions.TODO_RULE,
             *((project_instructions.TRACKER,) if tracker is not None else ()))
    for name in names:
        before = read(repo/name)
        base = planned.get(name, before)
        if base is None and name == 'CLAUDE.md':
            continue
        after = project_instructions.planned(name, base.encode() if base is not None else None).decode()
        if after != before:
            planned[name] = after
    order = [name for name, _, _ in result]+[n for n in names if n not in [m for m, _, _ in result]]
    items = [(name, read(repo/name), planned[name]) for name in order if name in planned]
    if not (repo/'docs/issues').exists():
        items.append(('docs/issues/README.md', None, read(TEMPLATES/'issues-readme.md')))
    if not (repo/NOTES).exists():
        items.append((NOTES, None, model('session-notes.md')))
    return items


def placeholders(repo):
    """Report template tokens in managed fields, excluding embedded examples."""
    pending = []
    agents = read(repo/'AGENTS.md') or ''
    dispatch = re.search(r'^## Dispatch\s*\n(.*?)(?=^## |\Z)', agents, re.M | re.S)
    todo = read(repo/'TODO.md') or ''
    header = re.match(r'---\n(.*?)\n---', todo, re.S)
    for name, text, template, labels in (
            ('AGENTS.md', dispatch[1] if dispatch else '',
             dispatch_section({}), [label for _, label in DISPATCH_FIELDS]),
            ('TODO.md', header[1] if header else '', read(TEMPLATES/'todo.md').split('---')[1],
             ['watchdog_todo', 'status', 'area', 'prioridade', 'resumo', 'atualizado', 'motivo'])):
        for label in labels:
            expected = re.search(r'^'+re.escape(label)+r':(.*)$', template, re.M)
            found = re.search(r'^'+re.escape(label)+r':(.*)$', text, re.M)
            if expected and found and any(token in found[1] for token in re.findall(r'<[^<>\n]+>', expected[1])):
                pending.append({'path': name, 'field': label, 'status': 'placeholder'})
    return pending


def describe(repo, items):
    files = []
    for name, before, after in items:
        diff = ''.join(difflib.unified_diff((before or '').splitlines(True), after.splitlines(True),
                                            fromfile=name, tofile=name))
        files.append({'path': name, 'status': 'absent' if before is None else 'outdated', 'diff': diff})
    pending = placeholders(repo)
    agents = read(repo/'AGENTS.md') or ''
    dispatch = re.search(r'^## Dispatch\s*\n(.*?)(?=^## |\Z)', agents, re.M | re.S)
    suggestions = []
    if not (repo/'GLOSSARY.md').is_file():
        suggestions.append('Warning: GLOSSARY.md is missing; executor contracts will omit it.')
    if not dispatch or not re.search(r'^Registro de tarefas:', dispatch[1], re.M):
        suggestions.append('Optional Registro de tarefas: supply the local command that reads one JSON record on stdin with --task-ledger COMMAND; preview before apply.')
    return {'suggestions': suggestions, 'project': str(repo), 'status': 'current' if not files and not pending else 'outdated',
            'files': files, 'placeholders': pending}


def apply(repo, items):
    for name, before, after in items:
        path = repo/name
        if read(path) != before:
            raise RuntimeError(name+' mudou durante a preparação; rode preview de novo')
        if before is None:
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open('x', encoding='utf-8', newline='') as stream:
                stream.write(after)
        else:
            with path.open('w', encoding='utf-8', newline='') as stream:
                stream.write(after)


def warn_global_launcher(repo):
    """Probe the installed launcher without changing the preparation result."""
    launcher = shutil.which('watchdog')
    if launcher is None:
        return
    candidates = (Path(__file__).resolve().parents[1]/'watchdog', Path(sys.argv[0]))
    if any(candidate.exists() and Path(launcher).samefile(candidate) for candidate in candidates):
        return
    try:
        result = subprocess.run([launcher, 'todo', 'validate', '--repo', str(repo)],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                timeout=10, check=False)
        if result.returncode == 0:
            return
    except (OSError, subprocess.TimeoutExpired):
        pass
    print('Warning: '+launcher+" cannot read this project's TODO.md; watchdog-dev reads it.",
          file=sys.stderr)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('preview', 'apply', 'check'))
    parser.add_argument('--repo', type=Path, default=Path.cwd())
    parser.add_argument('--area')
    parser.add_argument('--prioridade', dest='priority')
    parser.add_argument('--resumo', dest='summary')
    parser.add_argument('--human', action='store_true')
    parser.add_argument('--confirm', action='store_true')
    for key, label in DISPATCH_FIELDS:
        parser.add_argument('--'+key, dest=key, help=label)
    parser.add_argument('--tests', dest='integration-tests', help='Testes da integração (old name)')
    args = parser.parse_args(argv)
    dispatch = {key: getattr(args, key) for key, _ in DISPATCH_FIELDS if getattr(args, key)}
    try:
        repo, items = proposals(args.repo, area=args.area, priority=args.priority,
                                summary=args.summary, dispatch=dispatch)
        if args.action == 'apply':
            if not args.confirm:
                raise RuntimeError('apply exige --confirm depois de mostrar o preview')
            apply(repo, items)
            repo, items = proposals(repo)
        report = describe(repo, items)
    except (OSError, RuntimeError) as error:
        print(json.dumps({'error': str(error)}, ensure_ascii=False), file=sys.stderr)
        return 2
    if args.action == 'check':
        warn_global_launcher(repo)
    if args.human:
        print(report['project']+': '+report['status'])
        for suggestion in report['suggestions']:
            print(suggestion)
        for entry in report['placeholders']:
            print(entry['path']+': '+entry['field']+' still holds a placeholder')
        for entry in report['files']:
            print('\n'+entry['path']+' ('+entry['status']+')\n'+entry['diff'])
    else:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if args.action != 'check' or report['status'] == 'current' else 1


if __name__ == '__main__':
    sys.exit(main())
