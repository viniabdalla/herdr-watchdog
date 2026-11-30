---
number: 52
title: "T28: Serve `project-instructions` and `project-plan` from Rust"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/52
blocked_by: [51]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Move the managed-instructions preview/check/apply and the JSON plan reader into the TODO drawer in Rust, sharing the snapshot/hash rule of the TODO. The bounded regular-file read that other drawers use moves to the Base.

## Acceptance criteria

- [ ] `watchdog project-instructions` preview, check and apply match Python, including refusal when the hash no longer matches.
- [ ] `watchdog project-plan` matches Python on valid and invalid plans and never authorizes anything by itself.
- [ ] A symlink or non-regular file is refused by the Base read, not by each caller.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
