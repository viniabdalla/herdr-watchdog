"""Mission Control's durable intent and evidence ledger (never edits TODO.md)."""
from contextlib import contextmanager
from dataclasses import asdict
from .compat import fcntl
import json
from pathlib import Path
import time
import uuid

from .store import atomic, state_root, file_stamp
from .todo import locked
from .mission_scope import capture, overlaps

LABELS = {'ready': 'Ready to start', 'working': 'Working', 'blocked': 'Needs help',
          'review': 'Checking the result', 'done': 'Done', 'unavailable': 'Unavailable',
          'closed': 'Closed'}
FINISHED = ('done', 'closed')
STALL_SECONDS = 20 * 60


def alive(pid):
    return bool(pid) and (Path('/proc') / str(pid)).exists()


def last_activity(run):
    stamps = [run.get('created', 0), run.get('monitor_updated', 0), run.get('observed', 0)]
    stamps += [t.get('updated', 0) for t in run['tasks'].values()]
    stamps += [e.get('received', 0) for e in (run.get('events') or {}).values()]
    return max(stamps)


def stalled(run, *, now=None):
    """A forgotten run: unfinished, no live monitor and no activity for a while."""
    if run['phase'] in FINISHED or run.get('operation'):
        return False
    if run['phase'] in ('active', 'blocked') and alive(run.get('monitor_pid')):
        return False
    now = time.time() if now is None else now
    return now - last_activity(run) > STALL_SECONDS


def accepted_in_todo(run, snapshot):
    """Every selected task now appears completed in TODO.md (the user's acceptance)."""
    if run.get('scope', {}).get('version') == 2:
        from .mission_scope import descriptors
        descriptors(run)
        done = {t.id for t in snapshot.tasks if t.done and not t.historical}
        return snapshot.format_version == 1 and bool(run['tasks']) and set(run['tasks']) <= done
    done = {t.text for t in snapshot.tasks if t.done}
    return bool(run['tasks']) and all(t['title'] in done for t in run['tasks'].values())


def run_status(run, *, now=None):
    """One honest state for the whole run: label, detail, colour and section."""
    phase, tasks = run['phase'], list(run['tasks'].values())
    when = time.strftime('%H:%M', time.localtime(last_activity(run)))
    if phase == 'done':
        return dict(key='done', label='Done', detail='accepted', section='Done', color='done', finished=True)
    if phase == 'closed':
        return dict(key='closed', label='Closed', detail=run.get('closed', {}).get('reason', ''),
                    section=None, color='unavailable', finished=True)
    if phase in ('requested', 'launching') and stalled(run, now=now):
        return dict(key='stalled', label='Stalled', detail='no activity since ' + when +
                    ' · close it in Progress (x)', section='Blocked', color='blocked', finished=False)
    if phase == 'requested':
        detail = ('request not confirmed · inspect the main queue' if run.get('request_delivery') != 'sent'
                  else 'main is preparing the brief')
        return dict(key='preparing', label='Preparing', detail=detail, section='Next', color='ready', finished=False)
    if phase == 'launching':
        return dict(key='preparing', label='Preparing', detail='opening the team · ' + (run.get('operation') or ''),
                    section='Next', color='ready', finished=False)
    problem = run.get('reason') or run.get('monitor_problem')
    if phase == 'blocked' or any(t['state'] == 'blocked' for t in tasks):
        blocked = next((t['summary'] for t in tasks if t['state'] == 'blocked'), problem or '')
        return dict(key='decision', label='Needs your decision', detail=blocked[:160],
                    section='Blocked', color='blocked', finished=False)
    if stalled(run, now=now):
        return dict(key='stalled', label='Stalled', detail='no activity since ' + when +
                    ' · close it in Progress (x)', section='Blocked', color='blocked', finished=False)
    if run.get('purpose') == 'plan' and tasks and all(t.get('plan') for t in tasks):
        return dict(key='decision', label='Plano pronto', detail='Confira a proposta antes de despachar a implementação',
                    section='Blocked', color='review', finished=False)
    from .mission_single import is_single, review_valid
    if is_single(run) and tasks and all(t['state'] in ('review', 'done') for t in tasks):
        approved = review_valid(run, run.get('candidate'))
        return dict(key='decision' if approved else 'verifying',
            label='Aguardando aprovação' if approved else 'Verificando',
            detail=('Revisão do líder aprovada · ' + str(run.get('candidate') or '')[:8]) if approved else 'Aguardando revisão do líder',
            section='Blocked' if approved else 'In progress', color='review', finished=False)
    qa = run.get('qa') or {}
    if tasks and all(t['state'] in ('review', 'done') for t in tasks):
        if qa.get('verdict') == 'pass' and run.get('qa_finished'):
            return dict(key='decision', label='Waiting for approval', detail='QA passed ' +
                        str(run.get('candidate') or '')[:8], section='Blocked', color='review', finished=False)
        return dict(key='verifying', label='Verifying', detail='QA is checking the result',
                    section='In progress', color='review', finished=False)
    if problem:
        return dict(key='running', label='Running', detail='monitor: ' + problem[:140],
                    section='In progress', color='working', finished=False)
    return dict(key='running', label='Running', detail='last update ' + when,
                section='In progress', color='working', finished=False)


