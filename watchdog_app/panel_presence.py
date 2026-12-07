"""Live Progress records and event-driven loaded-revision hints (shared with Rust)."""
import ctypes
from contextlib import contextmanager
import json
import os
from pathlib import Path
import struct
import sys
import time
from . import store
from .compat import fcntl


def _directory():
    runtime = os.environ.get('XDG_RUNTIME_DIR')
    root = (Path(runtime) / 'herdr-watchdog' if runtime else
            Path(os.environ.get('TMPDIR') or '/tmp') / ('herdr-watchdog-' + str(os.getuid())))
    return root / 'panel-presence'


def _started(pid):
    try:
        fields = (Path('/proc') / str(pid) / 'stat').read_text().rsplit(') ', 1)[1].split()
        return fields[19] if fields[0] != 'Z' else None
    except (OSError, IndexError):
        return None


@contextmanager
def _locked():
    # Shared with Rust; keep the lock outside the watched directory.
    parent = _directory().parent
    parent.mkdir(parents=True, exist_ok=True)
    with (parent / 'panel-presence.lock').open('a+b') as file:
        fcntl.flock(file, fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(file, fcntl.LOCK_UN)


def register(repo, binding_file, loaded, role='progress'):
    pid = os.getpid()
    record = dict(role=role, root=str(loaded.root) if loaded else None,
                  branch=loaded.branch if loaded else None, pid=pid, started=_started(pid), repo=str(Path(repo).resolve()),
                  binding=str(Path(binding_file).resolve()) if binding_file else '',
                  revision=loaded.revision if loaded else None)
    try:
        with _locked():
            store.atomic(_directory() / (str(pid) + '.json'), record)
    except OSError:
        pass


def unregister():
    """Remove only this process's Progress record on a normal exit."""
    path = _directory() / (str(os.getpid()) + '.json')
    try:
        with _locked():
            record = json.loads(path.read_text())
            if (record.get('pid') == os.getpid() and record.get('role', 'progress') == 'progress'
                    and record.get('started') == _started(os.getpid())):
                path.unlink(missing_ok=True)
    except (OSError, ValueError, TypeError):
        pass


def _presence(repo, binding_file):
    try:
        with _locked():
            return _read_presence(repo, binding_file)
    except OSError:
        return []


def _read_presence(repo, binding_file):
    repo = str(Path(repo).resolve())
    binding = str(Path(binding_file).resolve()) if binding_file else ''
    live = []
    for path in _directory().glob('*.json'):
        try:
            record = json.loads(path.read_text())
            if not record['started'] or _started(record['pid']) != record['started']:
                path.unlink(missing_ok=True)
            elif (record.get('role', 'progress') == 'progress'
                  and record.get('repo') == repo and record.get('binding') == binding):
                live.append(record)
        except (OSError, ValueError, KeyError, TypeError):
            continue
    return live


def _hint(records, loaded):
    if not records:
        return 'Progress fechado'
    if not loaded or any(record.get('revision') != loaded.revision for record in records):
        return 'Progress em outra versão'
    return ''


def progress_hint(repo, binding_file, loaded):
    return _hint(_presence(repo, binding_file), loaded)


class DirectoryChanges:
    """Watch record events on Linux; fall back to directory mtime if unavailable."""
    def __init__(self):
        self.path = self.stamp = self.fd = None
        self.tried = False

    def _open(self, directory):
        if not sys.platform.startswith('linux'):
            return None
        try:
            libc = ctypes.CDLL(None, use_errno=True)
            libc.inotify_init1.argtypes = [ctypes.c_int]
            libc.inotify_add_watch.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_uint32]
            fd = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
            if fd < 0:
                return None
            # Record writes/renames, creation, removal, and removal of the watched folder.
            if libc.inotify_add_watch(fd, os.fsencode(directory), 0x00000fc8) < 0:
                os.close(fd)
                return None
            return fd
        except (AttributeError, OSError):
            return None

    def close(self):
        if self.fd is not None:
            os.close(self.fd)
            self.fd = None

    def __del__(self):
        self.close()

    def changed(self, directory):
        if directory != self.path:
            self.close()
            self.path, self.stamp, self.tried = directory, None, False
        if not self.tried:
            self.tried = True
            self.fd = self._open(directory)
            if self.fd is not None:
                return True  # Attach before the initial scan, so no event is lost.
        if self.fd is not None:
            changed = False
            try:
                while True:
                    events = os.read(self.fd, 65536)
                    if not events:
                        break
                    changed = True
                    offset = 0
                    while offset + 16 <= len(events):
                        _, mask, _, size = struct.unpack_from('iIII', events, offset)
                        if mask & 0x00008c00:  # ignored, delete-self, move-self
                            self.close()
                            self.tried = False
                            return True
                        offset += 16 + size
            except BlockingIOError:
                return changed
            except OSError:
                self.close()
            if self.fd is not None:
                return changed
        try:
            stamp = directory.stat().st_mtime_ns
        except OSError:
            stamp = None
        changed = stamp != self.stamp
        self.stamp = stamp  # Capture before scanning: concurrent registration stays visible.
        if changed and stamp is not None:
            self.tried = False
        return changed


class ProgressHint:
    """Recompute on record events/input; probe only known Progress PIDs for crashes."""
    def __init__(self):
        self.key = None
        self.records = []
        self.changes = DirectoryChanges()
        self.next_probe = 0
        self.dirty = False
        self.hint = ''

    def close(self):
        self.changes.close()

    def invalidate(self):
        self.dirty = True

    def read(self, repo, binding_file, loaded, *, force=False):
        directory = _directory()
        key = (directory, Path(repo).resolve(),
               Path(binding_file).resolve() if binding_file else None,
               loaded.revision if loaded else None)
        changed = self.changes.changed(directory)
        now = time.monotonic()
        recompute = force or self.dirty or self.key != key or changed
        if not recompute and self.records and now >= self.next_probe:
            self.next_probe = now + 10
            recompute = any(_started(record['pid']) != record['started'] for record in self.records)
        if recompute:
            self.records = _presence(repo, binding_file)
            self.hint = _hint(self.records, loaded)
            self.key, self.next_probe, self.dirty = key, now + 10, False
        return self.hint
