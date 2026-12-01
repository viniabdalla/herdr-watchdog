"""Deliveries to a pane: ask only whether the composer is empty (spec #66), serialized per pane."""
from contextlib import contextmanager
from .compat import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import uuid

from .composer import composer, is_rule, matches, state as composer_state  # noqa: F401 (the Religar still compares rows)
from .herdr import Herdr
from .store import atomic


def pending_path(pane, session=None):
    # All writers share this namespace regardless of project or worktree.
    root = Path(os.environ.get('XDG_STATE_HOME', str(Path.home()/'.local/state')))/'herdr-watchdog/pane-locks'
    root.mkdir(parents=True, exist_ok=True, mode=0o700)
    endpoint = (str(Path.home()/'.config/herdr/sessions'/session/'herdr.sock') if session else
                os.environ.get('HERDR_SOCKET_PATH', str(Path.home()/'.config/herdr/herdr.sock')))
    key = hashlib.sha256((endpoint+'\0'+pane).encode()).hexdigest()
    return root/(key+'.pending.json')


@contextmanager
def pane_lock(pane, session=None, *, deadline=None):
    pending = pending_path(pane, session)
    with pending.with_name(pending.name.removesuffix('.pending.json')+'.lock').open('a') as stream:
        while True:
            try:
                fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if deadline is not None and time.monotonic() >= deadline:
                    raise DeliveryPending('Aguardando a entrega anterior ao mesmo pane')
                time.sleep(.05)
        yield pending


def identity(agent):
    session = agent['agent_session']
    if not agent['agent'] or not session or session['kind'] != 'id' or not session['value']:
        raise RuntimeError('Identidade nativa indisponível')
    return (agent['pane_id'], agent['terminal_id'], agent['agent'], session['value'])


def check_binding(agent, binding):
    if identity(agent) != (binding.pane, binding.terminal, binding.kind, binding.session):
        raise RuntimeError('O líder mudou; confira o vínculo antes de enviar')



class DeliveryPending(RuntimeError):
    """Saved delivery is waiting; this is not an acknowledgement of submission."""


class Refused(RuntimeError):
    """The pane is gone or hosts neither Claude nor Codex (spec #66, "Recusas de envio")."""


HARNESSES = ('claude', 'codex')
# Docs: docs/composer-captures.md, "Recommended send sequence (T43)".
PASTE_PAUSE = 0.3      # between the paste and Enter
CONSUME_POLL = 0.25
CONSUME_AFTER = 0.4    # an `empty` read counts only this long after Enter (the paste is rendered by then)
ENTER_WINDOW = 1.5     # wait after each Enter
ENTER_RETRIES = 2
WAIT_POLL = 0.5
HELD_POLL = 0.5
# Spec #66, "Entrega parada avisa o Vini, não o pane": two minutes waiting or held, then Tasks, Progress
# and one desktop notification; never a line typed into the pane.
STALL_AFTER = 120
EXCERPT = 60


def excerpt(text):
    """The beginning of the text: whitespace collapsed, at most 60 characters, then an ellipsis."""
    flat = ' '.join(str(text).split())
    return flat if len(flat) <= EXCERPT else flat[:EXCERPT].rstrip()+'…'


def release_text(pane):
    return 'esvazie o compositor ou aperte Enter no pane '+pane


def stalled_since(job):
    """When the delivery began to wait (`waiting`) or to be held (`held`); other phases are not stalled."""
    if job.get('phase') == 'held':
        return job.get('held_at') or job.get('last_progress_at')
    if job.get('phase') == 'waiting':
        return job.get('created_at') or job.get('last_progress_at')
    return None


def stalled(job, now=None):
    since = stalled_since(job)
    return since is not None and (now or time.time())-since >= STALL_AFTER


def notice_of(job):
    """(title, body) of the desktop notification of one stalled delivery."""
    state = 'parada' if job.get('phase') == 'held' else 'aguardando o compositor'
    return ('Entrega '+state+' · '+job['pane'], excerpt(job['text'])+' — '+release_text(job['pane']))


