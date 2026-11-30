---
number: 59
title: "T35: Serve `watchdog artifacts` from Rust (Curator drawer)"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/59
blocked_by: [53]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Port the artifact listing into the Curator: it receives the conversation already verified by Identity and returns the files created by successful tools in that conversation. It no longer knows the launcher or the panel.

## Acceptance criteria

- [ ] `watchdog artifacts` matches Python on the existing transcript fixtures.
- [ ] A file touched by a failed tool is not listed.
- [ ] The Curator crate has no dependency on the UI or Despacho crates.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
