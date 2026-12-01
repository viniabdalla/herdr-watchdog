---
number: 63
title: "T39: Serve Tasks actions from Rust: curator suggestions, checkpoint, Matt skills, Trocar líder"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/63
blocked_by: [62, 58, 75, 28]
updated: 2026-12-01
---

## Parent

#49 (local copy `docs/issues/49-port-rust-rack-de-gavetas.md`). Architecture: `DRAWERS.md` (rack v2). The send and the link follow spec #66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`), which replaces stories 22, 24, 26, 27 and 28 of spec #49.

## What to build

Port the third Tasks screen. Curator suggestions appear with their evidence and are applied only by Vini, through the TODO drawer. Checkpoint shows pending changes and makes one local commit. The Matt skills strip goes through the Despacho. "Trocar líder" lists the panes with an agent and stores the chosen one (spec #66); there is no Religar button.

## Acceptance criteria

- [ ] A suggestion is never applied without Vini's action, and a stale snapshot refuses it (story 12).
- [ ] "Testes passaram" alone never becomes a completion suggestion.
- [ ] Checkpoint makes one local commit and never pushes.
- [ ] "Trocar líder" lists the panes with an agent in the workspace and stores the chosen pane as the link (spec #66, T45).
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every subcommand this ticket moves to Rust.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Each "Never does" item of the drawers touched here (DRAWERS.md, section 2) has at least one test, and tests that pin behavior cite the line of spec #49 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`.


## Comentários

**2026-11-30 — viniabdalla**

2026-11-30: rewired to spec #66. This ticket is now also blocked by T50 (#75) and ports the send and the link as spec #66 defines them (delivery by empty composer, link by pane, "Trocar líder" in place of Religar). The criteria that cited the old identity proof were rewritten.

**2026-12-01 — viniabdalla**

2026-12-01: now also blocked by T23 (#28). T23 makes the skill buttons carry the marked tasks, in the Python Tasks. Doing it first means this port carries that behaviour through the parity suite, instead of the behaviour being written twice.