def announce(job, path):
    """One desktop notification per stalled delivery, saved before the call so it is never repeated.

    The notification goes to the desktop, never to a pane. A desktop without `notify-send` changes nothing:
    the delivery goes on and the lines in Tasks and Progress remain."""
    if job.get('notified_at') or not stalled(job):
        return
    job['notified_at'] = time.time()
    atomic(path, job)
    title, body = notice_of(job)
    try:
        subprocess.run(['notify-send', '--app-name=Herdr Watchdog', '--', title, body],
                       check=True, capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.SubprocessError):
        pass


def surface(api, pane):
    return composer(api.output('agent', 'read', pane, '--source', 'visible', '--format', 'ansi'))


def composer_of(api, pane):
    """`empty`, `busy` or `unknown` for the pane's composer (`unknown` counts as busy)."""
    return composer_state(api.output('agent', 'read', pane, '--source', 'visible', '--format', 'ansi'))


def pane_agent(api, pane):
    """The agent in the pane, or `Refused` with one sentence (spec #66 story 22)."""
    try:
        agent = api.call('agent', 'get', pane)['agent']
    except RuntimeError as error:
        if re.search(r'unknown pane|not found|no such|not exist', str(error), re.I):
            raise Refused('O pane '+pane+' não existe mais.') from error
        raise
    if agent.get('pane_id', pane) != pane or agent.get('agent') not in HARNESSES:
        raise Refused('O pane '+pane+' não tem Claude nem Codex rodando.')
    return agent


def identity(agent):
    session = agent['agent_session']
    if not agent['agent'] or not session or session['kind'] != 'id' or not session['value']:
        raise RuntimeError('Identidade nativa indisponível')
    return (agent['pane_id'], agent['terminal_id'], agent['agent'], session['value'])


def check_binding(agent, binding):
    if identity(agent) != (binding.pane, binding.terminal, binding.kind, binding.session):
        raise RuntimeError('O líder mudou; confira o vínculo antes de enviar')


def prefix_of(pending):
    return pending.name.removesuffix('.pending.json')


def queued_paths(pending):
    return sorted(pending.parent.glob(prefix_of(pending)+'.queued.*.json'))


def oldest(queued, pending):
    jobs = queued_paths(pending)
    return not jobs or queued == jobs[0]


def consume(job, pending):
    """The composer is empty again: run the confirm callback and close the record."""
    callback = job.get('on_confirm')
    if callback:
        path = Path(callback['path'])
        if json.loads(path.read_text()) == callback['expected']:
            atomic(path, callback['value'])
    pending.unlink()
    return 'consumed'


def fail(job, pending, error, source=None):
    """The record ends as failed: it leaves the queue so the next delivery can proceed."""
    failed = pending.with_name(prefix_of(pending)+'.failed.'+str(time.time_ns())+'.json')
    atomic(failed, dict(job, phase='failed', error=str(error), failed_at=time.time()))
    (source or pending).unlink(missing_ok=True)


def press_enter(api, job, pending):
    job.update(keys=job.get('keys', [])+['Enter'], last_key_at=time.time(), last_progress_at=time.time())
    atomic(pending, job)  # saved before the key: a restart never counts it twice
    api.call('pane', 'send-keys', job['pane'], 'Enter')


