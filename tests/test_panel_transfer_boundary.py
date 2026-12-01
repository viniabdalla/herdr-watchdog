"""The normal path knows nothing of released or transferring panels (spec #66, "Transferência e posse do vínculo";
ticket #72, criterion 4: "What only Clean sessions needs stays in the Frozen drawer").

Only `panel_transfer.py` (Frozen, with Clean sessions and audit) may name those ownership states and the redirect
file. `relink.py` is the Religar sender and stays as the named exception until Vini decides about the Religar.
"""
from pathlib import Path
import re
import unittest

APP = Path(__file__).resolve().parents[1]/'watchdog_app'
NORMAL_PATH = ('actions.py', 'store.py', 'tasks_ui.py', 'session_progress.py', 'progress_ui.py', 'progress_agents.py',
               'artifacts.py', 'panes.py', 'pane_link.py', 'dispatch.py', 'pane_delivery.py', 'curate.py',
               'leader_kit.py', 'notice.py', 'matt_skills.py', 'progress_notices.py', 'app.py', 'layouts.py')
STATES = re.compile(r"\b(?:released|transferring|successor_binding_file)\b")


def naming(files):
    return sorted(name for name, text in files.items()
                  if name in NORMAL_PATH and STATES.search('\n'.join(l for l in text.splitlines()
                                                                      if not l.lstrip().startswith('#'))))


class PanelTransferBoundaryTests(unittest.TestCase):
    def test_a_normal_path_module_that_names_the_ownership_states_fails(self):
        self.assertEqual(naming({'tasks_ui.py': "if data.get('ownership') == 'released': pass"}), ['tasks_ui.py'])
        self.assertEqual(naming({'store.py': "data['successor_binding_file']"}), ['store.py'])
        self.assertEqual(naming({'clean_sessions.py': "'released'", 'panel_transfer.py': "'transferring'",
                                 'relink.py': "'transferring'", 'actions.py': '# was released'}), [])

    def test_the_normal_path_does_not_name_released_transferring_or_the_successor_file(self):
        files = {path.name: path.read_text() for path in APP.glob('*.py')}
        self.assertIn('panel_transfer.py', files)
        self.assertEqual(naming(files), [])


if __name__ == '__main__':
    unittest.main()
