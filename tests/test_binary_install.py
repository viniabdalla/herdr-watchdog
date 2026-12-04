"""T41: spec #49 L62-64/L97: portable builds and owned runtime installation."""
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


class BinaryInstallTests(unittest.TestCase):
    def test_build_selects_native_binary_and_checks_output(self):
        # #49 L97: compile the platform binary, not a Python-only launcher.
        from watchdog_app.binary_install import build_binary, binary_path
        for platform, name in [('linux', 'watchdog'), ('darwin', 'watchdog'), ('win32', 'watchdog.exe')]:
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                def compile(command, **kwargs):
                    self.assertEqual(command, ['cargo', 'build', '--locked', '--manifest-path',
                                              str(root/'rust/Cargo.toml'), '--workspace', '--release'])
                    self.assertTrue(kwargs['check'])
                    output = root/'rust/target/release'/name
                    output.parent.mkdir(parents=True)
                    output.touch()
                with patch('watchdog_app.binary_install.subprocess.run', side_effect=compile):
                    self.assertEqual(build_binary(root, platform=platform), binary_path(root, platform=platform))
                    self.assertEqual(binary_path(root, platform=platform).name, name)

    def test_success_without_binary_is_an_install_error(self):
        # #49 L64/L97: a clean installer must produce an executable.
        from watchdog_app.binary_install import build_binary
        with tempfile.TemporaryDirectory() as tmp, patch('watchdog_app.binary_install.subprocess.run'):
            with self.assertRaisesRegex(RuntimeError, 'watchdog'):
                build_binary(Path(tmp))

    def test_plugin_boot_selects_exe_and_sets_runtime_for_fallbacks(self):
        # #49 L63/L97: every manifest command uses the native platform binary.
        spec = importlib.util.spec_from_file_location('plugin_boot', ROOT/'plugin-boot.py')
        boot = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(boot)
        for platform, executable, python in [('linux', 'watchdog', 'bin/python'),
                                             ('darwin', 'watchdog', 'bin/python'),
                                             ('win32', 'watchdog.exe', 'Scripts/python.exe')]:
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                runtime = root/'.watchdog-runtime'/python
                runtime.parent.mkdir(parents=True)
                runtime.touch()
                native = root/'rust/target/release'/executable
                native.parent.mkdir(parents=True)
                native.touch()
                with patch.object(boot.subprocess, 'call', return_value=23) as call:
                    self.assertEqual(boot.main(['plugin-panel', 'tasks', '--repo', 'space path'],
                                               root=root, platform=platform), 23)
                command = call.call_args.args[0]
                self.assertEqual(command, [str(native), 'plugin-panel', 'tasks', '--repo', 'space path'])
                self.assertEqual(call.call_args.kwargs['env']['WATCHDOG_PYTHON'], str(runtime))

    def test_relocated_binary_discovers_runtime_for_forwarded_command(self):
        # #49 L63-64: no system psutil is needed for frozen/forwarded Python commands.
        binary = Path(os.environ.get('WATCHDOG_BIN', str(ROOT/'rust/target/release/watchdog')))
        if not binary.is_file() or binary == ROOT/'watchdog':
            self.skipTest('native binary required')
        with tempfile.TemporaryDirectory(prefix='wd runtime space ') as tmp:
            root = Path(tmp)
            (root/'watchdog_app').mkdir()
            entry = root/'watchdog'
            entry.write_text('unused by interpreter double')
            native = root/'rust/target/release/watchdog'
            native.parent.mkdir(parents=True)
            shutil.copy2(binary, native)
            runtime = root/'.watchdog-runtime/bin/python'
            runtime.parent.mkdir(parents=True)
            runtime.write_text('#!'+sys.executable+'\nimport json,sys\nprint(json.dumps(sys.argv[1:]))\nraise SystemExit(23)\n')
            runtime.chmod(0o755)
            env = dict(os.environ, WATCHDOG_PY_ENTRY=str(entry), WATCHDOG_PYTHON='', PATH='')
            result = subprocess.run([str(native), 'mission', 'argument with spaces'], env=env,
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 23, result.stderr)
            self.assertEqual(json.loads(result.stdout), [str(entry), 'mission', 'argument with spaces'])

    def test_clean_installer_launches_native_and_forwarded_commands(self):
        # #49 L62-64/L97: Linux install works without touching another app's state.
        binary = ROOT/'rust/target/release/watchdog'
        if not binary.exists():
            self.skipTest('release build required')
        with tempfile.TemporaryDirectory(prefix='wd clean install ') as tmp:
            root = Path(tmp)/'checkout'
            root.mkdir()
            for name in ('install.py', 'plugin-boot.py', 'watchdog'):
                shutil.copy2(ROOT/name, root/name)
            shutil.copytree(ROOT/'watchdog_app', root/'watchdog_app')
            shutil.copytree(ROOT/'skills', root/'skills')
            native = root/'rust/target/release/watchdog'
            native.parent.mkdir(parents=True)
            # Build double supplies this run's actual Linux release binary.
            tools = Path(tmp)/'tools'
            tools.mkdir()
            cargo = tools/'cargo'
            cargo.write_text('#!'+sys.executable+'\nimport shutil\nshutil.copy2('+repr(str(binary))+','+repr(str(native))+')\n')
            cargo.chmod(0o755)
            env = dict(os.environ, HOME=tmp, CODEX_HOME=str(Path(tmp)/'account'),
                       PATH=str(tools)+os.pathsep+os.environ.get('PATH',''),
                       XDG_STATE_HOME=str(Path(tmp)/'state'), WATCHDOG_STATE_DIR=str(Path(tmp)/'wdstate'))
            installed = subprocess.run([sys.executable, str(root/'install.py'), '--no-plugin',
                                        '--skip-dependencies'], env=env, capture_output=True, text=True)
            self.assertEqual(installed.returncode, 0, installed.stderr)
            launcher = Path(tmp)/'.local/bin/watchdog'
            self.assertIn(str(native), launcher.read_text())
            for args in (['layout', '--list'], ['mission', '--help']):
                actual = subprocess.run([str(launcher), *args], env=env, capture_output=True)
                expected = subprocess.run([sys.executable, str(root/'watchdog'), *args], env=env, capture_output=True)
                self.assertEqual((actual.returncode, actual.stdout, actual.stderr),
                                 (expected.returncode, expected.stdout, expected.stderr))
            self.assertFalse((Path(tmp)/'state/left-undone').exists())

    def test_windows_native_launcher_sets_runtime_and_quotes_exe(self):
        # #49 L63: Windows uses its executable suffix and keeps argv quoting.
        from watchdog_app.installation import launcher_text
        python = Path('C:/Program Files/Watchdog/.watchdog-runtime/Scripts/python.exe')
        native = Path('C:/Program Files/Watchdog/rust/target/release/watchdog.exe')
        text = launcher_text(python, binary=native, windows=True)
        self.assertIn('set "WATCHDOG_PYTHON='+str(python)+'"', text)
        self.assertIn('"'+str(native)+'" %*', text)
