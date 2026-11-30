"""Spec #66 (Solution, steps 1 to 3): wait for an empty composer, paste, Enter, consumed when the composer is empty again."""
import json
import subprocess
import sys
import time
from pane_submission_fixture import SubmissionFixture


class PaneSubmissionTests(SubmissionFixture):
    def test_idle_and_busy_pane_messages_materialize_and_are_consumed_separately(self):
        # Spec #1 L58-59,137,174-175; reported paste+Enter race.
        for agent,status in (('codex','idle'),('codex','working'),('claude','working')):
            with self.subTest(agent=agent,status=status):
                self.state.update(draft='',submitted=[],status=status,agent=agent)
                self.save()
                self.send('T9 pronto\ntexto intacto');self.send('T5 pronto')
                self.assertEqual(self.actual()['submitted'],['T9 pronto\ntexto intacto','T5 pronto'])
                self.assertEqual(self.actual()['draft'],'')
                self.assertFalse(any(c[:2]==['agent','prompt'] for c in self.commands()))
                self.assertEqual(self.actual()['queued'],[])

    def test_human_draft_is_preserved_and_delivery_is_saved_for_later(self):
        # T6 correction: wait instead of deleting/concatenating human input.
        self.state['draft']='rascunho humano\nsegunda linha';self.save()
        self.send('aviso',success=False)
        self.assertEqual(self.actual()['draft'],self.state['draft'])
        self.assertFalse(any(c[0]=='pane' for c in self.commands()))
        self.assertTrue(list((self.root/'xdg/herdr-watchdog/pane-locks').glob('*.pending.json')))

    def test_human_draft_with_placeholder_words_or_prompt_marker_is_preserved(self):
        # T6 correction: neither placeholder words nor a quoted › mean empty input.
        for draft in ('Ask Codex to do anything','humano\n› '):
            with self.subTest(draft=draft):
                for path in (self.root/'xdg/herdr-watchdog/pane-locks').glob('*.pending.json'):path.unlink()
                self.state['draft']=draft;self.save()
                self.send('aviso',success=False)
                self.assertEqual(self.actual()['draft'],draft)

    def test_lock_covers_delayed_consumption_and_both_notices_stay_whole(self):
        # Spec #1 L137,174: release after consumption, not after Enter exit zero.
        self.state['consume_delay']=.3;self.save()
        a=self.start(self.notice('pronto','--commit','abc1234','--testes','12 OK','--resumo','Feito'))
        self.wait_for('paste-started')
        b=self.start(self.notice('BLOQUEIO','--duvida','Qual aceite?'))
        self.finish(a);self.finish(b)
        self.assertEqual(self.actual()['submitted'],[
            '[T6 · painel w11:pE] T6 pronto: commit abc1234, testes 12 OK. Feito',
            '[T6 · painel w11:pE] BLOQUEIO: Qual aceite?'])

    def test_second_notice_is_saved_while_first_delivery_waits(self):
        # Spec #1 L59,174: pending A must not drop B or append B to a draft.
        self.state.update(draft='humano',status='working',wrap=True);self.save()
        def call(text):
            return [sys.executable,'-c',
                'from watchdog_app.pane_delivery import send; import sys; send("w11:p8",sys.argv[1],timeout=.4,background=False)',text]
        one=self.start(call('Aviso A'));two=self.start(call('Aviso B'))
        self.finish(one,success=False);self.finish(two,success=False)
        self.assertFalse(any(c[0]=='pane' for c in self.commands()))
        root=self.root/'xdg/herdr-watchdog/pane-locks'
        pending=list(root.glob('*.pending.json'))[0]
        queued=list(root.glob('*.queued.*.json'))
        self.assertEqual(len(queued),1)
        a=self.start([sys.executable,'-m','watchdog_app.pane_delivery','resume',str(pending)])
        b=self.start([sys.executable,'-m','watchdog_app.pane_delivery','resume',str(queued[0])])
        time.sleep(.15)
        current=self.actual();self.assertEqual(current['draft'],'humano')
        current['draft']='';p=self.root/'state-new.json';p.write_text(json.dumps(current));p.replace(self.root/'state.json')
        self.finish(a);self.finish(b)
        self.assertCountEqual(self.actual()['submitted'],['Aviso A','Aviso B'])

    def test_saved_waiter_delivers_after_human_finishes_without_repaste_or_resend(self):
        # T6 correction: durable waiting with a background worker, no caller retry.
        self.state['draft']='humano';self.save()
        self.send('Aviso salvo',success=False)
        pending=list((self.root/'xdg/herdr-watchdog/pane-locks').glob('*.pending.json'))[0]
        worker=self.start([sys.executable,'-m','watchdog_app.pane_delivery','resume',str(pending)])
        time.sleep(.15)
        current=self.actual();self.assertEqual(current['draft'],'humano')
        current['draft']='';(self.root/'state.json').write_text(json.dumps(current))
        self.finish(worker)
        self.assertEqual(self.actual()['submitted'],['Aviso salvo'])
        self.assertEqual(len([c for c in self.commands() if c[:2]==['pane','send-text']]),1)

    def test_a_held_delivery_closes_by_itself_and_runs_the_confirm_callback(self):
        # spec #66, Solution step 4 and story 11 (bug #32, criteria 1 and 2): the text stays in the composer after
        # the Enter retries, the delivery is held, nothing else is typed, and when the composer empties it closes
        # as consumed and the meta is written to the group.
        meta = self.root / 'meta.json'
        meta.write_text(json.dumps({'goal': None}))
        self.state.update(stall=True);self.save()  # the fixture's Enter leaves the text in the composer
        code = ('from watchdog_app.pane_delivery import send, DeliveryPending; import sys\n'
                'callback=dict(path=sys.argv[1], expected={"goal": None}, value={"goal": "gravada"})\n'
                'try:\n send("w11:p8","meta longa",timeout=20,background=False,on_confirm=callback)\n'
                'except DeliveryPending as error: print(error)\n')
        p = self.start([sys.executable, '-c', code, str(meta)])
        out, err = p.communicate(timeout=30)
        self.assertEqual(p.returncode, 0, err)
        self.assertIn('Entrega parada', out)
        keys = self.actual()['keys']
        self.assertEqual(keys, ['enter'] * 3)
        pending = list((self.root/'xdg/herdr-watchdog/pane-locks').glob('*.pending.json'))[0]
        self.assertEqual(json.loads(pending.read_text())['phase'], 'held')
        self.assertEqual(json.loads(meta.read_text()), {'goal': None}, 'not written while the text is in the composer')
        current = self.actual();current.update(draft='', stall=False);(self.root/'state.json').write_text(json.dumps(current))
        self.finish(self.start([sys.executable, '-m', 'watchdog_app.pane_delivery', 'watch', str(pending)]))
        self.assertFalse(pending.exists())
        self.assertEqual(json.loads(meta.read_text()), {'goal': 'gravada'})
        self.assertEqual(len([c for c in self.commands() if c[:2] == ['pane', 'send-text']]), 1, 'never pasted twice')
        self.assertEqual(self.actual()['keys'], ['enter'] * 3, 'closing types nothing')
