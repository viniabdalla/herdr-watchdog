"""Interactive project tasks, explicit routing and confirmed Codex suggestions."""
import curses
from functools import cached_property, lru_cache
import os
from pathlib import Path
from dataclasses import asdict
import signal
import textwrap
import time

from .actions import Session, Busy
from .herdr import Herdr
from .pane_delivery import DeliveryPending
from .curate import ReviewJob, Awaiting, apply_review
from .todo import Snapshot, SECTIONS, change
from .clean_sessions import SETTLED, defaults as clean_defaults
from .clean_sessions_ui import Controller, Setup, confirmation_rows
from .checkpoint import pending, describe, conflicted, commit
from .installation import LoadedRevision
from .panel_presence import ProgressHint


def safe(text):
    text = str(text)
    return text if text.isprintable() else ''.join(c if c.isprintable() else ' ' for c in text)


@lru_cache(maxsize=2048)
def wrapped(text, width, indent):
    return tuple(textwrap.wrap(safe(text), width, subsequent_indent=' ' * indent) or [''])


def release_flow_control(fd):
    """Spec #45 L50: Ctrl-Q (XON) precisa chegar ao painel; devolve o restauro do terminal.

    Sem terminal (pipe, arquivo) não há nada a liberar e o restauro não faz nada.
    Ctrl-C continua gerando SIGINT: só o IXON é desligado.
    """
    try:
        import termios
        saved = termios.tcgetattr(fd)
    except Exception:  # not a tty: termios.error, OSError, ValueError or no termios module
        return lambda: None
    no_ixon = list(saved)
    no_ixon[0] &= ~termios.IXON
    termios.tcsetattr(fd, termios.TCSADRAIN, no_ixon)

    def restore():
        termios.tcsetattr(fd, termios.TCSADRAIN, saved)
    return restore


def put(screen, y, text, attr=0, x=0):
    h, w = screen.getmaxyx()
    if 0 <= y < h and 0 <= x < w - 1:
        try:
            screen.addnstr(y, x, safe(text), w - x - 1, attr)
        except curses.error:
            pass


def colors():
    palette = {section: curses.A_BOLD for section in SECTIONS}
    try:
        if curses.has_colors():
            curses.start_color()
            try:
                curses.use_default_colors();background = -1
            except curses.error:
                background = curses.COLOR_BLACK
            bright = curses.COLORS >= 16
            for pair, (section, foreground) in enumerate((('Next', 12 if bright else curses.COLOR_BLUE),
                    ('In progress', 11 if bright else curses.COLOR_YELLOW),
                    ('Blocked', 9 if bright else curses.COLOR_RED),
                    ('Done', 10 if bright else curses.COLOR_GREEN)), 1):
                curses.init_pair(pair, foreground, background)
                palette[section] = curses.color_pair(pair)
    except curses.error:
        pass
    return palette


def remap(old, new, ids):
    """Selected task IDs in the new snapshot, or None if a selected block changed."""
    if old.format_version != new.format_version:
        return None
    lines_old = old.raw.decode('utf-8').splitlines(keepends=True)
    lines_new = new.raw.decode('utf-8').splitlines(keepends=True)
    blocks = {}
    for task in new.tasks:
        blocks.setdefault(''.join(lines_new[task.start:task.end]), []).append(task)
    result = set()
    for task in old.tasks:
        if task.id in ids:
            matches = blocks.get(''.join(lines_old[task.start:task.end]), [])
            if old.format_version:
                matches = [match for match in matches if match.id == task.id]
            if len(matches) != 1 or matches[0].section != task.section:
                return None
            result.add(matches[0].id)
    return result


def task_summary(snapshot, task):
    """Show only declared human summary; never fall back to technical task.text."""
    if task.summary:
        return task.summary
    lines = snapshot.raw.decode('utf-8').splitlines()
    for line in lines[task.start + 1:task.end]:
        text = line.strip()
        if text.startswith('Resumo:'):
            return text[len('Resumo:'):].strip() or 'Resumo ainda não informado.'
    return 'Conclusão registrada no histórico.' if task.done else 'Resumo ainda não informado.'


# Seleção, despacho ao líder, curador e verificação ficam disponíveis no painel.
# WATCHDOG_FULL_CONTROLS=1 restaura os fluxos anteriores de execução e edição manual.
def full_controls():
    return os.environ.get('WATCHDOG_FULL_CONTROLS') == '1'


DISABLED_KEYS = {'A', 'm', 'M', 'c', 'C', 'D', 'P', '0', 'o', 's', 'd', 'i', 'n'}


def leader_rows(offer):
    """The preview names the leader's pane, the harness in it and its folder; the text follows (spec #66, "Recusas de envio")."""
    return [('Pane do líder: ' + offer['pane'], None, None), ('Harness: ' + offer.get('harness', ''), None, None),
            ('Pasta: ' + (offer.get('folder') or 'não informada pelo Herdr'), None, None)]


def verification_prompt(tasks):
    titles = '; '.join(task.title.strip() for task in tasks)
    return ('Verifique se estas tarefas do TODO.md estão realmente prontas: ' + titles + '. '
            'Para cada uma, confira o Resumo/Aceite contra as evidências (commits, testes, issue no GitHub) '
            'e responda: pronta (com evidência) ou não pronta (o que falta). '
            'Se confirmar, atualize o TODO.md e a issue.')


