"""Spec #78 L43, L61, L69: reject Dispatch placeholders before launching anything."""
import re
import unittest
import test_parity
from test_parity import DISPATCH_SECTION, kit_open


class KitPlaceholderParityTests(unittest.TestCase):
    twin = test_parity.KitParityTests.twin

    def test_each_dispatch_placeholder_names_the_field_without_opening_an_executor(self):
        # Spec #78 L61: diagnose placeholders before validating their values.
        for label in ('Branch de integração', 'Modelo dos executores',
                      'Esforço dos executores', 'Permissões dos executores',
                      'Harness dos executores', 'Checkout de integração',
                      'Testes obrigatórios', 'Testes do executor', 'Testes da integração',
                      'Limites', 'Sempre porta única'):
            text = re.sub(r'^'+label+r':.*\n', '', DISPATCH_SECTION, flags=re.M)
            text += label+': `<esforço>`\n'
            seen = self.twin(test_parity.KitParityTests.steps(kit_open()), agents=text)
            self.assertEqual(seen['results'][0]['code'], 1)
            self.assertEqual(seen['results'][0]['stderr'],
                             'Watchdog kit: Dispatch field '+label+' still holds a placeholder\n')
            self.assertEqual(seen['herdr'], [])
            self.assertEqual(seen['worktrees'], [])

    def test_ledger_command_placeholder_is_rejected_before_opening(self):
        # #86 L38, L42: the optional command participates in the placeholder guard.
        seen = self.twin(test_parity.KitParityTests.steps(kit_open()),
                         agents=DISPATCH_SECTION+'Registro de tarefas: `<command>`\n')
        self.assertEqual(seen['results'][0]['code'], 1)
        self.assertIn('Dispatch field Registro de tarefas still holds a placeholder',
                      seen['results'][0]['stderr'])
        self.assertEqual((seen['herdr'], seen['worktrees']), ([], []))

    def test_ledger_step_has_real_identity_and_never_executes_the_command(self):
        # #86 L35-39, L42, L47: executor/reviewer contracts only instruct recording.
        for axis in (None, 'Standards', 'Spec'):
            def scenario(box, binary):
                import json
                from pathlib import Path
                ticket = 'T40' if axis is None else 'R1-'+axis
                extra = []
                if axis:
                    head = box.git('rev-parse', 'HEAD')
                    extra = ['--revisor', axis, '--base', head, '--fim', head]
                p = box.run(binary, kit_open(ticket, 'g1', *extra, '--modelo', 'gpt-6.1-sol'))
                self.assertEqual(p.returncode, 0, p.stderr)
                body = Path(json.loads(p.stdout)['contract']).read_text()
                prefix = 'repo · '+ticket+' (#9) · .worktrees/'+ticket+': '
                self.assertIn(prefix, body)
                self.assertIn('Ledger record (mandatory before pronto)', body)
                for text in ('task_id', 'UUID', 'retries', 'gpt-6.1-sol', 'concluido',
                             'parcial', 'falhou', 'BLOQUEIO', '"ok": true', '"verified": true',
                             'pronto summary', 'why it failed'):
                    self.assertIn(text, body)
                self.assertLess(body.index('Ledger record (mandatory before pronto)'),
                                body.index(' pronto --commit'))
                self.assertEqual(list(box.root.rglob('ledger-was-run')), [])
                return test_parity.observe_kit(box, p)
            self.twin(scenario, agents=DISPATCH_SECTION+
                      'Registro de tarefas: `touch ledger-was-run`\n')

    def test_absent_ledger_line_keeps_the_contract_bytes(self):
        # #86 L37: preserve the existing contract exactly when the option is absent.
        import json
        from pathlib import Path
        from watchdog_app import leader_kit
        def scenario(box, binary):
            p = box.run(binary, kit_open())
            self.assertEqual(p.returncode, 0, p.stderr)
            r = json.loads(p.stdout)
            footer = leader_kit.DISPATCH.read_text().split('## Rodapé comum do contrato\n', 1)[1].split('### CLI de aviso', 1)[0]
            notice = str(leader_kit.ROOT/'watchdog')+' aviso --lider w1:p1 --pane '+r['pane']+' --ticket T40'
            expected = (f"Executor T40 · grupo g1\nHarness e modelo deste executor: codex · gpt-6.1-sol\n"
                        f"Projeto: {r['project']}\nWorktree: {r['worktree']}\nBranch: {r['branch']}\n"
                        f"Pane próprio: {r['pane']}\nPane líder: w1:p1\nAceite: docs/issues/9.md\nSpec/plano: docs/spec.md\n"
                        f"Leia GLOSSARY.md, AGENTS.md (## Dispatch) e {leader_kit.DISPATCH}.\n"
                        f"Configuração do projeto:\n{DISPATCH_SECTION.split('## Dispatch', 1)[1].strip()}\n\n{footer}\n"
                        "Antes do último commit: git merge integration; execute os testes obrigatórios do Dispatch. Não abra outros executores.\n"
                        f"Pronto: {notice} pronto --commit SHA --testes RESULTADO --resumo RESUMO\n"
                        f"Dúvida não decidida: {notice} BLOQUEIO --duvida TEXTO\n")
            self.assertEqual(Path(r['contract']).read_text(), expected)
            return test_parity.observe_kit(box, p)
        self.twin(scenario)

    def test_ledger_uses_acceptance_frontmatter_issue_number(self):
        # #86 L38: the issue is the real acceptance issue, even without a numbered filename.
        def scenario(box, binary):
            path = box.repo/'docs/issues/acceptance.md'
            path.parent.mkdir(parents=True)
            path.write_text('---\nnumber: 86\n---\n# Task\n')
            command = kit_open()
            command[command.index('--aceite')+1] = 'docs/issues/acceptance.md'
            seen = test_parity.KitParityTests.steps(command)(box, binary)
            self.assertEqual(seen['results'][0]['code'], 0)
            body = next(v for k, v in seen['files'].items() if k.endswith('-contrato.md'))
            self.assertIn('repo · T40 (#86) · .worktrees/T40: ', body)
            return seen
        self.twin(scenario, agents=DISPATCH_SECTION+'Registro de tarefas: `local-ledger record`\n')

    def test_ledger_refuses_unknown_issue_before_opening(self):
        # #86 L38: never deliver a placeholder in the task prefix.
        command = kit_open()
        command[command.index('--aceite')+1] = 'docs/acceptance.md'
        seen = self.twin(test_parity.KitParityTests.steps(command),
                         agents=DISPATCH_SECTION+'Registro de tarefas: `local-ledger record`\n')
        self.assertEqual(seen['results'][0]['code'], 1)
        self.assertIn('Ledger record needs an issue number in the acceptance pointer or its frontmatter',
                      seen['results'][0]['stderr'])
        self.assertEqual((seen['herdr'], seen['worktrees']), ([], []))