def advance(api, job, pending, *, deadline=None):
    """One delivery to its end: consumed, or `DeliveryPending` until the deadline (spec #66, "Sequência do envio").

    Pane exists with Claude/Codex → wait for `empty` → paste → pause → Enter → consumed when `empty` again
    → Enter again (two retries) → otherwise held. Nothing compares the screen with the sent text."""
    pane = job['pane']
    sleep = time.sleep
    while True:
        if deadline is not None and time.monotonic() >= deadline:
            raise DeliveryPending('Entrega guardada, aguardando confirmação em '+str(pending))
        if pending.with_suffix('.relink.json').exists():
            raise DeliveryPending('Religar protege este pane; entrega anterior preservada')
        pane_agent(api, pane)
        phase = job['phase']
        announce(job, pending)
        if phase in ('pasting', 'materialized', 'submitting'):
            # A record of an older version, mid-flight: its paste is never repeated; it only waits for `empty`.
            job.update(phase='sent', sent_at=job.get('sent_at', time.time()), keys=job.get('keys', []))
            atomic(pending, job)
            continue
        if phase == 'waiting':
            if composer_of(api, pane) != 'empty' or composer_of(api, pane) != 'empty':
                sleep(WAIT_POLL)
                continue
            # Saved before the paste: a restart can never paste this delivery twice.
            job.update(phase='sent', sent_at=time.time(), keys=[], last_progress_at=time.time())
            atomic(pending, job)
            api.call('pane', 'send-text', pane, job['text'])
            time.sleep(PASTE_PAUSE)
            press_enter(api, job, pending)
        elif phase == 'sent':
            screen = composer_of(api, pane)
            keys, last = job.get('keys', []), job.get('last_key_at')
            if screen == 'empty' and last is not None and time.time()-last >= CONSUME_AFTER:
                return consume(job, pending)
            if screen == 'empty' and last is None and time.time()-job['sent_at'] >= CONSUME_AFTER:
                return consume(job, pending)  # a restart after the paste: empty counts as consumed (spec #66, limite aceito)
            if screen != 'empty':
                if last is None:
                    press_enter(api, job, pending)
                elif time.time()-last >= ENTER_WINDOW:
                    if len(keys) <= ENTER_RETRIES:
                        press_enter(api, job, pending)
                    else:
                        job.update(phase='held', held_at=time.time(), last_progress_at=time.time())
                        atomic(pending, job)
                        raise DeliveryPending('Entrega parada: o texto continua no compositor de '+pane+
                                              '; fecha sozinha quando ele esvaziar')
            sleep(CONSUME_POLL)
        elif phase == 'held':
            if composer_of(api, pane) == 'empty':
                return consume(job, pending)
            sleep(HELD_POLL)
        else:
            raise RuntimeError('Registro de entrega desconhecido (fase '+repr(phase)+'): '+str(pending))


def archive_dir(root):
    return root.parent/'archived-deliveries'


def archive_legacy(root=None):
    """First run after the change: uncertain or stalled records of older versions are archived.

    Nothing is resent and nothing is typed (spec #66, "Registros antigos"). A pane whose front is
    `uncertain`, a stall notice, or whose queue has a stalled state loses its whole saved queue to the
    archive folder; every other record keeps going."""
    root = root or pending_path('x').parent
    for pending in sorted(root.glob('*.pending.json')) + sorted(root.glob('*.stalled.json')):
        key = pending.name.split('.')[0]
        front, stalled = root/(key+'.pending.json'), root/(key+'.stalled.json')
        try:
            job = json.loads(front.read_text()) if front.exists() else {}
        except (OSError, ValueError):
            continue
        if not (stalled.exists() or job.get('phase') == 'uncertain' or job.get('stall_notice')):
            continue
        with (root/(key+'.lock')).open('a') as stream:
            try:
                fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                continue
            folder = archive_dir(root); folder.mkdir(exist_ok=True, mode=0o700)
            names = [front, stalled, root/(key+'.progress.json')] + sorted(root.glob(key+'.queued.*.json'))
            for path in names:
                if path.exists():
                    target = folder/path.name
                    n = 0
                    while target.exists():
                        n += 1; target = folder/(path.name+'.'+str(n))
                    path.replace(target)


def queue_state_path(pending):
    return pending.with_name(prefix_of(pending)+'.stalled.json')


def queue_notice(pane, session=None):
    """No queue notice is typed any more (spec #66); Tasks and Progress read `held_deliveries` instead."""
    return ''


