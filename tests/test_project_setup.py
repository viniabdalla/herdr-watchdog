"""watchdog setup: creates only what is missing and never rewrites existing text."""
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from watchdog_app import project_setup, project_instructions  # noqa: E402
from watchdog_app.leader_kit import configuration  # noqa: E402
from watchdog_app.todo import Snapshot  # noqa: E402

DISPATCH = {'harness': 'claude', 'model': 'claude-opus-5-5', 'effort': 'high',
            'permissions': 'full access', 'tests': 'python3 -m unittest'}


class ProjectSetupTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name)/'demo'
        self.repo.mkdir()

    def tearDown(self):
        self.tmp.cleanup()

    def run_setup(self, **extra):
        repo, items = project_setup.proposals(self.repo, area='pessoal', priority='alta',
                                              summary='Demo', dispatch=DISPATCH,
                                              today='2026-11-28', **extra)
        project_setup.apply(repo, items)
        return [name for name, _, _ in items]

    def test_empty_folder_gets_every_file_and_a_valid_empty_todo(self):
        self.assertEqual(self.run_setup(), ['TODO.md', 'CLAUDE.md', 'AGENTS.md', '.gitignore'])
        todo = (self.repo/'TODO.md').read_text()
        self.assertIn('Como escrever neste arquivo', todo)
        self.assertIn('atualizado: 2026-11-28', todo)
        self.assertIn('# TODO — demo', todo)
        snapshot = Snapshot.read(self.repo)
        self.assertEqual((snapshot.format_version, len(snapshot.tasks)), (1, 0))
        self.assertEqual((self.repo/'CLAUDE.md').read_text(), '@AGENTS.md\n')
        self.assertEqual((self.repo/'.gitignore').read_text(), '/.worktrees/\n/.watchdog/\n')
        config = configuration(self.repo)
        self.assertEqual((config['integration'], config['harness'], config['effort']),
                         ('main', 'claude', 'high'))

    def test_second_run_changes_nothing(self):
        self.run_setup()
        before = {p.name: p.read_bytes() for p in self.repo.iterdir()}
        self.assertEqual(project_setup.proposals(self.repo)[1], [])
        self.assertEqual({p.name: p.read_bytes() for p in self.repo.iterdir()}, before)

    def test_existing_text_is_kept_and_only_missing_parts_appended(self):
        (self.repo/'TODO.md').write_text('meu todo\n')
        (self.repo/'CLAUDE.md').write_text('# Regras\nsem nova linha')
        (self.repo/'AGENTS.md').write_text('# Projeto\n\n## Dispatch\n\nBranch de integração: `dev`\n')
        (self.repo/'.gitignore').write_text('node_modules\n.watchdog\n')
        self.assertEqual(self.run_setup(), ['CLAUDE.md', '.gitignore'])
        self.assertEqual((self.repo/'TODO.md').read_text(), 'meu todo\n')
        self.assertEqual((self.repo/'CLAUDE.md').read_text(), '# Regras\nsem nova linha\n\n@AGENTS.md\n')
        self.assertIn('`dev`', (self.repo/'AGENTS.md').read_text())
        self.assertEqual((self.repo/'.gitignore').read_text(), 'node_modules\n.watchdog\n\n/.worktrees/\n')

    def test_file_changed_after_preview_is_refused(self):
        repo, items = project_setup.proposals(self.repo)
        (self.repo/'TODO.md').write_text('escrito por outro\n')
        with self.assertRaises((RuntimeError, FileExistsError)):
            project_setup.apply(repo, items)
        self.assertEqual((self.repo/'TODO.md').read_text(), 'escrito por outro\n')

    def test_instructions_install_on_top_of_setup(self):
        self.run_setup()
        plan = project_instructions.preview(self.repo)
        project_instructions.apply(self.repo, plan, confirmed=True,
                                   root=Path(self.tmp.name)/'state')
        self.assertEqual(project_instructions.check(self.repo)['status'], 'current')
        rule = (self.repo/'docs/agents/todo.md').read_text()
        self.assertIn('## Modelo local do TODO.md\n\n````markdown', rule)
        self.assertNotIn('/home/tropico/Projects', rule)
        self.assertEqual(project_setup.proposals(self.repo)[1], [])


if __name__ == '__main__':
    unittest.main()
