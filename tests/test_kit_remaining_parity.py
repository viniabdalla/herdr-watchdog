"""T33: spec #49 L66-67, L85-90, L102-108; dispatch L162-170.
The same CLI scenarios compare outputs, state and external calls in isolated projects.
"""
import json
import re
import unittest
import test_parity
from test_parity import observe_kit

GH = '''#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
root = Path(os.environ['KIT_DOUBLE_DIR'])
args = sys.argv[1:]
with (root/'gh-calls.jsonl').open('a') as f:
    f.write(json.dumps(args)+'\\n')
path = root/'issue.json'
x = json.loads(path.read_text())
if args[1] == 'comment':
    body = Path(args[-1]).read_text()
    x['comments'].append(dict(body=body, createdAt='2026-12-01T00:00:00Z', author=dict(login='tester')))
if args[1] == 'close' and not os.environ.get('KIT_CLOSE_UNCONFIRMED'):
    x['state'] = 'CLOSED'
path.write_text(json.dumps(x))
if args[1] == 'view': print(json.dumps(x))
'''

class RemainingKitParityTests(unittest.TestCase):
    twin = test_parity.KitParityTests.twin

    def test_questions_answers_and_unblock_preserve_group_and_todo(self):
        # #49 L85-86: arguments/notices and registry v1 remain shared with Python.
        def scenario(box, binary):
            box.group(['ticket:T1#2', 'ticket:T2#3'])
            before = (box.repo/'TODO.md').read_bytes()
            path = box.repo/'.watchdog/executors.json'
            path.parent.mkdir()
            path.write_text(json.dumps(dict(version=1, project=str(box.repo), executors=[dict(id='0'*32, group='g', ticket='T2', blocked=dict(reason='x'))])))
            def question(action, *args):
                return box.run(binary, ['kit', action, '--repo', '{repo}', '--grupo', 'a'*40, *args])
            results = [question('perguntar', '--ticket', 'T9', '--duvida', 'x'),
                       question('perguntar', '--ticket', 'T2', '--duvida', ' '),
                       question('perguntar', '--tarefa', 'T2', '--duvida', '  Qual destino?  '),
                       question('perguntar', '--ticket', 'T2', '--duvida', 'Qual destino?'),
                       question('responder', '--tarefa', 'T2'), question('responder', '--ticket', 'T2')]
            for ticket in ['T9', 'T2', 'T2']:
                results.append(box.run(binary, ['kit', 'desbloquear', '--repo', '{repo}', '--grupo', 'g', '--ticket', ticket]))
            self.assertEqual(before, (box.repo/'TODO.md').read_bytes())
            return observe_kit(box, *results)
        seen = self.twin(scenario)
        self.assertEqual([r['code'] for r in seen['results']], [1,1,0,0,0,0,1,0,0])
        self.assertEqual(len(seen['notify']), 1)
        self.assertEqual(seen['herdr'], [])
        self.assertEqual(seen['git'], [])

    def test_questions_validate_group_and_keep_the_banner_when_notification_fails(self):
        # #49 L66, L87, L103: keep errors, persisted notices and desktop calls.
        def scenario(box, binary):
            def ask(group):
                return box.run(binary, ['kit', 'perguntar', '--repo', '{repo}', '--grupo', group,
                                        '--ticket', 'T2', '--duvida', 'Qual destino?'])
            results = [ask('a'*40)]
            box.group(['ticket:T1#2', 'ticket:T2#3'])
            results.append(ask('wrong'))
            box.env['KIT_NOTIFY_EXIT'] = '3'
            results.extend([ask('a'*40), ask('a'*40)])
            return observe_kit(box, *results)
        seen = self.twin(scenario)
        self.assertEqual([r['code'] for r in seen['results']], [1,1,0,0])
        self.assertEqual(len(seen['notify']), 1)
        event = json.loads(seen['results'][2]['stdout'])['questions']['ticket:T2#3']
        self.assertIn('returned non-zero exit status 3', event['notification_error'])

    def test_close_evidence_validation_confirmation_and_idempotence(self):
        # #49 L66-67, L103-104; #57 L22-23: invalid close never mutates the copy;
        # repeated evidence never comments again. No Herdr, TODO edit, push or merge.
        def scenario(box, binary):
            executable = box.bin/'gh'
            executable.write_text(GH)
            executable.chmod(0o755)
            issue = dict(number=57, title='T33: "evidência"', state='OPEN', body='Authoritative body', labels=[dict(name='pronto-é')], url='https://example.test/57', comments=[])
            (box.root/'issue.json').write_text(json.dumps(issue))
            copy = box.repo/'copy.md'
            original = '---\nnumber: 57\nstate: open\nblocked_by: [56]\n---\n\nOld body\n'
            copy.write_text(original)
            before = (box.repo/'TODO.md').read_bytes()
            def close(number='57', path='copy.md', comment='commit abc, tests OK'):
                return box.run(binary, ['kit', 'fechar', '--repo', '{repo}', '--issue', number, '--copia', path, '--comentario', comment])
            results = [close(comment=' '), close(number='58'), close(path='../outside.md')]
            box.env['KIT_CLOSE_UNCONFIRMED'] = '1'
            results.append(close())
            self.assertEqual(copy.read_text(), original)
            del box.env['KIT_CLOSE_UNCONFIRMED']
            results.extend([close(), close()])
            self.assertEqual(before, (box.repo/'TODO.md').read_bytes())
            self.assertIn('blocked_by: [56]', copy.read_text())
            self.assertIn('Authoritative body', copy.read_text())
            seen = observe_kit(box, *results)
            # UUID fragment in retained evidence filename is deliberately nondeterministic.
            seen = json.loads(re.sub(r'[0-9a-f]{8}(?=-comentario)', '<ID8>', json.dumps(seen)))
            seen['copy'] = copy.read_text()
            seen['gh'] = json.loads(re.sub(r'[0-9a-f]{8}(?=-comentario)', '<ID8>', box.norm(json.dumps(box.log('gh-calls.jsonl')))))
            return seen
        seen = self.twin(scenario)
        self.assertEqual([r['code'] for r in seen['results']], [1,1,1,1,0,0])
        self.assertEqual(sum(c[1] == 'comment' for c in seen['gh']), 1)
        self.assertEqual(seen['herdr'], [])
