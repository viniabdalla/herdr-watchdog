"""Just enough of psutil for the Religar process proof, read from /proc (psutil is not installed here)."""
from pathlib import Path
import os


class Error(Exception):
    pass


class NoSuchProcess(Error):
    def __init__(self, pid):
        super().__init__('process no longer exists (pid=%s)' % pid)


class Process:
    def __init__(self, pid):
        self.pid = int(pid)
        self.dir = Path('/proc') / str(self.pid)
        if not self.dir.is_dir():
            raise NoSuchProcess(self.pid)

    def name(self):
        return (self.dir / 'comm').read_text().strip()

    def cmdline(self):
        return [a.decode() for a in (self.dir / 'cmdline').read_bytes().split(b'\0') if a]

    def environ(self):
        items = (self.dir / 'environ').read_bytes().decode().split('\0')
        return dict(i.split('=', 1) for i in items if '=' in i)

    def cwd(self):
        return os.readlink(self.dir / 'cwd')
