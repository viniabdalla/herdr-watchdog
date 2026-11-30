---
number: 60
title: "T36: Serve the launcher, `layout N` and the picker from Rust"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/60
blocked_by: [53]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Port `watchdog` with no arguments, `layout N`, `pick` and `panel` with a ratatui/crossterm picker and the four layout presets, reusing terminals instead of recreating them. Panels not yet ported are still opened from Python. With `WATCHDOG_FULL_CONTROLS=1`, the Tasks and Progress panels are forwarded whole to Python (decided by Vini on 2026-11-29).

## Acceptance criteria

- [ ] Esc in the picker produces no mutation call to the Herdr double (story 3).
- [ ] Switching layouts moves owned terminals and creates none (stories 1 and 2).
- [ ] An incomplete panel set, repeated ids or a swapped terminal are refused before anything moves.
- [ ] With `WATCHDOG_FULL_CONTROLS=1`, opening Tasks or Progress runs the Python panel with the same arguments (story 15).
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
