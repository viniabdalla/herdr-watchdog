"""Spec #1 L102-107,144,153,162: skills through an isolated real terminal."""
import fcntl
import json
import os
from pathlib import Path
import signal
import struct
import termios
import time
import unittest

import test_group_dispatch


class MattSkillsTerminalTests(test_group_dispatch.GroupDispatchTests):
    # Reuse only the fixture/transport helpers, not the dispatch scenarios.
    test_first_dispatch_preview_cancel_then_delivery_group_and_integration_base = None
    test_dispatch_adds_and_deduplicates_preserving_base = None
    test_manual_group_action_is_gone = None
    test_legacy_list_group_remains_readable_and_dispatch_preserves_its_members = None

    def setUp(self):
        super().setUp()
        self.home = self.repo / 'home'
        self.home.mkdir()
        self.account = self.home / 'account'
        value = json.loads(self.binding.read_text())
        value['binding']['account'] = str(self.account)
        self.binding.write_text(json.dumps(value))
        self.env.update(HOME=str(self.home), CODEX_HOME=str(self.home/'wrong'),
                        CLAUDE_CONFIG_DIR=str(self.home/'wrong'))
        self.env.pop('WATCHDOG_CODEX_HOME', None)

    def install(self, root, name):
        skill = root / name / 'SKILL.md'
        skill.parent.mkdir(parents=True, exist_ok=True)
        skill.write_text('---\nname: ' + name + '\n---\nFixture skill\n')

    def test_review_uses_saved_group_base_and_branch_and_allows_editing(self):
        # Spec #1 L105,108,139,153,163: never replace the group's base with HEAD.
        for kind in ('claude', 'codex'):
            with self.subTest(kind=kind):
                self.install(self.account/'skills', 'code-review')
                terminal = self.open(kind=kind)
                self.dispatch(terminal, b' ')
                self.git('update-ref', 'refs/heads/integration', self.git('rev-parse', 'HEAD'))
                prefix = '/' if kind == 'claude' else '$'
                expected = prefix + 'code-review ' + self.base + '..integration'
                before = len(self.commands())
                os.write(terminal.master, b'5')
                self.wait(terminal, 'Editar comando')
                self.wait(terminal, self.base)
                os.write(terminal.master, b'\r')
                self.wait(terminal, 'Skill enviada')
                self.assertEqual(self.commands()[before][3], expected)
                terminal.output = b''
                before = len(self.commands())
                os.write(terminal.master, b'5\x1b')
                self.wait(terminal, 'Cancelled')
                self.assertEqual(len(self.commands()), before)
                os.write(terminal.master, b'5\x15' + (prefix+'code-review outra-base..outra-branch').encode() + b'\r')
                self.wait(terminal, 'Skill enviada')
                self.assertEqual(self.commands()[before][3], prefix+'code-review outra-base..outra-branch')
                terminal.close()

    def test_review_without_group_does_not_invent_a_base(self):
        # Spec #1 L105,108,139: absent group metadata needs an explicit interval.
        self.install(self.account/'skills', 'code-review')
        terminal = self.open()
        os.write(terminal.master, b'5')
        self.wait(terminal, 'Editar comando')
        self.wait(terminal, 'Grupo sem base')
        os.write(terminal.master, b'\x1b')
        self.wait(terminal, 'Cancelled')
        self.assertEqual(self.commands(), [])

    def test_prefix_visibility_edit_cancel_and_confirm(self):
        # Spec #1 L102-105,144,162: only leader-visible skills; editable before Enter.
        for kind in ('claude', 'codex'):
            with self.subTest(kind=kind):
                root = self.repo / ('.claude' if kind == 'claude' else '.agents') / 'skills'
                self.install(root, 'to-spec')
                terminal = self.open(kind=kind, full=kind == 'codex')
                self.wait(terminal, ('/' if kind == 'claude' else '$') + 'to-spec')
                self.assertNotIn(b'to-tickets', terminal.output)
                before = self.commands()
                os.write(terminal.master, b'2')
                self.wait(terminal, 'Editar comando')
                self.assertEqual(self.commands(), before)
                os.write(terminal.master, b'\x1b')
                self.wait(terminal, 'Cancelled')
                self.assertEqual(self.commands(), before)
                os.write(terminal.master, b'2\x15comando editado\r')
                self.wait(terminal, 'Skill enviada')
                self.assertEqual(self.commands()[-2][3], 'comando editado')
                self.assertEqual(self.commands()[-1], ['pane', 'send-keys', 'project:p4', 'Enter'])
                terminal.close()

    def test_spec_prefill_warning_and_narrow_terminal(self):
        # Spec #1 L106-107,153: spec found locally, tracker warning and narrow controls.
        self.install(self.home/'.agents/skills', 'to-tickets')
        docs = self.repo/'docs/issues'
        docs.mkdir(parents=True)
        (docs/'1-spec-feature.md').write_text('---\ntitle: "Spec: feature"\n---\nBody\n')
        terminal = self.open()
        self.wait(terminal, '$to-tickets')
        fcntl.ioctl(terminal.master, termios.TIOCSWINSZ, struct.pack('HHHH', 30, 40, 0, 0))
        os.kill(terminal.process.pid, signal.SIGWINCH)
        os.write(terminal.master, b'3')
        self.wait(terminal, 'Editar comando')
        self.wait(terminal, 'local das issues')
        os.write(terminal.master, b'\r')
        self.wait(terminal, 'Skill enviada')
        self.assertEqual(self.commands()[0][3], '$to-tickets docs/issues/1-spec-feature.md')

    def test_account_skill_and_tracker_local_section(self):
        # Spec #1 L104,107,144: account root, not panel's harness environment.
        self.install(self.account/'skills', 'to-spec')
        tracker = self.repo/'docs/agents/issue-tracker.md'
        tracker.parent.mkdir(parents=True)
        tracker.write_text('## Cópia local em `docs/issues/`\nAtualize a cópia.\n')
        terminal = self.open(kind='claude')
        self.wait(terminal, '/to-spec')
        os.write(terminal.master, b'2')
        self.wait(terminal, 'Editar comando')
        self.assertNotIn('não guarda cópia local'.encode(), terminal.output)

    def test_harness_excludes_other_roots_and_uninstalled_skill(self):
        # Spec #1 L104,144,162: Codex cannot see Claude or the panel account's skills.
        self.install(self.repo/'.claude/skills', 'to-spec')
        self.install(self.home/'wrong/skills', 'to-spec')
        terminal = self.open(kind='codex')
        os.write(terminal.master, b'2')
        self.wait(terminal, 'Skill indisponível')
        self.assertNotIn(b'$to-spec', terminal.output)
        self.assertEqual(self.commands(), [])

    def test_all_buttons_account_and_ancestor_roots_keep_task_shortcuts(self):
        # Spec #1 L102-105,144,153: global, ancestor and account skills share a strip.
        self.install(self.account/'skills', 'retro')
        self.install(self.home/'.agents/skills', 'grill-with-docs')
        self.install(self.repo/'.agents/skills', 'to-spec')
        self.install(self.repo/'.agents/skills', 'to-tickets')
        terminal = self.open(kind='codex')
        for name in ('grill-with-docs', 'to-spec', 'to-tickets', 'retro'):
            self.wait(terminal, '$' + name)
        os.write(terminal.master, b'4 extra\x7f!\r')
        self.wait(terminal, 'Skill enviada')
        self.assertEqual(self.commands()[0][3], '$retro extr!')
        terminal.output = b''
        os.write(terminal.master, b' v')
        self.wait(terminal, 'Verify Leader')
        self.assertEqual(len(self.commands()), 2)

    def test_uninstalled_after_preview_refuses_delivery(self):
        # Spec #1 L104-105: preview does not authorize a skill that disappeared.
        self.install(self.account/'skills', 'retro')
        terminal = self.open(kind='codex')
        self.wait(terminal, '$retro')
        os.write(terminal.master, b'4')
        self.wait(terminal, 'Editar comando')
        (self.account/'skills/retro/SKILL.md').unlink()
        os.write(terminal.master, b'\r')
        self.wait(terminal, 'Skill indisponível')
        self.assertEqual(self.commands(), [])


