"""Spec #47 L40-55: read integration executors through the normal AGENTES board."""
import os
from pathlib import Path
import shlex
from unittest.mock import patch

import test_progress_agents
from watchdog_app import leader_kit
from watchdog_app.store import atomic

READ_EXECUTORS = leader_kit.executors


class IntegrationAgentsTests(test_progress_agents.ProgressAgentsTests):
    def setUp(self):
        super().setUp()
        # Retain the isolated Herdr/history fixture, but exercise real registry reads.
        patch('watchdog_app.leader_kit.executors', READ_EXECUTORS).start()
        self.integration = self.repo / 'integration checkout'
        self.integration.mkdir()
        self.record.update(id='executor-one', project=str(self.integration),
                           workspace='w', tab='w:t8', leva='Kit T1')
        self.declare(self.integration)

    def declare(self, path):
        (self.repo / 'AGENTS.md').write_text(
            f'## Dispatch\nCheckout de integração: `{path}`\n')

    def save(self, repo, records):
        target = repo / '.watchdog/executors.json'
        atomic(target, dict(version=1, project=str(repo), executors=records))
        return target

    def text(self, monitor=None):
        return '\n'.join(t for t, _, _ in (monitor or self.monitor()).poll())

    def test_integration_executor_has_tab_batch_state_usage_and_actions(self):
        # Spec #47 L21,35,49: missing integration reads hide the executor and its actions.
        target = self.save(self.integration, [self.record])
        before = target.read_bytes()
        monitor = self.monitor()
        rows = monitor.poll()
        text = '\n'.join(t for t, _, _ in rows)
        for expected in ('t8 · Kit T1', 'T1 · w:p2 · Trabalhando', '12k/100k', '12%'):
            self.assertIn(expected, text)
        item = next(item for _, _, item in rows if item and item.ticket == 'T1')
        self.assertEqual((item.pane, item.terminal), ('w:p2', 't2'))
        self.assertEqual(target.read_bytes(), before)  # L45,54: read only
        self.assertFalse((self.repo / '.watchdog/executors.json').exists())

    def test_duplicate_id_is_displayed_once_without_changing_either_registry(self):
        # Spec #47 L40-41,50,54: two sources must not duplicate an executor or rewrite state.
        targets = [self.save(repo, [self.record]) for repo in (self.repo, self.integration)]
        before = [p.read_bytes() for p in targets]
        text = self.text()
        self.assertEqual(text.count('T1 · w:p2 ·'), 1)
        self.assertEqual([p.read_bytes() for p in targets], before)

    def test_no_dispatch_no_line_or_same_checkout_keeps_local_executor(self):
        # Spec #47 L40,42,51: absent settings preserve local reads; aliases read once.
        self.save(self.repo, [self.record])
        alias = self.repo / 'alias'
        alias.symlink_to(self.repo, target_is_directory=True)
        variants = (None, '## Other\nCheckout de integração: missing\n',
                    '## Dispatch\nBranch de integração: drawers\n',
                    f'## Dispatch\nCheckout de integração: `{alias}`\n')
        for content in variants:
            with self.subTest(content=content):
                agents = self.repo / 'AGENTS.md'
                if content is None:
                    agents.unlink(missing_ok=True)
                else:
                    agents.write_text(content)
                with patch('watchdog_app.leader_kit.executors', wraps=READ_EXECUTORS) as reader:
                    text = self.text()
                self.assertIn('T1 · w:p2 ·', text)
                self.assertEqual(reader.call_count, 1)
                self.assertNotIn('Registro de agentes', text)

    def test_missing_integration_paths_are_silent_and_never_create_registry(self):
        # Spec #47 L42,52,54: neither missing directory nor missing file is an error/write.
        for repo in (self.integration, self.integration / 'nonexistent'):
            with self.subTest(repo=repo):
                self.declare(repo)
                text = self.text()
                self.assertNotIn('Registro de agentes', text)
                self.assertFalse((repo / '.watchdog/executors.json').exists())
        self.assertFalse((self.integration / 'nonexistent').exists())

    def test_checkout_line_outside_dispatch_is_ignored(self):
        # Spec #47 L40: other headings cannot supply the integration checkout.
        self.save(self.integration, [self.record])
        (self.repo / 'AGENTS.md').write_text(
            f'## Dispatch\nBranch de integração: drawers\n## Other\n'
            f'Checkout de integração: `{self.integration}`\n')
        self.assertNotIn('T1 · w:p2 ·', self.text())

    def test_unreadable_registry_identifies_source_and_preserves_other_source(self):
        # Spec #47 L42: a bad source must be reported without hiding healthy executors.
        self.save(self.repo, [self.record])
        target = self.integration / '.watchdog/executors.json'
        target.parent.mkdir()
        target.write_text('{broken')
        text = self.text()
        self.assertIn('T1 · w:p2 ·', text)
        self.assertIn('Registro de agentes', text)
        error = next(t for t in text.splitlines() if t.startswith('Registro de agentes'))
        self.assertIn(str(self.integration), error)
        self.assertEqual(target.read_text(), '{broken')

    def test_unblock_uses_record_project_instead_of_panel(self):
        # Spec #47 L43,53: wrong --repo clears the wrong registry; spaces must survive.
        self.record['blocked'] = dict(at=10**12, reason='needs answer')
        self.save(self.integration, [self.record])
        monitor = self.monitor()
        rows = monitor.poll()
        self.assertTrue(any(item and item.ticket == 'T1' for _, _, item in rows))
        item = next(item for _, _, item in rows if item and item.ticket == 'T1')
        delivered = []
        monitor.unblock(item, send=lambda pane, text: delivered.append((pane, text)))
        command = shlex.split(delivered[0][1].split('limpe o bloqueio: ', 1)[1])
        self.assertEqual(command[command.index('--repo') + 1], str(self.integration))
        self.assertEqual(delivered[0][0], self.leader.pane)

    def test_integration_executor_is_visible_in_real_progress_terminal(self):
        # Spec #47 L49,54 and spec #1 L153,167: real panel, isolated leader/registry.
        from test_artifacts_yazi import Terminal
        boot = """
import curses, sys
sys.path.insert(0, sys.argv[1])
from test_progress_integration import IntegrationAgentsTests
from watchdog_app.progress_ui import panel
f = IntegrationAgentsTests(); f.setUp()
target = f.save(f.integration, [f.record])
original = target.read_bytes()
try:
    curses.wrapper(panel, f.repo, f.file)
    assert target.read_bytes() == original
    assert not (f.repo / '.watchdog/executors.json').exists()
finally:
    f.doCleanups()
"""
        terminal = Terminal(['python3', '-c', boot, str(Path(__file__).parent)],
                            dict(os.environ, TERM='xterm-256color'))
        self.addCleanup(terminal.close)
        for expected in ('AGENTES', 't8 · Kit T1', 'w:p2', 'Trabalhando', '12k/100k'):
            self.assertTrue(terminal.wait_for(expected), terminal.output.decode(errors='replace'))
        os.write(terminal.master, b'q')
        self.assertEqual(terminal.process.wait(timeout=8), 0)


# Reuse only the isolated fixture; original tests run in their own module.
for _name in [n for n in dir(test_progress_agents.ProgressAgentsTests) if n.startswith('test_')]:
    setattr(IntegrationAgentsTests, _name, None)
