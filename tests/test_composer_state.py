"""T43 (#68): the one module that reads what each harness shows in its composer answers `empty`, `busy` or
`unknown` (spec #66, story 39), over the real captures of T42 (`tests/fixtures/composer`)."""
import json
from pathlib import Path
import unittest

from watchdog_app import composer

FIX = Path(__file__).resolve().parent / 'fixtures'
CAPTURES = FIX / 'composer'
MANIFEST = json.loads((CAPTURES / 'manifest.json').read_text())
RULE = '\x1b[0m\x1b[38;2;136;136;136m' + '─' * 30 + '\x1b[0m'


class ComposerStateTests(unittest.TestCase):
    def test_a_capture_read_as_ansi_answers_what_the_manifest_says(self):
        # spec #66, Implementation Decisions: "A gaveta pergunta 'o compositor deste pane está vazio?' e recebe
        # vazio, ocupado ou não sei"; the ANSI companions carry the dim hint a text read cannot see.
        for capture in MANIFEST:
            if 'ansi' not in capture:
                continue
            with self.subTest(capture=capture['name']):
                expected = {'empty': 'empty', 'busy': 'busy', 'unknown': 'unknown'}[capture['answer']]
                self.assertEqual(composer.state((CAPTURES / capture['ansi']).read_text()), expected)

    def test_unknown_screens_never_read_as_empty(self):
        # spec #66, story 40: "'não sei' conta como ocupado antes de colar": permission dialog, trust screen and a
        # pane too short for the composer are `unknown`; a draft, a wrapped text, a pasted label and an open menu
        # are `busy`; none of them is `empty`, even when only the text of the capture is available.
        for capture in MANIFEST:
            with self.subTest(capture=capture['name']):
                answer = composer.state((CAPTURES / capture['text']).read_text())
                if capture['answer'] == 'unknown':
                    self.assertEqual(answer, 'unknown')
                elif capture['answer'] == 'busy':
                    self.assertIn(answer, ('busy', 'unknown'))
                if capture['state'] in ('draft', 'wrapped', 'pasted', 'slash-menu', 'permission', 'trust', 'short-pane'):
                    self.assertNotEqual(answer, 'empty')

    def test_the_dim_hint_is_empty_in_ansi_and_a_draft_in_plain_text(self):
        # docs/composer-captures.md, "What a reader must know" 1.
        ghost = (CAPTURES / 'claude-ghost.ansi').read_text()
        self.assertEqual(composer.state(ghost), 'empty')
        self.assertEqual(composer.state((CAPTURES / 'claude-ghost.txt').read_text()), 'busy')

    def test_the_older_claude_captures_keep_their_answers(self):
        self.assertEqual(composer.state((FIX / 'claude-composer-empty.ansi').read_text()), 'empty')
        self.assertEqual(composer.state((FIX / 'claude-composer-wrapped.ansi').read_text()), 'busy')
        self.assertEqual(composer.state((FIX / 'claude-composer-cut-by-short-pane.ansi').read_text()), 'unknown')

    def test_no_prompt_marker_is_unknown(self):
        self.assertEqual(composer.state('nothing here\n'), 'unknown')

    def test_a_codex_composer_is_empty_with_a_dim_placeholder_and_busy_with_a_draft(self):
        bg = '\x1b[0m\x1b[48;2;51;30;30m'
        self.assertEqual(composer.state(bg + '› \x1b[2mAsk Codex to do anything\x1b[0m\n\n  GPT-6 Context 10%'), 'empty')
        self.assertEqual(composer.state(bg + '› Ask Codex to do anything\x1b[0m\n'), 'busy')
        self.assertEqual(composer.state(bg + '› uma linha\x1b[0m\n' + bg + '  outra\x1b[0m\n'), 'busy')

    def test_a_claude_composer_needs_its_closing_rule(self):
        # docs/composer-captures.md: "Claude's composer sits between two rules, followed by a status line".
        closed = RULE + '\n❯\xa0\x1b[0m\x1b[2mTry "x"\x1b[0m\n' + RULE + '\n  auto mode\n'
        self.assertEqual(composer.state(closed), 'empty')
        self.assertEqual(composer.state(closed.replace('Try "x"', 'texto')), 'empty', 'a dim hint stays empty whatever it says')
        draft = RULE + '\n❯\xa0texto\n' + RULE + '\n'
        self.assertEqual(composer.state(draft), 'busy')
        self.assertEqual(composer.state(RULE + '\n❯\xa0texto\n'), 'unknown')


if __name__ == '__main__':
    unittest.main()
