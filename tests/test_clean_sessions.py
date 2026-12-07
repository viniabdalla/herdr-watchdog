"""Real temporary Git/remotes and Store; native model, Herdr and queue simulated."""
from dataclasses import asdict
import json
import os
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
import uuid
from unittest.mock import patch

from test_actions import FakeBinding
from watchdog_app import bindings, clean_sessions as clean
from watchdog_app.actions import Session
from watchdog_app.store import Store


def git(repo,*args):
    return subprocess.check_output(['git','-C',str(repo),*args],stderr=subprocess.STDOUT,text=True).strip()


class Binding(FakeBinding):
    @property
    def key(self):
        import hashlib
        return hashlib.sha256((self.kind+'\0'+self.account+'\0'+self.session).encode()).hexdigest()


class NativeSimulation:
    """Controlled external boundary; no production actors or queue deliveries."""
    Binding=Binding
    def __init__(self,repo):
        self.repo=repo;self.actors={};self.deliveries=[];self.fail_queue=False
    def verify(self,binding):
        if self.actors.get(binding.session)!=asdict(binding):raise RuntimeError('replaced native identity')
        return {'agent_status':'idle'}
    def candidates(self):return [FakeBinding(**b) for b in self.actors.values()],[]
    def queue(self,binding,text):
        self.verify(binding);self.deliveries.append((binding.session,text))
        if self.fail_queue:raise RuntimeError('simulated uncertain delivery')
        return str(uuid.uuid4())


class HerdrSimulation:
    def __init__(self):self.calls=[];self.fail=None
    def checked(self,pane):return pane
    def panel(self,pane,repo):return pane
    def call(self,*args):
        self.calls.append(args)
        if self.fail==args[:2]:raise RuntimeError('simulated Herdr uncertainty')
        if args[:2]==('pane','split'):
            return {'pane':{'pane_id':'project:new','terminal_id':'new-terminal','workspace_id':'project','tab_id':'project:tab'}}
        return {}


class CleanSessionsTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.addCleanup(self.tmp.cleanup)
        self.root=Path(self.tmp.name);self.repo=self.root/'repo';self.repo.mkdir()
        git(self.repo,'init','-b','main');git(self.repo,'config','user.email','test@example.test');git(self.repo,'config','user.name','Test')
        (self.repo/'TODO.md').write_text('## Next\n- [ ] Unfinished\n');(self.repo/'owned.py').write_text('old\n')
        git(self.repo,'add','.');git(self.repo,'commit','-m','base')
        self.remote=self.root/'remote.git';git(self.root,'init','--bare',str(self.remote))
        git(self.repo,'remote','add','origin',str(self.remote));git(self.repo,'push','-u','origin','main')
        self.account=self.root/'account';self.account.mkdir()
        self.old=Binding(session=str(uuid.uuid4()),account=str(self.account),history=str(self.root/'old.jsonl'))
        self.new=Binding(session=str(uuid.uuid4()),account=str(self.account),history=str(self.root/'new.jsonl'),pane='project:new',terminal='new-terminal',pid=456,started='789')
        for b in (self.old,self.new):Path(b.history).touch()
        env=patch.dict(os.environ,{'WATCHDOG_STATE_DIR':str(self.root/'state')});env.start();self.addCleanup(env.stop)
        self.runtime=NativeSimulation(self.repo);self.runtime.actors[self.old.session]=asdict(self.old)
        self.api=HerdrSimulation();self.store=Store(self.root/'state')
        self.file=self.store.root/(self.old.key+'.json')
        self.panes={r:{'pane_id':r,'terminal_id':r+'-terminal'} for r in ('tasks','progress','artifacts','files')}
        self.state={'repo':str(self.repo),'binding':asdict(self.old),'panes':self.panes,'yazi_client_id':'keep-client','layout':2,'binding_file':str(self.file)}
        self.file.parent.mkdir();self.file.write_text(json.dumps(self.state))
        for p in (patch.object(bindings,'engine',return_value=self.runtime),patch.object(bindings,'project_for',return_value=self.repo),patch.object(bindings,'discover',side_effect=lambda repo:self.runtime.candidates())):
            p.start();self.addCleanup(p.stop)
        delivery = patch('watchdog_app.pane_delivery.send', side_effect=lambda pane, text: self.runtime.queue(next(b for b in (self.old, self.new) if b.pane == pane), text))
        delivery.start();self.addCleanup(delivery.stop)
        self.session=Session(self.file,self.repo)
        self.policy={'remote':'origin','branch':'main','owned_paths':['TODO.md','owned.py'],'integrate':[],
                     'executable':'/usr/bin/true','model':'gpt-6.1-sol','effort':'medium'}

    def request(self):return clean.request(self.session,self.policy,confirmed=True,store=self.store)
    def tick(self):return clean.advance(self.store,self.op['operation_id'],api=self.api)
    def reply(self,binding,kind,**extra):
        op=clean.load(self.store,self.op['operation_id'])
        payload={'operation_id':op['operation_id'],'token':op['tokens'][kind],'kind':kind,**extra}
        with Path(binding.history).open('a') as f:
            f.write(json.dumps({'type':'event_msg','payload':{'type':'task_complete','turn_id':str(uuid.uuid4()),'last_agent_message':'WATCHDOG_CLEAN '+json.dumps(payload)}})+'\n')
    def prepared(self,**extra):
        self.reply(self.old,'prepared',todo_reconciled=True,memory_handoff_id=str(uuid.uuid4()),
                   memory_scope=clean.load(self.store,self.op['operation_id'])['memory_scope'],memory_handoff_list_verified=True,summary='Continue pending work',open_questions=['Question'],unfinished_tasks=['Unfinished'],next_steps=['Next'],references=[],**extra)
    def to_receipt(self):
        self.op=self.request();self.prepared();self.tick() # verified preparation, commit/integrate/push checkpoint
        self.tick() # split and startup command
        self.runtime.actors[self.new.session]=asdict(self.new)
        clean.atomic(clean.folder(self.store,self.op['operation_id'])/'leader-proof.json',{'native':asdict(self.new)})
        return self.tick() # native verification and bounded continuation delivery
    def receive(self):
        op=clean.load(self.store,self.op['operation_id'])
        self.reply(self.new,'received',checkpoint=op['checkpoint'],handoff_sha256=op['handoff_sha256'],memory_handoff_id=op['preparation']['memory_handoff_id'],
                   memory_receipt={'method':'exact_id_tool_accept','operation_id':op['operation_id'],'project':str(self.repo),'memory_scope':op['preparation']['memory_scope'],
                                   'accepted_handoff_id':op['preparation']['memory_handoff_id']})
        return self.tick()

    def test_automatic_checkpoint_includes_only_leader_confirmed_work(self):
        (self.repo/'owned.py').write_text('foreign changes')
        self.op=clean.request(self.session,self.policy,automatic=True,confirmed=True,store=self.store)
        (self.repo/'TODO.md').write_text('reconciled')
        self.prepared(owned_paths=['TODO.md'])
        op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'))
        self.assertEqual(git(self.remote,'show','main:owned.py'),'old')
        self.assertEqual(git(self.remote,'show','main:TODO.md'),'reconciled')
        self.assertEqual(self.tick()['stage'],'successor')

    def test_live_leader_in_sibling_worktree_cannot_push_this_branch(self):
        sibling=self.root/'other'
        git(self.repo,'worktree','add','-b','other',str(sibling))
        with patch.object(self.session,'verify',return_value={'foreground_cwd':str(sibling)}):
            with self.assertRaisesRegex(RuntimeError,'worktree'):
                self.request()
        self.assertFalse(self.runtime.deliveries)

    def test_checkpoint_accepts_concurrent_owned_commit_without_duplicate(self):
        self.op=self.request()
        (self.repo/'TODO.md').write_text('updated')
        git(self.repo,'commit','-am','Updated TODO')
        head=git(self.repo,'rev-parse','HEAD')
        self.prepared()
        op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'))
        self.assertEqual(git(self.remote,'rev-parse','main'),head)
        self.assertNotIn('commit-owned',op['effects'])

    def test_checkpoint_rejects_foreign_file_even_if_later_reverted(self):
        self.op=self.request()
        (self.repo/'foreign').write_text('foreign')
        git(self.repo,'add','foreign')
        git(self.repo,'commit','-m','foreign')
        git(self.repo,'revert','--no-edit','HEAD')
        self.prepared()
        self.assertEqual(self.tick()['state'],'partial')
        self.assertEqual(git(self.remote,'rev-parse','main'),self.op['base_sha'])

    def test_requires_explicit_confirmation_and_requests_exact_current_leader(self):
        with self.assertRaisesRegex(RuntimeError,'confirmation'):clean.request(self.session,self.policy,store=self.store)
        before=(self.repo/'TODO.md').read_bytes();self.op=self.request()
        self.assertEqual(self.op['state'],'pending')
        self.assertEqual(self.runtime.deliveries[0][0],self.old.session)
        self.assertIn('memory_handoff_begin',self.runtime.deliveries[0][1]);self.assertIn(str(self.repo),self.runtime.deliveries[0][1])
        self.assertEqual((self.repo/'TODO.md').read_bytes(),before)
        with self.assertRaisesRegex(RuntimeError,'existing|pending'):self.request()

    def test_full_flow_commits_pushes_receives_releases_and_rebinds_orchestrate(self):
        (self.repo/'owned.py').write_text('new\n')
        before=(self.repo/'TODO.md').read_bytes()
        op=self.to_receipt();self.assertEqual(op['state'],'pending');self.assertEqual(op['stage'],'receipt')
        self.assertEqual(git(self.remote,'rev-parse','refs/heads/main'),op['checkpoint'])
        self.assertNotEqual(op['checkpoint'],op['base_sha']);self.assertEqual(self.runtime.deliveries[-1][0],self.new.session)
        self.assertEqual(json.loads(self.file.read_text())['binding'],asdict(self.old),'queue is not receipt')
        self.receive();op=clean.load(self.store,self.op['operation_id']);self.assertEqual(op['state'],'received')
        self.assertEqual(self.runtime.deliveries[-1][0],self.old.session)
        self.reply(self.old,'released',checkpoint=op['checkpoint'],successor=self.new.session)
        op=self.tick();self.assertEqual(op['state'],'released')
        successor=Session(op['new_binding_file'],self.repo)
        self.assertEqual(successor.binding.session,self.new.session)
        new_state=json.loads(Path(op['new_binding_file']).read_text());old_state=json.loads(self.file.read_text())
        self.assertEqual(new_state['panes'],self.panes);self.assertEqual(new_state['yazi_client_id'],'keep-client');self.assertEqual(new_state['layout'],2)
        self.assertEqual(old_state['panes'],{});self.assertEqual(old_state['successor_binding_file'],op['new_binding_file'])
        from watchdog_app.mission import request,RunStore
        from watchdog_app.todo import Snapshot
        snap=Snapshot.read(self.repo)
        run=request(successor,snap,{snap.tasks[0].id},confirmed=True,store=RunStore(self.root/'new-runs'))
        self.assertEqual(run['main'],asdict(self.new));self.assertEqual(self.runtime.deliveries[-1][0],self.new.session)
        self.assertEqual((self.repo/'TODO.md').read_bytes(),before)
        count=len(self.api.calls);self.tick();self.assertEqual(len(self.api.calls),count)

    def test_only_explicit_approved_branch_is_integrated_using_real_remote(self):
        git(self.repo,'checkout','-b','approved');(self.repo/'owned.py').write_text('approved\n');git(self.repo,'commit','-am','approved')
        candidate=git(self.repo,'rev-parse','HEAD');git(self.repo,'checkout','main')
        self.policy['integrate']=['approved'];self.op=self.request();self.prepared();op=self.tick()
        self.assertEqual(op['checkpoint'],candidate);self.assertEqual(git(self.remote,'rev-parse','main'),candidate)

    def test_dirty_unowned_or_staged_files_are_left_untouched_and_never_committed(self):
        for staged in (False,True):
            with self.subTest(staged=staged):
                (self.repo/'foreign').write_text('not ours')
                if staged:git(self.repo,'add','foreign')
                (self.repo/'owned.py').write_text('ours '+str(staged)+'\n')
                self.op=self.request();self.prepared();op=self.tick()
                self.assertEqual(op['stage'],'launch',op.get('problem'));self.assertEqual(op['left_uncommitted'],['foreign'])
                self.assertNotIn('foreign',git(self.repo,'ls-tree','-r','--name-only','HEAD').split())
                self.assertEqual(git(self.remote,'rev-parse','main'),op['checkpoint'])
                self.assertEqual((self.repo/'foreign').read_text(),'not ours')
                self.assertEqual(bool(git(self.repo,'diff','--cached','--name-only')),staged,'foreign index state is preserved')
                clean.close(self.store,self.op['operation_id']);git(self.repo,'reset');(self.repo/'foreign').unlink()

    def test_partial_operation_retries_from_saved_reply_or_closes_with_evidence(self):
        (self.repo/'owned.py').write_text('ours\n')
        self.op=self.request();self.prepared()
        real=clean.prepare_checkpoint;calls=[]
        def flaky(store,op,receipt):
            calls.append(receipt)
            if len(calls)==1:raise RuntimeError('transient checkpoint problem')
            return real(store,op,receipt)
        with patch.object(clean,'prepare_checkpoint',side_effect=flaky):
            op=self.tick();self.assertEqual(op['state'],'partial')
            with self.assertRaisesRegex(RuntimeError,'press c'):self.request()
            clean.retry(self.store,self.op['operation_id']);op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'));self.assertEqual(calls[0],calls[1],'same leader reply reused')
        self.assertEqual(len([d for d in self.runtime.deliveries if d[0]==self.old.session]),1,'leader is not asked again')
        self.api.fail=('pane','split');op=self.tick();self.assertEqual(op['state'],'partial')
        with self.assertRaisesRegex(RuntimeError,'half-run'):clean.retry(self.store,self.op['operation_id'])
        op=clean.close(self.store,self.op['operation_id']);self.assertEqual(op['state'],'closed')
        self.assertEqual(op['closed']['stage'],'launch');self.assertIn('split',op['effects'])
        self.api.fail=None;self.assertEqual(self.request()['state'],'pending')

    def test_transfer_problem_after_release_retries_without_a_new_release_reply(self):
        op=self.to_receipt();self.receive();op=clean.load(self.store,self.op['operation_id'])
        self.reply(self.old,'released',checkpoint=op['checkpoint'],successor=self.new.session)
        real=self.api.panel;self.api.panel=lambda pane,repo:(_ for _ in ()).throw(RuntimeError('Panel wD:p8 was replaced'))
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertIn('replaced',op['problem'])
        self.assertEqual(json.loads(self.file.read_text())['binding'],asdict(self.old),'nothing transferred')
        self.api.panel=real;clean.retry(self.store,op['operation_id'])
        op=self.tick();self.assertEqual(op['state'],'released',op.get('problem'))

    def test_closed_predecessor_transfers_after_real_correlated_receipt(self):
        self.to_receipt()
        del self.runtime.actors[self.old.session]
        call=self.api.call
        def inventory(*args):
            if args==('pane','list'):return {'panes':[{'pane_id':self.new.pane}]}
            if args==('agent','list'):return {'agents':[{'agent':'codex','pane_id':self.new.pane,
                'agent_session':{'kind':'id','value':self.new.session}}]}
            return call(*args)
        self.api.call=inventory
        with Path(self.new.history).open('a') as f:
            f.write(json.dumps({'type':'event_msg','payload':{'text':'x'*90000}})+'\n')
        op=self.receive()
        self.assertEqual(op['state'],'released',op.get('problem'))
        self.assertIn('receiver_receipt',op)
        self.assertIn('predecessor_exit',op)
        self.assertNotIn('release_receipt',op)
        self.assertEqual(json.loads(self.file.read_text())['ownership'],'released')

    def test_missing_predecessor_requires_absent_pane_and_no_resumed_agent(self):
        op=self.to_receipt()
        call=self.api.call
        inventories=(
            ([{'pane_id':self.old.pane}],[]),
            ([],[{'agent':'codex','agent_session':{'value':self.old.session}}]),
            ([],[{'agent':'codex','workspace_id':self.old.workspace}]),
        )
        for panes,agents in inventories:
            with self.subTest(panes=panes,agents=agents):
                self.api.call=lambda *args: ({'panes':panes} if args==('pane','list') else
                    {'agents':agents} if args==('agent','list') else call(*args))
                self.assertFalse(clean.predecessor_exited(op,self.api))

    def test_unidentified_older_codex_frontend_does_not_block_receipt(self):
        op=self.to_receipt()
        del self.runtime.actors[self.old.session]
        call=self.api.call
        def inventory(*args):
            if args==('pane','list'):return {'panes':[op['pane']]}
            if args==('agent','list'):return {'agents':[{'agent':'codex','workspace_id':self.old.workspace,'pane_id':'other'}]}
            if args==('pane','process-info','--pane','other'):
                return {'process_info':{'foreground_processes':[{'pid':os.getpid(),'name':'codex','argv':['codex']}]}}
            return call(*args)
        self.api.call=inventory
        # The fixture frontend exited. Use a start tick after this test process.
        op['source']['started']=str(int(Path('/proc/self/stat').read_text().rsplit(')',1)[1].split()[19])+1)
        state=clean.handoff.read_json(self.file)
        state['binding']=op['source']
        clean.atomic(self.file,state)
        self.assertTrue(clean.predecessor_exited(op,self.api))
        op['source']['started']='1'
        state['binding']=op['source'];clean.atomic(self.file,state)
        self.assertFalse(clean.predecessor_exited(op,self.api))

    def test_missing_memory_handoff_is_partial_not_false_transferred(self):
        self.op=self.request();self.reply(self.old,'prepared',todo_reconciled=True,memory_handoff_id=None)
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertIn('ai-memory',op['problem']);self.assertFalse(self.api.calls)

    def test_queue_uncertainty_and_split_uncertainty_are_never_retried(self):
        self.runtime.fail_queue=True;self.op=self.request();self.assertEqual(self.op['state'],'partial')
        count=len(self.runtime.deliveries);self.tick();self.assertEqual(len(self.runtime.deliveries),count)
        clean.path(self.store,self.op['operation_id']).unlink();self.runtime.fail_queue=False
        self.op=self.request();self.prepared();self.tick();self.api.fail=('pane','split')
        op=self.tick();self.assertEqual(op['state'],'partial');count=len(self.api.calls)
        self.tick();self.assertEqual(len(self.api.calls),count)

    def test_stale_checkpoint_tampered_receipt_or_replaced_native_cannot_rebind(self):
        self.to_receipt();self.reply(self.new,'received',checkpoint='0'*40,handoff_sha256='tampered',memory_handoff_id='wrong')
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertEqual(json.loads(self.file.read_text())['binding'],asdict(self.old))

    def test_foreign_account_successor_and_changed_branch_or_remote_are_rejected(self):
        self.op=self.request();self.prepared();self.tick();self.tick()
        bad=asdict(self.new);bad['account']='/foreign';self.runtime.actors[self.new.session]=bad
        clean.atomic(clean.folder(self.store,self.op['operation_id'])/'leader-proof.json',{'native':bad})
        self.assertEqual(self.tick()['state'],'partial')

    def test_active_native_run_and_legacy_ledger_stay_byte_untouched(self):
        from watchdog_app.mission import RunStore
        rs=RunStore(self.store.root/'runs');legacy={'id':str(uuid.uuid4()),'repo':str(self.repo),'phase':'active','created':0,'transport':{'kind':'gossip'}}
        rs.save(legacy);before=rs.path(legacy['id']).read_bytes();self.op=self.request()
        self.assertEqual(rs.path(legacy['id']).read_bytes(),before)
        clean.path(self.store,self.op['operation_id']).unlink()
        native=dict(legacy,id=str(uuid.uuid4()),transport={'kind':'native'});rs.save(native)
        with self.assertRaisesRegex(RuntimeError,'native run'):self.request()
        self.assertEqual(rs.path(legacy['id']).read_bytes(),before)

    def test_checkpoint_changed_after_delivery_blocks_release_and_preserves_panels(self):
        self.to_receipt();git(self.repo,'commit','--allow-empty','-m','unapproved concurrent head')
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertIn('Checkpoint',op['problem'])
        self.assertEqual(json.loads(self.file.read_text())['panes'],self.panes)

    def test_duplicate_successor_receipt_is_visible_and_does_not_release(self):
        op=self.to_receipt()
        fields=dict(checkpoint=op['checkpoint'],handoff_sha256=op['handoff_sha256'],memory_handoff_id=op['preparation']['memory_handoff_id'])
        self.reply(self.new,'received',**fields);self.reply(self.new,'received',**fields)
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertIn('Duplicate',op['problem'])
        self.assertNotIn('release',op['effects'])

    def test_receipt_in_file_or_noncompleted_native_message_is_not_acknowledgement(self):
        self.to_receipt()
        (self.root/'receipt.json').write_text('{"kind":"received"}')
        with Path(self.new.history).open('a') as f:f.write(json.dumps({'type':'response_item','payload':{'role':'assistant','content':'received'}})+'\n')
        op=self.tick();self.assertEqual(op['stage'],'receipt');self.assertNotIn('receiver_receipt',op)

    def test_replaced_native_or_foreign_project_after_delivery_cannot_release(self):
        self.to_receipt();self.runtime.actors[self.new.session]['started']='recycled'
        self.assertEqual(self.tick()['state'],'partial');self.assertEqual(json.loads(self.file.read_text())['panes'],self.panes)

    def test_unavailable_push_retains_commit_and_never_splits_or_retries(self):
        (self.repo/'owned.py').write_text('owned new content\n')
        self.op=self.request();self.prepared()
        hook=self.remote/'hooks/pre-receive';hook.write_text('#!/bin/sh\nexit 1\n');hook.chmod(0o755)
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertEqual(op['effects']['push']['state'],'uncertain')
        self.assertNotEqual(git(self.repo,'rev-parse','HEAD'),op['base_sha']);self.assertEqual(self.api.calls,[])
        hook.unlink();again=self.tick();self.assertEqual(again['effects']['push']['state'],'uncertain')
        self.assertEqual(git(self.remote,'rev-parse','main'),op['base_sha'])

    def test_changed_approved_integration_ref_is_not_merged(self):
        git(self.repo,'branch','approved');self.policy['integrate']=['approved'];self.op=self.request()
        git(self.repo,'checkout','approved');git(self.repo,'commit','--allow-empty','-m','changed approved ref');git(self.repo,'checkout','main')
        self.prepared();op=self.tick();self.assertEqual(op['state'],'partial');self.assertIn('integration branch changed',op['problem'])
        self.assertEqual(git(self.repo,'rev-parse','HEAD'),op['base_sha'])

    def test_startup_uncertainty_keeps_created_pane_and_does_not_repeat_run(self):
        self.op=self.request();self.prepared();self.tick();self.api.fail=('pane','run')
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertIn('pane',op)
        calls=list(self.api.calls);self.tick();self.assertEqual(self.api.calls,calls)

    def test_changed_push_remote_before_preparation_is_blocked(self):
        self.op=self.request();self.prepared();git(self.repo,'remote','set-url','origin',str(self.root/'foreign.git'))
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertIn('remote changed',op['problem']);self.assertFalse(self.api.calls)

    def test_continuation_tampering_blocks_exact_thread_delivery(self):
        self.op=self.request();self.prepared();self.tick();self.tick()
        self.runtime.actors[self.new.session]=asdict(self.new)
        clean.atomic(clean.folder(self.store,self.op['operation_id'])/'leader-proof.json',{'native':asdict(self.new)})
        clean.atomic(clean.folder(self.store,self.op['operation_id'])/'continuation.json',{'tampered':True})
        op=self.tick();self.assertEqual(op['state'],'partial');self.assertNotIn('continuation',op['effects'])

    def test_rebind_failure_relinquishes_old_ownership_and_never_retries(self):
        self.to_receipt();self.receive();op=clean.load(self.store,self.op['operation_id'])
        self.reply(self.old,'released',checkpoint=op['checkpoint'],successor=self.new.session)
        with patch.object(self.store,'save',side_effect=OSError('simulated Store write interruption')):
            op=self.tick()
        self.assertEqual(op['state'],'partial');self.assertEqual(json.loads(self.file.read_text())['ownership'],'transferring')
        with self.assertRaisesRegex(RuntimeError,'released'):self.session.verify()
        self.assertEqual(self.tick()['effects']['rebind']['state'],'sending')

    def test_pushurl_is_verified_instead_of_unrelated_fetch_remote(self):
        push_remote=self.root/'push.git';git(self.root,'clone','--bare',str(self.remote),str(push_remote))
        git(self.repo,'remote','set-url','--push','origin',str(push_remote))
        (self.repo/'owned.py').write_text('push destination only\n')
        self.op=self.request();self.prepared();op=self.tick()
        self.assertEqual(op['state'],'pending',op.get('problem'))
        self.assertEqual(op['checkpoint'],git(push_remote,'rev-parse','main'))
        self.assertEqual(git(self.remote,'rev-parse','main'),op['base_sha'])

    def test_fresh_wrapper_sanitizes_thread_environment_and_restores_terminal(self):
        self.op=self.request();self.prepared();self.tick();self.tick()
        self.runtime.actors[self.new.session]=asdict(self.new)
        child=SimpleNamespace(pid=self.new.pid,poll=lambda:None,wait=lambda:0)
        from watchdog_app import mission_terminal
        with patch.dict(os.environ,{'CODEX_THREAD_ID':'must-not-inherit','AI_MEMORY_SESSION_ID':'old','OPENAI_API_KEY':'secret'}), \
             patch.object(clean,'Herdr',return_value=self.api), \
             patch.object(clean.subprocess,'Popen',return_value=child) as popen, \
             patch.object(mission_terminal,'TerminalLease') as terminal:
            self.assertEqual(clean.leader(self.store,self.op['operation_id']),0)
        launch_env=popen.call_args.kwargs['env']
        self.assertNotIn('CODEX_THREAD_ID',launch_env);self.assertNotIn('AI_MEMORY_SESSION_ID',launch_env);self.assertNotIn('OPENAI_API_KEY',launch_env)
        self.assertEqual(launch_env['CODEX_HOME'],self.old.account)
        self.assertIn(self.policy['model'],popen.call_args.args[0]);terminal.return_value.restore.assert_called_once()
        proof=clean.handoff.read_json(clean.folder(self.store,self.op['operation_id'])/'leader-proof.json')
        self.assertEqual(proof['native'],asdict(self.new))
        with patch.object(clean,'Herdr',return_value=self.api):
            with self.assertRaises(FileExistsError):clean.leader(self.store,self.op['operation_id'])

    def test_wrapped_frontend_exit_keeps_pane_and_restores_terminal(self):
        self.op=self.request();self.prepared();self.tick();self.tick()
        child=SimpleNamespace(pid=456,poll=lambda:1)
        from watchdog_app import mission_terminal
        with patch.object(clean,'Herdr',return_value=self.api),patch.object(clean.subprocess,'Popen',return_value=child),patch.object(mission_terminal,'TerminalLease') as terminal:
            with self.assertRaisesRegex(RuntimeError,'exited'):clean.leader(self.store,self.op['operation_id'])
        terminal.return_value.restore.assert_called_once()
        self.assertTrue(clean.folder(self.store,self.op['operation_id']).joinpath('leader-error.json').exists())
        self.assertFalse(any('kill' in c or 'close' in c for c in self.api.calls))

    def test_pending_cleanup_blocks_new_orchestrate_and_send_until_transfer(self):
        from watchdog_app.mission import request,RunStore
        from watchdog_app.todo import Snapshot
        self.op=self.request();snap=Snapshot.read(self.repo)
        count=len(self.runtime.deliveries)
        with self.assertRaisesRegex(RuntimeError,'Clean sessions'):
            request(self.session,snap,{snap.tasks[0].id},confirmed=True,store=RunStore(self.store.root/'runs'))
        with self.assertRaisesRegex(RuntimeError,'Clean sessions'):
            self.session.dispatch(snap,{snap.tasks[0].id})
        self.assertEqual(len(self.runtime.deliveries),count)

    def test_explicit_leader_blocker_is_visible_without_git_side_effects(self):
        self.op=self.request();value={'operation_id':self.op['operation_id'],'token':self.op['tokens']['prepared'],'kind':'blocked','reason':'ai-memory MCP unavailable'}
        with Path(self.old.history).open('a') as f:f.write(json.dumps({'type':'event_msg','payload':{'type':'task_complete','last_agent_message':clean.PREFIX+json.dumps(value)}})+'\n')
        op=self.tick();self.assertEqual(op['state'],'blocked');self.assertIn('ai-memory',op['problem']);self.assertFalse(self.api.calls)

    def test_unowned_index_masked_by_restored_worktree_is_kept_out_of_the_commit(self):
        unowned=self.repo/'unowned.txt';unowned.write_text('base\n')
        git(self.repo,'add','unowned.txt');git(self.repo,'commit','-m','fixture tracked unowned');git(self.repo,'push','origin','main')
        unowned.write_text('unapproved staged content\n');git(self.repo,'add','unowned.txt');unowned.write_text('base\n')
        (self.repo/'owned.py').write_text('authorized work\n')
        self.op=self.request();head=git(self.repo,'rev-parse','HEAD')
        index=subprocess.check_output(['git','-C',str(self.repo),'ls-files','--stage','-z'])
        index_file=self.repo/git(self.repo,'rev-parse','--git-path','index');index_bytes=index_file.read_bytes()
        self.prepared();op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'));self.assertEqual(op['left_uncommitted'],['unowned.txt'])
        self.assertEqual(git(self.repo,'show','HEAD:unowned.txt'),'base','Unowned staged content never enters the commit')
        self.assertEqual(git(self.repo,'show','HEAD:owned.py'),'authorized work')
        self.assertEqual(git(self.repo,'show',':unowned.txt'),'unapproved staged content','Foreign index entry is preserved')
        self.assertEqual(git(self.remote,'rev-parse','main'),op['checkpoint'])
        self.assertEqual(unowned.read_text(),'base\n')

    def test_owned_staged_and_unstaged_edits_commit_only_authorized_worktree_content(self):
        file=self.repo/'owned.py';file.write_text('owned staged\n');git(self.repo,'add','owned.py');file.write_text('owned final\n')
        self.op=self.request();self.prepared();op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'))
        self.assertEqual(git(self.repo,'show','HEAD:owned.py'),'owned final')
        self.assertEqual(git(self.repo,'status','--porcelain'),'')
        self.assertEqual(git(self.remote,'rev-parse','main'),op['checkpoint'])

    def test_owned_deletion_and_filename_whitespace_are_committed_exactly(self):
        for name in (' spaced name.txt','line\nbreak.txt'):
            (self.repo/name).write_text('old\n')
        git(self.repo,'add','.');git(self.repo,'commit','-m','fixture unusual filenames');git(self.repo,'push','origin','main')
        for name in (' spaced name.txt','line\nbreak.txt'):
            (self.repo/name).write_text('new\n');self.policy['owned_paths'].append(name)
        git(self.repo,'add','--',' spaced name.txt')
        (self.repo/'owned.py').unlink()
        self.op=self.request();self.prepared();op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'))
        for name in (' spaced name.txt','line\nbreak.txt'):self.assertEqual(git(self.repo,'show','HEAD:'+name),'new')
        self.assertFalse((self.repo/'owned.py').exists());self.assertEqual(git(self.repo,'status','--porcelain'),'')

    def test_commit_excludes_an_unowned_index_entry_added_after_the_ownership_check(self):
        unowned=self.repo/'unowned.txt';unowned.write_text('base\n')
        git(self.repo,'add','unowned.txt');git(self.repo,'commit','-m','fixture foreign file');git(self.repo,'push','origin','main')
        (self.repo/'owned.py').write_text('authorized edit\n');self.op=self.request();self.prepared()
        real_effect=clean.effect
        def inject(store,op,name,action):
            result=real_effect(store,op,name,action)
            if name=='stage-owned':
                unowned.write_text('late foreign index\n');git(self.repo,'add','unowned.txt');unowned.write_text('base\n')
            return result
        with patch.object(clean,'effect',side_effect=inject):op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'))
        self.assertEqual(git(self.repo,'show','HEAD:unowned.txt'),'base','Bounded commit must never include unrelated index entries')
        self.assertEqual(git(self.repo,'show',':unowned.txt'),'late foreign index')
        self.assertEqual(git(self.remote,'rev-parse','main'),op['checkpoint'])

    def test_bounded_commit_excludes_foreign_index_change_racing_the_commit_itself(self):
        unowned=self.repo/'unowned.txt';unowned.write_text('base\n')
        git(self.repo,'add','unowned.txt');git(self.repo,'commit','-m','fixture foreign file');git(self.repo,'push','origin','main')
        (self.repo/'owned.py').write_text('authorized final\n');self.op=self.request();self.prepared()
        real_effect=clean.effect
        def inject(store,op,name,action):
            if name=='commit-owned':
                def raced():
                    unowned.write_text('foreign racing commit\n');git(self.repo,'add','unowned.txt');unowned.write_text('base\n')
                    return action()
                return real_effect(store,op,name,raced)
            return real_effect(store,op,name,action)
        with patch.object(clean,'effect',side_effect=inject):op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'));self.assertEqual(git(self.repo,'show','HEAD:unowned.txt'),'base')
        self.assertEqual(git(self.repo,'show','HEAD:owned.py'),'authorized final')
        self.assertEqual(git(self.remote,'rev-parse','main'),op['checkpoint'])

    def test_owned_filename_that_looks_like_git_pathspec_is_treated_literally(self):
        name=':(glob)owned*.py';file=self.repo/name;file.write_text('old\n')
        git(self.repo,'--literal-pathspecs','add','--',name);git(self.repo,'commit','-m','fixture literal pathspec name');git(self.repo,'push','origin','main')
        file.write_text('authorized literal filename\n');self.policy['owned_paths'].append(name)
        self.op=self.request();self.prepared();op=self.tick()
        self.assertEqual(op['stage'],'launch',op.get('problem'))
        self.assertEqual(git(self.repo,'show','HEAD:'+name),'authorized literal filename')
        self.assertEqual(git(self.repo,'show','HEAD:owned.py'),'old')

    def test_idless_sessionstart_hook_receipt_is_correlated_by_operation_and_preserved(self):
        op=self.to_receipt()
        evidence={'method':'session_start_hook','operation_id':op['operation_id'],'project':str(self.repo),'memory_scope':op['preparation']['memory_scope'],
                  'operation_excerpt':'Saved ai-memory handoff for Clean sessions operation '+op['operation_id']+'; preserve unfinished tasks.'}
        self.reply(self.new,'received',checkpoint=op['checkpoint'],handoff_sha256=op['handoff_sha256'],
                   memory_handoff_id=op['preparation']['memory_handoff_id'],memory_receipt=evidence)
        op=self.tick();self.assertEqual(op['state'],'received',op.get('problem'))
        self.assertEqual(op['receiver_receipt']['value']['memory_receipt'],evidence)
        self.assertNotIn('accepted_handoff_id',op['receiver_receipt']['value']['memory_receipt'],'Hook receipt must not claim tool acceptance')
        self.assertEqual(op['receiver_receipt']['value']['memory_handoff_id'],op['preparation']['memory_handoff_id'],'ID is the predecessor reference, not a claimed hook display')
        self.reply(self.old,'released',checkpoint=op['checkpoint'],successor=self.new.session)
        self.assertEqual(self.tick()['state'],'released')

    def test_hook_receipt_requires_matching_operation_excerpt_and_project(self):
        bad_cases=[{'operation_id':str(uuid.uuid4())},{'operation_id':None},{'operation_excerpt':'unrelated hook content'},
                   {'operation_excerpt':'Operation '+str(uuid.uuid4())},
                   {'operation_excerpt':None},{'project':'/foreign/project'}]
        for bad in bad_cases:
            with self.subTest(bad=bad):
                f=CleanSessionsTests();f.setUp()
                try:
                    op=f.to_receipt()
                    evidence={'method':'session_start_hook','operation_id':op['operation_id'],'project':str(f.repo),'memory_scope':op['preparation']['memory_scope'],
                              'operation_excerpt':'Clean sessions '+op['operation_id']}
                    evidence.update(bad)
                    if bad.get('operation_id',1) is None:evidence.pop('operation_id')
                    f.reply(f.new,'received',checkpoint=op['checkpoint'],handoff_sha256=op['handoff_sha256'],
                            memory_handoff_id=op['preparation']['memory_handoff_id'],memory_receipt=evidence)
                    result=f.tick();self.assertEqual(result['state'],'partial');self.assertIn('memory',result['problem'].lower())
                    self.assertNotIn('release',result['effects']);self.assertEqual(json.loads(f.file.read_text())['binding'],asdict(f.old))
                finally:f.doCleanups()

    def test_exact_tool_accept_receipt_requires_explicit_matching_acceptance_evidence(self):
        for evidence in (None,{'method':'exact_id_tool_accept','accepted_handoff_id':'wrong-id'},
                         {'method':'unknown'}, {'method':'session_start_hook','accepted_handoff_id':'invented'}):
            with self.subTest(evidence=evidence):
                f=CleanSessionsTests();f.setUp()
                try:
                    op=f.to_receipt();value=None if evidence is None else {'operation_id':op['operation_id'],'project':str(f.repo),'memory_scope':op['preparation']['memory_scope'],**evidence}
                    f.reply(f.new,'received',checkpoint=op['checkpoint'],handoff_sha256=op['handoff_sha256'],
                            memory_handoff_id=op['preparation']['memory_handoff_id'],memory_receipt=value)
                    result=f.tick();self.assertEqual(result['state'],'partial');self.assertNotIn('release',result['effects'])
                finally:f.doCleanups()

    def test_continuation_instructs_matching_idless_hook_before_single_use_tool_lookup(self):
        op=self.to_receipt();message=self.runtime.deliveries[-1][1]
        self.assertIn('even if it does not display the handoff ID',message)
        self.assertIn('Do NOT call list/accept again',message)
        self.assertIn('memory_receipt',message);self.assertIn('session_start_hook',message)
        self.assertIn('exact_id_tool_accept',message);self.assertIn(op['operation_id'],message)
        self.receive();op=clean.load(self.store,self.op['operation_id'])
        evidence=op['receiver_receipt']['value']['memory_receipt']
        self.assertEqual(evidence['method'],'exact_id_tool_accept')
        self.assertEqual(evidence['accepted_handoff_id'],op['preparation']['memory_handoff_id'])

    def test_preparation_references_require_exact_absolute_files_or_empty_list(self):
        self.op=self.request();message=self.runtime.deliveries[0][1]
        for guidance in ('existing ABSOLUTE regular-file paths','no :line/#line citations',
                         'no directories','no duplicate references','at most 8','use []'):
            self.assertIn(guidance,message)
        self.assertIn(json.dumps(str(self.repo/'TODO.md')),message)
        self.assertNotIn(str(self.repo/'TODO.md')+':',message)

    def test_preparation_pins_explicit_memory_scope_and_exact_id_list_verification(self):
        self.op=self.request();message=self.runtime.deliveries[0][1]
        self.assertEqual(self.op.get('memory_scope'),{'workspace':'default','project':self.repo.name})
        self.assertIn('memory_handoff_begin with explicit workspace+project',message)
        self.assertIn('memory_handoff_list with the SAME explicit workspace+project',message)
        self.assertIn('returned exact handoff ID',message)
        self.assertIn(json.dumps(self.op['memory_scope'],sort_keys=True),message)
        self.assertNotIn('Session-aware clients omit scope',message)

    def test_prepared_memory_scope_must_exist_match_and_attest_list_verification(self):
        for changes in ({'memory_scope':None},{'memory_scope':{'workspace':'default','project':'foreign'}},
                        {'memory_handoff_list_verified':False}):
            with self.subTest(changes=changes):
                f=CleanSessionsTests();f.setUp()
                try:
                    f.op=f.request()
                    value=dict(todo_reconciled=True,memory_handoff_id=str(uuid.uuid4()),summary='Continue',
                               open_questions=[],unfinished_tasks=[],next_steps=[],references=[],
                               memory_scope={'workspace':'default','project':f.repo.name},memory_handoff_list_verified=True)
                    value.update(changes);f.reply(f.old,'prepared',**value);result=f.tick()
                    self.assertEqual(result['state'],'partial');self.assertIn('scope',result['problem'])
                    self.assertNotIn('push',result['effects']);self.assertFalse(f.api.calls)
                finally:f.doCleanups()

    def test_memory_scope_uses_nearest_marker_hosted_upstream_origin_and_local_fallback(self):
        marker=self.root/'.ai-memory.toml';marker.write_text('workspace="parent"\nproject="parent-project"\n')
        nearest=self.repo/'.ai-memory.toml';nearest.write_text('workspace="nearest"\nproject="exact-project"\n')
        self.assertEqual(clean.memory_scope(self.repo),{'workspace':'nearest','project':'exact-project'})
        nearest.unlink();self.assertEqual(clean.memory_scope(self.repo),{'workspace':'parent','project':'parent-project'});marker.unlink()
        git(self.repo,'remote','set-url','origin','git@GitHub.com:Owner/Group/Repo.git')
        self.assertEqual(clean.memory_scope(self.repo),{'workspace':'default','project':'owner-group-repo'})
        git(self.repo,'remote','add','upstream',str(self.remote))
        self.assertEqual(clean.memory_scope(self.repo),{'workspace':'default','project':'owner-group-repo'})
        git(self.repo,'remote','set-url','upstream','ssh://git@code.example:2222/Org/Primary.git')
        self.assertEqual(clean.memory_scope(self.repo),{'workspace':'default','project':'org-primary'})
        git(self.repo,'remote','set-url','upstream',self.remote.as_uri());git(self.repo,'remote','set-url','origin',str(self.remote))
        self.assertEqual(clean.memory_scope(self.repo),{'workspace':'default','project':self.repo.name})

    def test_continuation_uses_saved_scope_verbatim_and_never_rederives_it(self):
        marker=self.root/'.ai-memory.toml';saved={'workspace':'explicit-workspace','project':'saved-project'}
        marker.write_text('workspace="explicit-workspace"\nproject="saved-project"\n')
        self.op=self.request();self.prepared();self.tick();self.tick()
        marker.write_text('workspace="other"\nproject="unrelated"\n')
        self.runtime.actors[self.new.session]=asdict(self.new)
        clean.atomic(clean.folder(self.store,self.op['operation_id'])/'leader-proof.json',{'native':asdict(self.new)})
        op=self.tick();self.assertEqual(op['stage'],'receipt',op.get('problem'))
        self.assertEqual(op['preparation']['memory_scope'],saved)
        context=clean.handoff.read_json(clean.folder(self.store,self.op['operation_id'])/'continuation.json')
        self.assertEqual(context['context']['memory_scope'],saved)
        self.assertIn(json.dumps(saved,sort_keys=True),self.runtime.deliveries[-1][1]);self.assertIn('SAME explicit workspace+project',self.runtime.deliveries[-1][1])
        self.receive();op=clean.load(self.store,self.op['operation_id'])
        self.assertEqual(op['receiver_receipt']['value']['memory_receipt']['memory_scope'],saved)

    def test_receiver_missing_or_foreign_memory_scope_cannot_release(self):
        for scope in (None,{}, {'workspace':'default','project':'foreign'}):
            with self.subTest(scope=scope):
                f=CleanSessionsTests();f.setUp()
                try:
                    op=f.to_receipt()
                    evidence={'method':'exact_id_tool_accept','operation_id':op['operation_id'],'project':str(f.repo),
                              'memory_scope':scope,'accepted_handoff_id':op['preparation']['memory_handoff_id']}
                    f.reply(f.new,'received',checkpoint=op['checkpoint'],handoff_sha256=op['handoff_sha256'],
                            memory_handoff_id=op['preparation']['memory_handoff_id'],memory_receipt=evidence)
                    result=f.tick();self.assertEqual(result['state'],'partial');self.assertIn('scope',result['problem']);self.assertNotIn('release',result['effects'])
                finally:f.doCleanups()

    def test_scope_marker_fallback_when_tomllib_is_unavailable(self):
        import importlib.util,sys
        spec=importlib.util.spec_from_file_location('watchdog_app.clean_sessions_py310',clean.__file__)
        module=importlib.util.module_from_spec(spec)
        with patch.dict(sys.modules,{'tomllib':None}):
            try:spec.loader.exec_module(module)
            except ImportError as error:self.fail('Python 3.10 must import Clean sessions without tomllib: '+str(error))
        marker=self.repo/'.ai-memory.toml'
        marker.write_text('# scoped marker\nworkspace = "test-workspace" # explicit\nproject = \'literal-project\'\n')
        self.assertEqual(module.memory_scope(self.repo),{'workspace':'test-workspace','project':'literal-project'})
        for text in ('workspace="one"\nworkspace="two"\nproject="p"\n',
                     '[scope]\nworkspace="w"\nproject="p"\n',
                     'workspace="""multiline"""\nproject="p"\n'):
            marker.write_text(text)
            with self.assertRaisesRegex(RuntimeError,'unsupported|ambiguous|Python 3.10'):module.memory_scope(self.repo)
