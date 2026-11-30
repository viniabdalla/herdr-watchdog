"""Reference oracle for the Rust TODO crate (T27, spec #49 "Suite de paridade").

Runs the Python implementation (watchdog_app.todo*, long_run, dispatch_preview,
project_history) over the TODO fixtures the Python tests already use, plus
CRLF/no-final-newline variants, and writes one directory per fixture with the
input `TODO.md` and `expected.json`. The cargo test
`rust/crates/todo/tests/python_parity.rs` replays the same operations in Rust
and compares everything, including error messages and the bytes written.

Usage: python3 tests/support/todo_reference.py <outdir>
"""
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / 'tests'))

from watchdog_app import dispatch_preview, long_run, project_history, todo_migrate  # noqa: E402
from watchdog_app.mission import RunStore  # noqa: E402
from watchdog_app.todo import Snapshot, change  # noqa: E402
from watchdog_app.todo_format import render  # noqa: E402
import test_todo  # noqa: E402
import test_todo_format  # noqa: E402
import test_todo_migrate  # noqa: E402

IDS = [f'00000000-0000-4000-8000-{n:012d}' for n in range(1, 5)]


def task(index, title, execution='Trabalhar', done=False):
    return render(title, dict(id=IDS[index], summary=title, execution=execution,
                              acceptance='Verificar', origin='pedido-humano'), done=done)


FIXTURES = {
    'repo_todo': (ROOT / 'TODO.md').read_text(),
    'legacy_python_test': test_todo.TEXT,
    'legacy_migration': test_todo_migrate.LEGACY,
    'stable_ids': test_todo_format.TEXT,
    'dispatch_positional': ('## Next\n- [ ] A\n- [ ] B\n  Bloqueado por: A.\n'
                            '- [ ] C\n  Bloqueado por: D.\n- [ ] E\n  Bloqueado por: Vini.\n'
                            '- [ ] F\n  Bloqueado por: G.\n- [ ] D\n## Done\n- [x] G\n'),
    'dispatch_cycle': '## Next\n- [ ] A\n  Bloqueado por: B.\n- [ ] B\n  Bloqueado por: A.\n',
    'dispatch_stable_ids': ('---\nwatchdog_todo: 1\n---\n## Próximo\n' +
                            task(0, 'T2 (#3) Consumidor', 'Bloqueado por: ' + IDS[2] + ', T1 (#2).') +
                            task(1, 'T10 (#11) Outro ticket') +
                            '## Feito\n' + task(2, 'Dependência renomeada', done=True) +
                            task(3, 'T1 (#2) Concluído', done=True)),
    # a reference matching two tasks must not become a blocker
    'blocker_ambiguous': ('## Next\n- [ ] Consumidor\n  Bloqueado por: Duplicada, Unica.\n'
                          '- [ ] Duplicada\n- [ ] Unica\n## Blocked\n- [ ] Duplicada\n'),
    'blocker_unknown_and_semicolons': ('## Next\n- [ ] X\n  Bloqueado por: T9 (#9); Nada e Y.\n'
                                       '- [ ] Y\n- [ ] T4 (#5) tarefa\n  depende do Vini\n'),
    'long_run': '## Next\n- [ ] T2 — Worker (#3)\n- [ ] Outra tarefa\n## Done\n',
    'fenced_and_headings': ('# T\n\n## Próximo\n- [ ] Um\n```md\n## Done\n- [ ] Exemplo\n```\n'
                            '## Próximo\n- [ ] Dois\n## Feito\n- [x] 2026-11-17 Três\n'),
    'no_sections': '# nada\ntexto\n',
}
for name in list(FIXTURES):
    text = FIXTURES[name]
    FIXTURES[name + '_crlf'] = text.replace('\n', '\r\n')
    FIXTURES[name + '_nofinal'] = text.rstrip('\n')
FIXTURES['invalid_version'] = '---\nwatchdog_todo: 99\n---\n'
FIXTURES['invalid_field'] = test_todo_format.TEXT.replace('Origem: pedido-humano', 'Origem: robo')
FIXTURES['unknown_field'] = test_todo_format.TEXT.replace('  Origem:', '  Cor: azul\n  Origem:')


def safe(function):
    try:
        return {'ok': function()}
    except (RuntimeError, OSError, ValueError, TypeError, KeyError) as error:
        return {'error': str(error)}


def describe_task(t):
    return dict(id=t.id, section=t.section, text=t.text, done=t.done, start=t.start, end=t.end,
                title=t.title, summary=t.summary, execution=t.execution, acceptance=t.acceptance,
                origin=t.origin, reference=t.reference, reason=t.reason, historical=t.historical)


def describe(snapshot):
    return dict(format_version=snapshot.format_version, digest=snapshot.digest,
                tasks=[describe_task(t) for t in snapshot.tasks],
                migrations=[dict(kind=m['kind'], ids=list(m['ids'].items())) for m in snapshot.migrations])


def sandbox(text):
    box = tempfile.TemporaryDirectory()
    repo = Path(box.name) / 'repo'
    repo.mkdir()
    (repo / 'TODO.md').write_bytes(text.encode())
    return box, repo, Path(box.name) / 'state'


def history_text(repo, state):
    path = project_history.path(repo, state)
    if not path.exists():
        return None
    return path.read_text()