def held_deliveries(now=None, root=None):
    """The deliveries waiting or held for two minutes, oldest first, for Tasks and Progress (spec #66).

    Read only: the saved records are never changed, and a record that disappears mid-read is skipped, so a
    closed delivery leaves the lines on the next read."""
    root = root or pending_path('x').parent
    found = []
    for path in sorted(root.glob('*.pending.json')) + sorted(root.glob('*.queued.*.json')):
        try:
            job = json.loads(path.read_text())
            if not isinstance(job, dict) or not stalled(job, now):
                continue
            found.append(dict(id=delivery_id(job, path), pane=job['pane'], session=job.get('session'),
                              phase=job['phase'], since=stalled_since(job), excerpt=excerpt(job['text']),
                              release=release_text(job['pane'])))
        except (OSError, ValueError, KeyError, TypeError):
            continue
    return sorted(found, key=lambda item: item['since'])


def panel_lines(items):
    """The lines Tasks and Progress print for the stalled deliveries: a header, then two lines for each."""
    if not items:
        return []
    lines = ['ENTREGAS PARADAS ('+str(len(items))+')']
    for item in items:
        state = 'parada' if item['phase'] == 'held' else 'aguardando o compositor'
        lines += [item['pane']+' · '+state+' · '+item['excerpt'], '  libera: '+item['release']]
    return lines


def delivery_id(job, path):
    return job.get('delivery_id') or 'legacy-'+hashlib.sha256(
        (str(path)+'\0'+json.dumps(job, sort_keys=True)).encode()).hexdigest()[:24]


def discard(pane, delivery, session=None):
    """Remove the record of a waiting or held delivery. The pane is never touched; the next delivery proceeds.

    A delivery already being sent (text pasted, Enter not yet seen consumed) is refused: dropping its record
    would let the next paste land on top of the text that is still there."""
    with pane_lock(pane, session) as pending:
        for path in ([pending] if pending.exists() else []) + queued_paths(pending):
            job = json.loads(path.read_text())
            if delivery_id(job, path) != delivery:
                continue
            if job.get('phase') not in ('waiting', 'held'):
                raise RuntimeError('A entrega '+delivery+' já está sendo enviada; só aguardando ou parada pode ser descartada')
            path.unlink()
            return delivery
    raise RuntimeError('Entrega '+delivery+' não encontrada no pane '+pane)


def watch(record):
    """Durable pane monitor: carries the saved queue of the pane to its end."""
    record = Path(record)
    try:
        job = json.loads(record.read_text())
    except FileNotFoundError:
        return 0
    archive_legacy()
    while True:
        with pane_lock(job['pane'], job['session']) as pending:
            if not pending.exists():
                paths = queued_paths(pending)
                if not paths: return 0
                front = json.loads(paths[0].read_text())
                front['last_progress_at'] = time.time()
                atomic(paths[0], front)
                paths[0].replace(pending)
            for path in queued_paths(pending):
                try:
                    waiting = json.loads(path.read_text())
                    announce(waiting, path)
                except (OSError, ValueError, KeyError, TypeError):
                    pass
            if pending.exists():
                front = json.loads(pending.read_text())
                try:
                    advance(Herdr(front['session']), front, pending, deadline=time.monotonic()+1)
                except DeliveryPending:
                    pass
                except Refused as error:
                    fail(front, pending, error)
                except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
                    print('Watchdog: '+str(error), file=sys.stderr)
        time.sleep(.25)


def background_waiter(pending):
    # The detached process only continues this saved record; it never pastes a
    # second copy. It owns the same pane lease and records errors beside the job.
    log = pending.with_suffix('.log')
    with log.open('a') as output:
        process = subprocess.Popen([sys.executable, '-m', 'watchdog_app.pane_delivery', 'watch', str(pending)],
            cwd=Path(__file__).resolve().parents[1], stdin=subprocess.DEVNULL,
            stdout=output, stderr=output, start_new_session=True)
    return process.pid