class MarkedTasksInSkillsTests(MattSkillsTerminalTests):
    """Spec #24 L1-4, ticket #28: the six skill buttons carry the marked tasks."""
    # Only the new scenarios run here; the parent's scenarios already ran in their own class.
    for _name in [n for n in dir(MattSkillsTerminalTests) if n.startswith('test_')]:
        locals()[_name] = None
    del _name

    ALL = ('grill-with-docs', 'to-spec', 'to-tickets', 'retro', 'code-review', 'merge-danger')

    def prepare(self, titles=('A', 'B', 'C')):
        (self.repo/'TODO.md').write_text('## Next\n' + ''.join(f'- [ ] {x}\n' for x in titles))
        for name in self.ALL:
            self.install(self.account/'skills', name)
        self.git('add', 'TODO.md')
        self.git('commit', '-qm', 'todo')
        from watchdog_app.todo import Snapshot
        return Snapshot.read(self.repo)

    def own_arguments(self, kind, name):
        if name == 'code-review':
            self.git('update-ref', 'refs/heads/integration', self.git('rev-parse', 'HEAD'))
        return ''

    def send_skill(self, terminal, number):
        terminal.output = b''
        os.write(terminal.master, number)
        self.wait(terminal, 'Editar comando')
        before = len(self.commands())
        os.write(terminal.master, b'\r')
        # The notice text repeats between sends and curses repaints only changes: wait on the delivery itself.
        for _ in range(100):
            if len(self.commands()) >= before + 2:
                break
            time.sleep(.1)
        commands = self.commands()[before:]
        self.assertEqual(len(commands), 2)
        return commands[0][3]

    def reset_delivery(self):
        # A fresh leader pane for the next harness: no draft, queue or log from the previous one.
        import shutil
        for name in ('xdg', 'state'):
            shutil.rmtree(self.repo/name, ignore_errors=True)
        for name in ('composer.json', 'commands.jsonl'):
            (self.repo/name).unlink(missing_ok=True)

    def reference(self, snapshot, *indexes):
        return 'Tarefas marcadas em %s: %s' % (snapshot.repo/'TODO.md', '; '.join(
            '"%s" (ID %s)' % (snapshot.tasks[i].title, snapshot.tasks[i].id) for i in indexes))

    def test_nothing_marked_sends_the_usual_command_without_reference(self):
        # Ticket #28 criterion 1 (spec #24 L3): regression for every skill and both prefixes.
        self.prepare()
        for kind, prefix in (('claude', '/'), ('codex', '$')):
            self.reset_delivery()
            terminal = self.open(kind=kind)
            os.write(terminal.master, b'j')
            for number, name in enumerate(self.ALL, 1):
                sent = self.send_skill(terminal, str(number).encode())
                self.assertTrue(sent.startswith(prefix + name), sent)
                self.assertNotIn('Tarefas marcadas', sent)
            terminal.close()

    def test_one_marked_task_with_cursor_on_another_carries_only_the_marked_one(self):
        # Spec #24 L2 and "Uma marcada": A marked, cursor on B → only A, with TODO path, title and ID.
        snapshot = self.prepare()
        self.git('update-ref', 'refs/heads/integration', self.git('rev-parse', 'HEAD'))
        for kind, prefix in (('claude', '/'), ('codex', '$')):
            self.reset_delivery()
            terminal = self.open(kind=kind)
            os.write(terminal.master, b' j')
            for number, name in enumerate(self.ALL, 1):
                sent = self.send_skill(terminal, str(number).encode())
                self.assertTrue(sent.startswith(prefix + name), sent)
                self.assertTrue(sent.endswith(' ' + self.reference(snapshot, 0)), sent)
                self.assertNotIn(snapshot.tasks[1].id, sent)
                self.assertEqual(sent.count('\n'), 0)
            terminal.close()

    def test_several_marked_keep_panel_order_and_distinguish_equal_titles(self):
        # Spec #24 "Várias marcadas": same titles stay apart by ID; unmarked stay out.
        snapshot = self.prepare(('Igual', 'Igual', 'Outra'))
        terminal = self.open(kind='claude')
        os.write(terminal.master, b' j ')  # marks the first and the second; the third stays unmarked
        sent = self.send_skill(terminal, b'1')
        self.assertTrue(sent.endswith(' ' + self.reference(snapshot, 0, 1)), sent)
        self.assertNotIn(snapshot.tasks[2].id, sent)
        terminal.close()

    def test_own_arguments_come_first_and_stay_with_marked_tasks(self):
        # Spec #24 "Argumentos próprios": code-review range and to-tickets spec path survive the marks.
        snapshot = self.prepare()
        docs = self.repo/'docs/issues'
        docs.mkdir(parents=True)
        (docs/'1-spec-x.md').write_text('---\ntitle: "Spec: x"\n---\nBody\n')
        terminal = self.open(kind='claude')
        self.send_skill(terminal, b'3')  # nothing marked: just the spec path
        os.write(terminal.master, b' ')
        sent = self.send_skill(terminal, b'3')
        self.assertEqual(sent, '/to-tickets docs/issues/1-spec-x.md ' + self.reference(snapshot, 0))
        terminal.close()

    def test_code_review_keeps_the_group_range_with_marked_tasks(self):
        # Spec #24 "Argumentos próprios": the range comes first, the reference after it.
        snapshot = self.prepare()
        terminal = self.open(kind='claude')
        self.dispatch(terminal, b' ')
        self.git('update-ref', 'refs/heads/integration', self.git('rev-parse', 'HEAD'))
        os.write(terminal.master, b' ')
        sent = self.send_skill(terminal, b'5')
        self.assertEqual(sent, '/code-review %s..integration %s' % (self.base, self.reference(snapshot, 0)))
        terminal.close()

    def test_edit_cancel_and_marks_survive(self):
        # Spec #24 "Edição e cancelamento": Esc sends nothing; marks stay; Enter sends the edited text once.
        snapshot = self.prepare()
        terminal = self.open(kind='claude')
        os.write(terminal.master, b' 1')
        self.wait(terminal, 'Editar comando')
        before = len(self.commands())
        os.write(terminal.master, b'\x1b')
        self.wait(terminal, 'Cancelled')
        self.assertEqual(len(self.commands()), before)
        os.write(terminal.master, b'1!\r')
        self.wait(terminal, 'Skill enviada')
        self.assertEqual(self.commands()[before][3], '/grill-with-docs ' + self.reference(snapshot, 0) + '!')
        self.assertEqual(len(self.commands()), before + 2)
        terminal.close()

    def test_triage_item_under_cursor_adds_nothing(self):
        # Ticket #28: Triage items are never part of the reference.
        from watchdog_app.matt_skills import marked_reference
        from watchdog_app.todo import Snapshot
        (self.repo/'TODO.md').write_text('## Next\n- [ ] A\n\n## Triage\n- [ ] T\n')
        snapshot = Snapshot.read(self.repo)
        self.assertEqual(len(snapshot.triage), 1)
        self.assertEqual(marked_reference(snapshot, {snapshot.triage[0].id}), '')
        self.assertEqual(marked_reference(snapshot, set()), '')


