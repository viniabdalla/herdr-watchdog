---
number: 65
title: "T41: Build or download the binary per platform in the plugin and installer"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/65
blocked_by: [64]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

The plugin build compiles or downloads the `watchdog` binary for Linux, macOS and Windows, and the installer keeps offering Herdr, Yazi and herdr-pane-ids. Python stays installed for the forwarded subcommands.

## Acceptance criteria

- [ ] A clean Linux machine gets a working `watchdog` from the installer, and the forwarded subcommands still reach Python (story 18).
- [ ] The plugin build produces or fetches the right binary on Linux, macOS and Windows (story 17); the CI-equivalent check runs at least the Linux build and a cross-target check for the other two.
- [ ] The installer never writes into Left Undone's state (story 16).
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
