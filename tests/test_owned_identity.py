"""#97 L25-30: Watchdog owns identity, project discovery and old panel loading."""
import json
import os
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

from watchdog_app import bindings, portable_runtime as runtime
from watchdog_app.store import Store
from support.fake_agents import FakeAgent
from support.herdr_double import HerdrDouble


class OwnedIdentityTests(unittest.TestCase):
    def test_engine_never_probes_an_optional_install(self):
        # #97 L25,29: environment and PATH cannot select a different engine.
        bindings.engine.cache_clear()
        with patch.dict(os.environ, WATCHDOG_LEFT_UNDONE_ROOT='/forbidden'), \
                patch('shutil.which', side_effect=AssertionError('must not probe PATH')):
            self.assertIs(bindings.engine(), runtime)
        bindings.engine.cache_clear()

    def test_claude_and_codex_identity_and_project_without_optional_install(self):
        # #97 L25-26,34: exact native session/account/transcript for both harnesses.
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            api = HerdrDouble(root/'herdr')
            agents = []
            try:
                for kind in ('claude', 'codex'):
                    agent = FakeAgent(root, kind, 'w1:'+kind, kind+'-session', root)
                    agents.append(agent)
                    agent.add_to(api)
                with patch.dict(os.environ, api.env(dict(os.environ, HERDR_ENV='1'))), \
                        patch.object(bindings, 'engine', return_value=runtime):
                    found, errors = bindings.discover(root)
                    self.assertEqual(errors, [])
                    self.assertEqual({b.kind for b in found}, {'claude', 'codex'})
                    for b in found:
                        bindings.verify(b)
                        self.assertEqual(bindings.project_for(b), root)
            finally:
                for agent in agents:
                    agent.close()
                api.close()

    def test_portable_native_foreground_verifies_both_harnesses(self):
        # #97 L25: the owned engine retains the native process boundary on every OS.
        from types import SimpleNamespace
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            agents, processes = {}, {}
            for pid, kind in enumerate(('claude', 'codex'), 41):
                pane, session = 'w1:'+kind, kind+'-session'
                account = root/kind
                history = (account/'projects/project'/(session+'.jsonl') if kind == 'claude'
                           else account/'sessions'/('rollout-'+session+'.jsonl'))
                history.parent.mkdir(parents=True)
                meta = {'sessionId':session, 'cwd':folder} if kind == 'claude' else {
                    'type':'session_meta', 'payload':{'id':session, 'cwd':folder}}
                history.write_text(json.dumps(meta)+'\n')
                variable = 'CLAUDE_CONFIG_DIR' if kind == 'claude' else 'CODEX_HOME'
                processes[pid] = SimpleNamespace(name=lambda kind=kind:kind,
                    environ=lambda variable=variable,account=account,pane=pane: {
                        variable:str(account), 'HERDR_PANE_ID':pane}, create_time=lambda:123.5)
                agents[pane] = dict(agent=kind, pane_id=pane, terminal_id='t'+kind,
                    workspace_id='w1', agent_session={'kind':'id', 'value':session})
            def native(*args):
                if args[:2] == ('agent','list'):
                    return {'agents':list(agents.values())}
                if args[:2] == ('agent','get'):
                    return {'agent':agents[args[2]]}
                pid = 41 if args[-1] == 'w1:claude' else 42
                return {'process_info':{'foreground_processes':[{'pid':pid}]}}
            for platform in ('darwin','win32'):
                with self.subTest(platform=platform), patch.object(runtime,'platform',platform), \
                        patch.object(runtime,'herdr',side_effect=native), \
                        patch.object(runtime,'psutil',SimpleNamespace(Process=processes.__getitem__,Error=OSError)):
                    found, errors = runtime.candidates()
                    self.assertEqual(errors, [])
                    self.assertEqual({b.kind for b in found}, {'claude','codex'})
                    for b in found:
                        runtime.verify(b)
                        self.assertEqual(runtime.binding_project(b), root)

    def test_linux_without_native_context_fails_before_querying_herdr(self):
        # #97 L25: preserve the existing native-context identity contract.
        with patch.object(runtime, 'platform', 'linux'), patch.dict(os.environ, {}, clear=True), \
                patch.object(runtime, 'Herdr') as api:
            with self.assertRaisesRegex(RuntimeError, 'Herdr context missing'):
                runtime.herdr('agent', 'list')
            api.assert_not_called()

    def test_linux_context_recovery_uses_only_the_exact_native_session(self):
        # #97 L25: removing the optional engine preserves exact Codex context recovery.
        from types import SimpleNamespace
        context = dict(HERDR_ENV='1', HERDR_PANE_ID='native:p',
                       HERDR_SOCKET_PATH='/isolated/socket', HERDR_BIN_PATH='/isolated/herdr')
        proc = dict(kind='codex', pane='native:p', pid=42)
        def call(*args):
            if args[:2] == ('agent', 'list'):
                return {'agents':[dict(agent='codex', pane_id='native:p',
                    agent_session=dict(kind='id', value='native-session'))]}
            return {'process_info':{'foreground_processes':[{'pid':42}]}}
        with patch.object(runtime, 'platform', 'linux'), \
                patch.dict(os.environ, {'CODEX_THREAD_ID':'native-session','HERDR_PANE_ID':'stale:p'}, clear=True), \
                patch.object(runtime, 'processes', return_value=[proc]), \
                patch.object(runtime, 'process_environment', return_value=context), \
                patch.object(runtime, 'Herdr', return_value=SimpleNamespace(call=call)):
            runtime.herdr('agent','list')
            self.assertEqual(os.environ['HERDR_PANE_ID'], 'native:p')
            self.assertEqual(os.environ['HERDR_SOCKET_PATH'], '/isolated/socket')

    def test_old_binding_ignores_obsolete_panel(self):
        # #97 L28,36: old panes open without consulting the obsolete companion.
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            b = runtime.Binding('claude', 's', folder, 'p', 't', 'w', 'h', 1, '1')
            store = Store(root/'state')
            state = store.load(b, root)
            state['panes'] = {'left_undone': {'pane_id':'foreign'}, 'tasks': {'pane_id':'tasks'}}
            store.save(b, state)
            self.assertEqual(store.load(b, root)['panes'], {'tasks': {'pane_id':'tasks'}})

    def test_no_external_identity_dependency_in_runtime_sources(self):
        # #97 L35: no optional import, path, environment or diagnostic remains.
        root = Path(__file__).resolve().parents[1]
        matches = []
        for directory in ('watchdog_app', 'tools', 'rust/crates'):
            for file in (root/directory).rglob('*'):
                if file.suffix in ('.py', '.rs') and re.search(r'left.?undone', file.read_text(), re.I):
                    matches.append(str(file.relative_to(root)))
        self.assertEqual(matches, [])
