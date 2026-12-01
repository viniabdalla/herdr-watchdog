"""Only the Entrega types into a pane (spec #66, "Entrega fecha a frente"; ticket #72).

Pasting, pressing keys and reading the composer belong to `pane_delivery.py`. The one named exception is the
Religar sender, `relink_delivery.py`, until Vini decides about the Religar; the Rust twin of this test is
`rust/crates/watchdog/tests/architecture.rs`. Source-level on purpose: a drawer rule has no black-box seam.
"""
from pathlib import Path
import re
import unittest

APP = Path(__file__).resolve().parents[1]/'watchdog_app'
ENTREGA = 'pane_delivery.py'
RELIGAR_EXCEPTION = 'relink_delivery.py'
# Outside the Rust port (drawer Fora, Mission Control generation 1): its terminal reset presses ctrl+c in a shell the
# mission owns; it delivers no message and the port does not carry it.
FORA = ('mission_terminal.py',)
TYPING = (re.compile(r"""['"]send-text['"]|['"]send-keys['"]"""),
          re.compile(r"""['"]agent['"]\s*,\s*['"]prompt['"]"""),
          re.compile(r'\b(?:transport|pane_delivery)\.(?:surface|matches|composer_of)\b'),
          re.compile(r'from\s+\.composer\s+import|from\s+\.\s+import[^\n]*\bcomposer\b|import\s+composer\b'))


def code(text):
    return '\n'.join(line for line in text.splitlines() if not line.lstrip().startswith('#'))


def typists(files):
    """Every module that types or reads a composer without being the Entrega or the named Religar exception."""
    return sorted(name for name, text in files.items()
                  if name not in (ENTREGA, RELIGAR_EXCEPTION, 'composer.py') + FORA
                  and any(pattern.search(code(text)) for pattern in TYPING))


class TypingArchitectureTests(unittest.TestCase):
    def test_a_module_that_pastes_or_presses_keys_outside_the_entrega_fails(self):
        self.assertEqual(typists({'tasks_ui.py': "api.call('pane','send-text',pane,text)"}), ['tasks_ui.py'])
        self.assertEqual(typists({'notice.py': "api.call('agent', 'prompt', pane, text)"}), ['notice.py'])
        self.assertEqual(typists({'curate.py': 'rows = transport.surface(api, pane)'}), ['curate.py'])
        self.assertEqual(typists({'x.py': '# send-text is only a word here', ENTREGA: "'send-text'",
                                  RELIGAR_EXCEPTION: "'send-keys'"}), [])

    def test_only_the_entrega_and_the_named_religar_exception_type_into_a_pane(self):
        files = {path.name: path.read_text() for path in APP.glob('*.py')}
        self.assertIn(RELIGAR_EXCEPTION, files)
        self.assertEqual(typists(files), [])


if __name__ == '__main__':
    unittest.main()
