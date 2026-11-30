---
number: 58
title: "T34: Serve `watchdog religar` from Rust (Identity proves, Despacho sends)"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/58
blocked_by: [54]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Port the Religar end to end with the new split: Identity persists the request and returns the command text, the Despacho sends it through the Entrega, and Identity confirms only when the marker comes back. The link follows the leader to the new pane.

## Acceptance criteria

- [ ] `religar` matches Python on confirmed, failed and cancelled outcomes (story 27).
- [ ] Without the marker nothing is confirmed; an invalid reference is refused.
- [ ] The Identity crate makes no pane-send call; the send comes from the Despacho.
- [ ] A Religar started by Python can be confirmed by Rust, and the reverse.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
