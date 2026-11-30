---
number: 61
title: "T37: Serve the Progress panel from Rust"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/61
blocked_by: [60, 56, 51]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Port Progress: group bar, project bar and the AGENTES section with BLOQUEIO executors in red at the top and queued ones with a yellow dot, plus the Unblock button that asks the leader. The verified state of each agent comes from Identity. Generation-1 run rows are no longer shown.

## Acceptance criteria

- [ ] In a pty against the Herdr double, the rendered screen matches Python for the same group and executor registry (stories 8 and 9).
- [ ] Unblock sends the same request to the leader as Python, through the Entrega (story 10).
- [ ] Progress writes no executor registry and reads no generation-1 state.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
