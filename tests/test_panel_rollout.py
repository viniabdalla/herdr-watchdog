"""Observable rollout boundaries: issue #90 L22–24 (spec #1 points A/B)."""
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


class RolloutTests(unittest.TestCase):
    def test_process_inventory_keeps_workspace_binding_and_loaded_revision(self):
        # #90 L22: same processes/panels as a manual /proc inspection.
        from watchdog_app.panel_rollout import inventory
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            entry = root/'10'; entry.mkdir()
            (entry/'cmdline').write_bytes(b'python3\0/code/watchdog\0panel\0tasks\0--repo\0/project\0--binding-file\0/binding.json\0')
            (entry/'environ').write_bytes(b'HERDR_PANE_ID=w1:p2\0HERDR_WORKSPACE_ID=w1\0')
            (entry/'cwd').symlink_to(root)
            with patch('watchdog_app.panel_rollout._started', return_value='stamp'), patch('watchdog_app.panel_rollout.presence', return_value={10: {'revision':'abc','branch':'refs/heads/main','root':'/code'}}), patch('watchdog_app.panel_rollout.LoadedRevision.capture', return_value=__import__('watchdog_app.installation',fromlist=['LoadedRevision']).LoadedRevision(Path('/code'),'refs/heads/main','abc','main')), patch('watchdog_app.panel_rollout.LoadedRevision.status', return_value=('main',3)):
                rows = inventory(root)
            self.assertEqual(len(rows),1)
            self.assertEqual((rows[0]['workspace'],rows[0]['pane'],rows[0]['binding'],rows[0]['behind']),('w1','w1:p2','/binding.json',3))

    def test_test_update_restarts_tasks_and_progress_only_and_preserves_arguments(self):
        # #90 L23: update just the chosen workspace, same pane and binding.
        from watchdog_app.panel_rollout import restart
        rows = [self.panel('w1','tasks'),self.panel('w1','progress'),self.panel('w2','tasks')]
        calls=[]
        with patch('watchdog_app.panel_rollout.replace_panel', side_effect=lambda row,target,api:calls.append((row,target))):
            restart(rows,['w1'],Path('/installed'),object())
        self.assertEqual([r['role'] for r,t in calls],['tasks','progress'])
        self.assertTrue(all(r['binding']=='/binding.json' for r,t in calls))
        self.assertTrue(all(t==Path('/installed') for r,t in calls))

    @staticmethod
    def panel(workspace,role):
        return dict(workspace=workspace,pane=workspace+':'+role,role=role,binding='/binding.json',behind=0,channel='main',repo='/project',root='/old',pid=10,started='stamp',argv=['python3','/old/watchdog','panel',role,'--repo','/project','--binding-file','/binding.json'])

    def test_promotion_preview_cancel_and_exclusions(self):
        # #90 L24: list first, require confirmation, never touch excluded workspaces.
        from watchdog_app.panel_rollout import promote
        rows=[self.panel('w1','tasks'),self.panel('w2','progress'),self.panel('dev','tasks')]
        state={'test_workspace':'w1','target':'/installed','revision':'abc','excluded':['dev']}
        with patch('watchdog_app.panel_rollout.LoadedRevision.capture') as loaded, patch('watchdog_app.panel_rollout.restart') as restart:
            loaded.return_value.revision='abc'
            out=io.StringIO()
            promote(rows,state,Path('/installed'),object(),lambda prompt:'no',out)
            restart.assert_not_called()
            self.assertIn('w2',out.getvalue())
            promote(rows,state,Path('/installed'),object(),lambda prompt:'PROMOVER',out)
            self.assertEqual(restart.call_args.args[1],['w2'])

    def test_promotion_refuses_changed_target_since_test(self):
        # #90 L17: promotion is the same tested installed version.
        from watchdog_app.panel_rollout import promote
        with patch('watchdog_app.panel_rollout.LoadedRevision.capture') as loaded:
            loaded.return_value.revision='changed'
            with self.assertRaisesRegex(RuntimeError,'teste'):
                promote([],{'test_workspace':'w1','target':'/installed','revision':'abc','excluded':[]},Path('/installed'),object(),lambda p:'PROMOVER',io.StringIO())

    def test_restart_refuses_an_agent_in_panel_pane(self):
        # #90 L23: conversation and agent panes are untouched, including reused panes.
        from watchdog_app.panel_rollout import replace_panel
        from unittest.mock import Mock
        api=Mock()
        api.call.return_value={'process_info':{'shell_pid':1,'foreground_processes':[{'pid':99,'argv':['codex']}]}}
        with patch('watchdog_app.panel_rollout._started',return_value='stamp'), patch('watchdog_app.panel_rollout.os.kill') as kill:
            with self.assertRaisesRegex(RuntimeError,'outro processo'):
                replace_panel(self.panel('w1','tasks'),Path('/installed'),api)
            kill.assert_not_called()

    def test_python_tasks_opens_versions_in_a_separate_pane(self):
        # #90 L15: versions is reachable from Tasks without interrupting Tasks.
        from watchdog_app.panes import open_versions
        from unittest.mock import Mock
        api=Mock()
        api.call.return_value={'pane':{'pane_id':'w1:new'}}
        with patch.dict(os.environ,{'HERDR_PANE_ID':'w1:tasks'}):
            open_versions(Path('/project'),api=api)
        calls=api.call.call_args_list
        self.assertEqual(calls[0].args[:3],('pane','split','w1:tasks'))
        self.assertIn('versions manage', calls[1].args[3])

    def test_restart_real_isolated_process_keeps_pane_and_binding(self):
        # #90 L16,23: signal only the discovered panel, then launch in place.
        import subprocess
        import sys
        import shlex
        from watchdog_app.panel_rollout import replace_panel, _started
        process = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'])
        def cleanup():
            if process.poll() is None: process.kill()
            process.wait()
        self.addCleanup(cleanup)
        row = self.panel('w1', 'tasks')
        row.update(pid=process.pid, started=_started(process.pid))
        calls=[]
        class API:
            command=None
            def call(self, *args):
                calls.append(args)
                if args[:2] == ('pane', 'run'):
                    self.command=shlex.split(args[3])[3:]; return {}
                foreground=([{'pid':process.pid,'argv':row['argv']}] if process.poll() is None else
                            [{'pid':999,'argv':self.command}] if self.command else [])
                return {'process_info':{'shell_pid':1,'foreground_processes':foreground}}
        with tempfile.TemporaryDirectory() as tmp:
            replace_panel(row, Path(tmp), API())
        runs=[c for c in calls if c[:2]==('pane','run')]
        self.assertEqual(len(runs),1)
        self.assertEqual(runs[0][2],row['pane'])
        self.assertIn('WATCHDOG_PY_ENTRY=', runs[0][3])
        self.assertEqual(shlex.split(runs[0][3])[-2:],['--binding-file','/binding.json'])

    def test_failed_test_update_cannot_promote_a_previous_test(self):
        # #90 L16–17: promotion requires a completed test of this version.
        from watchdog_app import panel_rollout
        from unittest.mock import Mock
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            (root/'watchdog').touch()
            file=root/'panel-rollout.json'
            file.write_text(json.dumps({'test_workspace':'old','target':str(root),'revision':'abc'}))
            store=panel_rollout.Store(root)
            loaded=Mock(revision='abc')
            with patch.object(panel_rollout,'Store',return_value=store), patch.object(panel_rollout,'inventory',return_value=[self.panel('w1','tasks')]), patch.object(panel_rollout.LoadedRevision,'capture',return_value=loaded), patch.object(panel_rollout,'restart',side_effect=RuntimeError('not restarted')), patch('sys.stderr',new_callable=io.StringIO), patch('sys.stdout',new_callable=io.StringIO):
                self.assertEqual(panel_rollout.main(['update-test','--workspace','w1','--target-root',str(root)]),1)
            self.assertNotIn('test_workspace',json.loads(file.read_text()))

    def test_registered_tasks_does_not_count_as_progress(self):
        # #90 L16 + #89 L26: registering Tasks must preserve the closed hint.
        from watchdog_app.panel_presence import register, progress_hint
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ,{'XDG_RUNTIME_DIR':tmp}):
            repo=Path(tmp)/'repo'
            register(repo, None, None, role='tasks')
            self.assertEqual(progress_hint(repo,None,None),'Progress fechado')

    def test_same_pid_exec_to_an_agent_is_not_interrupted(self):
        # #90 L23: an exec keeps PID/start time but can turn a panel into an agent.
        from watchdog_app.panel_rollout import replace_panel
        from unittest.mock import Mock
        api=Mock()
        api.call.return_value={'process_info':{'shell_pid':1,'foreground_processes':[{'pid':10,'argv':['codex']}]}}
        with patch('watchdog_app.panel_rollout._started',return_value='stamp'), patch('watchdog_app.panel_rollout.os.kill') as kill:
            with self.assertRaisesRegex(RuntimeError,'outro processo'):
                replace_panel(self.panel('w1','tasks'),Path('/installed'),api)
            kill.assert_not_called()