def close(store, identity, reason):
    """Retire a run without deleting evidence; finished runs never block new work."""
    with store.lock(identity):
        run = store.load(identity)
        if run['phase'] in FINISHED:
            return run
        now = time.time()
        run['closed'] = {'from_phase': run['phase'], 'reason': reason, 'at': now}
        run['phase'] = 'closed'
        for task in run['tasks'].values():
            if task['state'] != 'done':
                task.update(state='closed', summary='Run closed: ' + reason, updated=now)
        store.save(run)
        return run


def blocking(store, repo, scope, tasks, snapshot):
    """Split overlapping unfinished runs into settled (auto-closable) and live ones."""
    settle, live = [], []
    for previous in store.list(repo):
        if previous['phase'] in FINISHED or not overlaps(previous, scope, tasks):
            continue
        if previous.get('purpose') == 'plan' and all(t.get('plan') for t in previous['tasks'].values()):
            settle.append((previous, 'planning finished; new dispatch explicitly requested'))
        elif accepted_in_todo(previous, snapshot):
            settle.append((previous, 'tasks were accepted as Done in TODO'))
        elif stalled(previous):
            settle.append((previous, 'stalled with no activity since ' +
                           time.strftime('%H:%M', time.localtime(last_activity(previous)))))
        else:
            live.append(previous)
    return settle, live


class SupersededReview(RuntimeError):
    """A finished review is retained as stale evidence, never approval."""


class RunStore:
    def __init__(self, root=None, *, cache=False):
        self.root = Path(root) if root is not None else state_root() / 'runs'
        # Panel-only read views; writers and ordinary callers keep fresh mutable loads.
        self._cache = {} if cache else None
        self._folder = None
        self._paths = None

    def invalidate(self):
        if self._cache is not None:
            self._cache.clear()

    def _view(self, path):
        stamp = file_stamp(path, follow_symlinks=True)
        previous = self._cache.get(path)
        if previous is None or previous[0] != stamp:
            try:
                value = json.loads(path.read_text())
            except (OSError, ValueError) as error:
                value = error
            previous = self._cache[path] = (stamp, value)
        if isinstance(previous[1], Exception):
            raise previous[1].with_traceback(None)
        return previous[1]

    def path(self, identity):
        if str(uuid.UUID(identity)) != identity:
            raise RuntimeError('Invalid run identity')
        return self.root / (identity + '.json')

    def load(self, identity):
        return json.loads(self.path(identity).read_text())

    def save(self, run):
        atomic(self.path(run['id']), run)

    def list(self, repo):
        result = []
        project = str(Path(repo).resolve())
        if self._cache is not None:
            folder = file_stamp(self.root, follow_symlinks=True)
            if self._paths is None or folder != self._folder:
                self._paths = tuple(self.root.glob('*.json'))
                self._folder = folder
                self._cache = {p: value for p, value in self._cache.items() if p in self._paths}
            paths = self._paths
        else:
            paths = self.root.glob('*.json')
        for path in paths:
            run = self._view(path) if self._cache is not None else json.loads(path.read_text())
            if run['repo'] == project:
                result.append(run)
        return sorted(result, key=lambda run: run['created'], reverse=True)

    @contextmanager
    def lock(self, identity):
        path = self.path(identity).with_suffix('.lock')
        path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
        with path.open('a') as stream:
            try:
                fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as error:
                raise RuntimeError('This run is busy; wait for its current operation') from error
            yield