class SkillBusyComposerTests(unittest.TestCase):
    def test_pending_delivery_closes_the_preview_and_blocks_a_second_copy(self):
        # Ticket #28 "Leader's composer busy": same as Despachar (dispatch.py:173-174).
        from unittest.mock import patch
        from watchdog_app import matt_skills
        from watchdog_app.pane_delivery import DeliveryPending
        calls = []
        def pending(pane, text, **kw):
            calls.append(text)
            raise DeliveryPending('Entrega guardada')
        session = type('S', (), {'link': True, 'repo': '.', 'verify': lambda s: None,
                                 'routing': lambda s: __import__('contextlib').nullcontext(),
                                 'binding': type('B', (), {'pane': 'p', 'kind': 'claude', 'account': '/x'})()})()
        offer = {'prompt': '/retro', 'pane': 'p', 'binding': session.binding, 'key': '1'}
        with patch.object(matt_skills, 'send', pending), patch.object(matt_skills, 'installed',
                                                                       lambda *a: [('1', '/retro')]):
            with self.assertRaises(DeliveryPending) as raised:
                matt_skills.deliver(session, offer)
        self.assertIn('sem reenviar', str(raised.exception))
        self.assertEqual(calls, ['/retro'])


class SkillBusyComposerTerminalTests(MarkedTasksInSkillsTests):
    for _name in [n for n in dir(MarkedTasksInSkillsTests) if n.startswith('test_')]:
        locals()[_name] = None
    del _name

    def test_busy_composer_closes_the_preview_and_second_enter_saves_no_copy(self):
        # Ticket #28 "Leader's composer busy": preview closes, notice says saved/do not resend.
        from unittest.mock import patch
        self.prepare()
        script = test_group_dispatch.BOUND_SCRIPT.replace(
            'from watchdog_app.tasks_ui import run',
            "from watchdog_app import matt_skills, pane_delivery\n"
            "matt_skills.send=lambda pane,text,**kw: pane_delivery.send(pane,text,timeout=1,background=False,**kw)\n"
            "from watchdog_app.tasks_ui import run", 1)
        self.assertIn('timeout=1', script)
        (self.repo/'composer.json').write_text(json.dumps('rascunho do Vini'))
        with patch.object(test_group_dispatch, 'BOUND_SCRIPT', script):
            terminal = self.open(kind='claude')
        os.write(terminal.master, b'4')
        self.wait(terminal, 'Editar comando')
        os.write(terminal.master, b'\r')
        self.wait(terminal, 'sem reenviar')
        os.write(terminal.master, b'\r')  # a second Enter lands on the task list: no preview, no second copy
        time.sleep(1.5)
        queued = [p for pattern in ('*.queued.*.json', '*.pending.json') for p in (self.repo/'xdg').rglob(pattern)]
        self.assertEqual(len(queued), 1, queued)
        self.assertEqual(self.commands(), [])
