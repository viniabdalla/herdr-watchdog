---
number: 57
title: "T33: Serve `kit fechar`, `perguntar`, `responder` and `desbloquear` from Rust"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/57
blocked_by: [56]
updated: 2026-11-29
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2).

## What to build

Port the rest of the kit: closing an issue only with an evidence comment and then updating the local copy, leader questions and answers, and the unblock request, with the same notices that Progress reads.

## Acceptance criteria

- [ ] The four subcommands keep arguments, output and exit codes (story 20).
- [ ] `kit fechar` without an evidence comment, with a copy outside the project, or with a mismatched number is refused; an unconfirmed close leaves the local copy unchanged.
- [ ] Closing an already closed issue with the same evidence succeeds and does not comment again.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.