def request(session, snapshot, ids, *, confirmed=False, store=None, checkpoint=None, mode='team', executor=None, provisioning='existing', grouping='single', purpose='implementation', _defer=False):
    if not confirmed:
        raise RuntimeError('Explicit confirmation is required')
    store = store or RunStore()
    with session.routing(), locked(snapshot.repo):
        snapshot.assert_current()
        tasks = snapshot.selected(ids)
        scope = capture(snapshot, tasks)
        session.verify()
        if mode not in ('team', 'single'):
            raise RuntimeError('Unknown execution mode')
        if provisioning not in ('existing', 'fresh') or (mode != 'single' and provisioning != 'existing'):
            raise RuntimeError('Unknown or incompatible provisioning mode')
        if grouping not in ('single', 'together') or purpose not in ('implementation', 'plan'):
            raise RuntimeError('Unknown grouping or contract purpose')
        if purpose != 'implementation' and (mode != 'single' or provisioning != 'fresh'):
            raise RuntimeError('Grouped/planning dispatch requires a fresh single executor')
        if grouping == 'together' and mode == 'single' and provisioning != 'fresh':
            raise RuntimeError('Grouped single dispatch requires a fresh executor')
        if mode == 'single':
            from .mission_single import validate_executor, available
            if len(tasks) != 1 and not (provisioning == 'fresh' and grouping == 'together'):
                raise RuntimeError('Para um agente: selecione uma tarefa por execução')
            if provisioning == 'existing':
                validate_executor(snapshot.repo, asdict(session.binding), executor)
                available(store, snapshot.repo, executor)
        if session.binding.kind != 'codex':
            if mode != 'single' or provisioning != 'fresh':
                raise RuntimeError('Orchestrate needs an exact Codex thread')
            from .mission_fresh import leader_ready
            leader_ready(session)
        settle, live = blocking(store, snapshot.repo, scope, tasks, snapshot)
        if live:
            raise RuntimeError('These tasks already have a running team ' + live[0]['id'][:8] +
                               '. Follow it in Progress, or close it there with x to start over.')
        for previous, reason in settle:
            if previous.get('purpose') == 'plan' and set(previous['tasks']) != {t.id for t in tasks}:
                continue  # A joint proposal is not acceptance of a smaller execution scope.
            close(store, previous['id'], reason)
        now = time.time()
        from .mission_native import boot_id
        run = {'transport': {'kind':'native','boot_id':boot_id()}, 'version': 1, 'id': str(uuid.uuid4()), 'repo': str(snapshot.repo),
               'created': now, 'main': asdict(session.binding), 'binding_file': str(session.file.resolve()),
               'source_digest': snapshot.digest, 'scope': scope, 'phase': 'requested', 'request_delivery': 'sending',
               'participants': {}, 'resources': {}, 'events': {}, 'cursor': 0, 'candidate': None, 'qa': None,
               'tasks': {t.id: {'title': t.text, 'state': 'ready', 'agent': 'main', 'updated': now,
                                'summary': 'Waiting for the main conversation to prepare the brief'} for t in tasks}}
        run['execution_mode'] = mode
        if grouping != 'single': run['grouping'] = grouping
        if purpose != 'implementation': run['purpose'] = purpose
        if mode == 'single':
            if provisioning == 'existing': run['executor'] = executor
            else: run['provisioning'] = 'fresh'
        if checkpoint:
            run['checkpoint'] = checkpoint
        snapshot.assert_current()
        store.save(run)
        prior_plans = []
        if purpose == 'implementation':
            from .mission_scope import resolve
            for previous, _ in settle:
                if previous.get('purpose') != 'plan' or set(previous['tasks']) != set(run['tasks']): continue
                try: resolve(previous, snapshot)
                except RuntimeError: continue
                for key, old_task in previous['tasks'].items():
                    if key in run['tasks'] and old_task.get('plan') and old_task['plan'] not in prior_plans:
                        prior_plans.append(old_task['plan'])
        if prior_plans: run['approved_plans'] = prior_plans
        message = (f"Watchdog Mission Control run {run['id']} was explicitly confirmed.\n"
                   f"Project: {run['repo']}\nMain: {session.binding.session}\n"
                   + (f"Committed checkpoint (use as base_sha): {checkpoint['sha']}\n" if checkpoint else '') +
                   (('Approved mode: single fresh executor in an isolated worktree, reviewed by main; no QA actor.\n'
                       if provisioning == 'fresh' else 'Approved mode: single existing executor, reviewed by main; no QA actor.\n'
                       'Confirmed executor: ' + json.dumps(executor, ensure_ascii=False) + '\n') if mode == 'single' else
                       'Approved team: one new Codex worker and one new Codex QA, in one execution tab.\n') +
                   'Prepare an explicit brief with allowed files, acceptance criteria, test commands, '
                   'dependencies, clean base SHA and the approved accounts/executable. '
                   'Use `watchdog mission template --run ' + run['id'] + '` for the JSON contract, '
                   'then `watchdog mission launch --run ' + run['id'] + ' --brief FILE --confirm`.\n'
                   'Coordinate; delegate implementation. No extra agents. Never merge or push by hand and never ask '
                   'the user to review branches: after the required exact-candidate review passes, use mission approve; it merges '
                   'the approved work into the project branch and pushes it. '
                   'Dispatch does not complete TODO. Return compact results and concrete blockers.\n'
                   + ('In single mode, inspect the result and run the declared tests yourself. Record a leader-review '
                      'with --candidate SHA --file JSON --confirm (run_id, candidate, result_version, verdict, summary, tests) '
                      'before approval. Never invent QA or review evidence.\n' if mode == 'single' else '')
                   + ('Produce a plan only, no source edits or commits. Prefer the strongest suitable planning model and high effort.\n'
                      if purpose == 'plan' else 'Execution: choose the weakest suitable model and effort that reliably meets this contract.\n')
                   + ('Handle all selected IDs TOGETHER as one logical task.\n' if grouping == 'together' else '')
                   + ('Provider: choose kind codex or claude with its explicit executable and account; Watchdog-owned commands and state.\n' if provisioning == 'fresh' else '')
                   + ('Approved proposal from the preceding planning dispatch:\n' + '\n'.join(prior_plans) + '\n' if prior_plans else '')
                   + '\n'.join(f"{t.id}: {t.text}" for t in tasks))
        if _defer:
            run.update(request_delivery='pending', request_message=message)
            store.save(run)
            return run
        try:
            from .mission_fresh import send_to_leader
            send_to_leader(session, message)
        except Exception as error:
            run['request_delivery'] = 'uncertain'
            run['reason'] = 'Coordination request delivery was not confirmed; inspect the exact main queue before recovery'
            store.save(run)
            raise RuntimeError(run['reason']) from error
        run['request_delivery'] = 'sent'
        store.save(run)
        return run


