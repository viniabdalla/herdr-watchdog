"""Build the plugin's native executable in its checkout, without application state."""
from pathlib import Path
import subprocess
import sys


def binary_path(root, *, platform=None):
    platform = platform or sys.platform
    name = 'watchdog.exe' if platform == 'win32' else 'watchdog'
    return Path(root)/'rust/target/release'/name


def build_binary(root, *, platform=None):
    root = Path(root)
    try:
        subprocess.run(['cargo', 'build', '--locked', '--manifest-path',
                        str(root/'rust/Cargo.toml'), '--workspace', '--release'],
                       cwd=root, check=True)
    except FileNotFoundError as error:
        raise RuntimeError('Rust/Cargo is required to build watchdog; install the Rust toolchain first.') from error
    binary = binary_path(root, platform=platform)
    if not binary.is_file():
        raise RuntimeError('Build did not produce '+str(binary))
    return binary
