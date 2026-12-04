"""T40: #49 L57/L63 and #66 pane link: observable panel and plugin behavior."""
import json
import os
from pathlib import Path
import unittest

from test_artifacts_yazi import Terminal
from test_parity import Sandbox, REFERENCE, SUBJECT
import test_parity as parity


class ArtifactsPluginPortTests(unittest.TestCase):
    def box(self):
        box = Sandbox()
        self.addCleanup(box.close)
        box.herdr.state['panes'] = []
        box.herdr._write()
        box.agent('codex', 'w1:p1', 't40-session', transcript_lines=parity.ArtifactsParityTests.patch(
            'ok', '*** Begin Patch\n*** Add File: evidence.txt\n+hello\n*** End Patch'))
        (box.repo / 'evidence.txt').write_text('hello\n')
        return box

    def panel(self, box, binary, args, native=False):
        env = dict(box.env, TERM='xterm-256color')
        if native and binary != REFERENCE:
            env['WATCHDOG_PYTHON'] = '/bin/false'
        term = Terminal([binary, *args, '--repo', str(box.repo)], env)
        self.addCleanup(term.close)
        return term

    def test_bound_artifacts_lists_cli_evidence_without_python(self):
        # #49 L57: same successful-tool files as artifacts CLI; #66 story 25: current pane.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            with self.subTest(binary=binary):
                box = self.box()
                status = box.run(REFERENCE, ['status', '--repo', '{repo}', '--pane', 'w1:p1'])
                file = box.root / 'binding.json'
                binding = json.loads(status.stdout)['binding']
                file.write_text(json.dumps(dict(repo=str(box.repo), binding=binding)))
                term = self.panel(box, binary, ['panel', 'artifacts', '--binding-file', str(file)], native=True)
                self.assertTrue(term.wait_for('evidence.txt'), term.output.decode(errors='replace'))
                self.assertTrue(term.wait_for('present'), term.output.decode(errors='replace'))
                os.write(term.master, b'q')
                self.assertEqual(term.process.wait(timeout=5), 0)
                self.assertEqual((box.repo / 'evidence.txt').read_text(), 'hello\n')
                self.doCleanups()

    def test_plugin_persists_leader_pane_and_panel_before_rendering(self):
        # #49 L63; #66 pane link: focus is the leader, HERDR_PANE_ID is the plugin screen.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            with self.subTest(binary=binary):
                box = self.box()
                box.herdr.add_pane('w1:panel', terminal_id='panel-terminal')
                box.env.update(HERDR_PANE_ID='w1:panel', HERDR_PLUGIN_CONTEXT_JSON=json.dumps(
                    dict(focused_pane_id='w1:p1', focused_pane_cwd=str(box.repo))))
                term = self.panel(box, binary, ['plugin-panel', 'artifacts'], native=True)
                self.assertTrue(term.wait_for('evidence.txt'), term.output.decode(errors='replace'))
                files = list((box.root / 'wstate').glob('pane-*.json'))
                self.assertEqual(len(files), 1)
                saved = json.loads(files[0].read_text())
                self.assertEqual(saved['binding']['pane'], 'w1:p1')
                self.assertEqual(saved['panes']['artifacts']['pane_id'], 'w1:panel')
                os.write(term.master, b'q')
                self.assertEqual(term.process.wait(timeout=5), 0)
                self.doCleanups()

    def test_manual_artifacts_can_exit_without_mutation(self):
        # #49 L57, L88: manual preview stays available, UI does not edit TODO or type.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            box = self.box()
            (box.repo / 'docs').mkdir()
            (box.repo / 'docs/preview-artifacts.json').write_text(json.dumps([
                dict(path='evidence.txt', agent='Test', summary='manual evidence')]))
            before = (box.repo / 'TODO.md').read_bytes()
            term = self.panel(box, binary, ['panel', 'artifacts'], native=True)
            self.assertTrue(term.wait_for('evidence'), term.output.decode(errors='replace'))
            os.write(term.master, b'q')
            self.assertEqual(term.process.wait(timeout=5), 0)
            self.assertEqual((box.repo / 'TODO.md').read_bytes(), before)
            self.assertFalse(any(c['args'][:2] in (['pane','send-text'], ['pane','send-keys']) for c in box.herdr.calls()))
            self.doCleanups()

    def bound_file(self, box):
        status = box.run(REFERENCE, ['status', '--repo', '{repo}', '--pane', 'w1:p1'])
        self.assertEqual(status.returncode, 0, status.stderr)
        file = box.root / 'binding.json'
        file.write_text(json.dumps(dict(repo=str(box.repo), binding=json.loads(status.stdout)['binding'])))
        return file

    def test_failed_tools_are_absent_and_session_clear_drops_old_evidence(self):
        # #49 L57: successful tools only; #66 stories 23–25: pane is followed after /clear.
        from test_tasks_port_parity import terminal_text
        import time
        import select
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            box = self.box()
            agent = box.agents[0]
            with agent.history.open('a') as log:
                log.write('\n'.join(parity.ArtifactsParityTests.patch('bad', '*** Add File: failed.txt', ok=False)) + '\n')
            file = self.bound_file(box)
            term = self.panel(box, binary, ['panel', 'artifacts', '--binding-file', str(file)], native=True)
            self.assertTrue(term.wait_for('evidence.txt'), term.output.decode(errors='replace'))
            self.assertNotIn('failed.txt', terminal_text(term.output))
            box.herdr.update_pane('w1:p1', session='new-session', pids=[])
            until = time.monotonic() + 5
            while 'evidence.txt' in terminal_text(term.output) and time.monotonic() < until:
                if select.select([term.master], [], [], .1)[0]:
                    term.output += os.read(term.master, 65536)
            self.assertNotIn('evidence.txt', terminal_text(term.output))
            os.write(term.master, b'q')
            self.assertEqual(term.process.wait(timeout=5), 0)
            self.doCleanups()

    def test_plugin_tasks_and_progress_store_the_same_link(self):
        # #49 L63: plugin keeps all three native panel entries, not just Artifacts.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            for role, marker, quit_keys in [('tasks', 'Tasks', b'\x11y'), ('progress', 'AGENTES', b'q')]:
                box = self.box()
                box.herdr.add_pane('w1:panel', terminal_id='panel-terminal')
                box.env.update(HERDR_PANE_ID='w1:panel', HERDR_PLUGIN_CONTEXT_JSON=json.dumps(dict(focused_pane_id='w1:p1')))
                term = self.panel(box, binary, ['plugin-panel', role], native=True)
                self.assertTrue(term.wait_for(marker), term.output.decode(errors='replace'))
                file, = (box.root / 'wstate').glob('pane-*.json')
                data = json.loads(file.read_text())
                self.assertEqual(data['binding']['pane'], 'w1:p1')
                self.assertEqual(data['panes'][role]['pane_id'], 'w1:panel')
                os.write(term.master, quit_keys)
                self.assertEqual(term.process.wait(timeout=5), 0)
                self.doCleanups()

    def test_enter_and_click_reveal_only_to_named_yazi(self):
        # #49 L57/L63: preserve Artifacts activation without replacing its terminal.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            for keys in (b'jj\r', b'\x1b[<0;1;6M\x1b[<0;1;6m'):
                box = self.box()
                (box.repo / 'docs').mkdir()
                (box.repo / 'docs/preview-artifacts.json').write_text(json.dumps([
                    dict(path='evidence.txt', agent='Test', summary='manual')]))
                tool = box.root / 'ya'
                log = box.root / 'reveal.json'
                tool.write_text('#!/usr/bin/env python3\nimport json,sys\nfrom pathlib import Path\nPath('+repr(str(log))+').write_text(json.dumps(sys.argv[1:]))\n')
                tool.chmod(0o755)
                box.env['PATH'] = str(box.root) + os.pathsep + box.env['PATH']
                term = self.panel(box, binary, ['panel', 'artifacts', '--yazi-client-id', '987'], native=True)
                self.assertTrue(term.wait_for('evidence.txt'), term.output.decode(errors='replace'))
                os.write(term.master, keys)
                self.assertTrue(term.wait_for('Revealed'), term.output.decode(errors='replace'))
                self.assertEqual(json.loads(log.read_text()), ['emit-to', '987', 'reveal', str(box.repo / 'evidence.txt')])
                self.assertIsNone(term.process.poll())
                os.write(term.master, b'q')
                self.assertEqual(term.process.wait(timeout=5), 0)
                self.doCleanups()
    def test_plugin_refuses_to_replace_an_existing_panel(self):
        # #49 L48/L63 and DRAWERS UI: preserve existing terminals and panel ownership.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            box = self.box()
            binding = json.loads(self.bound_file(box).read_text())
            saved = dict(binding, version=1, layout=2, yazi_client_id='123',
                         panes=dict(artifacts=dict(pane_id='w1:old', terminal_id='old-terminal')))
            root = box.root / 'wstate'
            root.mkdir(exist_ok=True)
            file = root / 'legacy.json'
            file.write_text(json.dumps(saved))
            before = file.read_bytes()
            box.herdr.add_pane('w1:panel', terminal_id='panel-terminal')
            box.env.update(HERDR_PANE_ID='w1:panel', WATCHDOG_PANE='w1:p1')
            term = self.panel(box, binary, ['plugin-panel', 'artifacts'], native=True)
            self.assertTrue(term.wait_for('A bound panel already exists'), term.output.decode(errors='replace'))
            self.assertNotEqual(term.process.wait(timeout=5), 0)
            self.assertEqual(file.read_bytes(), before)
            self.assertFalse(any(c['args'][:2] in (['pane','split'], ['pane','run'], ['pane','close']) for c in box.herdr.calls()))
            self.doCleanups()

    def test_plugin_conversation_choice_cancel_creates_no_link(self):
        # #49 L49/L63: Esc in the selector cancels before changes, including plugin entry.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            box = self.box()
            box.agent('claude', 'w1:p2', 'other-t40')
            box.env.pop('WATCHDOG_PANE', None)
            box.env.pop('HERDR_PLUGIN_CONTEXT_JSON', None)
            term = self.panel(box, binary, ['plugin-panel', 'artifacts'], native=True)
            self.assertTrue(term.wait_for('conversation'), term.output.decode(errors='replace'))
            os.write(term.master, b'\x1b')
            self.assertEqual(term.process.wait(timeout=5), 0)
            self.assertFalse(list((box.root / 'wstate').glob('*.json')))
            self.doCleanups()
    def test_frozen_panel_entry_is_forwarded_intact_before_state_changes(self):
        # #49 L61/L78 and DRAWERS UI: full controls route the entire panel to Python.
        if SUBJECT == REFERENCE:
            self.skipTest('native forwarding boundary')
        box = self.box()
        tool = box.root / 'python-boundary'
        tool.write_text('#!/usr/bin/env python3\nimport json,sys\nprint("Frozen boundary: "+json.dumps(sys.argv[2:]),flush=True)\nraise SystemExit(23)\n')
        tool.chmod(0o755)
        for prefix in (['panel', 'artifacts'], ['plugin-panel', 'artifacts']):
            env = dict(box.env, TERM='xterm-256color', WATCHDOG_FULL_CONTROLS='1', WATCHDOG_PYTHON=str(tool))
            term = Terminal([SUBJECT, *prefix, '--repo', str(box.repo)], env)
            self.addCleanup(term.close)
            self.assertTrue(term.wait_for('Frozen boundary:'), term.output.decode(errors='replace'))
            self.assertEqual(term.process.wait(timeout=5), 23)
            self.assertFalse(list((box.root / 'wstate').glob('*.json')))
            self.assertFalse(box.herdr.calls())
    def test_linked_files_reveal_checks_foreground_client(self):
        # #49 L57/L63: Enter addresses the owned Files instance, never another Yazi.
        for binary in dict.fromkeys((REFERENCE, SUBJECT)):
            box = self.box()
            file = self.bound_file(box)
            saved = json.loads(file.read_text())
            saved.update(yazi_client_id='123', panes=dict(files=dict(pane_id='w1:files', terminal_id='files-terminal')))
            file.write_text(json.dumps(saved))
            box.herdr.add_pane('w1:files', terminal_id='files-terminal', agent=None)
            box.herdr.update_pane('w1:files', foreground=[dict(pid=42, name='yazi', argv=['yazi','--client-id','456'])])
            tool = box.root / 'ya'
            log = box.root / 'reveal.json'
            tool.write_text('#!/usr/bin/env python3\nimport json,sys\nfrom pathlib import Path\nPath('+repr(str(log))+').write_text(json.dumps(sys.argv[1:]))\n')
            tool.chmod(0o755)
            box.env['PATH'] = str(box.root) + os.pathsep + box.env['PATH']
            term = self.panel(box, binary, ['panel', 'artifacts', '--binding-file', str(file), '--yazi-client-id', '123'], native=True)
            self.assertTrue(term.wait_for('evidence.txt'), term.output.decode(errors='replace'))
            os.write(term.master, b'jj\r')
            self.assertTrue(term.wait_for('Linked'), term.output.decode(errors='replace'))
            self.assertFalse(log.exists())
            box.herdr.update_pane('w1:files', foreground=[dict(pid=42, name='yazi', argv=['yazi','--client-id','123'])])
            os.write(term.master, b'\r')
            self.assertTrue(term.wait_for('Revealed'), term.output.decode(errors='replace'))
            self.assertEqual(json.loads(log.read_text()), ['emit-to', '123', 'reveal', str(box.repo / 'evidence.txt')])
            os.write(term.master, b'q')
            self.assertEqual(term.process.wait(timeout=5), 0)
            self.doCleanups()
