"""Prepare a project's local files for Watchdog: TODO.md, CLAUDE.md, ## Dispatch, .gitignore.

Only creates missing files or appends missing parts; existing text is never
rewritten. The managed TODO rules (AGENTS.md, docs/agents/todo.md, issue tracker)
come from `watchdog project-instructions`. Stdlib only.
"""
import argparse
from datetime import date
import difflib
import json
from pathlib import Path
import re
import sys

TEMPLATES = Path(__file__).resolve().parents[1]/'docs/templates'
IGNORED = ('/.worktrees/', '/.watchdog/')
DISPATCH_FIELDS = (('branch', 'Branch de integração'), ('checkout', 'Checkout de integração'),
                   ('harness', 'Harness dos executores'), ('model', 'Modelo dos executores'),
                   ('effort', 'Esforço dos executores'), ('permissions', 'Permissões dos executores'),
                   ('tests', 'Testes obrigatórios'))


def read(path):
    return path.read_text(encoding='utf-8') if path.exists() else None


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
    for key, label in DISPATCH_FIELDS:
        if values.get(key):
            section = re.sub(r'^('+re.escape(label)+r':).*$', lambda m: m[1]+' `'+values[key]+'`',
                             section, count=1, flags=re.M)
    return section


def append(text, block):
    if not text:
        return block
    return text+('' if text.endswith('\n') else '\n')+('' if text.endswith('\n\n') else '\n')+block


def proposals(repo, *, area=None, priority=None, summary=None, dispatch=None, today=None):
    repo = Path(repo).resolve()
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
    if agents is None or not re.search(r'^## Dispatch\s*$', agents, re.M):
        head = '' if agents is not None else '# '+repo.name+'\n\n'
        result.append(('AGENTS.md', agents, append(agents or head, dispatch_section(dispatch))))

    ignore = read(repo/'.gitignore')
    lines = (ignore or '').splitlines()
    missing = [p for p in IGNORED if p not in lines and p.strip('/') not in lines
               and p.lstrip('/') not in lines]
    if missing:
        result.append(('.gitignore', ignore, append(ignore, '\n'.join(missing)+'\n')))
    return repo, result


def describe(repo, items):
    files = []
    for name, before, after in items:
        diff = ''.join(difflib.unified_diff((before or '').splitlines(True), after.splitlines(True),
                                            fromfile=name, tofile=name))
        files.append({'path': name, 'status': 'absent' if before is None else 'outdated', 'diff': diff})
    return {'project': str(repo), 'status': 'current' if not files else 'outdated', 'files': files}


def apply(repo, items):
    for name, before, after in items:
        path = repo/name
        if read(path) != before:
            raise RuntimeError(name+' mudou durante a preparação; rode preview de novo')
        if before is None:
            with path.open('x', encoding='utf-8') as stream:
                stream.write(after)
        else:
            path.write_text(after, encoding='utf-8')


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
        parser.add_argument('--'+key, help=label)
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
    if args.human:
        print(report['project']+': '+report['status'])
        for entry in report['files']:
            print('\n'+entry['path']+' ('+entry['status']+')\n'+entry['diff'])
    else:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if args.action != 'check' or report['status'] == 'current' else 1


if __name__ == '__main__':
    sys.exit(main())
