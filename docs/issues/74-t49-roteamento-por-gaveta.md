---
number: 74
title: "T49: Each drawer declares the subcommands it serves"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/74
blocked_by: [72]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

Each drawer declares the words it serves and answers "handled" or "not mine". The binary builds the routing table and is the only place that knows there is a Python to forward to. Porting a subcommand then edits only its owner drawer, not a central list that several executors dispute. Rust only. This ticket overlaps with T48 in the kit and launcher modules; the merge order is the leader's call.

## Acceptance criteria

- [ ] The central list of served subcommands is gone: adding a served subcommand changes only its owner drawer.
- [ ] No crate other than the binary mentions forwarding to Python, and an architecture test enforces it.
- [ ] The several outcome types with a forward variant are one type, defined at the entry.
- [ ] The command-line adapters for `list` and `status`, `pane`, `religar` and `artifacts` live in their owner drawers (Identity, Entrega, Despacho, Curator), not in the panels crate.
- [ ] The environment is read once at the entry and handed down as interpreted values; the Python entry is located once.
- [ ] Forwarding keeps the same arguments, environment and exit code: the parity suite produces the same results as before this ticket.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Tests that pin behavior cite the line of spec #66 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