def require_summary(report):
    text = report.get('summary')
    if not isinstance(text, str) or not text.strip() or len(text) > 8000:
        raise RuntimeError('A concrete summary is required (up to 8000 characters)')


def accept_event(run, event, *, now=None):
    """Accept only a correlated, pinned peer's structured result, once."""
    event_id = event.get('id')
    if not event_id or event_id in run['events'] or event.get('event') != 'task':
        return False
    native = run.get('transport', {}).get('kind') == 'native'
    if native:
        role = event.get('role')
        part = run['participants'].get(role, {})
        if (event.get('transport') != 'native' or not part.get('enrolled') or
                event.get('actor') != part.get('native') or not part.get('generation') or
                event.get('generation') != part['generation']): return False
    else:
        role = next((role for role, p in run['participants'].items()
                     if p.get('pubkey') == event.get('pubkey') and p['nickname'] == event.get('author')), None)
    if role is None:
        return False
    native_id = event.get('task_id')
    task_id = next((key for key, task in run['tasks'].items() if task.get('attempt_id' if native else 'gossip_task') == native_id), None)
    qa_event = role == 'qa' and native_id == run.get('qa_task') and native_id is not None
    if not qa_event and (role != 'worker' or task_id is None):
        return False
    if event.get('kind') not in ('status-update', 'artifact', 'artifact-update'):
        return False
    body = event.get('body')
    if (event.get('kind') == 'status-update' and event.get('state') == 'working'
            and (body is None or isinstance(body,str) and not body.strip())):
        return False  # Normal transport acknowledgement, not implementation evidence.
    try:
        report = json.loads(event.get('body', ''))
    except (ValueError, TypeError) as error:
        raise RuntimeError('Expected a structured JSON report; completion was not inferred') from error
    if not isinstance(report, dict) or report.get('run_id') != run['id']:
        raise RuntimeError('Report run identity differs')
    require_summary(report)
    if native and (not native_id or report.get('attempt_id') != native_id or report.get('event_id') != event_id):
        raise RuntimeError('Native report attempt or event identity differs')
    now = time.time() if now is None else now
    if qa_event:
        contract = run.get('review_contract') or {}
        if not contract or report.get('review_id') != contract.get('id'):
            raise RuntimeError('QA report belongs to another review attempt')
        if report.get('candidate') != run.get('candidate'):
            raise RuntimeError('QA report does not match the exact candidate')
        if report.get('status') == 'qa':
            if report.get('verdict') not in ('pass', 'fail') or not report.get('tests'):
                raise RuntimeError('QA requires a verdict and test evidence')
        elif report.get('status') != 'blocked' and not (native and report.get('status') == 'working'):
            raise RuntimeError('QA reports must contain qa or blocked status')
        if contract.get('version') != run.get('result_version', 0):
            run['qa_finished'] = True
            raise SupersededReview('QA review was superseded by newer implementation evidence')
        if native and run.get('qa_finished'):
            raise RuntimeError('QA attempt is terminal; main must request a new review')
        if report.get('status') == 'qa':
            run['qa'] = report
        run['qa_finished'] = report.get('status') != 'working'
        for task in run['tasks'].values():
            if task['state'] != 'done':
                task.update(state='review' if report.get('verdict') == 'pass' or report.get('status') == 'working' else 'blocked',
                            summary=report['summary'], agent='qa', updated=now)
    else:
        if report.get('task_id') != task_id:
            raise RuntimeError('Report task identity differs')
        task = run['tasks'][task_id]
        status = report.get('status')
        if status not in ('working', 'blocked', 'result') or task['state'] == 'done':
            raise RuntimeError('Invalid task transition')
        if status == 'result':
            if run.get('grouping') == 'together':
                covered = report.get('covered_tasks')
                if not isinstance(covered, list) or len(covered) != len(run['tasks']) or set(covered) != set(run['tasks']):
                    raise RuntimeError('Bundle result must cover every selected task')
            commits, tests = report.get('commits'), report.get('tests')
            if (not isinstance(commits, list) or not commits or
                    any(not isinstance(c, str) or len(c) != 40 or any(x not in '0123456789abcdef' for x in c) for c in commits)
                    or not isinstance(tests, list) or not tests or any(not isinstance(t, str) or not t.strip() for t in tests)):
                raise RuntimeError('Result requires ordered full commit SHAs and test evidence')
            task['result'] = report
            run['qa'] = None  # New implementation invalidates any older QA.
        run['result_version'] = run.get('result_version', 0) + 1
        task.pop('accepted_result', None)
        if status != 'result':
            task.pop('result', None)
            run['qa'] = None
        task.update(state={'result': 'review'}.get(status, status), summary=report['summary'],
                    agent='worker', updated=now)
        if run.get('grouping') == 'together':
            for key, member in run['tasks'].items():
                if key == task_id: continue
                member.pop('accepted_result', None)
                if status == 'result': member['result'] = report
                else: member.pop('result', None)
                member.update(state=task['state'], summary=report['summary'], agent='worker', updated=now)
    run.get('report_errors', {}).pop(native_id, None)
    run['events'][event_id] = {'report': report, 'delivery': 'pending', 'received': now}
    if native: run['events'][event_id].update(role=role, generation=event['generation'], actor=event['actor'])
    return True


