---
number: 69
title: "T44: A held delivery tells Vini, never the pane"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/69
blocked_by: [68]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

When a delivery has waited two minutes for an empty composer, or is held with its text still in the composer, Vini sees it in Tasks and in Progress and gets one desktop notification. Nothing about the queue is typed into any pane, and Vini can discard the delivery. This ticket touches the Tasks panel, as T45 does; the merge order is the leader's call.

## Acceptance criteria

- [ ] A delivery waiting or held for two minutes appears in Tasks and in Progress with its pane, the beginning of its text and what releases it (empty the composer, or press Enter there).
- [ ] One desktop notification is sent per delivery and is not repeated.
- [ ] No path types a queue notice into a pane: the Herdr double records no paste other than the deliveries themselves (bug #32, criterion 3).
- [ ] Vini can discard a waiting or held delivery from Tasks, and `watchdog pane` has the equivalent command. Discarding removes the record, never touches the pane, and lets the next delivery of that pane proceed.
- [ ] `watchdog pane queue-snapshot` lists the waiting and held deliveries without changing them.
- [ ] When the delivery closes, its line leaves both panels without a restart.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every behavior this ticket changes.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Tests that pin behavior cite the line of spec #66 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
