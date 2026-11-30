---
number: 71
title: "T46: Curator, Artifacts and Progress read whoever is in the leader's pane now"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/71
blocked_by: [70]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

Identity answers one question, "who is in this pane now?": harness, account, session and transcript, or no agent. The curator, Artifacts and Progress ask it at every read and follow the conversation that is there, instead of holding a stored proof.

## Acceptance criteria

- [ ] After the Herdr double replaces the session in the leader's pane, the curator reviews the new conversation, Artifacts lists its files and Progress shows its usage and state, with no relink step.
- [ ] Right after a session change, the curator line says it awaits the first reply of the new session; a TODO change during a review causes a new attempt; real failures still show as failures (bug #33).
- [ ] With no agent in the pane, the three panels say so in one sentence and keep running.
- [ ] `watchdog artifacts` works for a given pane, with the same output from Python and Rust.
- [ ] No panel stores a session as a condition for later reads.
- [ ] The Left Undone state is only read and is byte-identical after the tests; a transcript is read with a limit and never executed.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every behavior this ticket changes.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Tests that pin behavior cite the line of spec #66 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
