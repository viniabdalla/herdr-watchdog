"""Canonical project spelling shared by setup and managed instructions."""
from pathlib import Path

SECOND_MOUNT = Path('/run/media/tropico/KINGSTON240/nextcloud')
CANONICAL_MOUNT = Path('/mnt/nextcloud')


def canonical_project(repo):
    path = Path(repo).resolve()
    if path.is_relative_to(SECOND_MOUNT):
        candidate = CANONICAL_MOUNT/path.relative_to(SECOND_MOUNT)
        try:
            if candidate.samefile(path):
                return candidate
        except OSError:
            pass
    return path