def send(pane, text, *, api=None, timeout=30, background=True, on_confirm=None):
    """Deliver `text` to the pane. The destination is the pane: no session, terminal or account is checked."""
    api = api or Herdr()
    pending = pending_path(pane, api.session)
    archive_legacy(pending.parent)
    queued = None
    claimed = False
    job = dict(version=2, delivery_id=uuid.uuid4().hex, pane=pane, session=api.session, text=text,
               phase='waiting', on_confirm=on_confirm, created_at=time.time(), last_progress_at=time.time())
    try:
        queued = pending.with_name(prefix_of(pending)+'.queued.'+str(time.time_ns())+'.'+uuid.uuid4().hex+'.json')
        # Save before waiting for the lease: concurrent B survives even while A
        # is waiting for a human draft and owns the pane indefinitely.
        atomic(queued, job)
        pane_agent(api, pane)
        deadline = time.monotonic()+timeout
        with pane_lock(pane, api.session, deadline=deadline):
            if pending.exists() or not oldest(queued, pending):
                raise DeliveryPending('Entrega guardada atrás da anterior em '+str(queued))
            queued.replace(pending); claimed = True
            return advance(api, job, pending, deadline=deadline)
    except DeliveryPending as error:
        record = pending if claimed else queued
        if background and record is not None:
            pid = background_waiter(record)
            raise DeliveryPending(str(error)+' · registro '+str(record)+' · espera em segundo plano PID '+str(pid)) from error
        raise
    except Refused as error:
        fail(job, pending, error, source=pending if claimed else queued)
        raise RuntimeError(str(error)) from error
    except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
        if claimed and pending.exists() and background:
            background_waiter(pending)  # the saved delivery goes on without a second paste
        raise RuntimeError('Envio não confirmado ao pane '+pane+'; nada foi apagado ou reenviado: '+str(error)) from error


def resume(record):
    record = Path(record)
    job = json.loads(record.read_text())
    archive_legacy()
    while True:
        with pane_lock(job['pane'], job['session']) as pending:
            if record != pending:
                if record.parent != pending.parent or not record.name.startswith(prefix_of(pending)+'.queued.'):
                    raise RuntimeError('Registro fora da trava do pane')
                if not record.exists(): return 0
                if pending.exists() or not oldest(record, pending):
                    wait = True
                else:
                    record.replace(pending); record = pending; wait = False
            else:
                if not pending.exists(): return 0
                wait = False
            if not wait:
                job = json.loads(pending.read_text())
                try:
                    advance(Herdr(job['session']), job, pending)
                except Refused as error:
                    fail(job, pending, error)
                    raise RuntimeError(str(error)) from error
                return 0
        # Do not hold the lease while waiting behind another saved delivery.
        time.sleep(.25)


def queue_snapshot(pane, session=None):
    """The pending front and the saved queue behind it, unchanged (spec #66 story 35)."""
    with pane_lock(pane, session) as pending:
        entries = ([pending] if pending.exists() else []) + queued_paths(pending)
        return [dict(id=delivery_id(json.loads(path.read_text()), path), job=json.loads(path.read_text()))
                for path in entries]


RECOVERY_COMMANDS = ('resume', 'watch', 'queue-snapshot', 'discard')


def main(argv=None, prog=None):
    """`watchdog pane <comando>` e `python -m watchdog_app.pane_delivery <comando>`: a mesma CLI."""
    import argparse
    parser = argparse.ArgumentParser(prog=prog, description='Entrega pelo pane')
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('resume').add_argument('record')
    commands.add_parser('watch').add_argument('record')
    snapshot_parser = commands.add_parser('queue-snapshot')
    snapshot_parser.add_argument('--pane', required=True)
    snapshot_parser.add_argument('--session')
    discard_parser = commands.add_parser('discard')
    discard_parser.add_argument('--pane', required=True)
    discard_parser.add_argument('--id', required=True, dest='delivery')
    discard_parser.add_argument('--session')
    args = parser.parse_args(argv)
    try:
        if args.command == 'discard':
            print('Entrega descartada: '+discard(args.pane, args.delivery, args.session))
            return 0
        if args.command == 'queue-snapshot':
            print(json.dumps(queue_snapshot(args.pane, args.session), ensure_ascii=False, indent=2))
            return 0
        if args.command == 'watch':
            return watch(args.record)
        return resume(args.record)
    except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
        # Uma mensagem, nao um traceback: o binario Rust diz o mesmo (spec #49, historia 26).
        print('Watchdog: ' + str(error), file=sys.stderr)
        return 1


if __name__ == '__main__':
    raise SystemExit(main())
