---
number: 53
title: "T29: Serve `watchdog list` and `status` from Rust (Base Herdr, Identity drawer)"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/53
blocked_by: [50]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Port the Herdr part of the Base and the Identity drawer far enough to serve `watchdog list` and `watchdog status`: candidate conversations, the verified conversation (account, session, pane) proven from pane, terminal, harness and native session, using Left Undone's identity engine read-only. The verified conversation and the leader link live in Identity (they live in the Despacho today). Bounded transcript reading is included.

## Acceptance criteria

- [ ] `list` and `status` match Python against the Herdr double, for Claude and Codex panes.
- [ ] Two candidates on the same pane produce a choice request, never an automatic pick; none produce the "check Herdr's native registry" error.
- [ ] Left Undone's database is byte-identical after any Identity call.
- [ ] A transcript line containing a command produces no call to the Herdr double or to any process.
- [ ] A Herdr mutation that times out is reported as uncertain and appears once in the double's log.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
