"""Spec #1 L72-82, L115, L136, L145, L172-176: kit at external boundaries."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]


class KitBoundaryTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root/'another-project'
        self.repo.mkdir()
        self.env = dict(os.environ, XDG_STATE_HOME=str(self.root/'state'),
                        KIT_FAKE_ROOT=str(self.root))
        self.git('init', '-b', 'integration')
        self.git('config', 'user.email', 'test@example.invalid')
        self.git('config', 'user.name', 'Test')
        (self.repo/'AGENTS.md').write_text('## Dispatch\nBranch de integração: `integration`\n'
            'Modelo dos executores: `gpt-6.1-sol`\nEsforço dos executores: médio\n'
            'Permissões dos executores: full access\nTestes obrigatórios: `python3 -m unittest`\n')
        (self.repo/'GLOSSARY.md').write_text('# Glossary\n')
        (self.repo/'docs/issues').mkdir(parents=True)
        (self.repo/'docs/issues/9-ticket.md').write_text('---\nnumber: 9\nstate: open\nparent: 1\n---\n\nAcceptance\n')
        self.git('add', '.')
        self.git('commit', '-m', 'base')
        self.base = self.git('rev-parse', 'HEAD')
        self.git('checkout', '-b', 'leader')
        (self.repo/'leader-only').write_text('not part of integration')
        self.git('add', '.')
        self.git('commit', '-m', 'leader change')
        fake = self.root/'herdr'
        fake.write_text('''#!/usr/bin/env python3
import json, os, pathlib, sys
root=pathlib.Path(os.environ['KIT_FAKE_ROOT']); args=sys.argv[1:]
with (root/'herdr.jsonl').open('a') as f:f.write(json.dumps(args)+'\\n')
if args[:1]==['--session']:args=args[2:]
path=root/'panes.json'
panes=json.loads(path.read_text()) if path.exists() else []
def pane(n,tab):return dict(pane_id='w9:p'+str(n),terminal_id='term'+str(n),tab_id=tab,workspace_id='w9',agent='codex',agent_session={'kind':'id','value':'thread'+str(n)})
if args[:2]==['tab','create']:
 p=pane(len(panes)+1,'w9:t'+str(len(panes)+1));panes.append(p);result={'root_pane':p,'tab':{'tab_id':p['tab_id']}}
elif args[:2]==['pane','split']:
 anchor=next(p for p in panes if p['pane_id']==args[2]);p=pane(len(panes)+1,anchor['tab_id']);panes.append(p);result={'pane':p}
elif args[:2]==['pane','list']:result={'panes':panes}
elif args[:2]==['pane','get']:
 p=dict(next(p for p in panes if p['pane_id']==args[2]))
 if os.environ.get('KIT_SESSION_ON_PROMPT') and not (root/'prompted').exists():p['agent_session']=None
 result={'pane':p}
elif args[:2]==['agent','get']:
 result={'agent':next(p for p in panes if p['pane_id']==args[2])}
elif args[:2]==['agent','read']:
 p=next(p for p in panes if p['pane_id']==args[2])
 bg='\x1b[0m\x1b[48;2;51;30;30m'
 print(bg+'\u203a '+p['draft']+'\x1b[0m' if p.get('draft') else bg+'\u203a \x1b[2mAsk to do anything\x1b[0m');sys.exit(0)
elif args[:2]==['pane','send-text']:
 if os.environ.get('KIT_FAIL_PROMPT'):sys.exit('agent_prompt_stalled')
 next(p for p in panes if p['pane_id']==args[2])['draft']=args[3]
 result={}
elif args[:2]==['pane','send-keys']:
 p=next(p for p in panes if p['pane_id']==args[2])
 if args[3]=='Enter' and p.get('draft'):p['draft']='';(root/'prompted').touch()
 result={}
elif args[:2]==['agent','start']:
 if os.environ.get('KIT_FAIL_START') and args[:2]==['agent','start']:sys.exit('startup uncertain')
 if args[:2]==['agent','start']:
  target=args[args.index('--pane')+1]
  for p in panes:
   if p['pane_id']==target:p['agent']=os.environ.get('KIT_FORCE_AGENT') or args[args.index('--kind')+1]
 result={}
else:sys.exit('Unexpected command: '+repr(args))
path.write_text(json.dumps(panes));print(json.dumps({'result':result}))
''')
        fake.chmod(0o755)
        self.env['HERDR_BIN_PATH'] = str(fake)
        gh = self.root/'gh'
        gh.write_text('''#!/usr/bin/env python3
import json, os, pathlib, sys
root=pathlib.Path(os.environ['KIT_FAKE_ROOT']);args=sys.argv[1:]
with (root/'gh.jsonl').open('a') as f:f.write(json.dumps(args)+'\\n')
p=root/'issue.json'
v=json.loads(p.read_text()) if p.exists() else dict(number=9,title='Ticket',state='OPEN',body='Acceptance',labels=[],url='https://example.invalid/9',comments=[])
if args[:2]==['issue','comment']:
 v['comments'].append(dict(body=pathlib.Path(args[args.index('--body-file')+1]).read_text(),author={'login':'test'},createdAt='2026-11-25T12:00:00Z'))
elif args[:2]==['issue','close']:
 if os.environ.get('KIT_FAIL_CLOSE'):sys.exit('close failed')
 v['state']='CLOSED'
elif args[:2]!=['issue','view']:sys.exit('Unexpected gh command')
p.write_text(json.dumps(v));print(json.dumps(v))
''')
        gh.chmod(0o755)
        self.env['PATH'] = str(self.root)+os.pathsep+self.env['PATH']

    def git(self, *args):
        return subprocess.check_output(['git','-C',str(self.repo),*args], stderr=subprocess.DEVNULL, text=True).strip()

    def cli(self, *args, ok=True):
        result = subprocess.run([str(ROOT/'watchdog'),'kit',*args,'--repo',str(self.repo)],
                                env=self.env, capture_output=True,text=True)
        if ok:self.assertEqual(result.returncode,0,result.stderr)
        else:self.assertNotEqual(result.returncode,0)
        return result

    def open(self, ticket='A', *extra, ok=True):
        return self.cli('abrir','--ticket',ticket,'--grupo','group-1','--lider','w9:p0',
                        '--workspace','w9','--leva','Theme A B','--aceite','docs/issues/9-ticket.md',
                        '--spec','docs/spec.md',*extra,ok=ok)

    def records(self):
        return json.loads(self.cli('listar','--grupo','group-1').stdout)['executors']

    def test_reviewers_share_tab_and_pinned_interval_with_read_only_contracts(self):
        # Spec #1 L109-115,145,172: kit opens two visible readers, not implementers.
        head = self.git('rev-parse', 'HEAD')
        self.git('update-ref', 'refs/heads/integration', head)
        readers = [json.loads(self.open('Review'+axis, '--leva', 'Code Review',
                      '--revisor', axis, '--base', self.base, '--fim', head).stdout)
                   for axis in ('Standards', 'Spec')]
        self.assertEqual(readers[0]['tab'], readers[1]['tab'])
        self.assertNotEqual(readers[0]['pane'], readers[1]['pane'])
        calls = [json.loads(line) for line in (self.root/'herdr.jsonl').read_text().splitlines()]
        create = next(call for call in calls if call[:2] == ['tab', 'create'])
        self.assertEqual(create[create.index('--label')+1], 'Code Review')
        # spec #66, story 36: each contract is pasted once through the Entrega's send door
        prompts = [call[3] for call in calls if call[:2] == ['pane', 'send-text']]
        for reader, prompt in zip(readers, prompts):
            self.assertEqual(reader['review_base'], self.base)
            self.assertEqual(reader['review_head'], head)
            self.assertEqual(self.git('-C', reader['worktree'], 'rev-parse', 'HEAD'), head)
            report = Path(reader['report'])
            self.assertTrue(report.is_relative_to(self.repo/'.watchdog/run'))
            self.assertIn(str(report), prompt)
            self.assertIn(self.base+'..'+head, prompt)
            self.assertIn('somente leitura', prompt)
            self.assertNotIn('Antes do último commit', prompt)
            self.assertNotIn('git merge ', prompt)
            self.assertIn('watchdog aviso', prompt)
        self.assertIn('padrões documentados', prompts[0])
        self.assertIn('critérios de aceite', prompts[1])
        self.assertNotEqual(readers[0]['report'], readers[1]['report'])

    def test_review_requires_valid_interval_before_creating_resources(self):
        # Spec #1 L109: reviewers cannot silently review different or missing endpoints.
        for extra in (('--revisor','Spec'),
                      ('--revisor','Standards','--base','missing','--fim','integration'),
                      ('--base',self.base,'--fim','integration')):
            self.open('Review', *extra, ok=False)
        self.assertFalse((self.root/'herdr.jsonl').exists())
        self.assertFalse((self.repo/'.worktrees/Review').exists())

    def test_missing_glossary_is_not_required_by_executor_contract(self):
        # #98 L31, L38: no instruction to read a glossary absent from the project.
        (self.repo/'GLOSSARY.md').unlink()
        result = json.loads(self.open().stdout)
        contract = Path(result['contract']).read_text()
        self.assertNotIn('GLOSSARY.md', contract)
        self.assertIn('AGENTS.md', contract)

    def test_open_isolated_worktree_contract_and_confirmed_identity(self):
        # L72-80, L136, L173: wrong base, missing identity/contract or wrong model must fail.
        before=time.time()
        result=json.loads(self.open().stdout)
        self.assertGreaterEqual(result['created_at'],before)
        tree=Path(result['worktree'])
        self.assertEqual(self.git('-C',str(tree),'rev-parse','HEAD'),self.base)
        self.assertFalse((tree/'leader-only').exists())
        self.assertEqual(result['project'],str(self.repo))
        self.assertEqual(result['group'],'group-1')
        self.assertEqual(result['pane'],'w9:p1')
        self.assertEqual(result['terminal'],'term1')
        self.assertEqual(result['session'],'thread1')
        self.assertEqual(self.records()[0]['ticket'],'A')
        calls=[json.loads(s) for s in (self.root/'herdr.jsonl').read_text().splitlines()]
        start=next(c for c in calls if c[:2]==['agent','start'])
        self.assertIn('--no-daemon',start[start.index('--')+1:])
        self.assertEqual([c for c in calls if c[:2]==['agent','prompt']],[])  # spec #66, story 36
        prompt=next(c for c in calls if c[:2]==['pane','send-text'])
        self.assertEqual(prompt[2],result['pane'])
        self.assertEqual(prompt[3],Path(result['contract']).read_text())
        self.assertEqual([c[3] for c in calls if c[:2]==['pane','send-keys']],['Enter'])
        self.assertIn('gpt-6.1-sol',start)
        self.assertIn('model_reasoning_effort="medium"',start)
        contract=Path(result['contract']).read_text()
        for text in ('w9:p1','w9:p0','docs/issues/9-ticket.md','docs/spec.md','GLOSSARY.md',
                     'git merge integration','watchdog aviso','aprovação','python3 -m unittest'):
            self.assertIn(text,contract)
        self.assertEqual(self.git('check-ignore',str(tree)),str(tree))
        self.assertEqual(self.git('check-ignore',result['contract']),result['contract'])

    def test_claude_harness_starts_claude_with_chosen_model(self):
        # Spec #45 follow-up (kit provider): --harness claude --modelo X starts Claude with X,
        # full access as skipped permissions, Claude effort, and the contract names the real model.
        result=json.loads(self.open('A','--harness','claude','--modelo','claude-haiku-5-5').stdout)
        calls=[json.loads(s) for s in (self.root/'herdr.jsonl').read_text().splitlines()]
        start=next(c for c in calls if c[:2]==['agent','start'])
        self.assertEqual(start[start.index('--kind')+1],'claude')
        args=start[start.index('--')+1:]
        self.assertEqual(args[args.index('--model')+1],'claude-haiku-5-5')
        self.assertIn('--dangerously-skip-permissions',args)
        self.assertEqual(args[args.index('--effort')+1],'medium')
        for codex_only in ('--no-daemon','--sandbox','--ask-for-approval'):
            self.assertNotIn(codex_only,args)
        self.assertEqual((result['harness'],result['model']),('claude','claude-haiku-5-5'))
        self.assertEqual(result['state'],'ready')
        self.assertIn('Harness e modelo deste executor: claude · claude-haiku-5-5',
                      Path(result['contract']).read_text())

    def test_codex_remains_default_harness(self):
        # Without --harness or AGENTS line, the kit keeps opening Codex with the Dispatch model.
        result=json.loads(self.open().stdout)
        calls=[json.loads(s) for s in (self.root/'herdr.jsonl').read_text().splitlines()]
        start=next(c for c in calls if c[:2]==['agent','start'])
        self.assertEqual(start[start.index('--kind')+1],'codex')
        self.assertEqual((result['harness'],result['model']),('codex','gpt-6.1-sol'))
        self.assertIn('Harness e modelo deste executor: codex · gpt-6.1-sol',
                      Path(result['contract']).read_text())

    def test_agents_md_harness_line_selects_claude(self):
        # "Harness dos executores: claude" in Dispatch picks Claude; the model still comes from Dispatch.
        (self.repo/'AGENTS.md').write_text('## Dispatch\nBranch de integração: `integration`\n'
            'Harness dos executores: claude\nModelo dos executores: `claude-sonnet-5-5`\n'
            'Esforço dos executores: alto\nPermissões dos executores: full access\n')
        result=json.loads(self.open().stdout)
        self.assertEqual((result['harness'],result['model']),('claude','claude-sonnet-5-5'))
        calls=[json.loads(s) for s in (self.root/'herdr.jsonl').read_text().splitlines()]
        start=next(c for c in calls if c[:2]==['agent','start'])
        self.assertEqual(start[start.index('--kind')+1],'claude')
        self.assertEqual(start[start.index('--effort')+1],'high')

    def test_claude_with_codex_model_is_refused_before_resources(self):
        # A GPT model on Claude would start a broken executor: refuse before worktree or pane.
        self.open('A','--harness','claude',ok=False)
        self.assertFalse((self.repo/'.worktrees/A').exists())
        self.assertFalse((self.root/'herdr.jsonl').exists())

    def test_pronto_recovers_failed_opening_and_preserves_error_history(self):
        # #93 L24,35: a notice proves contract arrival even after failed opening.
        from unittest.mock import patch
        from watchdog_app.leader_kit import mark_notice
        path = self.repo / '.watchdog/executors.json'
        path.parent.mkdir(exist_ok=True)
        record = dict(ticket='A', pane='w9:p1', state='failed', operation='contract',
                      error='old opening', error_history=['earlier'])
        path.write_text(json.dumps(dict(version=1, project=str(self.repo), executors=[record])))
        with patch.dict(os.environ, self.env):
            for event in ('BLOQUEIO', 'pronto'):
                path.write_text(json.dumps(dict(version=1, project=str(self.repo), executors=[record])))
                result = mark_notice(self.repo, pane='w9:p1', ticket='A', event=event, detail='detail')
                self.assertEqual(result['state'], 'ready')
                self.assertIsNone(result['operation'])
                self.assertNotIn('error', result)
                self.assertEqual(result['error_history'], ['earlier', 'old opening'])
                self.assertEqual('blocked' in result, event == 'BLOQUEIO')

    def test_only_positive_contract_receipt_recovers_and_keeps_other_updates(self):
        # #93 L23,34: missing queue files are not proof; receipt consumption is.
        from unittest.mock import patch
        from watchdog_app.leader_kit import executors
        path = self.repo / '.watchdog/executors.json'
        path.parent.mkdir(exist_ok=True)
        receipt = self.repo / '.watchdog/contract-receipt.json'
        receipt.write_text('false')
        (self.root / 'panes.json').write_text(json.dumps([dict(
            pane_id='w9:p1', terminal_id='term1', agent='codex',
            agent_session={'kind': 'id', 'value': 'late-session'})]))
        record = dict(ticket='A', pane='w9:p1', terminal='term1', group='g',
                      state='waiting_contract', operation='contract', session=None,
                      contract_receipt=str(receipt), notes='concurrent update', checks=[{'step': 1}])
        path.write_text(json.dumps(dict(version=1, project=str(self.repo), executors=[record])))
        with patch.dict(os.environ, self.env):
            self.assertEqual(executors(self.repo)['executors'][0]['state'], 'waiting_contract')
            receipt.write_text('true')
            result = executors(self.repo)['executors'][0]
        self.assertEqual(result['state'], 'ready')
        self.assertEqual(result['session'], 'late-session')
        self.assertEqual(result['notes'], 'concurrent update')
        self.assertEqual(result['checks'], [{'step': 1}])
        self.assertEqual(json.loads(path.read_text())['executors'][0]['state'], 'ready')

    def test_wrong_harness_in_pane_fails(self):
        # Pane reports another agent than the one started: opening is not confirmed.
        env=dict(self.env)
        self.env['KIT_FORCE_AGENT']='codex'
        self.open('A','--harness','claude','--modelo','claude-haiku-5-5',ok=False)
        self.env=env
        self.assertEqual(self.records()[0]['state'],'failed')

    def test_later_dependency_uses_same_tab_until_capacity(self):
        # L74, L173: ignoring dependency leva or capacity opens the wrong tab.
        a=json.loads(self.open('A','--capacidade','2').stdout)
        b=json.loads(self.open('B','--depende','A','--capacidade','2').stdout)
        c=json.loads(self.open('C','--depende','A','--capacidade','2').stdout)
        self.assertEqual(a['tab'],b['tab'])
        self.assertNotEqual(a['tab'],c['tab'])
        self.assertEqual(len(self.records()),3)

    def test_uncertain_start_keeps_record_and_does_not_duplicate(self):
        # L72 and L151: an uncertain startup must never silently open a second executor.
        self.env['KIT_FAIL_START']='1'
        self.open(ok=False)
        before=(self.root/'herdr.jsonl').read_text()
        self.open(ok=False)
        self.assertEqual((self.root/'herdr.jsonl').read_text(),before)
        self.assertEqual(self.records()[0]['state'],'failed')
        self.assertTrue(Path(self.records()[0]['worktree']).exists())

    def test_close_preserves_local_metadata_and_records_remote_comment(self):
        # L82, L176: a successful close must update state AND evidence in the copy.
        self.cli('fechar','--issue','9','--copia','docs/issues/9-ticket.md',
                 '--comentario','T8 concluído: commit abc, testes OK')
        copy=(self.repo/'docs/issues/9-ticket.md').read_text()
        self.assertIn('state: closed',copy)
        self.assertIn('parent: 1',copy)
        self.assertIn('T8 concluído: commit abc, testes OK',copy)
        calls=[json.loads(s) for s in (self.root/'gh.jsonl').read_text().splitlines()]
        self.assertEqual([c[1] for c in calls],['view','comment','close','view'])
        self.assertTrue(list((self.repo/'.watchdog/run').glob('*/*comentario*.md')))

    def test_failed_close_does_not_claim_closed_in_copy(self):
        # L176: failing remote close cannot mark local evidence closed.
        self.env['KIT_FAIL_CLOSE']='1'
        result = self.cli('fechar','--issue','9','--copia','docs/issues/9-ticket.md','--comentario','Evidence',ok=False)
        self.assertIn('close failed', result.stderr)
        self.assertIn('state: open',(self.repo/'docs/issues/9-ticket.md').read_text())

    def test_configuration_missing_fails_before_creating_resources(self):
        # L136: model/effort must come from Dispatch, never an invented default.
        (self.repo/'AGENTS.md').write_text('## Dispatch\nBranch de integração: `integration`\n')
        result = self.open(ok=False)
        self.assertIn('Modelo dos executores',result.stderr)
        self.assertFalse((self.root/'herdr.jsonl').exists())
        self.assertFalse((self.repo/'.worktrees/A').exists())

    def test_malformed_copy_is_rejected_before_remote_changes(self):
        # L176: invalid local copy must not close a real issue before failing.
        (self.repo/'docs/issues/9-ticket.md').write_text('number: 9\nNo YAML header\n')
        self.cli('fechar','--issue','9','--copia','docs/issues/9-ticket.md','--comentario','Evidence',ok=False)
        self.assertFalse((self.root/'gh.jsonl').exists())

    def test_concurrent_opens_keep_both_records(self):
        # L72-74, L151: separate CLI processes must not lose executor records.
        common = [str(ROOT/'watchdog'),'kit','abrir','--repo',str(self.repo),
                  '--grupo','group-1','--lider','w9:p0','--workspace','w9','--leva','Theme',
                  '--aceite','docs/issues/9-ticket.md','--spec','docs/spec.md']
        processes = [subprocess.Popen(common+['--ticket',ticket],env=self.env,
                                     stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
                     for ticket in ('A','B')]
        for process in processes:
            out, err = process.communicate(timeout=20)
            self.assertEqual(process.returncode,0,err)
        self.assertEqual({r['ticket'] for r in self.records()},{'A','B'})

    def test_draft_contract_is_not_reported_as_ready(self):
        # L77-80, L151: accepted text without a working turn is not delivery.
        self.env['KIT_FAIL_PROMPT']='1'
        result = self.open(ok=False)
        self.assertIn('agent_prompt_stalled',result.stderr)
        self.assertEqual(self.records()[0]['state'],'failed')
        self.assertEqual(self.records()[0]['operation'],'contract')

    def test_retry_partial_close_does_not_repeat_existing_comment(self):
        # L176 + user correction: retrying a partial close keeps one evidence comment.
        self.env['KIT_FAIL_CLOSE']='1'
        args=('fechar','--issue','9','--copia','docs/issues/9-ticket.md','--comentario','Evidence')
        self.cli(*args,ok=False)
        self.env.pop('KIT_FAIL_CLOSE')
        self.cli(*args)
        remote=json.loads((self.root/'issue.json').read_text())
        self.assertEqual(remote['state'],'CLOSED')
        self.assertEqual([c['body'] for c in remote['comments']],['Evidence'])
        calls=[json.loads(s) for s in (self.root/'gh.jsonl').read_text().splitlines()]
        self.assertEqual(sum(c[:2]==['issue','comment'] for c in calls),1)
        self.assertIn('Evidence',(self.repo/'docs/issues/9-ticket.md').read_text())

    def test_session_available_after_prompt_is_registered(self):
        # L92-93 + user correction: use confirmed session from the working pane.
        self.env['KIT_SESSION_ON_PROMPT']='1'
        result=json.loads(self.open().stdout)
        self.assertEqual(result['session'],'thread1')

    def test_two_dependents_share_overflow_tab_of_their_leva(self):
        # L74: after dependency tab fills, dependents reuse their own live leva.
        a=json.loads(self.open('A','--capacidade','2').stdout)
        self.open('B','--depende','A','--capacidade','2')
        with ThreadPoolExecutor(max_workers=2) as pool:
            pending=[pool.submit(self.open,ticket,'--depende','A','--capacidade','2',
                                 '--leva','Next C D') for ticket in ('C','D')]
            c,d=[json.loads(result.result().stdout) for result in pending]
        self.assertNotEqual(a['tab'],c['tab'])
        self.assertEqual(c['tab'],d['tab'])
        calls=[json.loads(s) for s in (self.root/'herdr.jsonl').read_text().splitlines()]
        self.assertEqual(sum(c[:2]==['tab','create'] for c in calls),2)


if __name__ == '__main__':unittest.main()
