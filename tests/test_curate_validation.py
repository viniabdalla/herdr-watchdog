from dataclasses import asdict, replace
import json
from pathlib import Path
import tempfile
import os
import unittest
from types import SimpleNamespace
from unittest.mock import patch
from test_actions import FakeBinding
from watchdog_app import curate
from watchdog_app.todo import Snapshot
from watchdog_app.todo_format import render
ID='9f4cdfb9-3b30-4d69-a178-aa3ff61301a6'
class CuratorValidationTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.addCleanup(self.tmp.cleanup);self.repo=Path(self.tmp.name)
        env=patch.dict(os.environ,{'WATCHDOG_STATE_DIR':str(self.repo/'state'),'XDG_STATE_HOME':str(self.repo/'xdg'),'XDG_RUNTIME_DIR':str(self.repo/'runtime')});env.start();self.addCleanup(env.stop)
        (self.repo/'TODO.md').write_text('---\nwatchdog_todo: 1\n---\n## Next\n'+render('Colors',dict(id=ID,summary='Colors',origin='pedido-humano',execution='Details',acceptance='Verify colors')))
        self.snap=Snapshot.read(self.repo);self.log=self.repo/'real-selected.jsonl'
        self.binding=FakeBinding(history=str(self.log));self.session=SimpleNamespace(repo=self.repo,binding=self.binding,verify=lambda:None)
        self.reply('Colors implemented and tests passed.')
    def reply(self,text):self.log.write_text(json.dumps(dict(type='event_msg',payload=dict(type='task_complete',turn_id='t',last_agent_message=text)))+'\n')
    def output(self,quote):return dict(done=[dict(id=ID,evidence=quote)],blocked=[],add=[])
    def test_replay_is_labelled_and_never_calls_model_or_changes_task_before_selection(self):
        with patch.object(curate,'ask_codex',side_effect=AssertionError('no model')):
            result=curate.validate_existing(self.session,self.snap,self.output('Colors implemented and tests passed.'))
        self.assertEqual(result['observation'],'bounded-replay; no curator model invoked')
        self.assertEqual((self.repo/'TODO.md').read_bytes(),self.snap.raw)
        curate.apply_review(self.session,self.snap,result,set())
        self.assertEqual((self.repo/'TODO.md').read_bytes(),self.snap.raw)
        self.assertTrue(curate.apply_review(self.session,self.snap,result,{0}).tasks[0].done)
    def test_unsupported_and_contradicted_completion_withheld(self):
        for text in ['Colors still pending.','Colors implemented. Colors are not done.','Colors partially implemented.','Unrelated feature implemented.','Colors não concluído.','Colors implemented. Colors remains unfinished.']:
            result=curate.validate_proposals(self.output(text),self.snap,text)
            self.assertFalse(result['actions'],text);self.assertTrue(result['rejected'])
    def test_recipient_stale_source_and_partial_refused(self):
        result=curate.validate_existing(self.session,self.snap,self.output('Colors implemented and tests passed.'))
        self.session.binding=replace(self.binding,session='different')
        with self.assertRaises(RuntimeError):curate.apply_review(self.session,self.snap,result,{0})
        self.session.binding=self.binding
        with self.log.open('a') as f:f.write('{"type":')
        with self.assertRaises(RuntimeError):curate.apply_review(self.session,self.snap,result,{0})
        with self.assertRaises(RuntimeError):curate.validate_existing(self.session,self.snap,self.output('Colors implemented and tests passed.'))
    def test_duplicate_proposals_and_blocking_without_impediment_withheld(self):
        raw=self.output('Colors implemented and tests passed.');raw['done']*=2
        self.assertFalse(curate.validate_proposals(raw,self.snap,'Colors implemented and tests passed.')['actions'])
        raw=dict(done=[],blocked=[dict(id=ID,reason='Waiting',evidence='Colors are next.')],add=[])
        self.assertFalse(curate.validate_proposals(raw,self.snap,'Colors are next.')['actions'])

    def test_bound_conversation_cannot_apply_other_project_snapshot(self):
        self.session.repo=self.repo/'another-project'
        with self.assertRaises(RuntimeError):
            curate.validate_existing(self.session,self.snap,self.output('Colors implemented and tests passed.'))

    def test_qa_literal_counterexamples_and_uncertain_completion_are_withheld(self):
        cases=[
            'Colors tests passed, but the implementation does not work.',
            'Colors implemented. Ainda falta verificar o aceite.',
            'Colors tests passed for another project; this task has not been started.',
            'Colors implemented. Aguardando ajuda para commit.',
            'Colors concluído. Aguardando aceite do usuário.',
            'Colors implementado. Não funciona.',
            'Colors implementado. O aceite ainda não foi verificado.',
            'Colors tests passed.',
            'Colors works.',
            'Colors completed tests.',
            'Completed task: Colors dashboard.',
            'Complete task: Colors.',
            'Colors implemented. Waiting for help committing the changes.',
            'Colors implementado em outro projeto.',
            'Colors implemented. Acceptance verification remains.',
        ]
        for text in cases:
            with self.subTest(reply=text):
                result=curate.validate_proposals(self.output(text),self.snap,text)
                self.assertEqual(result['actions'],[])
                self.assertTrue(result['rejected'])

    def test_apply_revalidates_old_or_tampered_proposal_against_full_reply(self):
        for text in [
            'Colors tests passed, but the implementation does not work.',
            'Colors implemented. Ainda falta verificar o aceite.',
            'Colors tests passed for another project; this task has not been started.',
            'Colors implemented. Aguardando ajuda para commit/aceite.',
        ]:
            with self.subTest(reply=text):
                (self.repo/'TODO.md').write_bytes(self.snap.raw)
                self.reply(text)
                quote=text.split('.')[0]+'.' if '. ' in text else text
                raw=self.output(quote)
                result=curate.validate_existing(self.session,self.snap,raw)
                # Mimic a cached action produced by the previous permissive filter.
                result['actions']=[dict(kind='done',id=ID,evidence=quote)]
                with self.assertRaises(RuntimeError):
                    curate.apply_review(self.session,self.snap,result,{0})
                self.assertEqual((self.repo/'TODO.md').read_bytes(),self.snap.raw)

    def test_completion_requires_full_task_identity_not_a_shared_word(self):
        raw=self.snap.raw.replace(b'- [ ] Colors',b'- [ ] Colors dashboard')
        snapshot=Snapshot.parse(self.repo,raw)
        result=curate.validate_proposals(self.output('Colors implemented.'),snapshot,'Colors implemented.')
        self.assertFalse(result['actions']);self.assertTrue(result['rejected'])
        result=curate.validate_proposals(self.output('Colors dashboard is complete.'),snapshot,'Colors dashboard is complete.')
        self.assertEqual(len(result['actions']),1)

    def test_affirmative_task_completion_in_supported_formats_and_native_sources(self):
        for version in (0,1):
            for kind in ('codex','claude'):
                for quote in ('Colors implemented and tests passed.', 'Colors is complete.',
                              'Colors concluído e aceite verificado.', 'Colors finalizado.',
                              'Completed task: Colors.'):
                    with self.subTest(version=version,kind=kind,quote=quote):
                        raw=self.snap.raw if version else b'## Next\n- [ ] Colors\n'
                        (self.repo/'TODO.md').write_bytes(raw);snapshot=Snapshot.read(self.repo)
                        key=snapshot.tasks[0].id
                        if kind=='codex':self.reply(quote)
                        else:
                            self.log.write_text(json.dumps(dict(type='assistant',message=dict(id='m',stop_reason='end_turn',content=[dict(type='text',text=quote)])))+'\n')
                        self.session.binding=replace(self.binding,kind=kind)
                        output=dict(done=[dict(id=key,evidence=quote)],blocked=[],add=[])
                        result=curate.validate_existing(self.session,snapshot,output)
                        self.assertEqual(len(result['actions']),1,result['rejected'])
                        self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)
                        self.assertTrue(curate.apply_review(self.session,snapshot,result,{0}).tasks[0].done)

    def test_qa_cases_are_revalidated_in_both_todo_and_transcript_formats(self):
        replies=[
            'Colors tests passed, but the implementation does not work.',
            'Colors implemented. Ainda falta verificar o aceite.',
            'Colors tests passed for another project; this task has not been started.',
            'Colors implemented. Aguardando ajuda para commit/aceite.',
        ]
        for version in (0,1):
            for kind in ('codex','claude'):
                for text in replies:
                    with self.subTest(version=version,kind=kind,reply=text):
                        raw=self.snap.raw if version else b'## Next\n- [ ] Colors\n'
                        (self.repo/'TODO.md').write_bytes(raw);snapshot=Snapshot.read(self.repo)
                        key=snapshot.tasks[0].id
                        self.session.binding=replace(self.binding,kind=kind)
                        if kind=='codex':self.reply(text)
                        else:
                            self.log.write_text(json.dumps(dict(type='assistant',message=dict(id='m',stop_reason='end_turn',content=[dict(type='text',text=text)])))+'\n')
                        output=dict(done=[dict(id=key,evidence=text)],blocked=[],add=[])
                        result=curate.validate_existing(self.session,snapshot,output)
                        self.assertFalse(result['actions']);self.assertTrue(result['rejected'])
                        result['actions']=[dict(kind='done',id=key,evidence=text)]
                        with self.assertRaises(RuntimeError):curate.apply_review(self.session,snapshot,result,{0})
                        self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)

    def test_exact_uuid_can_identify_affirmative_completion(self):
        text='Task '+ID+' is complete.'
        self.reply(text);result=curate.validate_existing(self.session,self.snap,self.output(text))
        self.assertEqual(len(result['actions']),1,result['rejected'])
        self.assertTrue(curate.apply_review(self.session,self.snap,result,{0}).tasks[0].done)

    def test_blocking_qa_cases_and_fabricated_reasons_are_withheld_on_all_paths(self):
        cases=[
            ('Colors is not blocked.','Waiting for credentials'),
            ('Deployment is blocked because credentials expired.','Waiting for credentials'),
            ('Colors is blocked. Colors is no longer blocked; access restored.','Waiting for credentials'),
            ('Colors is blocked because credentials expired.','Waiting for approval'),
            ('Colors is blocked because credentials expired. Access restored.','credentials expired'),
            ('Colors não está bloqueado.','credenciais expiradas'),
            ('Colors is blocked because credentials are not expired.','credentials are not expired'),
            ('Colors is blocked because credentials expired. This blocker has been cleared.','credentials expired'),
            ('Colors is blocked because credentials expired. Approval granted.','credentials expired'),
            ('Colors está bloqueado porque as credenciais expiraram. Bloqueio resolvido.','as credenciais expiraram'),
        ]
        for version in (0,1):
            for text,reason in cases:
                with self.subTest(version=version,reply=text,reason=reason):
                    raw=self.snap.raw if version else b'## Next\n- [ ] Colors\n'
                    (self.repo/'TODO.md').write_bytes(raw);snapshot=Snapshot.read(self.repo);key=snapshot.tasks[0].id
                    self.reply(text)
                    output=dict(done=[],blocked=[dict(id=key,reason=reason,evidence=text)],add=[])
                    direct=curate.validate_proposals(output,snapshot,text)
                    self.assertEqual(direct['actions'],[]);self.assertTrue(direct['rejected'])
                    result=curate.validate_existing(self.session,snapshot,output)
                    self.assertFalse(result['actions'])
                    result['actions']=[dict(kind='blocked',id=key,reason=reason,evidence=text)]
                    with self.assertRaises(RuntimeError):curate.apply_review(self.session,snapshot,result,{0})
                    self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)

    def test_blocking_current_specific_impediment_with_literal_reason_in_pt_and_en(self):
        cases=[
            ('Colors is blocked because credentials expired.','credentials expired'),
            ('Colors cannot run because login expired.','login expired'),
            ('Colors está bloqueado porque as credenciais expiraram.','as credenciais expiraram'),
            ('Colors não consegue prosseguir porque o acesso foi negado.','o acesso foi negado'),
            ('Task '+ID+' is blocked because credentials are missing.','credentials are missing'),
        ]
        for version in (0,1):
            for text,reason in cases:
                with self.subTest(version=version,reply=text):
                    raw=self.snap.raw if version else b'## Next\n- [ ] Colors\n'
                    (self.repo/'TODO.md').write_bytes(raw);snapshot=Snapshot.read(self.repo);key=snapshot.tasks[0].id
                    # Version 0 has a snapshot identity rather than the v1 UUID.
                    text=text.replace(ID,key);self.reply(text)
                    output=dict(done=[],blocked=[dict(id=key,reason=reason,evidence=text)],add=[])
                    result=curate.validate_existing(self.session,snapshot,output)
                    self.assertEqual(len(result['actions']),1,result['rejected'])
                    self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)
                    curate.apply_review(self.session,snapshot,result,set())
                    self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)
                    self.assertEqual(curate.apply_review(self.session,snapshot,result,{0}).tasks[0].section,'Blocked')

    def test_apply_rejects_adulterated_block_reason_and_unquoted_resolution(self):
        for source,quote,reason in [
            ('Colors is blocked because credentials expired.', 'Colors is blocked because credentials expired.', 'Waiting for approval'),
            ('Colors is blocked because credentials expired. Access restored.', 'Colors is blocked because credentials expired.', 'credentials expired'),
        ]:
            with self.subTest(source=source,reason=reason):
                (self.repo/'TODO.md').write_bytes(self.snap.raw);self.reply(source)
                output=dict(done=[],blocked=[dict(id=ID,reason=reason,evidence=quote)],add=[])
                result=curate.validate_existing(self.session,self.snap,output)
                result['actions']=[dict(kind='blocked',id=ID,reason=reason,evidence=quote)]
                with self.assertRaises(RuntimeError):curate.apply_review(self.session,self.snap,result,{0})
                self.assertEqual((self.repo/'TODO.md').read_bytes(),self.snap.raw)

    def test_blocker_gate_with_claude_and_codex_records_in_both_todo_formats(self):
        for version in (0,1):
            for kind in ('codex','claude'):
                for resolved in (False,True):
                    with self.subTest(version=version,kind=kind,resolved=resolved):
                        raw=self.snap.raw if version else b'## Next\n- [ ] Colors\n'
                        (self.repo/'TODO.md').write_bytes(raw);snapshot=Snapshot.read(self.repo);key=snapshot.tasks[0].id
                        quote='Colors is blocked because credentials expired.'
                        text=quote+(' Access restored.' if resolved else '')
                        self.session.binding=replace(self.binding,kind=kind)
                        if kind=='codex':self.reply(text)
                        else:self.log.write_text(json.dumps(dict(type='assistant',message=dict(id='m',stop_reason='end_turn',content=[dict(type='text',text=text)])))+'\n')
                        output=dict(done=[],blocked=[dict(id=key,reason='credentials expired',evidence=quote)],add=[])
                        result=curate.validate_existing(self.session,snapshot,output)
                        self.assertEqual(len(result['actions']),0 if resolved else 1,result['rejected'])
                        if resolved:
                            result['actions']=[dict(kind='blocked',id=key,reason='credentials expired',evidence=quote)]
                            with self.assertRaises(RuntimeError):curate.apply_review(self.session,snapshot,result,{0})
                            self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)
                        else:self.assertEqual(curate.apply_review(self.session,snapshot,result,{0}).tasks[0].section,'Blocked')

    def causal_fixture(self, version, kind, cause):
        raw=self.snap.raw if version else b'## Next\n- [ ] Colors\n'
        (self.repo/'TODO.md').write_bytes(raw);snapshot=Snapshot.read(self.repo)
        self.session.binding=replace(self.binding,kind=kind)
        text='Colors is blocked because '+cause+'.'
        if kind=='codex':self.reply(text)
        else:self.log.write_text(json.dumps(dict(type='assistant',message=dict(id='cause',stop_reason='end_turn',content=[dict(type='text',text=text)])))+'\n')
        output=dict(done=[],blocked=[dict(id=snapshot.tasks[0].id,reason=cause,evidence=text)],add=[])
        return snapshot,output,text

    def test_causal_negations_and_ambiguity_are_uncertain_across_all_validation_paths(self):
        causes=(
            'credentials never expired', 'no permission is required',
            'credentials are not expired', "credentials aren't missing", 'credentials isnt missing',
            'credentials are never missing', 'access was never denied', 'permission is not required',
            'approval is not required', 'no approval is required', 'approval is never missing',
            'missing approval is not a blocker', 'credentials expired maybe', 'permission', 'approval',
            'credenciais nunca expiraram', 'credenciais nao expiraram', 'nenhuma permissao e necessaria',
            'permissao desnecessaria', 'aprovacao nao e necessaria', 'acesso nunca foi negado',
            'credenciais nao estao faltando', 'nao falta acesso', 'nenhuma aprovacao esta pendente',
            'no access is needed', 'not no access', 'sem acesso e desnecessario',
        )
        for version in (0,1):
            for kind in ('codex','claude'):
                for path in ('direct','existing','apply'):
                    for cause in causes:
                        with self.subTest(version=version,kind=kind,path=path,cause=cause):
                            snapshot,output,text=self.causal_fixture(version,kind,cause)
                            if path=='direct':
                                result=curate.validate_proposals(output,snapshot,text)
                                self.assertFalse(result['actions']);self.assertTrue(result['rejected'])
                            else:
                                result=curate.validate_existing(self.session,snapshot,output)
                                if path=='existing':
                                    self.assertFalse(result['actions']);self.assertTrue(result['rejected'])
                                else:
                                    result['actions']=[dict(kind='blocked',id=snapshot.tasks[0].id,reason=cause,evidence=text)]
                                    with self.assertRaises(RuntimeError):curate.apply_review(self.session,snapshot,result,{0})
                            self.assertEqual((self.repo/'TODO.md').read_bytes(),snapshot.raw)

    def test_affirmative_causal_forms_including_access_absence_still_require_confirmation(self):
        causes=('credentials expired', 'credentials are missing', 'access is denied',
                'permission is required', 'approval is pending', 'no access',
                'as credenciais expiraram', 'o acesso foi negado', 'permissao necessaria',
                'aprovacao pendente', 'sem acesso', 'faltam credenciais',
                'waiting for approval', 'missing credentials')
        for version in (0,1):
            for kind in ('codex','claude'):
                for cause in causes:
                    with self.subTest(version=version,kind=kind,cause=cause):
                        snapshot,output,text=self.causal_fixture(version,kind,cause)
                        direct=curate.validate_proposals(output,snapshot,text)
                        self.assertEqual(len(direct['actions']),1,direct['rejected'])
                        result=curate.validate_existing(self.session,snapshot,output)
                        self.assertEqual(len(result['actions']),1,result['rejected'])
                        self.assertEqual((self.repo/'TODO.md').read_bytes(),snapshot.raw)
                        curate.apply_review(self.session,snapshot,result,set())
                        self.assertEqual((self.repo/'TODO.md').read_bytes(),snapshot.raw)
                        self.assertEqual(curate.apply_review(self.session,snapshot,result,{0}).tasks[0].section,'Blocked')

    def test_negated_or_unknown_supplemental_cause_cannot_hide_outside_selected_quote(self):
        tails=(' Credentials never expired.', ' No permission is required.',
               ' Credenciais nunca expiraram.', ' Access is not needed.',
               '; no permission is required.')
        for version in (0,1):
            for kind in ('codex','claude'):
                for path in ('direct','existing','apply'):
                    for tail in tails:
                        with self.subTest(version=version,kind=kind,path=path,tail=tail):
                            snapshot,output,quote=self.causal_fixture(version,kind,'credentials expired')
                            text=quote[:-1]+tail if tail.startswith(';') else quote+tail
                            if kind=='codex':self.reply(text)
                            else:self.log.write_text(json.dumps(dict(type='assistant',message=dict(id='tail',stop_reason='end_turn',content=[dict(type='text',text=text)])))+'\n')
                            if tail.startswith(';'):
                                output['blocked'][0]['evidence']=text
                            if path=='direct':
                                self.assertFalse(curate.validate_proposals(output,snapshot,text)['actions'])
                            else:
                                result=curate.validate_existing(self.session,snapshot,output)
                                if path=='existing':self.assertFalse(result['actions'])
                                else:
                                    result['actions']=[dict(kind='blocked',id=snapshot.tasks[0].id,reason='credentials expired',evidence=output['blocked'][0]['evidence'])]
                                    with self.assertRaises(RuntimeError):curate.apply_review(self.session,snapshot,result,{0})
                            self.assertEqual((self.repo/'TODO.md').read_bytes(),snapshot.raw)

    def test_unknown_or_negated_blocker_predicates_do_not_supply_affirmative_support(self):
        for text in ('Colors cannot not run because credentials expired.',
                     'Colors cannot fail because credentials expired.',
                     'Colors is blockedby credentials expired.',
                     'Colors is blocked becausex credentials expired.'):
            with self.subTest(reply=text):
                self.reply(text)
                output=dict(done=[],blocked=[dict(id=ID,reason='credentials expired',evidence=text)],add=[])
                self.assertFalse(curate.validate_proposals(output,self.snap,text)['actions'])

    def reply_record(self, kind, text, turn='admission'):
        if kind=='codex':
            return dict(type='event_msg',payload=dict(type='task_complete',turn_id=turn,last_agent_message=text))
        return dict(type='assistant',message=dict(id=turn,stop_reason='end_turn',content=[dict(type='text',text=text)]))

    def test_normalized_reply_character_boundaries_preserve_complete_multibyte_text(self):
        limit=12000
        for kind in ('codex','claude'):
            for delta in (-1,0,1):
                for unit in ('é','🌞'):
                    with self.subTest(kind=kind,delta=delta,unit=unit):
                        prefix='Colors is complete.\n'
                        text=prefix+unit*(limit+delta-len(prefix))
                        raw='**Colors is complete.**\r\n'+text[len(prefix):]
                        normalized=curate.normalize_reply(raw)
                        self.assertEqual(len(normalized),limit+delta)
                        self.assertGreater(len(normalized.encode()),limit)
                        self.session.binding=replace(self.binding,kind=kind)
                        self.log.write_text(json.dumps(self.reply_record(kind,raw))+'\n')
                        if delta<=0:
                            self.assertEqual(curate.latest_reply(self.session.binding)['text'],normalized)
                            self.assertEqual(len(curate.validate_proposals(self.output('Colors is complete.'),self.snap,normalized)['actions']),1)
                            self.assertEqual(len(curate.validate_existing(self.session,self.snap,self.output('Colors is complete.'))['actions']),1)
                        else:
                            with self.assertRaisesRegex(RuntimeError,'12000'):curate.latest_reply(self.session.binding)
                            with self.assertRaisesRegex(RuntimeError,'12000'):curate.validate_proposals(self.output('Colors is complete.'),self.snap,normalized)
                            with self.assertRaisesRegex(RuntimeError,'12000'):curate.validate_existing(self.session,self.snap,self.output('Colors is complete.'))
                        self.assertEqual((self.repo/'TODO.md').read_bytes(),self.snap.raw)

    def test_oversize_latest_response_never_falls_back_and_does_not_poison_a_later_small_reply(self):
        for kind in ('codex','claude'):
            with self.subTest(kind=kind):
                self.session.binding=replace(self.binding,kind=kind)
                old=self.reply_record(kind,'Colors is complete.','old')
                huge=self.reply_record(kind,'Not complete.\n'+' '*12000+'\nColors is complete.','huge')
                self.log.write_text(json.dumps(old)+'\n'+json.dumps(huge)+'\n')
                with self.assertRaisesRegex(RuntimeError,'12000'):curate.latest_reply(self.session.binding)
                with self.log.open('a') as f:f.write(json.dumps(self.reply_record(kind,'Colors is complete.','new'))+'\n')
                self.assertEqual(curate.latest_reply(self.session.binding)['id'],'new')

    def test_oversize_contrary_prefix_refused_before_direct_replay_model_or_apply(self):
        import threading
        for version in (0,1):
            for kind in ('codex','claude'):
                for action in ('done','blocked'):
                    for path in ('direct','latest','existing','review','apply','tampered_apply'):
                        with self.subTest(version=version,kind=kind,action=action,path=path):
                            raw=self.snap.raw if version else b'## Next\n- [ ] Colors\n'
                            (self.repo/'TODO.md').write_bytes(raw);snapshot=Snapshot.read(self.repo);key=snapshot.tasks[0].id
                            self.session.binding=replace(self.binding,kind=kind)
                            quote='Colors is complete.' if action=='done' else 'Colors is blocked because credentials expired.'
                            output=dict(done=[],blocked=[],add=[])
                            output[action]=[dict(id=key,evidence=quote)]
                            if action=='blocked':output[action][0]['reason']='credentials expired'
                            self.log.write_text(json.dumps(self.reply_record(kind,quote,'old'))+'\n')
                            old_result=curate.validate_existing(self.session,snapshot,output)
                            prefix='Colors is not done.' if action=='done' else 'Colors is not blocked.'
                            text=prefix+'\n'+' '*12000+'\n'+quote
                            with self.log.open('a') as f:f.write(json.dumps(self.reply_record(kind,text,'oversized'))+'\n')
                            if path=='direct':
                                with self.assertRaisesRegex(RuntimeError,'12000'):curate.validate_proposals(output,snapshot,text)
                            elif path=='latest':
                                with self.assertRaisesRegex(RuntimeError,'12000'):curate.latest_reply(self.session.binding)
                            elif path=='existing':
                                with self.assertRaisesRegex(RuntimeError,'12000'):curate.validate_existing(self.session,snapshot,output)
                            elif path=='review':
                                with patch.object(curate,'ask_codex',side_effect=AssertionError('model must not be called')):
                                    with self.assertRaisesRegex(RuntimeError,'12000'):curate.review(self.session,snapshot,threading.Event())
                            else:
                                if path=='tampered_apply':old_result['context']=curate.source_context(self.session,snapshot)
                                with self.assertRaises(RuntimeError):curate.apply_review(self.session,snapshot,old_result,{0})
                            self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)

    def test_incomplete_normalization_or_transcript_context_is_not_admitted(self):
        for kind in ('codex','claude'):
            with self.subTest(kind=kind,case='unclosed-normalization-fence'):
                self.session.binding=replace(self.binding,kind=kind)
                text='Colors is complete.\n```text\nColors is not done.'
                self.log.write_text(json.dumps(self.reply_record(kind,text))+'\n')
                with self.assertRaises(RuntimeError):curate.latest_reply(self.session.binding)
                with self.assertRaises(RuntimeError):curate.normalize_reply(text)
            with self.subTest(kind=kind,case='completed-record-exceeds-bounded-tail'):
                self.session.binding=replace(self.binding,kind=kind)
                old=self.reply_record(kind,'Colors is complete.','old')
                giant=self.reply_record(kind,' '* (4*1024*1024+1)+'Colors is complete.','giant')
                self.log.write_text(json.dumps(old)+'\n'+json.dumps(giant)+'\n')
                with self.assertRaises(RuntimeError):curate.latest_reply(self.session.binding)

    def test_review_and_apply_admission_boundaries_in_both_formats_and_actions(self):
        import threading
        for version in (0,1):
            for kind in ('codex','claude'):
                for action in ('done','blocked'):
                    for delta in (-1,0,1):
                        with self.subTest(version=version,kind=kind,action=action,delta=delta):
                            raw=self.snap.raw if version else b'## Next\n- [ ] Colors\n'
                            (self.repo/'TODO.md').write_bytes(raw);snapshot=Snapshot.read(self.repo);key=snapshot.tasks[0].id
                            self.session.binding=replace(self.binding,kind=kind)
                            quote='Colors is complete.' if action=='done' else 'Colors is blocked because credentials expired.'
                            output=dict(done=[],blocked=[],add=[]);output[action]=[dict(id=key,evidence=quote)]
                            if action=='blocked':output[action][0]['reason']='credentials expired'
                            self.log.write_text(json.dumps(self.reply_record(kind,quote,'old'))+'\n')
                            old=curate.validate_existing(self.session,snapshot,output)
                            text=quote+' '*(12000+delta-len(quote))
                            self.log.write_text(json.dumps(self.reply_record(kind,text,'boundary'))+'\n')
                            if delta<=0:
                                with patch.object(curate,'ask_codex',return_value=output) as model:
                                    result=curate.review(self.session,snapshot,threading.Event(),force=True)
                                self.assertEqual(model.call_args.args[0]['reply'],text)
                                self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)
                                after=curate.apply_review(self.session,snapshot,result,{0})
                                self.assertEqual(after.tasks[0].section,'Done' if action=='done' else 'Blocked')
                            else:
                                with patch.object(curate,'ask_codex',side_effect=AssertionError('no model for oversized reply')):
                                    with self.assertRaisesRegex(RuntimeError,'12000'):
                                        curate.review(self.session,snapshot,threading.Event())
                                old['context']=curate.source_context(self.session,snapshot)
                                with self.assertRaisesRegex(RuntimeError,'12000'):curate.apply_review(self.session,snapshot,old,{0})
                                self.assertEqual((self.repo/'TODO.md').read_bytes(),raw)

    def test_tasks_ui_surfaces_oversize_reason_without_starting_review_or_changing_todo(self):
        from watchdog_app.tasks_ui import TasksUI
        self.reply('Colors is complete.\n'+'é'*12000)
        self.session.file = self.repo/'binding.json'
        self.session.successor_file=lambda:None
        clean=SimpleNamespace(operation=None,poll=lambda binding:None)
        with patch('watchdog_app.tasks_ui.colors',return_value={}), \
             patch('watchdog_app.tasks_ui.Controller',return_value=clean), \
             patch('watchdog_app.tasks_ui.Session.for_panel',return_value=self.session):
            ui=TasksUI(None,self.repo,self.repo/'binding.json')
            with patch.object(ui.job,'start',side_effect=AssertionError('UI must not start review')):
                ui.refresh()
        self.assertIn('12000',ui.review_status);self.assertIn('unavailable',ui.review_status)
        self.assertIsNone(ui.result);self.assertFalse(ui.job.running)
        self.assertEqual((self.repo/'TODO.md').read_bytes(),self.snap.raw)
