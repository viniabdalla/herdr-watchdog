"""Read-only Git repository identity shared across worktrees (Base)."""
import os
from pathlib import Path
import subprocess


def repository_key(repo):
    path = Path(repo).resolve()
    try:
        result = subprocess.run(['git', '-C', str(path), 'rev-parse', '--path-format=absolute', '--git-common-dir'],
            env={k: v for k, v in os.environ.items() if not k.startswith('GIT_')},
            capture_output=True, text=True, timeout=5)
        if result.returncode == 0:
            return Path(result.stdout.strip()).resolve()
    except (OSError, subprocess.TimeoutExpired):
        pass
    return path