def contact(run, live_keys, *, now=None):
    now = time.time() if now is None else now
    for participant in run['participants'].values():
        participant['available'] = participant.get('pubkey') in live_keys
        if participant['available']:
            participant['last_seen'] = now
    run['observed'] = now


def task_view(run, task_id, *, now=None):
    task = dict(run['tasks'][task_id])
    now = time.time() if now is None else now
    participant = run['participants'].get(task['agent'])
    unavailable = participant and (not participant.get('available', False) or now - run.get('observed', 0) > 45)
    state = 'unavailable' if unavailable and task['state'] != 'done' else task['state']
    task['label'] = LABELS[state]
    task['color'] = state
    if unavailable and task['state'] != 'done':
        task['summary'] = 'Contact unavailable; last report: ' + task.get('summary', '')
    return task


def finish(run, candidate, *, confirmed=False):
    if not confirmed:
        raise RuntimeError('Explicit approval is required')
    from .mission_single import is_single, review_valid
    if is_single(run):
        if not review_valid(run, candidate):
            raise RuntimeError('Completion requires passing leader review for this exact candidate and result version')
        for task in run['tasks'].values():
            task.update(state='done', summary='Leader reviewed; main approved ' + candidate, updated=time.time())
        run['phase'] = 'done'
        return
    qa = run.get('qa') or {}
    contract = run.get('review_contract') or {}
    if (run.get('qa_finished') is not True or qa.get('status') != 'qa' or
            not contract.get('verified_commits') or
            contract.get('version') != run.get('result_version', 0) or
            qa.get('review_id') != contract.get('id') or
            contract.get('candidate') != candidate or run.get('candidate') != candidate or qa.get('candidate') != candidate or
            qa.get('verdict') != 'pass' or not qa.get('tests') or
            any(not t.get('result') or t['state'] != 'review' for t in run['tasks'].values())):
        raise RuntimeError('Completion requires every result and passing QA for this exact candidate')
    for task in run['tasks'].values():
        task.update(state='done', summary='QA passed; main approved ' + candidate, updated=time.time())
    run['phase'] = 'done'


