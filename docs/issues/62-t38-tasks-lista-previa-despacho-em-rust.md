---
number: 62
title: "T38: Serve Tasks list, selection, preview and dispatch from Rust"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/62
blocked_by: [60, 54, 51, 75]
updated: 2026-11-30
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2). The send and the link follow spec #66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`), which replaces stories 22, 24, 26, 27 and 28 of spec #49.

## What to build

Port the first two Tasks screens: the task list with Space selection, and the send preview with the exact text and the leader pane for Despachar (p), Implementar aqui (h) and Verify Leader (v). The first dispatch sends the goal; later ones only send "Grupo atualizado: +…". All rules live in the drawers below; the screens only ask.

## Acceptance criteria

- [ ] Space marks tasks as today (story 4); p and h show the preview with the exact text and leader pane before sending (story 5).
- [ ] First dispatch sends the goal, later ones only add to the group (story 6); a repeated dispatch does not duplicate `members`.
- [ ] Verify Leader sends to the linked pane and is refused only when the pane is gone or hosts neither Claude nor Codex (spec #66; replaces story 7 of spec #49).
- [ ] Every send follows the delivery of spec #66 (wait for an empty composer, no text comparison), and the screen shows waiting and held deliveries with the discard action (T43, T44).
- [ ] Cancelling the preview sends nothing and leaves the group unchanged.
- [ ] The Tasks crate code has no TODO, delivery or identity rule of its own (architecture test plus review).
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.


## Comentários

**2026-11-30 — viniabdalla**

2026-11-30: rewired to spec #66. This ticket is now also blocked by T50 (#75) and ports the send and the link as spec #66 defines them (delivery by empty composer, link by pane, "Trocar líder" in place of Religar). The criteria that cited the old identity proof were rewritten.
