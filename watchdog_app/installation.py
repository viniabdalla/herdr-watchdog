"""Install owned launchers/skills without symlink privileges or shell splitting."""
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import venv
from dataclasses import dataclass, field
from .compat import shell_command
from .store import file_stamp

ROOT = Path(__file__).resolve().parents[1]
OWNER = '.watchdog-install.json'


@dataclass(frozen=True)
class LoadedRevision:
    """Code loaded at panel start; refresh only the original checkout's branch tip."""
    root: Path
    branch: str
    revision: str
    channel: str
    _status_cache: dict = field(default_factory=dict, init=False, compare=False, repr=False)

    def invalidate(self):
        self._status_cache.pop('stamp', None)

    def _ref_paths(self):
        marker = next((root / '.git' for root in (self.root, *self.root.parents)
                       if (root / '.git').exists()), self.root / '.git')
        gitdir = marker
        paths = []
        if marker.is_file():
            text = marker.read_text().strip()
            if not text.startswith('gitdir: '):
                raise OSError('Invalid checkout gitdir')
            gitdir = (marker.parent / text[8:]).resolve()
            paths.append(marker)
        common = gitdir
        link = gitdir / 'commondir'
        paths.append(link)
        if link.is_file():
            common = (gitdir / link.read_text().strip()).resolve()
        paths.extend((gitdir / 'HEAD', gitdir / self.branch, common / self.branch,
                      common / 'packed-refs', common / 'shallow'))
        return tuple(dict.fromkeys(paths))

    @staticmethod
    def _git(root, *args):
        env = {key: value for key, value in os.environ.items() if not key.startswith('GIT_')}
        return subprocess.check_output(['git', '-C', str(root), *args], env=env,
                                       stderr=subprocess.DEVNULL, timeout=2, text=True).strip()

    @classmethod
    def capture(cls, root=ROOT):
        try:
            branch = cls._git(root, 'symbolic-ref', '-q', 'HEAD')
            revision = cls._git(root, 'rev-parse', '--verify', 'HEAD')
            return cls(Path(root), branch, revision, 'main' if branch == 'refs/heads/main' else 'dev')
        except (OSError, subprocess.SubprocessError):
            return None

    def status(self):
        try:
            paths = self._status_cache.get('paths')
            if paths is not None:
                stamp = tuple(file_stamp(path, follow_symlinks=True) for path in paths)
                if self._status_cache.get('stamp') == stamp:
                    return self._status_cache['value']
            paths = self._ref_paths()
            stamp = tuple(file_stamp(path, follow_symlinks=True) for path in paths)
            try:
                tip = self._git(self.root, 'rev-parse', '--verify', self.branch)
                if tip == self.revision:
                    value = self.channel, 0
                else:
                    self._git(self.root, 'merge-base', '--is-ancestor', self.revision, tip)
                    value = self.channel, int(self._git(self.root, 'rev-list', '--count', self.revision + '..' + tip))
            except (OSError, subprocess.SubprocessError, ValueError):
                value = None
            self._status_cache.update(paths=paths, stamp=stamp, value=value)
            return value
        except (OSError, ValueError):
            return None


def account_root():
    return Path(os.environ.get('CODEX_HOME',str(Path.home()/'.codex'))).expanduser().resolve()


def python_path(root):
    return root/('Scripts/python.exe' if os.name=='nt' else 'bin/python')


def runtime_python(*, skip_dependencies=False):
    if skip_dependencies:
        return Path(sys.executable)
    directory = ROOT/'.watchdog-runtime'
    python = python_path(directory)
    if not python.is_file():
        venv.EnvBuilder(with_pip=True).create(directory)
    requirements=['psutil>=5.9,<8']
    if os.name=='nt':
        requirements.append('windows-curses>=2.4,<3')
    subprocess.run([str(python),'-m','pip','install',*requirements],check=True)
    subprocess.run([str(python),'-c','import psutil, curses'],check=True)
    return python


def owned_skill(target):
    try:
        return json.loads((target/OWNER).read_text()) == {'root':str(ROOT)}
    except (OSError, ValueError):
        return False


def check_skill(target):
    if (target.exists() or target.is_symlink()) and not owned_skill(target):
        raise RuntimeError('Refusing to overwrite another skill: '+str(target))


def install_skill(target, python):
    check_skill(target)
    target.mkdir(parents=True,exist_ok=True)
    source=(ROOT/'skills/religar/SKILL.md').read_text()
    command=shell_command([str(python),str(ROOT/'watchdog'),'religar'])+' <ref>'
    (target/'SKILL.md').write_text(source.replace('`watchdog religar <ref>`','`'+command+'`'),encoding='utf-8')
    (target/OWNER).write_text(json.dumps({'root':str(ROOT)}))


def launcher_text(python, *, binary=None, windows=False):
    if binary is not None:
        if windows:
            return ('@echo off\r\nrem watchdog-owned: '+str(ROOT)+'\r\nsetlocal\r\n'
                    'set "WATCHDOG_PYTHON='+str(python)+'"\r\n"'+str(binary)+'" %*\r\n')
        return ('#!/bin/sh\n# watchdog-owned: '+str(ROOT)+'\n'
                'export WATCHDOG_PYTHON='+shlex.quote(str(python))+'\n'
                'exec '+shlex.quote(str(binary))+' "$@"\n')
    if windows:
        return '@echo off\r\nrem watchdog-owned: '+str(ROOT)+'\r\n"'+str(python)+'" "'+str(ROOT/'watchdog')+'" %*\r\n'
    return '#!/bin/sh\n# watchdog-owned: '+str(ROOT)+'\nexec '+shlex.join([str(python),str(ROOT/'watchdog')])+' "$@"\n'


def check_launcher(target):
    if not (target.exists() or target.is_symlink()):
        return
    if target.is_symlink() and target.resolve()==ROOT/'watchdog':
        return
    if not target.is_symlink() and ('watchdog-owned: '+str(ROOT)+'\n') in target.read_text():
        return
    raise RuntimeError('Refusing to overwrite another command: '+str(target))