def request_batch(session, snapshot, ids, *, confirmed=False, grouping='together',
                  purpose='implementation', store=None, checkpoint=None):
    """LU's Separate/Together choice, with one verified parent message for the batch."""
    if not confirmed: raise RuntimeError('Explicit confirmation is required')
    if grouping not in ('separate', 'together'): raise RuntimeError('Unknown dispatch grouping')
    store = store or RunStore()
    tasks = snapshot.selected(ids)
    with session.routing(), locked(snapshot.repo):
        snapshot.assert_current(); session.verify()
        _, live = blocking(store, snapshot.repo, capture(snapshot, tasks), tasks, snapshot)
        if live: raise RuntimeError('These tasks already have a running dispatch ' + live[0]['id'][:8])
    groups = [[t.id for t in tasks]] if grouping == 'together' else [[t.id] for t in tasks]
    runs = []
    try:
        for group in groups:
            runs.append(request(session, snapshot, set(group), confirmed=True, store=store, checkpoint=checkpoint,
                mode='single', provisioning='fresh', grouping='together' if len(group)>1 else 'single',
                purpose=purpose, _defer=True))
        with session.routing(), locked(snapshot.repo):
            snapshot.assert_current(); session.verify()
            if any(run['main'] != asdict(session.binding) for run in runs):
                raise RuntimeError('Batch leader identity changed before delivery')
            for run in runs:
                run['request_delivery']='sending'; store.save(run)
            from .mission_fresh import send_to_leader
            send_to_leader(session, '\n\n'.join(run['request_message'] for run in runs))
            for run in runs:
                run['request_delivery']='sent'; store.save(run)
        return runs
    except Exception:
        for run in runs:
            if run['request_delivery'] == 'sending':
                run.update(request_delivery='uncertain', reason='Batch delivery uncertain; inspect the exact leader queue before recovery')
            elif run['request_delivery'] == 'pending':
                run.update(phase='closed', closed={'reason':'Batch preparation cancelled before delivery', 'at':time.time()})
            store.save(run)
        raise
