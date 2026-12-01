#!/usr/bin/env bash
# Build + Rust tests + parity suite in both modes (Python launcher, Rust binary).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(dirname "$here")"
cargo build --manifest-path "$here/Cargo.toml" --workspace
cargo test --manifest-path "$here/Cargo.toml" --workspace
cd "$repo"
echo "== parity: WATCHDOG_BIN = Python launcher"
WATCHDOG_BIN="$repo/watchdog" python3 -m unittest discover -s tests -p 'test_*parity.py'
WATCHDOG_BIN="$repo/watchdog" python3 -m unittest discover -s tests -p 'test_pane_link.py'
WATCHDOG_BIN="$repo/watchdog" python3 -m unittest discover -s tests -p 'test_pane_follow.py'
echo "== parity: WATCHDOG_BIN = Rust binary"
WATCHDOG_BIN="$here/target/debug/watchdog" python3 -m unittest discover -s tests -p 'test_*parity.py'
WATCHDOG_BIN="$here/target/debug/watchdog" python3 -m unittest discover -s tests -p 'test_pane_link.py'
WATCHDOG_BIN="$here/target/debug/watchdog" python3 -m unittest discover -s tests -p 'test_pane_follow.py'
