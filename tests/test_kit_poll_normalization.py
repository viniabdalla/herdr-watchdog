"""T54: spec #78 L65, L69, L74; spec #1 L172-175 (isolated kit observations)."""
import json
import unittest

from test_parity import KitSandbox, observe_kit


class KitPollObservationTests(unittest.TestCase):
    def observe(self, calls):
        box = KitSandbox()
        self.addCleanup(box.close)
        with (box.herdr.root / 'calls.jsonl').open('w') as stream:
            for args in calls:
                stream.write(json.dumps(dict(via='cli', args=args)) + '\n')
        return observe_kit(box)

    def test_repeated_identical_read_only_polls_do_not_change_parity(self):
        # #78 L65: polling count may vary, while order and every mutation stay compared.
        get = ['agent', 'get', 'w1:p1']
        read = ['agent', 'read', 'w1:p1', '--source', 'visible', '--format', 'ansi']
        paste = ['pane', 'send-text', 'w1:p1', 'contract']
        enter = ['pane', 'send-keys', 'w1:p1', 'Enter']
        expected = self.observe([get, read, paste, enter, get, read])
        repeated = self.observe([get, get, read, read, paste, enter, get, read, get, read, get, read])
        self.assertEqual(repeated, expected)

    def test_repeated_mutations_are_never_hidden(self):
        # #78 L65: even identical consecutive mutations must remain observable.
        for call in (['pane', 'send-text', 'w1:p1', 'contract'],
                     ['pane', 'send-keys', 'w1:p1', 'Enter'],
                     ['agent', 'start', 'executor', '--pane', 'w1:p1'],
                     ['tab', 'create', '--workspace', 'w1']):
            with self.subTest(call=call):
                self.assertEqual(self.observe([call, call])['herdr'], [call, call])

    def test_read_order_arguments_and_mutation_boundaries_are_preserved(self):
        # #78 L65: only identical repeated polls are equivalent, never reordered reads.
        get = ['agent', 'get', 'w1:p1']
        other = ['agent', 'get', 'w1:p2']
        read = ['agent', 'read', 'w1:p1', '--format', 'ansi']
        text = ['agent', 'read', 'w1:p1', '--format', 'text']
        enter = ['pane', 'send-keys', 'w1:p1', 'Enter']
        calls = [get, other, read, text, enter, text, read, other, get]
        self.assertEqual(self.observe(calls)['herdr'], calls)
        self.assertNotEqual(self.observe([get, read]), self.observe([read, get]))