def action_specs(snapshot):
    open_ = [i for i, t in enumerate(snapshot.tasks) if not t.done]
    done = [i for i, t in enumerate(snapshot.tasks) if t.done and not t.historical]
    specs = []
    if open_:
        first = open_[0]
        specs += [('done', [dict(kind='done', index=first)]),
                  ('blocked', [dict(kind='blocked', index=first, reason='esperando Vini')]),
                  ('start', [dict(kind='start', index=first)]),
                  ('next', [dict(kind='next', index=first)])]
    if done:
        specs.append(('reopen', [dict(kind='reopen', index=done[0])]))
    full = dict(summary='S', origin='pedido-humano', execution='E', acceptance='A')
    specs.append(('add', [dict(kind='add', text='Nova tarefa')]))
    specs.append(('add-with-fields', [dict(kind='add', text='Nova tarefa', **full)]))
    if open_:
        specs.append(('done-and-add', [dict(kind='done', index=open_[0]), dict(kind='add', text='Outra', **full)]))
        specs.append(('conflict', [dict(kind='done', index=open_[0]), dict(kind='start', index=open_[0])]))
    specs.append(('add-twice', [dict(kind='add', text='Dup'), dict(kind='add', text='dup')]))
    specs.append(('unknown-kind', [dict(kind='explode', index=0)]))
    specs.append(('empty', []))
    return specs


def python_actions(snapshot, specs):
    result = []
    for spec in specs:
        action = {k: v for k, v in spec.items() if k != 'index'}
        if 'index' in spec:
            action['id'] = snapshot.tasks[spec['index']].id if spec['index'] < len(snapshot.tasks) else 'missing'
        result.append(action)
    return result


def run_changes(text, snapshot):
    results = []
    for name, specs in action_specs(snapshot):
        box, repo, state = sandbox(text)
        try:
            before = Snapshot.read(repo)
            outcome = safe(lambda: change(before, python_actions(before, specs), state).raw.decode())
            adds = any(a['kind'] == 'add' for a in specs)
            results.append(dict(name=name, actions=specs, outcome=outcome,
                                compare_history=not (adds and before.format_version),
                                todo=(repo / 'TODO.md').read_bytes().decode(),
                                history=history_text(repo, state)))
        finally:
            box.cleanup()
    return results


def run_classify(snapshot):
    results = []
    open_ids = [t.id for t in snapshot.tasks if not t.done]
    selections = [open_ids] + [[i] for i in open_ids]
    for ids in selections:
        results.append(dict(ids=ids, outcome=safe(lambda: dispatch_preview.classify(snapshot, ids))))
    return results


def run_migration(text, snapshot):
    box, repo, state = sandbox(text)
    out = {}
    try:
        store = RunStore(state / 'runs')
        snap = Snapshot.read(repo)
        if snap.format_version:
            first = next((t for t in snap.tasks if not t.historical and not t.done), None)
            kwargs = dict(task_id=first.id, new_id='99999999-9999-4999-8999-999999999999') if first else {}
        else:
            kwargs = {}
        proposal = safe(lambda: todo_migrate.preview(snap, store=store, **kwargs))
        out['preview'] = proposal
        if 'ok' in proposal:
            p = proposal['ok']
            out['proposal'] = p
            out['render'] = safe(lambda: todo_migrate.render(snap, p).decode())
            tampered = dict(p, source_digest='0' * 64)
            out['render_stale'] = dict(proposal=tampered, outcome=safe(lambda: todo_migrate.render(snap, tampered).decode()))
            out['apply'] = safe(lambda: todo_migrate.apply(snap, p, store=store, root=state, confirmed=True).raw.decode())
            out['apply_todo'] = (repo / 'TODO.md').read_bytes().decode()
            out['apply_history'] = history_text(repo, state)
            out['apply_unconfirmed'] = safe(lambda: todo_migrate.apply(Snapshot.read(repo), p, store=store, root=state, confirmed=False).raw.decode())
        else:
            # preview refused (e.g. already-migrated file without --task); still record render on a legacy-like fixture
            pass
    finally:
        box.cleanup()
    return out


def run_long_run(text, snapshot):
    box, repo, state = sandbox(text)
    os.environ['WATCHDOG_STATE_DIR'] = str(state)
    try:
        snap = Snapshot.read(repo)
        out = dict(identities=[long_run.identity(snap, t) for t in snap.tasks])
        ids = [t.id for t in snap.tasks if not t.done]
        if ids:
            out['save'] = safe(lambda: long_run.save(snap, ids))
            out['file'] = long_run.path_for(repo).read_text() if long_run.path_for(repo).exists() else None
            out['members'] = [t.id if t else None for t in long_run.members(snap, long_run.load(repo) or [])]
            long_run.reset(repo)
            out['after_reset'] = long_run.path_for(repo).read_text()
    finally:
        os.environ.pop('WATCHDOG_STATE_DIR', None)
        box.cleanup()
    return out


def main(outdir):
    out = Path(outdir)
    shutil.rmtree(out, ignore_errors=True)
    for name, text in FIXTURES.items():
        folder = out / name
        folder.mkdir(parents=True)
        (folder / 'TODO.md').write_bytes(text.encode())
        box, repo, state = sandbox(text)
        try:
            parsed = safe(lambda: describe(Snapshot.read(repo)))
            expected = dict(parse=parsed)
            if 'ok' in parsed:
                snapshot = Snapshot.read(repo)
                expected['classify'] = run_classify(snapshot)
                expected['changes'] = run_changes(text, snapshot)
                expected['migration'] = run_migration(text, snapshot)
                expected['long_run'] = run_long_run(text, snapshot)
        finally:
            box.cleanup()
        (folder / 'expected.json').write_text(json.dumps(expected, ensure_ascii=False, indent=1))


if __name__ == '__main__':
    main(sys.argv[1])
