"""T43 (#68): a delivery asks the composer one question, "is it empty?" (spec #66, "Solution").

Black box through `watchdog aviso`, with the Herdr double serving the composer screens. Every case runs
the Python reference and the subject (`WATCHDOG_BIN`) side by side and compares stdout, stderr, exit
code, state files and the Herdr mutations, as the parity suite does. Each test names the line of spec #66
that requires it."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import unittest

import test_parity as tp
from test_parity import BLOCKED, BLOCKED_TEXT, PYTHON_PATH, READY, READY_TEXT, ROOT, observe_aviso, verbs

FIXTURES = ROOT / 'tests' / 'fixtures' / 'composer'
LOCKS = 'state/herdr-watchdog/pane-locks'


class EmptyComposerTests(unittest.TestCase):
    twin = tp.AvisoParityTests.twin
    plain = tp.AvisoParityTests.__dict__['plain']

    def records(self, seen, kind):
        return [name for name in seen['files'] if 'archived-deliveries' not in name
                and name.endswith('.json') and ('.' + kind + '.') in name]

    def scenario(self, **pane):
        def run(box, binary):
            box.herdr.update_pane('w1:p1', **pane)
            p = box.run(binary, READY)
            box.reap()
            return observe_aviso(box, p)
        return run

    # -- Acceptance 1: the four screens that stalled today end consumed --------------------------------
    def test_the_four_screens_that_stalled_end_consumed_with_one_paste_and_one_enter(self):
        # spec #66, Problem Statement: "um texto longo quebrado em várias linhas, um espaço especial depois
        # do marcador do prompt, uma colagem longa que o Claude mostra como `[Pasted text #N]`, e um comando
        # de barra que foi lido como compositor vazio"; Solution step 2: "Cola o texto e dá Enter, sem ler".
        screens = dict(
            wrapped_long_text=dict(agent='claude', style='claude', wrap=30),
            no_break_space_after_the_marker=dict(agent='claude', style='claude', nbsp=True),
            pasted_text_label=dict(agent='claude', style='claude', collapsed=True),
            read_as_empty_right_after_the_paste=dict(agent='claude', style='claude', render_delay_reads=4),
            codex_wrapped=dict(agent='codex', wrap=30),
        )
        for name, pane in screens.items():
            with self.subTest(screen=name):
                seen = self.twin(self.scenario(**pane))
                self.assertEqual((seen['code'], seen['stderr']), (0, ''))
                self.assertEqual(seen['submitted'], [READY_TEXT])
                self.assertEqual(seen['calls'], [['pane', 'send-text', 'w1:p1', READY_TEXT],
                                                 ['pane', 'send-keys', 'w1:p1', 'Enter']])
                self.assertEqual(self.records(seen, 'pending') + self.records(seen, 'queued'), [])

    # -- Acceptance 3: unknown receives no paste -------------------------------------------------------
    def test_a_screen_answered_as_unknown_receives_no_paste(self):
        # spec #66, story 40: "'não sei' conta como ocupado antes de colar, para que uma tela desconhecida
        # (diálogo de permissão, tela de confiança, pane curto demais) nunca receba texto".
        for capture in ('claude-permission.txt', 'claude-trust.txt', 'claude-short.txt'):
            with self.subTest(capture=capture):
                def run(box, binary):
                    text = (FIXTURES / capture).read_text()
                    box.herdr.set_raw_screen('w1:p1', text=text, ansi=text)
                    p = box.start(binary, READY)
                    time.sleep(2)
                    self.assertIsNone(p.poll(), 'still waiting, not failed')
                    p.kill()
                    p.communicate()
                    box.reap()
                    return observe_aviso(box)
                seen = self.twin(run)
                self.assertEqual(verbs(seen), [])
                self.assertEqual(seen['submitted'], [])

    # -- Acceptance 4: stays in the composer -> held -> closes by itself -----------------------------------
    def test_text_that_stays_after_the_enter_retries_is_held_and_closes_when_the_composer_empties(self):
        # spec #66, Solution step 4: "Se o texto continuar no compositor, a entrega fica parada ... Quando o
        # compositor esvaziar, por ação do Vini ou do líder, a entrega fecha sozinha como consumida";
        # Implementation Decisions: "até três Enter" (the first and two retries).
        def run(box, binary):
            box.herdr.consume_on_enter(False)
            p = box.run(binary, READY, timeout=60)
            held = observe_aviso(box, p)
            box.herdr.consume_on_enter(True)
            box.herdr.set_draft('w1:p1', '')  # Vini presses Enter by hand: the composer empties
            deadline = time.monotonic() + 20
            while time.monotonic() < deadline and list((box.root / LOCKS).glob('*.pending.json')):
                time.sleep(.1)
            time.sleep(1)
            box.reap()
            return dict(held=held, closed=observe_aviso(box))
        seen = self.twin(run)
        held, closed = seen['held'], seen['closed']
        self.assertEqual(held['code'], 2)
        self.assertIn('Entrega parada', held['stderr'])
        self.assertEqual(verbs(held), ['pane send-text', 'pane send-keys', 'pane send-keys', 'pane send-keys'])
        self.assertEqual([c for c in held['calls'] if c[1] == 'send-keys'], [['pane', 'send-keys', 'w1:p1', 'Enter']] * 3)
        self.assertEqual(len(self.records(held, 'pending')), 1)
        self.assertEqual(self.records(closed, 'pending'), [])
        self.assertEqual(verbs(closed), verbs(held), 'closing needs no command and types nothing')

    def test_one_swallowed_enter_is_repeated_and_the_delivery_is_consumed(self):
        # docs/composer-captures.md: Codex swallowed the first Enter after a fast burst; "one more Enter consumed it".
        seen = self.twin(self.scenario(swallow_enters=1))
        self.assertEqual((seen['code'], seen['submitted']), (0, [READY_TEXT]))
        self.assertEqual(seen['keys'], ['Enter', 'Enter'])
        self.assertEqual(verbs(seen), ['pane send-text', 'pane send-keys', 'pane send-keys'])

    # -- Acceptance 2 (fast part): nothing is pasted over a person's draft -----------------------------
    def test_nothing_is_pasted_over_a_draft_in_a_claude_composer_either(self):
        # spec #66, Solution step 1: "espera o compositor do líder ficar vazio ... protege um rascunho".
        def run(box, binary):
            box.herdr.update_pane('w1:p1', agent='claude', style='claude')
            box.herdr.set_draft('w1:p1', 'rascunho\nde duas linhas')
            p = box.start(binary, READY)
            time.sleep(1.5)
            self.assertIsNone(p.poll())
            self.assertFalse([c for c in box.herdr.calls() if c['args'][:2] == ['pane', 'send-text']])
            box.herdr.set_draft('w1:p1', '')
            out, err = p.communicate(timeout=30)
            box.reap()
            return observe_aviso(box, subprocess.CompletedProcess(p.args, p.returncode, out, err))
        seen = self.twin(run)
        self.assertEqual((seen['code'], seen['submitted']), (0, [READY_TEXT]))

    # -- Acceptance 5: ordering and no double paste --------------------------------------------------------
    def test_two_deliveries_to_one_pane_arrive_in_the_order_requested_one_copy_each(self):
        # spec #66, story 14: "as entregas a um mesmo pane saiam na ordem em que foram pedidas".
        def run(box, binary):
            box.herdr.set_draft('w1:p1', 'rascunho')
            first = box.start(binary, READY)
            time.sleep(.6)
            second = box.start(binary, BLOCKED)
            time.sleep(.6)
            box.herdr.set_draft('w1:p1', '')
            for p in (first, second):
                p.communicate(timeout=40)
            box.reap()
            return observe_aviso(box)
        seen = self.twin(run)
        self.assertEqual(seen['submitted'], [READY_TEXT, BLOCKED_TEXT])
        self.assertEqual(verbs(seen), ['pane send-text', 'pane send-keys'] * 2)

    # -- Acceptance 6: refusals -------------------------------------------------------------------------
    def test_the_pane_that_is_gone_refuses_with_one_sentence_and_the_record_ends_as_failed(self):
        # spec #66, story 22: "o envio só seja recusado quando o pane não existe mais ou não tem Claude nem
        # Codex rodando, com uma frase que diga isso"; Implementation Decisions, "Estados de uma entrega".
        def run(box, binary):
            p = box.run(binary, ['aviso', '--lider', 'w1:p77'] + READY[3:])
            box.reap()
            return observe_aviso(box, p)
        seen = self.twin(run)
        self.assertEqual((seen['code'], seen['stderr']), (1, 'O pane w1:p77 não existe mais.\n'))
        self.assertEqual(verbs(seen), [])
        self.assertEqual(self.records(seen, 'pending') + self.records(seen, 'queued'), [])
        self.assertEqual(len(self.records(seen, 'failed')), 1)

    def test_a_pane_without_claude_or_codex_refuses_and_nothing_else_is_checked(self):
        def run(box, binary):
            box.herdr.update_pane('w1:p1', agent='')
            p = box.run(binary, READY)
            box.reap()
            return observe_aviso(box, p)
        seen = self.twin(run)
        self.assertEqual((seen['code'], seen['stderr']), (1, 'O pane w1:p1 não tem Claude nem Codex rodando.\n'))
        self.assertEqual(len(self.records(seen, 'failed')), 1)

    def test_a_changed_session_terminal_or_status_never_refuses(self):
        # spec #66, story 22 and Implementation Decisions: "Não há conferência de sessão, conta, processo ou
        # pasta como condição de envio".
        def run(box, binary):
            box.herdr.update_pane('w1:p1', session='outra', terminal_id='T-novo', agent_status='blocked')
            p = box.run(binary, READY)
            box.reap()
            return observe_aviso(box, p)
        seen = self.twin(run)
        self.assertEqual((seen['code'], seen['submitted']), (0, [READY_TEXT]))

    def test_a_plain_notice_to_a_working_codex_goes_with_enter_only(self):
        # docs/composer-captures.md: "Do not use Tab for a plain notice to a working Codex with Codex 0.167".
        seen = self.twin(self.scenario(agent_status='working'))
        self.assertEqual((seen['code'], seen['keys'], seen['submitted']), (0, ['Enter'], [READY_TEXT]))

    # -- Acceptance 8: old records ----------------------------------------------------------------------
    def test_records_of_older_versions_are_archived_without_resending_or_typing(self):
        # spec #66, Implementation Decisions, "Registros antigos": "entregas incertas ou travadas de versões
        # anteriores são arquivadas numa pasta própria do estado, sem reenvio e sem digitar em nenhum pane".
        legacy = (
            'from watchdog_app.pane_delivery import pending_path\n'
            'import json\n'
            'pending = pending_path("w1:p8")\n'
            'job = dict(version=1, delivery_id="a", pane="w1:p8", session=None, identity=["w1:p8","t","codex","s"],\n'
            '           text="aviso antigo", phase="uncertain", enter="Enter", last_progress_at=1.0)\n'
            'pending.write_text(json.dumps(job))\n'
            'pending.with_name(pending.name.replace(".pending.json", ".queued.1.b.json")).write_text(json.dumps(dict(job, phase="waiting", text="atras")))\n'
            'pending.with_name(pending.name.replace(".pending.json", ".stalled.json")).write_text(json.dumps(dict(status="confirmed")))\n')

        def run(box, binary):
            box.herdr.add_pane('w1:p8', terminal_id='T8')
            subprocess.run([sys.executable, '-c', legacy], env=dict(box.env, **PYTHON_PATH), cwd=ROOT, check=True)
            p = box.run(binary, READY)
            box.reap()
            return observe_aviso(box, p)
        seen = self.twin(run)
        self.assertEqual((seen['code'], seen['submitted']), (0, [READY_TEXT]))
        archived = [name for name in seen['files'] if 'archived-deliveries' in name]
        self.assertEqual(len(archived), 3, archived)
        self.assertEqual([c for c in seen['calls'] if 'w1:p8' in c], [], 'nothing typed into the stalled pane')
        self.assertEqual(self.records(seen, 'stalled'), [])


if __name__ == '__main__':
    unittest.main()
