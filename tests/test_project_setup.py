"""watchdog setup: creates only what is missing and never rewrites existing text."""
from contextlib import redirect_stdout
import io
import json
import re
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from watchdog_app import project_setup, project_instructions  # noqa: E402
from watchdog_app.leader_kit import configuration  # noqa: E402
from watchdog_app.todo import Snapshot  # noqa: E402

DISPATCH = {'harness': 'claude', 'model': 'claude-opus-5-5', 'effort': 'high',
            'permissions': 'full access', 'executor-tests': 'python3 -m unittest tests.test_x',
            'integration-tests': 'python3 -m unittest',
            'limits': 'Preserve running panels', 'always-ask': 'Push and deploy'}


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

    def test_dispatch_delegation_rule_for_new_project(self):
        # #98 L23-28, L36: unconditional delegation cases and installed absolute paths.
        self.run_setup()
        text = (self.repo/'AGENTS.md').read_text().split('## Dispatch\n', 1)[1]
        for required in ('HERDR_PANE_ID', str(ROOT/'watchdog')+' kit abrir',
                         str(ROOT/'docs/dispatch.md'), 'Claude Code Agent tool',
                         'Codex sub-agents', 'Outside Herdr', 'Implementar aqui', 'docs/issues/'):
            self.assertIn(required, text)

    def test_existing_dispatch_rule_is_added_refreshed_and_other_bytes_preserved(self):
        # #98 L29-30, L37: check diagnoses, apply changes only the managed paragraph.
        self.run_setup()
        path = self.repo/'AGENTS.md'
        original = path.read_text()
        start = original.index('## Dispatch\n')+len('## Dispatch\n')
        custom = '\nProject-specific instruction.  \nBranch de integração: `dev`\n\n## Other\nKeep me.\n'
        path.write_text(original[:start]+custom)
        before = path.read_bytes()
        with redirect_stdout(io.StringIO()) as shown:
            self.assertEqual(project_setup.main(['check', '--repo', str(self.repo)]), 1)
        self.assertIn('Delegation rule:', shown.getvalue())
        self.assertEqual(path.read_bytes(), before)
        project_setup.apply(*project_setup.proposals(self.repo))
        installed = path.read_text()
        self.assertTrue(installed.endswith(custom.lstrip('\n')))
        path.write_text(installed.replace(str(ROOT/'watchdog'), '/missing/watchdog'))
        with redirect_stdout(io.StringIO()) as shown:
            self.assertEqual(project_setup.main(['check', '--repo', str(self.repo)]), 1)
        self.assertIn('/missing/watchdog', shown.getvalue())
        project_setup.apply(*project_setup.proposals(self.repo))
        self.assertEqual(path.read_text(), installed)
        self.assertEqual(project_setup.proposals(self.repo)[1], [])

    def test_dispatch_refresh_preserves_crlf_and_trailing_spaces(self):
        # #98 L30, L37: existing project lines stay byte for byte.
        self.run_setup()
        path = self.repo/'AGENTS.md'
        original = path.read_text()
        start = original.index('## Dispatch\n')+len('## Dispatch\n')
        custom = '\nCustom line.  \nBranch de integração: `dev`\n\n## More\nKeep this.\n'
        path.write_bytes((original[:start]+custom).replace('\n', '\r\n').encode())
        project_setup.apply(*project_setup.proposals(self.repo))
        self.assertTrue(path.read_bytes().endswith(custom.lstrip('\n').replace('\n', '\r\n').encode()))
        self.assertEqual(project_setup.proposals(self.repo)[1], [])

    def test_missing_glossary_warns_without_making_setup_outdated(self):
        # #98 L31, L38: the glossary is optional; check warns, without creating it.
        self.run_setup()
        with redirect_stdout(io.StringIO()) as shown:
            self.assertEqual(project_setup.main(['check', '--repo', str(self.repo)]), 0)
        self.assertIn('GLOSSARY.md', shown.getvalue())
        self.assertFalse((self.repo/'GLOSSARY.md').exists())
        (self.repo/'GLOSSARY.md').write_text('# Glossary\n')
        with redirect_stdout(io.StringIO()) as shown:
            self.assertEqual(project_setup.main(['check', '--repo', str(self.repo)]), 0)
        self.assertNotIn('GLOSSARY.md', shown.getvalue())

    def test_check_proposes_optional_ledger_without_writing(self):
        # #86 L41: check offers the local ledger command, without applying it.
        self.run_setup()
        path = self.repo/'AGENTS.md'
        path.write_text(re.sub(r'^Registro de tarefas:.*\n', '', path.read_text(), flags=re.M))
        before = path.read_bytes()
        with redirect_stdout(io.StringIO()) as shown:
            self.assertEqual(project_setup.main(['check', '--repo', str(self.repo)]), 0)
        report = json.loads(shown.getvalue())
        self.assertTrue(any('Registro de tarefas' in s for s in report.get('suggestions', [])))
        self.assertEqual(path.read_bytes(), before)
        command = 'local-ledger record'
        with redirect_stdout(io.StringIO()):
            self.assertEqual(project_setup.main(['apply', '--confirm', '--repo', str(self.repo),
                                                 '--task-ledger', command]), 0)
        self.assertIn('Registro de tarefas: `'+command+'`', path.read_text())
        self.assertEqual(project_setup.proposals(self.repo)[1], [])

    def test_setup_through_symlink_writes_resolved_checkout(self):
        # Spec #78 L62, L71: project aliases resolve before writing Dispatch.
        alias = self.repo.parent/'alias'
        alias.symlink_to(self.repo, target_is_directory=True)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(project_setup.main(['apply', '--confirm', '--repo', str(alias)]), 0)
        self.assertIn('Checkout de integração: `'+str(self.repo)+'`',
                      (self.repo/'AGENTS.md').read_text())

    def test_setup_second_mount_uses_canonical_only_for_same_directory(self):
        # Spec #78 L62, L71: compare device and inode, never rewrite by prefix alone.
        from watchdog_app import project_paths
        mount = self.repo.parent/'second-mount'
        canonical = self.repo.parent/'canonical'
        mount.mkdir()
        canonical.mkdir()
        for case in ('same', 'different', 'missing'):
            with self.subTest(case=case):
                source = mount/case
                source.mkdir()
                target = canonical/case
                if case == 'same':
                    target.symlink_to(source, target_is_directory=True)
                elif case == 'different':
                    target.mkdir()
                expected = target if case == 'same' else source
                with patch.object(project_paths, 'SECOND_MOUNT', mount), \
                     patch.object(project_paths, 'CANONICAL_MOUNT', canonical), \
                     redirect_stdout(io.StringIO()) as out:
                    self.assertEqual(project_setup.main(['apply', '--confirm', '--repo', str(source)]), 0)
                self.assertEqual(json.loads(out.getvalue())['project'], str(expected))
                self.assertIn('Checkout de integração: `'+str(expected)+'`',
                              (source/'AGENTS.md').read_text())

    def test_check_names_every_unfilled_template_field_in_json_and_human_output(self):
        # Spec #78 L41-42, L60, L71: existing template markers cannot pass check.
        with redirect_stdout(io.StringIO()):
            self.assertEqual(project_setup.main(['apply', '--confirm', '--repo', str(self.repo)]), 0)
        expected = ['Modelo dos executores', 'Esforço dos executores',
                    'Permissões dos executores', 'Testes do executor', 'Testes da integração', 'Limites',
                    'Sempre porta única', 'area', 'prioridade', 'resumo']
        for extra in ([], ['--human']):
            with redirect_stdout(io.StringIO()) as shown:
                code = project_setup.main(['check', '--repo', str(self.repo), *extra])
            self.assertEqual(code, 1)
            for field in expected:
                self.assertIn(field, shown.getvalue())
            self.assertIn('placeholder', shown.getvalue())

    def test_check_reports_checkout_and_date_markers_but_ignores_documentation_examples(self):
        # Spec #78 L41-42, L60: scan field values, not worktree/ticket examples.
        self.run_setup()
        agents = self.repo/'AGENTS.md'
        agents.write_text(agents.read_text().replace(str(self.repo), '<caminho absoluto>'))
        todo = self.repo/'TODO.md'
        todo.write_text(todo.read_text().replace('2026-11-28', '<AAAA-MM-DD>'))
        with redirect_stdout(io.StringIO()) as shown:
            code = project_setup.main(['check', '--repo', str(self.repo)])
        self.assertEqual(code, 1)
        self.assertIn('Checkout de integração', shown.getvalue())
        self.assertIn('atualizado', shown.getvalue())

    def test_empty_folder_gets_every_file_and_a_valid_empty_todo(self):
        self.assertEqual(self.run_setup(), ['TODO.md', 'CLAUDE.md', 'AGENTS.md', '.gitignore',
                                            'docs/agents/todo.md', 'docs/issues/README.md',
                                            'docs/notes/session-notes.md'])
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

    # T60 (#87): Session Notes, watchdog_app/project_setup.py proposals() and instructions()
    def test_session_notes_file_and_agents_section_land_before_dispatch(self):
        self.run_setup()
        agents = (self.repo/'AGENTS.md').read_text()
        self.assertLess(agents.index('## Watchdog'), agents.index('## Session Notes'))
        self.assertLess(agents.index('## Session Notes'), agents.index('## Dispatch'))
        self.assertIn('`docs/notes/session-notes.md`', agents)
        self.assertIn('Executors do not edit it.', agents)
        notes = (self.repo/'docs/notes/session-notes.md').read_text()
        self.assertTrue(notes.startswith('# Session Notes'))
        self.assertNotIn('<!--', notes)

    def test_existing_session_notes_file_and_section_are_left_untouched(self):
        (self.repo/'docs/notes').mkdir(parents=True)
        (self.repo/'docs/notes/session-notes.md').write_text('minhas notas\n')
        (self.repo/'AGENTS.md').write_text('# Projeto\n\n## Session Notes\n\nTexto próprio.\n\n## Dispatch\n\nBranch de integração: `dev`\n')
        names = self.run_setup()
        self.assertNotIn('docs/notes/session-notes.md', names)
        self.assertEqual((self.repo/'docs/notes/session-notes.md').read_text(), 'minhas notas\n')
        agents = (self.repo/'AGENTS.md').read_text()
        self.assertEqual(agents.count('## Session Notes'), 1)
        self.assertIn('## Session Notes\n\nTexto próprio.\n', agents)

    def test_skill_lists_the_session_notes_file(self):
        skill = (ROOT/'skills/watchdog-setup/SKILL.md').read_text()
        self.assertGreaterEqual(skill.count('docs/notes/session-notes.md'), 2)


    def test_second_run_changes_nothing(self):
        self.run_setup()
        before = {p: p.read_bytes() for p in self.repo.rglob('*') if p.is_file()}
        self.assertEqual(project_setup.proposals(self.repo)[1], [])
        self.assertEqual({p: p.read_bytes() for p in self.repo.rglob('*') if p.is_file()}, before)

    def test_new_dispatch_splits_executor_and_integration_tests(self):
        # QA test policy, .watchdog/run/2026-12-03/qa-testes-relatorio.md section 9: the executor runs
        # its own tests, the leader runs the full suite once per leva; docs/dispatch.md footer line 54.
        self.run_setup()
        agents = (self.repo/'AGENTS.md').read_text()
        self.assertIn('Testes do executor: `python3 -m unittest tests.test_x`\n', agents)
        self.assertIn('Testes da integração: `python3 -m unittest`\n', agents)
        self.assertNotIn('Testes obrigatórios:', agents)

    def test_an_old_single_tests_field_is_split_only_after_the_ok(self):
        # Same policy for existing projects: check flags the old field, preview proposes the split,
        # the old command becomes the integration tests, and nothing is written before apply.
        self.run_setup()
        agents = self.repo/'AGENTS.md'
        text = agents.read_text()
        old = re.sub(r'^Testes do executor:.*\nTestes da integração:.*$', 'Testes obrigatórios: `make test`',
                     text, count=1, flags=re.M)
        agents.write_text(old)
        with redirect_stdout(io.StringIO()) as shown:
            self.assertEqual(project_setup.main(['check', '--repo', str(self.repo)]), 1)
        self.assertIn('Testes obrigatórios', shown.getvalue())
        self.assertEqual(agents.read_text(), old)
        repo, items = project_setup.proposals(self.repo)
        proposed = dict((name, after) for name, _, after in items)['AGENTS.md']
        self.assertIn('Testes do executor: `<testes do que o executor mexeu>`\n', proposed)
        self.assertIn('Testes da integração: `make test`\n', proposed)
        self.assertNotIn('Testes obrigatórios:', proposed)
        project_setup.apply(repo, items)
        with redirect_stdout(io.StringIO()) as shown:
            self.assertEqual(project_setup.main(['check', '--repo', str(self.repo)]), 1)
        self.assertIn('Testes do executor', shown.getvalue())
        self.assertIn('placeholder', shown.getvalue())

    def test_existing_text_is_kept_and_only_missing_parts_appended(self):
        (self.repo/'TODO.md').write_text('meu todo\n')
        (self.repo/'CLAUDE.md').write_text('# Regras\nsem nova linha')
        (self.repo/'AGENTS.md').write_text('# Projeto\n\n## Dispatch\n\nBranch de integração: `dev`\n')
        (self.repo/'.gitignore').write_text('node_modules\n.watchdog\n')
        self.assertEqual(self.run_setup(), ['CLAUDE.md', 'AGENTS.md', '.gitignore',
                                            'docs/agents/todo.md', 'docs/issues/README.md',
                                            'docs/notes/session-notes.md'])
        self.assertEqual((self.repo/'TODO.md').read_text(), 'meu todo\n')
        self.assertEqual((self.repo/'CLAUDE.md').read_text(), '# Regras\nsem nova linha\n\n@AGENTS.md\n')
        agents = (self.repo/'AGENTS.md').read_text()
        self.assertTrue(agents.startswith('# Projeto\n\n## Watchdog\n'))
        self.assertTrue(agents.endswith('Branch de integração: `dev`\n'))
        self.assertEqual((self.repo/'.gitignore').read_text(), 'node_modules\n.watchdog\n\n/.worktrees/\n')

    def test_file_changed_after_preview_is_refused(self):
        repo, items = project_setup.proposals(self.repo)
        (self.repo/'TODO.md').write_text('escrito por outro\n')
        with self.assertRaises((RuntimeError, FileExistsError)):
            project_setup.apply(repo, items)
        self.assertEqual((self.repo/'TODO.md').read_text(), 'escrito por outro\n')

    def test_setup_installs_the_instructions_in_the_same_step(self):
        # Vini, 2026-12-02 (setup-fix-brief.md, F1): one preview, one ok, one apply.
        self.run_setup()
        self.assertEqual(project_instructions.check(self.repo)['status'], 'current')
        rule = (self.repo/'docs/agents/todo.md').read_text()
        self.assertIn('## Modelo local do TODO.md\n\n````markdown', rule)
        self.assertNotIn('/home/tropico/Projects', rule)
        self.assertEqual(project_setup.proposals(self.repo)[1], [])


    def test_the_skill_order_is_one_preview_one_apply_then_every_check_passes(self):
        # setup-fix-brief.md F1: the skill ran `project-instructions apply` after `setup apply`
        # and its saved preview was always refused as stale on a new project.
        # Spec #78 L44, L60, L71: both new answers fill their named Dispatch fields.
        args = ['--repo', str(self.repo), '--area', 'pessoal', '--prioridade', 'alta', '--resumo', 'Demo',
                '--harness', 'codex', '--model', 'gpt', '--effort', 'médio', '--permissions', 'full access',
                '--executor-tests', 'make test-unit', '--integration-tests', 'make test', '--limits', 'Preserve panels', '--always-ask', 'Push and deploy']
        with redirect_stdout(io.StringIO()) as shown:
            self.assertEqual(project_setup.main(['preview', '--human', *args]), 0)
        self.assertIn('docs/agents/todo.md (absent)', shown.getvalue())
        with redirect_stdout(io.StringIO()):
            self.assertEqual(project_setup.main(['apply', '--confirm', *args]), 0)
            self.assertEqual(project_setup.main(['check', '--repo', str(self.repo)]), 0)
        self.assertEqual(project_instructions.check(self.repo)['status'], 'current')
        dispatch = (self.repo/'AGENTS.md').read_text()
        self.assertIn('Limites: `Preserve panels`', dispatch)
        self.assertIn('Sempre porta única: `Push and deploy`', dispatch)
        self.assertIn('Testes do executor: `make test-unit`', dispatch)
        self.assertIn('Testes da integração: `make test`', dispatch)

    def test_agents_md_says_how_the_project_is_run_and_executors_never_get_the_todo_rules(self):
        # setup-fix-brief.md, item 2: the statement Vini approved; F2: Dispatch carries no TODO rules.
        self.run_setup()
        agents = (self.repo/'AGENTS.md').read_text()
        self.assertIn('This project is managed with Watchdog tasks in TODO.md.', agents)
        self.assertIn('In both cases only the main agent edits TODO.md.', agents)
        self.assertLess(agents.index('## Watchdog\n'), agents.index(project_instructions.BEGIN))
        self.assertLess(agents.index(project_instructions.END), agents.index('## Dispatch'))
        dispatch = configuration(self.repo)['dispatch']
        self.assertNotIn('watchdog-todo', dispatch)
        self.assertNotIn('TODO instructions', dispatch)
        self.assertEqual((self.repo/'CLAUDE.md').read_text(), '@AGENTS.md\n')

    def test_issue_tracker_gets_the_local_copy_rule_and_docs_issues_exists(self):
        # setup-fix-brief.md F3.
        tracker = self.repo/'docs/agents/issue-tracker.md'
        tracker.parent.mkdir(parents=True)
        tracker.write_text('# Issue tracker\n\n## When a skill says "publish to the issue tracker"\n\nCreate a GitHub issue.\n')
        self.assertIn('docs/agents/issue-tracker.md', self.run_setup())
        text = tracker.read_text()
        self.assertIn('## Local copy in `docs/issues/`', text)
        self.assertIn('crie ou atualize o `TODO.md`', text)
        self.assertTrue((self.repo/'docs/issues/README.md').is_file())
        self.assertEqual(project_setup.proposals(self.repo)[1], [])

    def test_an_existing_local_copy_section_in_portuguese_is_kept(self):
        tracker = self.repo/'docs/agents/issue-tracker.md'
        tracker.parent.mkdir(parents=True)
        tracker.write_text('# Issue tracker\n\n## Cópia local em `docs/issues/`\n\nRegra antiga.\n')
        self.run_setup()
        self.assertNotIn('## Local copy', tracker.read_text())

if __name__ == '__main__':
    unittest.main()
