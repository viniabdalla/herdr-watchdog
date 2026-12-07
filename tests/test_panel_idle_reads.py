"""#94 round 3: unchanged panel inputs are not reread on idle draws."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace

from watchdog_app import curate, installation
from watchdog_app.tasks_ui import TasksUI
from test_task_disclosure import Screen


class IdlePanelReadTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.repo = Path(self.tmp.name)
        (self.repo / 'TODO.md').write_text('## Next\n- [ ] First\n')
        env = patch.dict(os.environ, WATCHDOG_STATE_DIR=str(self.repo/'state'),
                         XDG_RUNTIME_DIR=str(self.repo/'runtime'))
        env.start(); self.addCleanup(env.stop)

    def run_file(self, name, reason='Needs decision'):
        root = self.repo/'state/runs'; root.mkdir(parents=True, exist_ok=True)
        path = root/(name+'.json')
        path.write_text(json.dumps(dict(id=name,repo=str(self.repo),created=1,phase='blocked',
                                        reason=reason,tasks={})))
        return path

    def test_twenty_idle_tasks_draws_reuse_run_files_and_observe_each_change(self):
        # #94 round 3 item 1 / Acceptance: no JSON rereads on unchanged draws.
        first=self.run_file('first')
        ui=TasksUI(Screen(),self.repo,None); self.addCleanup(ui.job.close)
        ui.refresh()
        original=Path.read_text
        with patch.object(Path,'read_text',autospec=True,side_effect=original) as read:
            for _ in range(20): ui.draw()
            run_reads=lambda:sum(call.args[0].parent==first.parent for call in read.call_args_list)
            self.assertEqual(run_reads(),1)
            self.run_file('first','Updated decision'); ui.draw()
            self.assertEqual(run_reads(),2)
            self.assertIn('Updated decision',' '.join(' '.join(''.join(x) for x in ui.screen.lines.values()).split()))
            second=self.run_file('second'); ui.draw()
            self.assertEqual(run_reads(),3)
            second.unlink(); ui.draw()
            self.assertEqual(run_reads(),3)
            ui.handle('down'); ui.draw()
            self.assertEqual(run_reads(),4)

    def git(self, *args):
        return subprocess.check_output(['git','-C',str(self.repo),'-c','user.name=Test',
            '-c','user.email=test@example.invalid',*args],text=True).strip()

    def test_version_badge_uses_ref_stamps_and_forces_on_input(self):
        # #94 round 3 item 2: unchanged HEAD/refs do not spawn git; ref changes stay live.
        self.git('init','-q','-b','main');self.git('commit','--allow-empty','-qm','base')
        loaded=installation.LoadedRevision.capture(self.repo)
        self.assertEqual(loaded.status(),('main',0))
        with patch.object(installation.LoadedRevision,'_git',wraps=installation.LoadedRevision._git) as git:
            for _ in range(20): self.assertEqual(loaded.status(),('main',0))
            self.assertEqual(git.call_count,0)
            self.git('commit','--allow-empty','-qm','next')
            self.assertEqual(loaded.status(),('main',1))
            calls=git.call_count
            for _ in range(20):loaded.status()
            self.assertEqual(git.call_count,calls)
            loaded.invalidate();loaded.status()
            self.assertGreater(git.call_count,calls)
            self.git('pack-refs','--all');self.assertEqual(loaded.status(),('main',1))

    def test_curator_tail_is_reused_until_append_replacement_or_input(self):
        # #94 round 3 item 3: new evidence is immediate; unchanged transcripts are not read.
        source=self.repo/'source.jsonl'
        def reply(turn,text):
            return json.dumps(dict(type='event_msg',payload=dict(type='task_complete',
                turn_id=turn,last_agent_message=text)))+'\n'
        source.write_text(reply('one','First reply'))
        binding=SimpleNamespace(kind='codex',session='one',history=str(source))
        reader=curate.ReplyReader()
        with patch('watchdog_app.curate.evidence_tail',wraps=curate.evidence_tail) as read:
            for _ in range(20):self.assertEqual(reader.read(binding)['text'],'First reply')
            self.assertEqual(read.call_count,1)
            with source.open('a') as file:file.write(reply('two','Second reply'))
            self.assertEqual(reader.read(binding)['text'],'Second reply')
            self.assertEqual(read.call_count,2)
            replacement=source.with_suffix('.new');replacement.write_text(reply('new','Replaced reply'))
            replacement.replace(source)
            self.assertEqual(reader.read(binding)['text'],'Replaced reply')
            reader.invalidate();reader.read(binding)
            self.assertEqual(read.call_count,4)

    def test_curator_cached_failure_does_not_hide_completed_evidence(self):
        # #94 item 3 / Does not change: incomplete evidence still refuses; completion refreshes.
        source=self.repo/'partial.jsonl';source.write_text('{')
        reader=curate.ReplyReader()
        binding=SimpleNamespace(kind='codex',session='one',history=str(source))
        with patch('watchdog_app.curate.evidence_tail',wraps=curate.evidence_tail) as read:
            for _ in range(20):
                with self.assertRaisesRegex(RuntimeError,'Partial or malformed'):reader.read(binding)
            self.assertEqual(read.call_count,1)
            source.write_text(json.dumps(dict(type='event_msg',payload=dict(type='task_complete',
                turn_id='done',last_agent_message='Completed reply')))+'\n')
            self.assertEqual(reader.read(binding)['text'],'Completed reply')
            self.assertEqual(read.call_count,2)

    def test_twenty_idle_refreshes_and_draws_do_no_run_tail_reads_or_git_calls(self):
        # #94 round 3 Acceptance: drive the complete Tasks refresh/draw boundary, including input.
        self.git('init','-q','-b','main');self.git('commit','--allow-empty','-qm','base')
        loaded=installation.LoadedRevision.capture(self.repo)
        source=self.repo/'source.jsonl'
        source.write_text(json.dumps(dict(type='event_msg',payload=dict(type='task_complete',
            turn_id='one',last_agent_message='First reply')))+'\n')
        run=self.run_file('first')
        ui=TasksUI(Screen(),self.repo,None);self.addCleanup(ui.job.close)
        ui.loaded_revision=loaded
        binding=SimpleNamespace(kind='codex',session='one',history=str(source))
        ui.session=SimpleNamespace(binding=binding,successor_file=lambda:None,verify=lambda:None,label='Test')
        ui.clean.poll=lambda b:None
        ui.job.start=lambda *a,**kw:None
        ui.refresh();ui.draw()
        original=Path.read_text
        with patch.object(Path,'read_text',autospec=True,side_effect=original) as read, \
                patch('watchdog_app.curate.evidence_tail',wraps=curate.evidence_tail) as tail, \
                patch.object(installation.LoadedRevision,'_git',wraps=installation.LoadedRevision._git) as git:
            for _ in range(20):
                ui.next_check=0
                ui.refresh();ui.draw()
            self.assertFalse(any(call.args[0].parent==run.parent for call in read.call_args_list))
            self.assertEqual(tail.call_count,0)
            self.assertEqual(git.call_count,0)
            ui.next_check=float('inf')
            ui.handle('down');ui.refresh();ui.draw()
            self.assertEqual(tail.call_count,1)
            self.assertGreater(git.call_count,0)
            self.assertEqual(sum(call.args[0].parent==run.parent for call in read.call_args_list),1)

    def test_cached_runs_follow_the_same_symlinks_as_the_original_file_reads(self):
        # #94 item 1 / Does not change: changes through supported state-directory/file links stay live.
        folder=self.repo/'disk-runs';folder.mkdir()
        state=self.repo/'state';state.mkdir()
        (state/'runs').symlink_to(folder,target_is_directory=True)
        target=self.repo/'run-data'
        data=dict(id='first',repo=str(self.repo),created=1,phase='blocked',reason='First decision',tasks={})
        target.write_text(json.dumps(data));(folder/'first.json').symlink_to(target)
        ui=TasksUI(Screen(),self.repo,None);self.addCleanup(ui.job.close)
        self.assertIn('First decision',' '.join(row[0] for row in ui.run_rows()))
        data['reason']='Changed decision';target.write_text(json.dumps(data))
        self.assertIn('Changed decision',' '.join(row[0] for row in ui.run_rows()))
        data.update(id='second',reason='Second decision')
        (folder/'second.json').write_text(json.dumps(data))
        self.assertIn('Second decision',' '.join(row[0] for row in ui.run_rows()))

    def test_version_badge_follows_checkout_refs_when_code_is_in_a_subdirectory(self):
        # #94 item 2 / Does not change: Git discovery already accepts a directory inside a checkout.
        self.git('init','-q','-b','main');self.git('commit','--allow-empty','-qm','base')
        nested=self.repo/'src';nested.mkdir()
        loaded=installation.LoadedRevision.capture(nested)
        self.assertEqual(loaded.status(),('main',0))
        self.git('commit','--allow-empty','-qm','next')
        self.assertEqual(loaded.status(),('main',1))
