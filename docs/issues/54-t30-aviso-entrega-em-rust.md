---
number: 54
title: "T30: Serve `watchdog aviso` from Rust, with the full pane delivery and lock interop"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/54
blocked_by: [53]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Tracer bullet through Base, Entrega and Despacho. Port the whole Entrega state machine (lock, wait for empty composer, paste, check the full text, Enter, check consumption; uncertain, queued and stalled records) and move the executor notice into the Despacho, next to the executor registry. The Rust lock uses the same lock file and semantics as Python under the per-pane locks folder, so Python and Rust writers never paste at the same time.

## Acceptance criteria

- [ ] `watchdog aviso … pronto|BLOQUEIO` matches Python: waits for an empty composer, checks the whole text, presses Enter and confirms consumption; the executor registry is marked the same way (spec #49, story 22).
- [ ] With a human draft still present after 30 s, the command exits with code 2 and exactly one copy arrives later in the background (story 23).
- [ ] An uncertain delivery is never pasted again (story 24); a changed pane identity suspends as uncertain.
- [ ] Tab is used as the second key only for a plain notice to a busy Codex, never for `/…` or `$…`.
- [ ] Interop: a lock held by Python makes Rust wait, and the reverse (story 25).
- [ ] The Entrega crate does not read the executor registry, the group or the TODO.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
