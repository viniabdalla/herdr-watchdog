#!/usr/bin/env python3
"""Herdr argv entry: select the native executable and its Python fallback runtime."""
from pathlib import Path
import os
import subprocess
import sys


def main(args=None, *, root=None, platform=None):
    root = Path(root) if root is not None else Path(__file__).resolve().parent
    windows = (platform or sys.platform) == 'win32'
    python = root/'.watchdog-runtime'/('Scripts/python.exe' if windows else 'bin/python')
    binary = root/'rust/target/release'/('watchdog.exe' if windows else 'watchdog')
    for path, description in ((python, 'dependencies'), (binary, 'binary')):
        if not path.is_file():
            print('Watchdog '+description+' unavailable. Run: '+sys.executable+' '+str(root/'install.py'),
                  file=sys.stderr)
            return 2
    env = dict(os.environ, WATCHDOG_PYTHON=str(python))
    return subprocess.call([str(binary), *(sys.argv[1:] if args is None else args)], env=env)


if __name__ == '__main__':
    raise SystemExit(main())
