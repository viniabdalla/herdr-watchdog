---
number: 72
title: "T47: Remove the reconciliation and link-transfer machinery and close the Entrega front"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/72
blocked_by: [69, 70, 71]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

Delete what T43 to T46 made unreachable, so the code says what the Watchdog now does, and make the Entrega the only place that types into a pane.

## Acceptance criteria

- [ ] `watchdog pane reconcile`, `resolve-queue` and `recover-notice` no longer exist in Python or Rust; `resume`, `watch`, `queue-snapshot` and the discard command remain. Both sides answer the removed commands with the same usage error.
- [ ] The passages of `docs/dispatch.md` and of the README that cite the removed commands are rewritten for the new behavior. The texts delivered to the leader and to executors that do not concern reconciliation are unchanged.
- [ ] The code for uncertain and stalled deliveries and for the typed queue notice is gone.
- [ ] The link states released and transferring, and the redirects between link files, are gone from the normal path. What only Clean sessions needs stays in the Frozen drawer and still passes the full-controls suite.
- [ ] Pasting, pressing keys and reading the composer are not public outside the Entrega. `kit abrir` delivers the contract to the new executor through the Entrega's send door, under the pane lock (spec #66, story 36).
- [ ] The Religar sender is the only remaining caller of the loose steps and is named as an exception in the architecture test, until Vini decides about Religar. `watchdog religar` still passes its existing tests.
- [ ] An architecture test fails if a crate other than the Entrega, apart from that named exception, pastes or presses keys in a pane.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every behavior this ticket changes.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Tests that pin behavior cite the line of spec #66 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
