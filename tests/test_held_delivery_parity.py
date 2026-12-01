"""T44 (#69): a held delivery tells Vini, never the pane (spec #66, "Entrega parada avisa o Vini, não o pane").

Black box through `watchdog pane watch|discard|queue-snapshot`, with the Herdr double serving the composer and
a `notify-send` double on PATH. Every case runs the Python reference and the subject (`WATCHDOG_BIN`) side by
side and compares stdout, stderr, exit code, state files, the Herdr mutations and the desktop notifications,
as the parity suite does. The records are seeded with old timestamps instead of waiting two minutes.
Each test names the line of spec #66 (or of the ticket, docs/issues/69) that requires it."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import unittest

import test_parity as tp
from test_parity import NOTIFY_DOUBLE, PYTHON_PATH, ROOT, observe_aviso, verbs

LOCKS = 'state/herdr-watchdog/pane-locks'
SEED = ('import json, sys\nfrom watchdog_app.pane_delivery import pending_path\n'
        'pending = pending_path(sys.argv[1]); jobs = json.loads(sys.argv[2])\n'
        'for name, job in jobs.items():\n'
        '    path = pending if name == "pending" else pending.with_name(\n'
        '        pending.name.replace(".pending.json", ".queued." + name + ".json"))\n'
        '    path.write_text(json.dumps(job))\n'
        'print(pending)\n')
OLD = 300          # seconds: older than the two minutes of the spec
TEXT_A = 'Primeira meta do grupo\ncom duas linhas e um texto bem longo ' + 'x' * 80
TEXT_B = '[T30 · painel w1:p9] T30 pronto: commit abc1234'
# The beginning of the text: whitespace collapsed, at most 60 characters, then an ellipsis.
EXCERPT_A = ' '.join(TEXT_A.split())[:60].rstrip() + '…'
RELEASE = 'esvazie o compositor ou aperte Enter no pane w1:p1'


def job(delivery_id, text, phase, **fields):
    now = time.time()
    base = dict(version=2, delivery_id=delivery_id, pane='w1:p1', session=None, text=text, phase=phase,
                on_confirm=None, created_at=now - OLD, last_progress_at=now - OLD)
    if phase == 'held':
        base.update(sent_at=now - OLD, keys=['Enter'] * 3, last_key_at=now - OLD, held_at=now - OLD)
    base.update(fields)
    return base


class HeldDeliveryTests(unittest.TestCase):
    twin = tp.AvisoParityTests.twin

    def prepare(self, box, draft='rascunho do Vini'):
        """notify-send double on PATH; the pane's composer holds a draft."""
        bin_dir = box.root / 'bin'
        bin_dir.mkdir()
        (bin_dir / 'notify-send').write_text(NOTIFY_DOUBLE)
        (bin_dir / 'notify-send').chmod(0o755)
        box.env.update(PATH=str(bin_dir) + os.pathsep + box.env['PATH'], KIT_DOUBLE_DIR=str(box.root))
        box.herdr.set_draft('w1:p1', draft)

    def seed(self, box, jobs):
        p = subprocess.run([sys.executable, '-c', SEED, 'w1:p1', json.dumps(jobs)], capture_output=True, text=True,
                           env=dict(box.env, **PYTHON_PATH), cwd=ROOT, check=True)
        return p.stdout.strip()

    def notifications(self, box):
        path = box.root / 'notify-calls.jsonl'
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def observe(self, box, p=None):
        return observe_aviso(box, p, notified=self.notifications(box))

    def watch(self, box, binary, record, seconds):
        p = box.start(binary, ['pane', 'watch', record])
        time.sleep(seconds)
        p.kill()
        p.communicate()
        box.reap()

    def records(self, seen, kind):
        return [name for name in seen['files'] if 'archived-deliveries' not in name
                and name.endswith('.json') and ('.' + kind + '.') in name]

    # -- criterion 2: one desktop notification per delivery, not repeated -------------------------------
    def test_a_delivery_waiting_for_two_minutes_notifies_once_and_types_nothing_into_the_pane(self):
        # spec #66, "Entrega parada avisa o Vini, não o pane": "Depois de dois minutos aguardando ou parada ...
        # dispara uma notificação de desktop, uma vez"; story 12: "nenhum aviso sobre a fila seja digitado".
        def run(box, binary):
            self.prepare(box)
            record = self.seed(box, dict(pending=job('a1', TEXT_A, 'waiting')))
            self.watch(box, binary, record, 3)
            first = self.observe(box)
            self.watch(box, binary, record, 2)  # the watcher restarts: the notice is not repeated
            return dict(first=first, second=self.observe(box))
        seen = self.twin(run)
        first, second = seen['first'], seen['second']
        self.assertEqual(first['notified'], [[
            '--app-name=Herdr Watchdog', '--', 'Entrega aguardando o compositor · w1:p1',
            EXCERPT_A + ' — ' + RELEASE]])
        self.assertEqual(second['notified'], first['notified'])
        self.assertEqual(verbs(first) + verbs(second), [], 'nothing is typed into the pane: no paste, no key')
        self.assertEqual((first['submitted'], first['draft']), ([], 'rascunho do Vini'))
        self.assertEqual(len(self.records(second, 'pending')), 1)

    def test_a_held_delivery_notifies_once_with_what_releases_it(self):
        # spec #66, Solution step 4: "o Tasks e o Progress mostram isso, o Vini recebe uma notificação no
        # desktop, e nada é digitado no pane".
        def run(box, binary):
            self.prepare(box, draft='texto parado')
            record = self.seed(box, dict(pending=job('h1', TEXT_B, 'held')))
            self.watch(box, binary, record, 3)
            return self.observe(box)
        seen = self.twin(run)
        self.assertEqual(seen['notified'], [[
            '--app-name=Herdr Watchdog', '--', 'Entrega parada · w1:p1', TEXT_B + ' — ' + RELEASE]])
        self.assertEqual(verbs(seen), [])

    def test_a_delivery_younger_than_two_minutes_is_not_announced(self):
        # spec #66: "Depois de dois minutos aguardando ou parada" (not before).
        def run(box, binary):
            self.prepare(box)
            now = time.time()
            record = self.seed(box, dict(pending=job('n1', TEXT_B, 'waiting', created_at=now - 20)))
            self.watch(box, binary, record, 2)
            return self.observe(box)
        seen = self.twin(run)
        self.assertEqual(seen['notified'], [])

    def test_each_delivery_of_the_queue_is_announced_once(self):
        # spec #66, story 9: "uma notificação no desktop quando uma entrega fica parada"; ticket #69, criterion 2:
        # "One desktop notification is sent per delivery".
        def run(box, binary):
            self.prepare(box)
            record = self.seed(box, {'pending': job('h1', TEXT_B, 'held'),
                                     '1.b': job('w2', TEXT_A, 'waiting')})
            self.watch(box, binary, record, 4)
            return self.observe(box)
        seen = self.twin(run)
        self.assertEqual(sorted(call[2] for call in seen['notified']),
                         ['Entrega aguardando o compositor · w1:p1', 'Entrega parada · w1:p1'])
        self.assertEqual(verbs(seen), [])

    def test_a_desktop_without_notify_send_never_stops_the_delivery(self):
        # spec #66: parada e aguardando "não são erro: o vigia em segundo plano continua olhando".
        def run(box, binary):
            self.prepare(box)
            box.env['KIT_NOTIFY_EXIT'] = '1'  # the desktop refuses the notification
            record = self.seed(box, dict(pending=job('a1', TEXT_B, 'waiting')))
            self.watch(box, binary, record, 2)
            box.herdr.set_draft('w1:p1', '')
            p = box.start(binary, ['pane', 'watch', record])
            out, err = p.communicate(timeout=30)
            box.reap()
            return self.observe(box, subprocess.CompletedProcess(p.args, p.returncode, out, err))
        seen = self.twin(run)
        self.assertEqual((seen['code'], seen['submitted']), (0, [TEXT_B]))
        self.assertEqual(len(seen['notified']), 1, 'tried once, never repeated')

    # -- criterion 4: discard ----------------------------------------------------------------------------
    def test_discarding_removes_the_record_never_touches_the_pane_and_the_next_delivery_proceeds(self):
        # spec #66, "Descartar": "Descartar remove o registro e não toca no pane"; ticket #69, criterion 4:
        # "lets the next delivery of that pane proceed".
        def run(box, binary):
            self.prepare(box, draft='texto parado')
            record = self.seed(box, {'pending': job('h1', TEXT_A, 'held'), '1.b': job('w2', TEXT_B, 'waiting')})
            p = box.run(binary, ['pane', 'discard', '--pane', 'w1:p1', '--id', 'h1'])
            discarded = self.observe(box, p)
            box.herdr.set_draft('w1:p1', '')
            q = box.start(binary, ['pane', 'watch', record.replace('.pending.json', '.queued.1.b.json')])
            out, err = q.communicate(timeout=30)
            box.reap()
            return dict(discarded=discarded, after=self.observe(
                box, subprocess.CompletedProcess(q.args, q.returncode, out, err)))
        seen = self.twin(run)
        discarded = seen['discarded']
        self.assertEqual((discarded['code'], discarded['stderr']), (0, ''))
        self.assertEqual(discarded['stdout'], 'Entrega descartada: h1\n')
        self.assertEqual(verbs(discarded), [], 'discarding never touches the pane')
        self.assertEqual(self.records(discarded, 'pending'), [])
        self.assertEqual(len(self.records(discarded, 'queued')), 1)
        self.assertEqual(seen['after']['submitted'], [TEXT_B])
        self.assertEqual(self.records(seen['after'], 'pending') + self.records(seen['after'], 'queued'), [])

    def test_discarding_a_waiting_delivery_behind_the_front_keeps_the_front(self):
        # spec #66, story 13: "descartar pelo Tasks uma entrega que ainda espera ou está parada".
        def run(box, binary):
            self.prepare(box)
            self.seed(box, {'pending': job('h1', TEXT_A, 'held'), '1.b': job('w2', TEXT_B, 'waiting')})
            return self.observe(box, box.run(binary, ['pane', 'discard', '--pane', 'w1:p1', '--id', 'w2']))
        seen = self.twin(run)
        self.assertEqual(seen['code'], 0)
        self.assertEqual((len(self.records(seen, 'pending')), len(self.records(seen, 'queued'))), (1, 0))

    def test_an_unknown_id_and_a_delivery_already_being_sent_are_refused_with_one_sentence(self):
        # ticket #69, criterion 4: only "a waiting or held delivery" is discarded.
        def run(box, binary):
            self.prepare(box)
            self.seed(box, dict(pending=job('s1', TEXT_A, 'sent', sent_at=time.time(), keys=['Enter'])))
            return dict(unknown=self.observe(box, box.run(binary, ['pane', 'discard', '--pane', 'w1:p1', '--id', 'zz'])),
                        sending=self.observe(box, box.run(binary, ['pane', 'discard', '--pane', 'w1:p1', '--id', 's1'])))
        seen = self.twin(run)
        self.assertEqual((seen['unknown']['code'], seen['unknown']['stderr']),
                         (1, 'Watchdog: Entrega zz não encontrada no pane w1:p1\n'))
        self.assertEqual((seen['sending']['code'], seen['sending']['stderr']),
                         (1, 'Watchdog: A entrega s1 já está sendo enviada; só aguardando ou parada pode ser descartada\n'))
        self.assertEqual(len(self.records(seen['sending'], 'pending')), 1)

    # -- criterion 5: queue-snapshot reads, never changes ------------------------------------------------
    def test_queue_snapshot_lists_the_waiting_and_held_deliveries_without_changing_them(self):
        # spec #66, story 35: "ver com `watchdog pane queue-snapshot` o que espera no meu pane ... sem alterá-la".
        def run(box, binary):
            self.prepare(box)
            self.seed(box, {'pending': job('h1', TEXT_A, 'held'), '1.b': job('w2', TEXT_B, 'waiting')})
            before = self.observe(box)
            p = box.run(binary, ['pane', 'queue-snapshot', '--pane', 'w1:p1'])
            return dict(before=before, after=self.observe(box, p))
        seen = self.twin(run)
        listed = json.loads(seen['after']['stdout'])
        self.assertEqual([(item['id'], item['job']['phase']) for item in listed], [('h1', 'held'), ('w2', 'waiting')])
        saved = lambda files: {name: text for name, text in files.items() if name.endswith('.json')}
        self.assertEqual(saved(seen['after']['files']), saved(seen['before']['files']))
        self.assertEqual((seen['after']['notified'], verbs(seen['after'])), ([], []))


if __name__ == '__main__':
    unittest.main()
