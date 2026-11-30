"""Spec #66 (Testing Decisions): "O dublê ganha telas de compositor reais".

The captures under tests/fixtures/composer come from real Claude and Codex panes (ticket T42, #67,
findings in docs/composer-captures.md). Each one is served by the Herdr double as a pane screen and
carries the expected answer to "is the composer empty?" (spec #66, Implementation Decisions:
`vazio`, `ocupado` or `não sei`)."""
import json
from pathlib import Path
import os
import re
import unittest

from support.herdr_double import HerdrDouble
from watchdog_app.herdr import Herdr

FIX = Path(__file__).resolve().parent / 'fixtures' / 'composer'
MANIFEST = json.loads((FIX / 'manifest.json').read_text())
# Spec #66 Problem Statement + #67 acceptance: the states that must exist per harness.
REQUIRED = {'empty', 'draft', 'wrapped', 'pasted', 'slash-menu', 'permission', 'trust', 'short-pane'}
ANSWERS = {'empty', 'busy', 'unknown'}


class ComposerCaptureTests(unittest.TestCase):
    def setUp(self):
        self.d = HerdrDouble()
        self.addCleanup(self.d.close)
        env = self.d.env()
        self._saved = {k: os.environ.get(k) for k in ('PATH', 'HERDR_BIN_PATH', 'HERDR_DOUBLE_DIR', 'HERDR_SOCKET_PATH')}
        os.environ.update({k: env[k] for k in self._saved})
        self.addCleanup(self._restore)
        self.h = Herdr()

    def _restore(self):
        for k, v in self._saved.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v

    def test_every_capture_is_served_verbatim_as_pane_screen(self):
        # Spec #66 L"O dublê ganha telas de compositor reais": text and ANSI come back byte for byte.
        for i, c in enumerate(MANIFEST):
            with self.subTest(capture=c['name']):
                pane = 'w1:p%d' % (i + 1)
                text = (FIX / c['text']).read_text()
                ansi = (FIX / c['ansi']).read_text() if 'ansi' in c else None
                self.d.add_pane(pane, terminal_id='T%d' % i, agent=c['harness'])
                self.d.set_raw_screen(pane, text=text, ansi=ansi)
                self.assertEqual(self.h.output('pane', 'read', pane, '--source', 'visible', '--format', 'text'), text)
                if ansi is not None:
                    self.assertEqual(self.h.output('pane', 'read', pane, '--source', 'visible', '--format', 'ansi'), ansi)

    def test_each_capture_states_the_expected_answer(self):
        # Spec #66 "uma pergunta de sim ou não": vazio, ocupado or não sei, "não sei" counts as ocupado.
        for c in MANIFEST:
            with self.subTest(capture=c['name']):
                self.assertIn(c['answer'], ANSWERS)
                self.assertTrue(c['why'])

    def test_both_harnesses_cover_the_required_states_or_say_there_is_none(self):
        # Codex 0.167 shows no folder-trust screen: the note says so instead of a capture.
        for harness in ('claude', 'codex'):
            states = {c['state'] for c in MANIFEST if c['harness'] == harness}
            missing = REQUIRED - states
            self.assertEqual(missing, {'trust'} if harness == 'codex' else set(), harness)
        note = (Path(__file__).resolve().parents[1] / 'docs' / 'composer-captures.md').read_text()
        self.assertIn('no folder-trust screen', note)

    def test_the_dim_hint_is_only_visible_in_ansi(self):
        # Spec #66 story 40: an unknown or misread screen must not receive text. The empty Claude composer
        # shows a hint that is plain text to a text read; only SGR 2 (dim) tells it from a draft.
        ghost = (FIX / 'claude-ghost.ansi').read_text()
        self.assertRegex(ghost, r'❯.\x1b\[0m\x1b\[2mPROBE_B2')
        self.assertNotIn('\x1b[2m', (FIX / 'claude-draft.txt').read_text())

    def test_captures_hold_no_session_account_or_home_path(self):
        # #67: the repository is public.
        bad = re.compile(r'/home/|tropico|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}|@[a-z]+\.[a-z]+|Session:', re.I)
        for f in list(FIX.iterdir()) + [Path(__file__).resolve().parents[1] / 'docs' / 'composer-captures.md']:
            if f.exists():
                self.assertIsNone(bad.search(f.read_text()), f.name)


if __name__ == '__main__':
    unittest.main()
