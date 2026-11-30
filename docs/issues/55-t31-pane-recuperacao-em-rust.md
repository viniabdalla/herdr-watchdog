---
number: 55
title: "T31: Serve `watchdog pane` recovery commands from Rust"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/55
blocked_by: [54]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Serve `pane resume`, `watch`, `reconcile`, `queue-snapshot`, `resolve-queue` and `recover-notice` from Rust over the delivery records written by either implementation, so the leader can unstick a queue the same way as today.

## Acceptance criteria

- [ ] Each recovery command matches Python on records created by Python and on records created by Rust (story 26).
- [ ] Resuming an already consumed delivery reports consumed and sends nothing to the pane.
- [ ] Resume continues from the saved step and never repeats a paste.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
