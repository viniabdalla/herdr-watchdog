---
number: 89
title: "T62: Tasks says when its Progress is closed or on another version"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/89
blocked_by: [88]
updated: 2026-12-04
---

## What to build

First step of "Tasks owns the panels' lifecycle and version" (decided 2026-12-04 after a GPT-6.2-Astra review against DRAWERS.md, `.watchdog/run/2026-12-04/resposta-tasks-hub.md`):

Tasks tells when its Progress is missing or runs another version:
- "Progress fechado" when no Progress panel of the same binding is running;
- "Progress em outra versão" when it runs, but its loaded revision differs from the Tasks one (compare revisions, even when both come from the same path).

Fact behind it: the launcher reuses a running Progress by its command line without comparing the revision (`rust/crates/ui/src/launcher.rs:165`, `:185`, `:224`), so a Tasks at `main ✓` can sit next to an old Progress.

Out of scope here (decided shape, later tickets): Progress keeps reading TODO.md and the agents' state from the drawers itself, not from the Tasks screen; executors keep reporting straight to the leader, also with Tasks closed; reopening Progress on update is T63.

## Acceptance criteria

- [ ] Current Tasks + old Progress on the same binding: Tasks shows "Progress em outra versão".
- [ ] Progress closed: Tasks shows "Progress fechado"; reopening it clears the hint.
- [ ] Same revision: no hint.
- [ ] The executor tests of the Dispatch section pass.

## Blocked by

- Blocked by #88