class TasksUI:
    @cached_property
    def presence(self):
        return ProgressHint()

    @cached_property
    def todo_reader(self):
        from .todo import SnapshotReader
        return SnapshotReader()

    @cached_property
    def run_store(self):
        from .mission import RunStore
        return RunStore(cache=True)

    @cached_property
    def reply_reader(self):
        from .curate import ReplyReader
        return ReplyReader()

    def invalidate_readers(self):
        self.presence.invalidate()
        self.run_store.invalidate()
        self.reply_reader.invalidate()
        self.next_check = 0
        loaded = getattr(self, 'loaded_revision', None)
        if loaded:
            loaded.invalidate()

    def __init__(self, screen, repo, binding_file):
        self.screen, self.repo = screen, Path(repo).resolve()
        self.loaded_revision = LoadedRevision.capture()
        from .panel_presence import register
        register(repo, binding_file, self.loaded_revision, role='tasks')
        self.revision_status = self.loaded_revision.status() if self.loaded_revision else None
        self.snapshot = None
        self.selected, self.proposal_selected = set(), set()
        self.expanded = set()
        self.triage_open = False
        self.actions_visible = False
        self.cursor, self.scroll = 0, 0
        self.mode, self.pending = 'tasks', None
        self.quit_return = ('tasks', None)
        self.notice, self.review_status = '', 'Codex: waiting for a completed reply'
        self.result = None
        self.job = ReviewJob()
        self.last_auto_key = None
        self.next_check = 0
        self.open_when_ready = False
        self.targets, self.mouse_armed = [], None
        self.palette = colors()
        self.clean = Controller(self.repo)
        self.binding_file = binding_file
        self.progress_hint = ''
        self.next_reconnect = 0
        self.next_leader_check = 0
        self.leader_problem = ''
        self.can_confirm = False
        self.deliveries, self.next_deliveries = [], 0
        try:
            self.session = Session.for_panel(binding_file, self.repo, link=True) if binding_file else Session(None, self.repo)
        except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
            self.session = Session(None, self.repo)
            self.notice = str(error)
        self.relink_ref = None
        self.restore_relink()
        if not self.session.binding:
            self.review_status = 'Codex: unbound · open with watchdog to review or send'

    def restore_relink(self):
        if not self.binding_file:
            return
        try:
            from . import relink
            current = self.session.file or self.binding_file
            self.relink_ref = relink.pending_for(current)
            if not self.relink_ref and Path(current) != Path(self.binding_file):
                self.relink_ref = relink.pending_for(self.binding_file)
            if self.relink_ref:
                self.mode = 'relink_wait'
        except ImportError:
            pass  # Legacy installation with no core attempts yet.
        except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
            self.notice = 'Religar: ' + str(error)

    def watch_leader(self, before):
        """The link is the pane: a new conversation or harness there is not an error, only a new current one."""
        problem = self.session.refresh_leader()
        if problem:
            self.leader_problem = problem
            self.review_status = problem  # the curator line says it too, in one sentence (ticket #71)
            if self.mode == 'tasks':
                self.notice = problem + ' Use Trocar líder (L).'
            return
        if self.leader_problem and self.notice.startswith(self.leader_problem):
            self.notice = ''
        if self.leader_problem and self.review_status == self.leader_problem:
            self.review_status, self.last_auto_key = 'Codex: waiting for a completed reply', None
        self.leader_problem = ''
        after = self.session.binding
        if (before.kind, before.session) != (after.kind, after.session):
            self.job.close()
            self.last_auto_key, self.result = None, None
            if before.kind != after.kind and self.mode == 'tasks':
                self.notice = 'Harness alterado: ' + before.kind + ' → ' + after.kind

    def poll_relink(self):
        from . import relink
        from .relink_delivery import step
        attempt = relink.read(self.relink_ref)
        delivery = step(self.relink_ref, attempt, read_attempt=relink.read)
        self.notice = delivery['notice']
        if attempt['state'] == 'confirmed':
            successor = Session.for_panel(Path(attempt['successor']), self.repo)
            self.job.close()
            self.session = successor
            self.last_auto_key, self.result = None, None
            self.mode, self.pending = 'tasks', None
            self.notice = ('Líder ligado · ' + successor.binding.pane + ' · '
                           + successor.binding.session[:8])
        elif attempt['state'] in ('failed', 'cancelled'):
            self.mode, self.pending = 'tasks', None
            self.notice = attempt.get('notice', attempt['state'])
        elif delivery['state'] == 'failed':
            relink.cancel(self.relink_ref)
            step(self.relink_ref, relink.read(self.relink_ref))
            self.mode, self.pending = 'tasks', None
        elif delivery['state'] == 'sent':
            self.notice = attempt.get('notice') or delivery['notice']

    def refresh_deliveries(self, force=False):
        """Deliveries waiting or held for two minutes (spec #66); the line leaves when the record closes."""
        if not force and time.monotonic() < self.next_deliveries:
            return
        self.next_deliveries = time.monotonic() + 1
        from .project_deliveries import held_deliveries
        try:
            self.deliveries = held_deliveries(self.repo, self.binding_file)
        except (OSError, ValueError, KeyError, TypeError):
            self.deliveries = []

    def delivery_rows(self):
        from .pane_delivery import panel_lines
        lines = panel_lines(self.deliveries)
        if not lines:
            return []
        rows = [(line, 'Blocked', None) for line in lines]
        return rows + [('  x descarta a entrega mais antiga · não toca no pane', None, None), ('', None, None)]

    def refresh(self):
        self.revision_status = self.loaded_revision.status() if self.loaded_revision else None
        self.progress_hint = self.presence.read(self.repo, self.binding_file, self.loaded_revision)
        self.refresh_deliveries()
        if self.mode == 'relink_wait':
            try:
                self.poll_relink()
            except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
                self.notice = 'Religar: ' + str(error)
        if self.mode == 'audit' and time.monotonic() >= getattr(self, 'audit_refresh', 0):
            self.audit_refresh = time.monotonic() + 2
            try:
                self.audit.refresh(self.session)
            except (OSError, RuntimeError, ValueError, KeyError) as error:
                self.notice = str(error)
        if self.mode != 'relink_wait':
            try:
                if self.binding_file and not self.session.binding and time.monotonic()>=self.next_reconnect:
                    self.next_reconnect=time.monotonic()+2
                    self.clean.poll_file(self.binding_file)
                    self.session=Session.for_panel(self.binding_file,self.repo,link=True)
                target = self.session.successor_file()
                if target:
                    self.job.close()
                    before = self.session.binding
                    self.session = Session(target, self.repo)
                    self.last_auto_key, self.result = None, None
                    self.mode, self.pending = 'tasks', None
                    after = self.session.binding
                    if (before.pane, before.terminal) == (after.pane, after.terminal):
                        self.notice = ('Harness alterado: ' + before.kind + ' → ' + after.kind
                                       if before.kind != after.kind else '')
                    else:
                        self.notice = 'Panel ownership transferred · Tasks and Orchestrate now target ' + after.session
                if self.session.binding:
                    self.clean.poll(self.session.binding)
                    if time.monotonic() >= self.next_leader_check:
                        self.next_leader_check = time.monotonic() + 2
                        before = self.session.binding
                        try:
                            if getattr(self.session, 'link', False):
                                self.watch_leader(before)
                            else:
                                self.session.verify()
                        except RuntimeError:
                            from .leader_link import follow
                            successor = follow(self.session)
                            self.job.close()
                            self.session = successor
                            self.last_auto_key, self.result = None, None
                            self.mode, self.pending = 'tasks', None
                            self.notice = ('Harness alterado: ' + before.kind + ' → ' + successor.binding.kind
                                           if before.kind != successor.binding.kind else '')
            except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
                if self.mode == 'tasks':
                    self.notice = str(error)
        try:
            snapshot = self.todo_reader.read(self.repo)
            if self.snapshot and snapshot.digest != self.snapshot.digest:
                if self.snapshot.format_version == snapshot.format_version == 1:
                    self.expanded.intersection_update(t.id for t in (*snapshot.tasks, *snapshot.triage))
                else:
                    self.expanded = remap(self.snapshot, snapshot, self.expanded) or set()
                # Keep the selection when only other tasks changed (ideas added, rows moved).
                kept = remap(self.snapshot, snapshot, self.selected)
                changed = kept is None
                self.selected = kept or set()
                self.result = None;self.proposal_selected.clear()
                retry = self.job.running  # a review was in flight: it starts again on the new list (bug #33)
                self.job.close()
                if retry:
                    self.last_auto_key, self.next_check = None, 0
                if self.session.binding:
                    self.review_status = 'Codex: tasks changed · press r to review'
                if self.mode == 'confirm' and self.pending and self.pending.get('ids') is not None and not changed:
                    self.pending.update(snapshot=snapshot, ids=set(self.selected))
                    if self.pending['kind'] in ('orchestrate', 'fresh'):
                        self.pending['changes'] = pending(self.repo)
                    self.notice = 'TODO changed elsewhere; selected tasks unchanged, confirmation updated'
                elif self.resume_mode() not in ('tasks', 'clean_setup', 'audit', 'skill_preview', 'relink_wait'):
                    self.notice = 'A selected task changed; confirmation cancelled. Select again.'
                    self.drop_to_tasks()
            self.snapshot = snapshot
        except (OSError, RuntimeError, UnicodeError) as error:
            self.snapshot = None
            self.notice = 'Cannot read TODO.md: ' + str(error)
        received = self.job.poll()
        if received:
            kind, result = received
            if kind == 'error':
                self.review_status = 'Codex review failed: ' + result
            elif kind == 'awaiting':
                self.review_status = result
            elif kind == 'stale':
                self.last_auto_key, self.next_check = None, 0  # the TODO or the evidence moved: try again
                self.review_status = 'Codex: o TODO mudou durante a revisão · tentando de novo'
            elif self.snapshot and result['digest'] == self.snapshot.digest:
                self.result = result
                self.proposal_selected = set(range(len(result['actions'])))
                self.review_status = (f"Codex: {len(result['actions'])} suggestions · "
                                      f"{len(result['rejected'])} rejected · press r")
                if self.open_when_ready and self.mode == 'tasks':
                    self.mode, self.cursor, self.scroll = 'proposals', 0, 0
                self.open_when_ready = False
            else:
                self.review_status = 'Codex result is stale; press r to review again'
        if self.job.running:
            self.review_status = 'Codex: reviewing the last completed reply…'
        if (self.mode != 'relink_wait' and self.session.binding and self.snapshot and not self.leader_problem
                and time.monotonic() >= self.next_check and
                not (self.clean.operation and self.clean.operation['state'] not in SETTLED)):
            self.next_check = time.monotonic() + 5
            try:
                source = self.reply_reader.read(self.session.binding)
                if source and source['key'] != self.last_auto_key and not self.job.running:
                    self.last_auto_key = source['key']
                    self.job.start(self.session, self.snapshot)
            except Awaiting as error:
                self.review_status = str(error)
            except (OSError, RuntimeError, ValueError) as error:
                self.review_status = 'Codex review unavailable: ' + str(error)

    def body(self):
        rows = []
        if self.mode == 'skill_preview':
            offer = self.pending
            return [('Editar comando · Enter envia · Esc cancela', 'In progress', None),
                    ('Líder: ' + offer['pane'] + ' · ' + self.session.label, None, None),
                    (offer['warning'], 'Blocked', None),
                    (offer['prompt'][:self.skill_cursor] + '▏' + offer['prompt'][self.skill_cursor:], None, None)]
        if self.mode == 'relink_wait':
            return [('Religar · aguardando confirmação', 'In progress', None),
                    (self.notice, None, None), ('Esc cancela a tentativa', None, None)]
        if self.mode == 'swap_leader':
            return [('Trocar líder · escolher o pane', 'In progress', None)] + [
                (a['pane_id'] + ' · ' + a['agent'] + (' · líder atual' if a['pane_id'] == self.session.binding.pane else ''), None, i)
                for i, a in enumerate(self.leader_choices)] + (
                [] if self.leader_choices else [('Nenhum pane com Claude ou Codex neste workspace.', 'Blocked', None)])
        if self.mode == 'relink':
            return [('Religar · escolher líder', 'In progress', None)] + [
                (b.pane + ' · ' + b.kind + ' · ' + b.session, None, i)
                for i, b in enumerate(self.leader_choices)] + (
                [] if self.leader_choices else [('Nenhum agente verificado neste workspace e projeto.', 'Blocked', None)])
        if self.mode == 'confirm' and self.pending['kind'] == 'resend_goal':
            return [('Reenviar meta do grupo', 'In progress', None),
                    (self.session.label, None, None), (self.pending['prompt'], None, None),
                    ('y envia · Esc cancela', None, None)]
        if self.mode == 'audit':
            return self.audit.rows()
        if self.mode == 'dispatch':
            return [('Despachar', 'In progress', None),
                    ('Para um agente · revisão pelo líder', None, 'single'),
                    ('Orquestrar equipe · executor + QA', None, 'team'),
                    ('Novo agente · abrir executor e revisar pelo líder', None, 'fresh'),
                    ('Planejar · proposta antes de implementar', None, 'plan')]
        if self.mode == 'grouping':
            return [('Organizar as tarefas selecionadas', 'In progress', None),
                    ('Juntas · um agente para o conjunto', None, 'together'),
                    ('Separadas · um novo agente por tarefa', None, 'separate')]
        if self.mode == 'executors':
            rows = [('Escolher executor · uma tarefa por execução', 'In progress', None),
                    ('Somente sessões Codex ociosas em worktree limpa deste repositório.', None, None)]
            if not self.executor_choices:
                rows.append(('Nenhum executor elegível. Abra uma sessão dedicada em uma worktree limpa e isolada do projeto.', 'Blocked', None))
            for index, executor in enumerate(self.executor_choices):
                actor = executor['binding']
                rows.extend([(actor['pane'] + ' · ' + actor['session'], None, index),
                    ('Conta: ' + actor['account'], None, index),
                    ('Worktree: ' + executor['worktree'], None, index)])
            return rows
        if self.mode == 'clean_setup':
            return self.clean_setup.rows(self.session)
        if self.mode == 'confirm':
            offer = self.pending
            if offer['kind'] == 'clean':
                return confirmation_rows(self.session, offer['policy'])
            if offer['kind'] == 'clean_stuck':
                return self.clean.stuck_rows() if self.clean.stuck else [('Clean sessions is no longer stopped.', 'Done', None)]
            if offer['kind'] == 'discard_delivery':
                from .pane_delivery import panel_lines
                return [('Descartar entrega', 'In progress', None)] + [
                    (line, None, None) for line in panel_lines([offer['delivery']])[1:]] + [
                    ('Remove o registro da entrega; não toca no pane e a próxima entrega segue.', None, None),
                    ('y confirma · Esc cancela', 'In progress', None)]
            title = {'group_dispatch': 'Confirmar despacho', 'done': 'Confirm completion', 'send': 'Confirm send',
                     'queue': 'Conversation is working — confirm queue',
                     'fresh': 'Novo executor · confirmar',
                     'orchestrate': 'Confirm orchestration', 'single': 'Confirmar envio para um agente',
                     'apply': 'Review Curator · confirmar alterações',
                     'verify': 'Verify Leader · pedir verificação ao líder'}[offer['kind']]
            rows.append((title, 'In progress', None))
            if offer['kind'] == 'group_dispatch':
                rows.append(('Modo: ' + ('Implementar aqui' if offer.get('mode') == 'here' else 'Despachar'), None, None))
            rows.append((self.session.label, None, None))
            if offer['kind'] == 'group_dispatch' and getattr(self.session, 'link', False):
                rows.extend(leader_rows(offer))
            if offer['kind'] in ('send', 'queue', 'orchestrate') and self.session.binding:
                rows.append(('Account: ' + self.session.binding.account, None, None))
            if offer['kind'] == 'group_dispatch':
                from .dispatch_preview import rows as classification_rows
                rows.extend(classification_rows(offer))
            if offer['kind'] in ('verify', 'group_dispatch'):
                if not getattr(self.session, 'link', False):
                    rows.append(('Enviar para o painel ' + offer.get('pane', self.session.binding.pane) + ' · sessão ' + self.session.binding.session, None, None))
                rows.append(('', None, None))
                rows.extend((line, None, None) for line in textwrap.wrap(offer['prompt'], 70))
                rows.append(('', None, None))
                if offer['kind'] == 'group_dispatch':
                    from .dispatch_preview import blocked
                    instruction = ('i inclui a dependência e volta à prévia; ! manda assim mesmo.' if blocked(offer)
                                   else 'y digita o texto acima no pane do líder e aperta Enter.')
                else:
                    instruction = 'y digita o pedido no prompt da sessão principal e aperta Enter.'
                rows.append((instruction, 'In progress', None))
            if offer['kind'] == 'single':
                actor = offer['executor']['binding']
                rows.extend([('Executor: ' + actor['pane'] + ' · ' + actor['session'], None, None),
                    ('Conta do executor: ' + actor['account'], None, None),
                    ('Worktree: ' + offer['executor']['worktree'], None, None),
                    ('Revisão pelo líder · evidências e commit exato antes de aprovar.', None, None),
                    ('A sessão escolhida será usada sem abrir outro agente. TODO continua aberto.', None, None),
                    ('', None, None)])
            if offer['kind'] in ('orchestrate', 'fresh'):
                rows.extend([(str(self.repo), None, None),
                    ('Main conversation: ' + self.session.binding.session, None, None),
                    ((('Novo executor · somente planejamento, sem implementação' if offer.get('purpose') == 'plan' else
                       'Novo executor · revisão pelo líder, sem QA') if offer['kind'] == 'fresh' else
                      'Team: one Codex worker + one Codex QA'), None, None),
                    ('One new execution tab; each agent gets an isolated worktree.', None, None),
                    ('Main prepares the brief and coordinates. TODO stays open.', None, None),
                    ('', None, None)])
                if offer['kind'] == 'fresh':
                    rows.append(('Tarefas: ' + ('separadas, um agente por tarefa' if offer.get('grouping') == 'separate' else 'juntas em um contrato'), None, None))
                elif len(offer['ids']) > 1:
                    rows.append((f"Uma entrega conjunta · {len(offer['ids'])} tarefas · um executor e um QA", None, None))
                changes = offer.get('changes')
                if changes is None:
                    rows.append(('Checkpoint: not a Git repository; nothing will be committed.', None, None))
                elif not changes:
                    rows.append(('Checkpoint: project is clean; the run starts from HEAD.', 'Done', None))
                else:
                    rows.append((f'Checkpoint: y saves these {len(changes)} change(s) in one local commit '
                                 '(no push), then starts the run:', 'In progress', None))
                    rows.extend(('  ' + line, None, None) for line in describe(changes))
                for previous, reason in offer.get('settle', []):
                    rows.append(('Closes earlier run ' + previous['id'][:8] + ': ' + reason, 'Blocked', None))
                rows.append(('', None, None))
            if offer['kind'] == 'apply':
                for index in sorted(offer['indices']):
                    action = offer['result']['actions'][index]
                    rows.append((action['kind'].upper() + ': ' + action['text'],
                                 'Blocked' if action['kind'] == 'blocked' else 'Done', None))
            else:
                rows.append((f"{len(offer['ids'])} selected task(s)", None, None))
                for task in offer['snapshot'].selected(offer['ids']):
                    rows.append(('- ' + task.text, None, None))
            rows.append(('', None, None))
            rows.append(('Sending keeps the task open.' if offer['kind'] in ('send', 'queue')
                         else 'Only confirm after checking the selected changes.', None, None))
            return rows
        if self.mode == 'proposals':
            rows.append(('Review Curator · propostas', 'In progress', None))
            if not self.result:
                return [('No review is available yet.', None, None)]
            source = self.result['source']
            rows.append(('Last completed reply: ' + source['timestamp'], None, None))
            rows.append(('Proposals only — TODO.md has not changed.', None, None))
            rows.append(('', None, None))
            for index, action in enumerate(self.result['actions']):
                section = {'done': 'Done', 'blocked': 'Blocked', 'add': 'Next'}[action['kind']]
                marker = '[+]' if index in self.proposal_selected else '[ ]'
                rows.append((marker + ' ' + action['kind'].upper() + ': ' + action['text'], section, index))
                if action['kind'] == 'blocked':
                    rows.append(('Reason: ' + action['reason'], section, index))
                rows.append(('Quote: ' + action['evidence'], None, index))
                rows.append(('', None, None))
            if not self.result['actions']:
                rows.append(('No task changes are supported by this reply.', None, None))
            for error in self.result['rejected']:
                rows.append(('Withheld: ' + error, 'Blocked', None))
            return rows
        rows.extend(self.clean.rows())
        rows.extend(self.delivery_rows())
        rows.extend(self.run_rows())
        if not self.snapshot:
            return rows + [('TODO.md is unavailable. Create or fix it in the project folder.', None, None)]
        if self.snapshot.triage:
            opened = getattr(self, 'triage_open', False)
            rows.append((('▼' if opened else '▶') + f' TRIAGEM ({len(self.snapshot.triage)})', None, 'triage-header'))
            if opened:
                for task in self.snapshot.triage:
                    origin = ('issue' if task.title.startswith('[Bug #') else
                              {'pedido-humano': 'Vini', 'sugestao-agente': 'agente',
                               'legado-nao-confirmado': 'legado'}.get(task.origin, 'legado'))
                    arrow = '▾' if task.id in self.expanded else '▸'
                    rows.append(('  ' + arrow + ' ' + task.title + ' (' + origin + ')', None, task.id))
                    if task.id in self.expanded:
                        rows.append(('    Resumo:', None, None))
                        rows.extend(('      ' + line, None, None)
                                    for line in task_summary(self.snapshot, task).splitlines())
        suggestions = {a['id']: a for a in (self.result or {}).get('actions', []) if 'id' in a}
        for section in SECTIONS:
            tasks = [t for t in self.snapshot.tasks if t.section == section]
            rows.append((section.upper() + f' ({len(tasks)})', section, None))
            for task in tasks:
                marker = '[x]' if task.done else '[+]' if task.id in self.selected else '[ ]'
                opened = task.id in self.expanded
                arrow = '▾' if opened else '▸'
                title = task.title.split(' — Blocked: ', 1)[0]
                rows.append((marker + ' ' + arrow + ' ' + title, 'Done' if task.done else section, task.id))
                if opened:
                    rows.append(('', None, None))
                    rows.append(('    Resumo:', None, None))
                    for line in task_summary(self.snapshot, task).splitlines():
                        rows.append(('      ' + line if line else '', None, None))
                    rows.append(('', None, None))
                    status = {'Next': 'Pendente', 'In progress': 'Em andamento',
                              'Blocked': 'Bloqueada', 'Done': 'Concluída'}[section]
                    rows.append(('    Situação: ' + status, section, None))
                    reason = task.reason or (task.title.split(' — Blocked: ', 1)[1]
                                            if ' — Blocked: ' in task.title else '')
                    if reason:
                        rows.append(('      Motivo: ' + reason, section, None))
                    rows.append(('', None, None))
                suggestion = suggestions.get(task.id)
                if suggestion and opened:
                    status = 'Done' if suggestion['kind'] == 'done' else 'Blocked'
                    detail = ': ' + suggestion['reason'] if status == 'Blocked' else ''
                    rows.append(('  ? Suggested ' + status + detail, status, task.id))
            if not tasks:
                rows.append(('  None', None, None))
            rows.append(('', None, None))
        return rows

    def resume_mode(self):
        """Modo a que a tela volta: o da pergunta de saída, quando ela está aberta."""
        return self.quit_return[0] if self.mode == 'quit_confirm' else self.mode

    def drop_to_tasks(self):
        """Spec #45 L48: a pergunta de saída continua aberta; só o modo guardado volta para tasks."""
        if self.mode == 'quit_confirm':
            self.quit_return = ('tasks', None)
        else:
            self.mode, self.pending = 'tasks', None

    def draw(self):
        screen = self.screen
        screen.erase()
        h, w = screen.getmaxyx()
        self.targets, self.can_confirm = [], False
        put(screen, 0, 'WATCHDOG / TASKS', curses.A_BOLD)
        if self.revision_status:
            channel, behind = self.revision_status
            badge = channel + (' ✓' if behind == 0 else ' ↓' + str(behind))
            x = w - 1 - len(badge)
            if x > len('WATCHDOG / TASKS'):
                put(screen, 0, badge, self.palette.get('Done' if behind == 0 else 'In progress', 0), x=x)
        put(screen, 1, self.repo.name + ' · ' + self.session.label)
        if h < 10 or w < 24:
            if self.mode == 'quit_confirm':
                put(screen, h - 2, 'Sair do Tasks? y sim · n não', curses.A_BOLD)
            else:
                put(screen, h - 2, 'Enlarge this pane · Ctrl-Q sai')
            screen.refresh()
            return
        put(screen, 2, ' · '.join(filter(None, (self.progress_hint, self.review_status))))
        put(screen, 3, 'Sair do Tasks?' if self.mode == 'quit_confirm' else self.notice, curses.A_BOLD)
        if self.mode == 'quit_confirm':
            buttons = [('Sim y', 'y'), ('Não n', 'n')]
            hint = 'y: sair do Tasks · n/Esc: continuar no painel'
        elif self.mode == 'relink_wait':
            buttons = [('Cancelar Esc', 'escape')]
            hint = 'Aguardando a skill no destino escolhido · Esc invalida a tentativa'
        elif self.mode == 'skill_preview':
            buttons = [('Enviar Enter', 'enter'), ('Cancelar Esc', 'escape')]
            hint = 'Digite para editar · ←/→: cursor · Ctrl+U: limpar'
        elif self.mode == 'audit':
            buttons = [('Confirmar y', 'y'), ('Escolher Enter', 'enter'), ('Cancelar Esc', 'escape')]
            hint = 'Setas/j/k: escolher · Enter/clique: continuar · y: confirmar · Esc: cancelar'
        elif self.mode == 'confirm' and self.pending['kind'] == 'group_dispatch':
            from .dispatch_preview import blocked
            buttons = [('Incluir dependência i', 'i'), ('Cancelar Esc', 'escape')]
            buttons.insert(0, ('Mandar assim mesmo !', '!') if blocked(self.pending) else ('Confirmar y', 'y'))
            hint = 'i: incluir e revisar prévia · !: mandar assim mesmo · Esc: cancelar'
        elif self.mode == 'confirm':
            buttons = [('Confirm y', 'y'), ('Cancel Esc', 'escape')]
            hint = 'y: confirm · Esc: cancel · j/k: scroll'
        elif self.mode in ('dispatch', 'executors', 'grouping', 'relink', 'swap_leader'):
            buttons = [('Escolher Enter', 'enter'), ('Cancelar Esc', 'escape')]
            hint = 'Setas/j/k: escolher · Enter/clique: continuar · Esc: cancelar'
        elif self.mode == 'clean_setup':
            buttons = [('Review Enter', 'enter'), ('Cancel Esc', 'escape')]
            hint = 'Tab/Up/Down: field · type to edit · Ctrl+U: clear · Enter: review'
        elif self.mode == 'proposals':
            buttons = [('Apply a', 'a'), ('Recheck R', 'R'), ('Back Esc', 'escape')]
            hint = 'Space: select · j/k: move · a: apply selected'
        elif not full_controls():
            buttons = [('Review Curator r', 'r'), ('Verify Leader v', 'v'), ('Despachar p', 'p'), ('Implementar aqui h', 'h'), ('Quit Ctrl-Q', '\x11')]
            hint = 'Space: selecionar · Enter/▸: resumo · r: Review Curator · v: Verify Leader'
        else:
            buttons = [('Auditoria A', 'A'), ('Agents m', 'm'), ('Clean sessions c', 'c'), ('Despachar p', 'p'), ('Implementar aqui h', 'h'), ('Orchestrate o', 'o'), ('Send s', 's'), ('Done d', 'd'), ('Review Curator r', 'r'), ('Verify Leader v', 'v'),
                       ('Start i', 'i'), ('Next n', 'n'), ('Envio avançado D', 'D'), ('Quit Ctrl-Q', '\x11')]
            hint = 'Space: select · Enter/▸: resumo · r: Review Curator · v: Verify Leader · 0: novo agente · P: planejar · C: opções'
        if self.mode == 'tasks' and not self.actions_visible:
            buttons = []
        elif self.mode == 'tasks':
            buttons += [('Versões V', 'V'), ('Session Notes N', 'N'), ('Trocar líder L', 'L'), ('Reenviar meta G', 'G')]
            from .matt_skills import installed
            buttons += [(command + ' ' + key, key) for key, command in installed(self.repo, self.session.binding)]
        packed, x, line = [], 0, 0
        for label, action in buttons:
            label = '[' + label + ']'
            if x and x + len(label) >= w:
                line += 1;x = 0
            packed.append((line, x, label, action));x += len(label) + 1
        if self.mode == 'tasks':
            label = '[Ocultar ações]' if self.actions_visible else '[Mostrar ações]'
            if packed:
                line += 1
            packed.append((line, 0, label, '?'))
            hint += ' · ?: ações'
        footer = h - line - 2
        room = max(1, footer - 4)
        rows = []
        for text, section, identity in self.body():
            indent = max(2, len(text) - len(text.lstrip()))
            if self.mode == 'tasks' and identity is not None:
                indent = 6
            for part in wrapped(text, max(4, w - 2), indent):
                rows.append((part, section, identity))
        identifiers = list(dict.fromkeys(identity for _, _, identity in rows if identity is not None))
        self.cursor = min(self.cursor, max(0, len(identifiers) - 1))
        focus = identifiers[self.cursor] if identifiers else None
        if getattr(self, 'follow_cursor', True) and focus is not None:
            position = next(i for i, row in enumerate(rows) if row[2] == focus)
            if position < self.scroll:
                self.scroll = position
            elif position >= self.scroll + room:
                self.scroll = position - room + 1
        self.follow_cursor = False
        self.scroll = max(0, min(self.scroll, max(0, len(rows) - room)))
        for index, (text, section, identity) in enumerate(rows[self.scroll:self.scroll + room]):
            attr = self.palette.get(section, 0)
            if identity is not None and identity == focus:
                attr |= curses.A_REVERSE
            if text.strip() == 'Resumo:' or text.strip().startswith('Situação:'):
                attr |= curses.A_BOLD
            y = index + 4
            put(screen, y, text, attr)
            if identity is not None:
                if self.mode == 'tasks':
                    if identity == 'triage-header':
                        self.targets.append((0, y, w - 1, ('toggle', identity)))
                    else:
                        self.targets.append((4, y, w - 5, ('toggle', identity)))
                        self.targets.append((0, y, 4, ('item', identity)))
                else:
                    self.targets.append((0, y, w - 1, ('item', identity)))
        for offset, x, label, action in packed:
            y = footer + offset
            put(screen, y, label, curses.A_REVERSE, x)
            self.targets.append((x, y, len(label), ('key', action)))
        self.can_confirm = self.mode == 'confirm'
        put(screen, h - 1, hint, curses.A_DIM)
        screen.refresh()
        self.visible_identifiers = identifiers

    def require_selection(self):
        if not self.snapshot:
            raise RuntimeError('TODO.md is unavailable')
        self.snapshot.selected(self.selected)

    def fresh_dispatch(self, purpose='implementation'):
        self.require_selection(); self.session.verify()
        self.dispatch_purpose = purpose
        self.dispatch_grouping = 'together'
        if len(self.selected) > 1:
            self.mode, self.cursor, self.scroll = 'grouping', 0, 0
        else:
            self.confirm('fresh')

    def confirm(self, kind, executor=None):
        self.require_selection()
        if kind in ('send', 'orchestrate', 'single', 'fresh'):
            self.session.verify()
        self.pending = {'kind': kind, 'snapshot': self.snapshot, 'ids': set(self.selected)}
        if kind == 'fresh':
            self.pending.update(purpose=getattr(self, 'dispatch_purpose', 'implementation'),
                                grouping=getattr(self, 'dispatch_grouping', 'together'))
        if kind == 'single':
            from .mission_single import validate_executor, available
            from .mission_launch import git
            from .mission import RunStore
            if len(self.selected) != 1:
                raise RuntimeError('Para um agente: selecione uma tarefa por execução')
            validate_executor(self.repo, asdict(self.session.binding), executor, base=git(self.repo, 'rev-parse', 'HEAD'))
            available(RunStore(), self.repo, executor)
            changes = pending(self.repo) or []
            if any(path != 'TODO.md' for _, path in changes):
                raise RuntimeError('Salve as alterações do projeto antes de despachar para a worktree existente')
            self.pending['executor'] = executor
        if kind in ('orchestrate', 'fresh'):
            from .mission import RunStore, blocking
            from .mission_scope import capture
            tasks = self.snapshot.selected(self.selected)
            settle, live = blocking(RunStore(), self.repo, capture(self.snapshot, tasks), tasks, self.snapshot)
            if live:
                raise RuntimeError('These tasks already have a running team ' + live[0]['id'][:8] +
                                   '. Follow it in Progress, or close it there with x to start over.')
            changes = pending(self.repo)
            if changes and conflicted(changes):
                raise RuntimeError('Resolve merge conflicts before Orchestrate: ' + ', '.join(conflicted(changes)))
            self.pending.update(changes=changes, settle=settle)
        self.mode, self.scroll = 'confirm', 0

    def busy(self, text):
        """Immediate visible feedback before a slow confirmed action."""
        self.notice = text
        try:
            self.draw()
        except Exception:
            pass  # Feedback is best effort; the action itself still runs.

    def run_rows(self):
        """Live state of this project's unfinished runs, so every click has visible effect."""
        from .mission import RunStore, run_status
        rows = []
        try:
            for run in self.run_store.list(self.repo):
                status = run_status(run)
                if status['finished']:
                    continue
                rows.append(('RUN ' + run['id'][:8] + ' · ' + status['label'] + ' · ' + status['detail'],
                             status['section'], None))
        except (OSError, ValueError, KeyError, RuntimeError) as error:
            rows.append(('Runs unavailable: ' + str(error), 'Blocked', None))
        return rows + ([('', None, None)] if rows else [])

    def in_live_run(self, ids):
        from .mission import RunStore, FINISHED
        texts = {t.text for t in self.snapshot.selected(ids)}
        for run in RunStore().list(self.repo):
            stable_overlap = (self.snapshot.format_version == 1 and run.get('scope', {}).get('version') == 2
                              and set(ids) & set(run['tasks']))
            if run['phase'] not in FINISHED and (stable_overlap or texts & {t['title'] for t in run['tasks'].values()}):
                return run
        return None

    def execute(self):
        offer = self.pending
        self.busy('Working…')
        if offer['kind'] == 'clean_stuck':
            operation = self.clean.retry()
            self.notice = 'Clean sessions retrying · ' + operation['operation_id'][:8] + ' · see the status above'
        elif (offer['kind'] != 'clean' and self.clean.operation and
                self.clean.operation['state'] not in SETTLED):
            raise RuntimeError('Clean sessions '+self.clean.operation['state']+'; press c to retry or close it')
        elif offer['kind'] == 'clean':
            self.job.close()
            operation = self.clean.start(self.session, offer['policy'])
            self.notice = 'Clean sessions ' + operation['state'] + ' · ' + operation['operation_id']
        elif offer['kind'] == 'resend_goal':
            from .dispatch import resend
            resend(self.session, offer)
            self.notice = 'Meta reenviada ao líder'
        elif offer['kind'] == 'discard_delivery':
            from .pane_delivery import discard
            item = offer['delivery']
            discard(item['pane'], item['id'], item['session'])
            self.notice = 'Entrega descartada · ' + item['pane']
            self.mode, self.pending = 'tasks', None
            self.refresh_deliveries(force=True)
            return
        elif offer['kind'] == 'group_dispatch':
            from .dispatch import deliver
            deliver(self.session, offer)
            self.notice = 'Despacho enviado · grupo com ' + str(len(offer['group']['members'])) + ' tarefa(s)'
        elif offer['kind'] == 'verify':
            self.session.verify()
            pane = self.session.binding.pane
            from .pane_delivery import send
            send(pane, offer['prompt'])
            self.notice = f"Pedido de verificação enviado à sessão principal ({len(offer['ids'])} tarefa(s))"
        elif offer['kind'] in ('send', 'queue'):
            try:
                self.session.dispatch(offer['snapshot'], offer['ids'], offer['kind'] == 'queue')
            except Busy as error:
                if error.can_queue:
                    offer['kind'] = 'queue'
                    self.notice = 'Nothing sent yet. Confirm queue or cancel.'
                    return
                raise RuntimeError('The conversation is working; wait until idle. Selection kept.') from error
            self.notice = 'Sent selected tasks to the leader pane; they remain open.'
        elif offer['kind'] == 'single':
            from .mission import request
            run = request(self.session, offer['snapshot'], offer['ids'], confirmed=True,
                          mode='single', executor=offer['executor'])
            self.notice = 'Execução ' + run['id'][:8] + ' · preparando contrato · acompanhe em Progresso'
        elif offer['kind'] in ('orchestrate', 'fresh'):
            from .mission import request
            self.busy('Saving checkpoint and starting the run…')
            saved = None
            if offer.get('changes') is not None:
                saved = commit(self.repo, offer['changes'], 'chore: Watchdog checkpoint before Orchestrate\n\n' +
                               '\n'.join('- ' + t.text for t in offer['snapshot'].selected(offer['ids'])))
            if offer['kind'] == 'fresh':
                from .mission import request_batch
                runs = request_batch(self.session, offer['snapshot'], offer['ids'], confirmed=True, checkpoint=saved,
                                     grouping=offer['grouping'], purpose=offer['purpose'])
                run = runs[0]
            else:
                run = request(self.session, offer['snapshot'], offer['ids'], confirmed=True, checkpoint=saved,
                              grouping='together' if len(offer['ids']) > 1 else 'single')
            self.notice = ('Checkpoint ' + saved['sha'][:8] + ' saved · ' if saved and saved['created'] else '') + \
                'Run ' + run['id'][:8] + ' · preparing the brief · see Progress'
        elif offer['kind'] == 'done':
            change(offer['snapshot'], [{'kind': 'done', 'id': key} for key in sorted(offer['ids'])])
            self.notice = f"Marked {len(offer['ids'])} task done" if len(offer['ids']) == 1 else f"Marked {len(offer['ids'])} tasks done"
        else:
            apply_review(self.session, offer['snapshot'], offer['result'], offer['indices'])
            self.notice = f"Applied {len(offer['indices'])} reviewed changes"
            self.result = None
        self.mode, self.pending = 'tasks', None
        self.selected.clear();self.scroll = 0;self.cursor = 0;self.follow_cursor = True

    def handle_quit(self, key):
        """Spec #45 L48: y sai; n e Esc voltam ao estado guardado; outras teclas são ignoradas."""
        if key == 'y':
            return False
        if key in ('n', 'escape'):
            self.mode, self.pending = self.quit_return
        return True

    def handle(self, key):
        self.invalidate_readers()
        if self.session.binding and getattr(self.session, 'link', False):
            self.session.refresh_leader(force=True)
        if self.mode == 'quit_confirm':
            return self.handle_quit(key)
        if key == '\x11':
            # Spec #45 L47: Ctrl-Q abre a confirmação em qualquer modo, guardando onde estava.
            self.quit_return = (self.mode, self.pending)
            self.mode = 'quit_confirm'
            return True
        if key == 'escape':
            if self.mode == 'tasks':
                return True  # Spec #45 L45: Esc na lista principal não fecha o painel.
            if self.mode == 'relink_wait':
                from . import relink
                from .relink_delivery import step
                relink.cancel(self.relink_ref)
                step(self.relink_ref, relink.read(self.relink_ref))
            self.mode, self.pending = 'tasks', None
            self.notice = 'Cancelled';self.scroll = 0;self.cursor = 0;self.follow_cursor = True
            return True
        if self.mode == 'relink_wait':
            return True
        h, w = self.screen.getmaxyx()
        if h < 10 or w < 24:
            return True
        if self.mode == 'skill_preview':
            text = self.pending['prompt']
            position = self.skill_cursor
            if key == 'enter':
                from .matt_skills import deliver
                deliver(self.session, self.pending)
                self.mode, self.pending = 'tasks', None
                self.notice = 'Skill enviada ao líder'
            elif key == '\x15':
                self.pending['prompt'], self.skill_cursor = '', 0
            elif key in ('backspace', '\x7f', '\b'):
                if position:
                    self.pending['prompt'] = text[:position-1] + text[position:]
                    self.skill_cursor -= 1
            elif key == 'left':
                self.skill_cursor = max(0, position-1)
            elif key == 'right':
                self.skill_cursor = min(len(text), position+1)
            elif key == 'home':
                self.skill_cursor = 0
            elif key == 'end':
                self.skill_cursor = len(text)
            elif isinstance(key, str) and len(key) == 1 and key.isprintable():
                self.pending['prompt'] = text[:position] + key + text[position:]
                self.skill_cursor += 1
            return True
        if self.mode == 'tasks' and key in tuple('123456789'):
            from .matt_skills import preview
            self.pending = preview(self.session, key, self.snapshot, self.selected)
            self.skill_cursor = len(self.pending['prompt'])
            self.mode, self.scroll = 'skill_preview', 0
            return True
        if self.mode == 'audit':
            if key in ('up', 'k', 'down', 'j'):
                self.cursor = max(0, self.cursor + (1 if key in ('down', 'j') else -1))
                self.follow_cursor = True
            elif key in ('enter', ' ', 'y'):
                if self.audit.stage in ('confirm', 'deliver'):
                    self.busy('Abrindo auditoria…' if self.audit.stage == 'confirm' else 'Entregando relatório…')
                    self.notice = self.audit.confirm(self.session)
                    self.mode = 'tasks'
                elif key != 'y':
                    ids = getattr(self, 'visible_identifiers', [])
                    if ids:
                        self.cursor = self.audit.choose(ids[min(self.cursor, len(ids)-1)])
                        self.scroll = 0; self.follow_cursor = True
            elif key in ('pageup', 'pagedown'):
                self.scroll = max(0, self.scroll + (max(1, h-8) if key == 'pagedown' else -max(1, h-8)))
                self.follow_cursor = False
            return True
        if self.mode == 'clean_setup':
            if key == 'enter':
                self.session.verify()
                self.pending = {'kind': 'clean', 'policy': self.clean_setup.policy.copy()}
                self.mode, self.scroll = 'confirm', 0
            else:
                self.clean_setup.handle(key)
            return True
        if key in ('up', 'k', 'down', 'j'):
            if self.mode == 'confirm':
                self.scroll = max(0, self.scroll + (1 if key in ('down', 'j') else -1))
            else:
                self.cursor = max(0, self.cursor + (1 if key in ('down', 'j') else -1))
                self.follow_cursor = True
            return True
        if key in ('pageup', 'pagedown'):
            self.scroll = max(0, self.scroll + (max(1, h - 8) if key == 'pagedown' else -max(1, h - 8)))
            self.follow_cursor = False
            return True
        if key == 'home':
            self.cursor, self.scroll, self.follow_cursor = 0, 0, True
            return True
        if self.mode == 'confirm' and self.pending and self.pending['kind'] == 'clean_stuck':
            if key == 'x' and self.clean.stuck:
                self.busy('Closing…')
                operation = self.clean.close()
                self.notice = 'Clean sessions ' + operation['operation_id'][:8] + ' closed · press c to start again'
                self.mode, self.pending = 'tasks', None
            elif key in ('y', 'enter') and self.clean.stuck and self.clean.stuck['state'] == 'partial':
                self.execute()
            return True
        if self.mode == 'confirm' and self.pending['kind'] == 'group_dispatch':
            from .dispatch_preview import blocked
            if key == 'i':
                from .dispatch import preview
                additions = {identity for task in self.pending['classification'] for identity in task['outside']}
                selection = self.selected | additions
                offer = preview(self.session, self.pending['snapshot'], selection,
                                mode=self.pending['mode'])
                self.selected, self.pending, self.scroll = selection, offer, 0
            elif key == '!' and blocked(self.pending):
                self.pending['allow_blocked'] = True
                self.execute()
            elif key in ('y', 'enter') and self.can_confirm and not blocked(self.pending):
                self.execute()
            return True
        if self.mode == 'confirm':
            if key in ('y', 'enter') and self.can_confirm:
                self.execute()
            return True
        if self.mode == 'swap_leader':
            if key in ('enter', ' '):
                identities = getattr(self, 'visible_identifiers', [])
                if identities:
                    agent = self.leader_choices[identities[min(self.cursor, len(identities)-1)]]
                    before = self.session.binding
                    self.session.choose(agent['pane_id'])
                    self.job.close()
                    self.last_auto_key, self.result = None, None
                    self.mode, self.pending = 'tasks', None
                    self.cursor, self.scroll = 0, 0
                    self.leader_problem = ''
                    self.notice = 'Líder ligado · ' + agent['pane_id']
                    if before.kind != agent['agent']:
                        self.notice += ' · Harness alterado: ' + before.kind + ' → ' + agent['agent']
            return True
        if self.mode == 'relink':
            if key in ('enter', ' '):
                identities = getattr(self, 'visible_identifiers', [])
                if identities:
                    candidate = self.leader_choices[identities[min(self.cursor, len(identities)-1)]]
                    if candidate.kind == 'codex':
                        from . import relink
                        from .relink_delivery import start
                        try:
                            ref = start(self.session, candidate, relink.begin)
                        except (RuntimeError, OSError, ValueError, KeyError, TypeError):
                            self.restore_relink()
                            raise
                        self.relink_ref = ref
                        self.mode, self.pending = 'relink_wait', None
                        self.notice = 'Religar · ' + candidate.pane + ' · aguardando confirmação'
                        return True
                    from .leader_link import connect
                    before = self.session.binding
                    successor = connect(self.session, candidate)
                    self.job.close()
                    self.session = successor
                    self.last_auto_key, self.result = None, None
                    self.mode, self.pending = 'tasks', None
                    self.cursor, self.scroll = 0, 0
                    self.notice = 'Líder ligado · ' + candidate.pane
                    if before.kind != candidate.kind:
                        self.notice += ' · Harness alterado: ' + before.kind + ' → ' + candidate.kind
            return True
        if self.mode in ('dispatch', 'executors', 'grouping'):
            if key in ('enter', ' '):
                identities = getattr(self, 'visible_identifiers', [])
                if not identities:
                    return True
                identity = identities[min(self.cursor, len(identities) - 1)]
                if self.mode == 'grouping':
                    self.dispatch_grouping = identity
                    self.confirm('fresh')
                elif self.mode == 'dispatch':
                    if identity in ('fresh', 'plan'):
                        self.fresh_dispatch('plan' if identity == 'plan' else 'implementation')
                    elif identity == 'team':
                        self.confirm('orchestrate')
                    else:
                        self.require_selection()
                        if len(self.selected) != 1:
                            raise RuntimeError('Para um agente: selecione uma tarefa por execução')
                        from .mission_single import choices
                        self.executor_choices, _ = choices(self.repo, asdict(self.session.binding))
                        self.mode, self.cursor, self.scroll = 'executors', 0, 0
                else:
                    self.confirm('single', self.executor_choices[identity])
            return True
        if self.mode == 'tasks' and key == '?':
            self.actions_visible = not self.actions_visible
            self.follow_cursor = True
            return True
        if self.mode == 'tasks' and key in ('enter', 'toggle', 'left', 'right'):
            identities = getattr(self, 'visible_identifiers', [])
            if identities:
                identity = identities[min(self.cursor, len(identities) - 1)]
                if identity == 'triage-header':
                    self.triage_open = (key == 'right' or
                                        (key != 'left' and not getattr(self, 'triage_open', False)))
                    return True
                if key == 'right':
                    self.expanded.add(identity)
                elif key == 'left':
                    self.expanded.discard(identity)
                else:
                    self.expanded.symmetric_difference_update({identity})
            return True
        if key in (' ', 'enter'):
            identities = getattr(self, 'visible_identifiers', [])
            if not identities:
                return True
            identity = identities[min(self.cursor, len(identities) - 1)]
            if self.mode == 'tasks' and (identity == 'triage-header' or
                                         any(t.id == identity for t in self.snapshot.triage)):
                self.notice = 'Triagem: classifique o item antes de selecionar ou despachar.'
                return True
            if self.mode == 'proposals':
                selected = self.proposal_selected
            else:
                self.snapshot.selected({identity})
                selected = self.selected
            selected.symmetric_difference_update({identity})
            self.notice = (f'{len(selected)} proposal(s) selected' if self.mode == 'proposals'
                           else f'{len(selected)} task(s) selected')
        elif self.mode == 'proposals':
            if key == 'a':
                if not self.proposal_selected:
                    raise RuntimeError('Select at least one verified proposal')
                self.pending = {'kind': 'apply', 'snapshot': self.snapshot, 'result': self.result,
                                'indices': set(self.proposal_selected)}
                self.mode, self.scroll = 'confirm', 0
            elif key == 'R':
                self.job.start(self.session, self.snapshot, force=True)
                self.mode = 'tasks';self.open_when_ready = True
        elif key == 'q':
            return True  # Spec #45 L46: q não sai mais; só Ctrl-Q, com confirmação.
        elif not full_controls() and key in DISABLED_KEYS:
            return True
        elif key == 'L' and getattr(self.session, 'link', False):
            from . import pane_link
            self.leader_choices = pane_link.choices(Herdr(), self.session.binding.workspace)
            self.mode, self.cursor, self.scroll = 'swap_leader', 0, 0
        elif key == 'x':
            self.refresh_deliveries(force=True)
            if not self.deliveries:
                self.notice = 'Nenhuma entrega parada'
            else:
                self.pending = {'kind': 'discard_delivery', 'delivery': self.deliveries[0]}
                self.mode, self.scroll = 'confirm', 0
        elif key == 'L':
            from .relink_delivery import choices
            self.leader_choices = choices(self.session)
            self.mode, self.cursor, self.scroll = 'relink', 0, 0
        elif key == 'G':
            from .dispatch import resend_preview
            self.pending = resend_preview(self.session)
            self.mode, self.scroll = 'confirm', 0
        elif key in ('p', 'h'):
            self.require_selection()
            from .dispatch import preview
            self.pending = preview(self.session, self.snapshot, self.selected, mode='here' if key == 'h' else 'dispatch')
            self.mode, self.scroll = 'confirm', 0
        elif key == 'v':
            self.require_selection()
            if not self.selected:
                raise RuntimeError('Selecione as tarefas com Space antes de pedir verificação')
            self.session.verify()
            self.pending = {'kind': 'verify', 'snapshot': self.snapshot, 'ids': set(self.selected),
                            'prompt': verification_prompt(self.snapshot.selected(self.selected))}
            self.mode, self.scroll = 'confirm', 0
        elif key == 'V':
            from .panes import open_versions
            pane = open_versions(self.repo)
            self.notice = 'Versões aberto · ' + pane['pane_id']
        elif key == 'N':
            from .panes import open_notes
            pane = open_notes(self.session.file, self.repo)
            self.notice = 'Session Notes aberto · ' + pane['pane_id']
        elif key == 'A':
            from .audit_ui import AuditUI
            self.audit = AuditUI(self.session)
            self.mode, self.cursor, self.scroll = 'audit', 0, 0
            self.follow_cursor = True
        elif key in ('m', 'M'):
            self.session.verify()
            from .panes import open_pane
            pane = open_pane(self.session.file, self.repo, 'agents')
            self.notice = 'Agents aberto · ' + pane['pane_id']
        elif key == 'c' and self.clean.stuck and self.clean.stuck.get('problem') == 'Preparation base changed before Git authorization':
            self.pending = {'kind': 'clean_stuck'}
            self.execute()
        elif key == 'c' and self.clean.stuck:
            self.pending = {'kind': 'clean_stuck'}
            self.mode, self.scroll = 'confirm', 0
        elif key == 'c':
            self.session.verify()
            if self.clean.operation and self.clean.operation['state'] not in SETTLED:
                self.notice = 'Clean sessions · ' + self.clean.operation['stage']
            else:
                self.job.close()
                policy = clean_defaults(self.session)
                if not policy['remote'] or not policy['branch']:
                    self.clean_setup = Setup(self.session)
                    self.mode, self.scroll = 'clean_setup', 0
                    self.notice = 'Escolha o destino do push para esta worktree'
                    return True
                operation = self.clean.start(self.session, policy, automatic=True)
                self.notice = 'Clean sessions ' + operation['state'] + ' · ' + operation['operation_id']
        elif key == 'C':
            self.session.verify()
            self.clean_setup = Setup(self.session)
            self.mode, self.scroll = 'clean_setup', 0
        elif key == 'P':
            self.fresh_dispatch('plan')
        elif key == '0':
            self.fresh_dispatch()
        elif key == 'D':
            self.require_selection(); self.session.verify()
            self.mode, self.cursor, self.scroll = 'dispatch', 0, 0
        elif key == 'o':
            self.confirm('orchestrate')
        elif key == 's':
            self.confirm('send')
        elif key == 'd':
            self.confirm('done')
        elif key in ('i', 'n'):
            self.require_selection()
            run = self.in_live_run(self.selected)
            if run:
                raise RuntimeError('Task is part of run ' + run['id'][:8] + '; moving it would change its '
                                   'contract. Finish it, or close the run in Progress (x) and Orchestrate again.')
            change(self.snapshot, [{'kind': 'start' if key == 'i' else 'next', 'id': k} for k in self.selected])
            self.notice = 'Moved selected tasks to ' + ('In progress' if key == 'i' else 'Next')
            self.selected.clear()
        elif key in ('r', 'R'):
            self.session.verify()
            if self.result and key == 'r':
                self.mode, self.cursor, self.scroll = 'proposals', 0, 0
            elif self.snapshot:
                self.job.start(self.session, self.snapshot, force=key == 'R')
                self.open_when_ready = True
        return True

    def mouse(self):
        try:
            _, x, y, _, mask = curses.getmouse()
        except curses.error:
            return None
        if mask & curses.BUTTON4_PRESSED:
            return 'pageup'
        if mask & getattr(curses, 'BUTTON5_PRESSED', 0):
            return 'pagedown'
        target = next((action for left, row, width, action in self.targets if row == y and left <= x < left + width), None)
        if mask & curses.BUTTON1_PRESSED:
            self.mouse_armed = target
            return None
        clicked = mask & (curses.BUTTON1_CLICKED | curses.BUTTON1_DOUBLE_CLICKED)
        button_up = mask & curses.BUTTON1_RELEASED and self.mouse_armed == target
        self.mouse_armed = None
        if target and (clicked or button_up):
            kind, value = target
            if kind == 'key':
                return value
            identities = getattr(self, 'visible_identifiers', [])
            if value in identities:
                self.cursor = identities.index(value)
                return 'toggle' if kind == 'toggle' else ' '
        return None

    def loop(self):
        screen = self.screen
        try:
            curses.curs_set(0)
        except curses.error:
            pass
        restore_tty = release_flow_control(0)  # Spec #45 L50: Ctrl-Q chega ao painel (IXON desligado).
        screen.keypad(True);screen.timeout(300)
        curses.mouseinterval(150)
        curses.mousemask(curses.ALL_MOUSE_EVENTS)
        keys = {curses.KEY_UP: 'up', curses.KEY_DOWN: 'down', curses.KEY_NPAGE: 'pagedown',
                curses.KEY_LEFT: 'left', curses.KEY_RIGHT: 'right',
                curses.KEY_PPAGE: 'pageup', curses.KEY_HOME: 'home', curses.KEY_ENTER: 'enter',
                curses.KEY_BACKSPACE: 'backspace', curses.KEY_BTAB: 'backtab',
                '\n': 'enter', '\r': 'enter', '\x1b': 'escape'}
        try:
            while True:
                self.refresh();self.draw()
                try:
                    raw = screen.get_wch()
                except curses.error:
                    continue
                self.invalidate_readers()  # Includes clicks on empty space.
                key = self.mouse() if raw == curses.KEY_MOUSE else keys.get(raw, raw)
                if key is None:
                    continue
                try:
                    if not self.handle(key):
                        return
                except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
                    self.notice = str(error)
                    # A saved delivery goes on in the background: close the preview so Enter cannot save a copy (#28).
                    if self.mode in ('confirm', 'audit') or (self.mode == 'skill_preview' and isinstance(error, DeliveryPending)):
                        self.mode, self.pending = 'tasks', None
        finally:
            restore_tty()
            self.job.close()
            self.presence.close()


def run(repo, binding_file=None):
    def stop(*_):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, stop)
    if hasattr(signal, "SIGHUP"):
        signal.signal(signal.SIGHUP, stop)
    try:
        curses.wrapper(lambda screen: TasksUI(screen, repo, binding_file).loop())
    except KeyboardInterrupt:
        pass
