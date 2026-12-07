"""The Herdr double scripts what spec #49 (Testing Decisions) requires:
pane list, screen text, composer empty or with draft, consumption after Enter,
changed pane identity; and it speaks the protocol of watchdog_app/herdr.py."""
import json
import socket
import unittest

from support.herdr_double import HerdrDouble
from watchdog_app.herdr import Herdr


class HerdrDoubleTests(unittest.TestCase):
    def setUp(self):
        self.d = HerdrDouble()
        self.addCleanup(self.d.close)
        self.d.add_pane('w1:p1', terminal_id='T1', screen='hello')
        self.d.add_pane('w1:p2', terminal_id='T2', workspace_id='w2')
        env = self.d.env()
        import os
        for k in ('PATH', 'HERDR_BIN_PATH', 'HERDR_DOUBLE_DIR', 'HERDR_SOCKET_PATH'):
            self._restore = getattr(self, '_restore', {})
            self._restore[k] = os.environ.get(k)
            os.environ[k] = env[k]
        self.addCleanup(self._undo)
        self.h = Herdr()

    def _undo(self):
        import os
        for k, v in self._restore.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v

    def test_pane_list_get_and_workspace_filter(self):
        self.assertEqual(len(self.h.call('pane', 'list')['panes']), 2)
        self.assertEqual([p['pane_id'] for p in self.h.call('pane', 'list', '--workspace', 'w2')['panes']], ['w1:p2'])
        self.assertEqual(self.h.checked(dict(pane_id='w1:p1', terminal_id='T1'))['pane_id'], 'w1:p1')

    def test_screen_text_and_empty_or_draft_composer(self):
        out = self.h.output('pane', 'read', 'w1:p1', '--source', 'visible', '--format', 'text')
        self.assertEqual(out, 'hello\n› Ask to do anything\n')
        self.d.set_draft('w1:p1', 'texto humano')
        self.assertTrue(self.h.output('pane', 'read', 'w1:p1', '--format', 'text').endswith('› texto humano\n'))

    def test_enter_consumes_draft_and_can_be_scripted_not_to(self):
        self.h.call('pane', 'send-text', 'w1:p1', 'cmd')
        self.assertEqual(self.d.pane('w1:p1')['draft'], 'cmd')
        self.h.call('pane', 'send-keys', 'w1:p1', 'Enter')
        self.assertEqual((self.d.pane('w1:p1')['draft'], self.d.pane('w1:p1')['submitted']), ('', ['cmd']))
        self.d.consume_on_enter(False)
        self.h.call('pane', 'send-text', 'w1:p1', 'again')
        self.h.call('pane', 'send-keys', 'w1:p1', 'Enter')
        self.assertEqual(self.d.pane('w1:p1')['draft'], 'again')

    def test_changed_identity_is_seen_by_checked(self):
        self.d.change_identity('w1:p1', 'OTHER')
        with self.assertRaises(RuntimeError):
            self.h.checked(dict(pane_id='w1:p1', terminal_id='T1'))
        self.assertEqual(self.h.call('agent', 'get', 'w1:p1')['agent']['terminal_id'], 'OTHER')

    def test_every_call_is_recorded_including_session_and_failures(self):
        Herdr('s9').call('tab', 'focus', 't1')
        self.d.fail('pane run', 'boom')
        with self.assertRaises(RuntimeError):
            self.h.call('pane', 'run', 'w1:p1', 'ls')
        calls = self.d.calls()
        self.assertEqual(calls[0]['session'], 's9')
        self.assertEqual(calls[0]['args'], ['tab', 'focus', 't1'])
        self.assertEqual(calls[1]['args'], ['pane', 'run', 'w1:p1', 'ls'])

    def test_scoped_context_queries_do_not_change_the_parent_environment(self):
        # #97 L25: context recovery must prove a native session before adopting its environment.
        import os
        other = HerdrDouble()
        self.addCleanup(other.close)
        other.add_pane('other:p', terminal_id='other-terminal')
        before = dict(os.environ)
        api = Herdr(env=other.env())
        self.assertEqual(api.call('pane','get','other:p')['pane']['terminal_id'], 'other-terminal')
        self.assertEqual(dict(os.environ), before)
        self.assertEqual(self.d.calls(), [], 'probing a different native context does not query this server')

    def test_socket_requests_are_recorded(self):
        self.d.start_socket()
        self.assertEqual(self.h.request('layout.export', {'tab_id': 't1'}), {'layout': {}})
        self.assertEqual(self.d.calls()[-1]['method'], 'layout.export')


if __name__ == '__main__':
    unittest.main()
