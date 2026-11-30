---
number: 73
title: "T48: Give the Base named Herdr operations"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/73
blocked_by: [72]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

The Base offers operations with names (read a pane's screen, list panes, the agent of a pane, paste, press a key, split, move, swap, create and focus a tab, panel information) and stops exposing the generic call that takes an argument list. It is the design DRAWERS.md already chose for the Base. Rust only: the Python is not refactored. This ticket overlaps with T49 in the kit and launcher modules; the merge order is the leader's call.

## Acceptance criteria

- [ ] No argument list of the Herdr CLI is written outside the Base, and an architecture test enforces it.
- [ ] The generic call is not public, and the helpers that only forwarded to it are gone.
- [ ] A Herdr mutation with an uncertain result is still never repeated: on a timeout the double records a single call.
- [ ] There is still a single Herdr double in the tests.
- [ ] Behavior does not change: the parity suite produces the same outputs, state files and Herdr-double calls as before this ticket.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Tests that pin behavior cite the line of spec #66 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
