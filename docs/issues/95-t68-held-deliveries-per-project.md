---
number: 95
title: "T68: ENTREGAS PARADAS shows only the panel's own project, uncertain deliveries included"
state: open
labels: ["bug", "ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/95
blocked_by: []
updated: 2026-12-07
---

## What to build

The ENTREGAS PARADAS block in Tasks and Progress shows only the held deliveries of the panel's own project, and also shows deliveries left "uncertain".

Seen on 2026-12-07: the watchdog-dev panels (wA:p3, wA:p4, project herdr-watchdog) list three held deliveries from tropico-homologacoes (w13:p1, notices T5, T7, T8 pronto). Vini cannot tell which project the block belongs to.

Cause, Python and Rust alike:
- `watchdog_app/pane_delivery.py:283` (`held_deliveries`) reads every `*.pending.json` / `*.queued.*.json` in the shared pane-locks folder, with no project filter. Callers: `tasks_ui.py:241`, `progress_ui.py:200`.
- `rust/crates/entrega/src/held.rs:110` (`panel_lines`) does the same.
- A delivery left "uncertain" is not listed at all, so its release hint never reaches Vini.

Behavior wanted:
- A panel lists a held delivery only when its target pane belongs to the panel's project: the pane of the linked leader, a pane of an executor in the project's registry (`.watchdog/executors.json`), or a pane in a workspace whose worktree is this repository (any worktree of the same repo counts).
- Deliveries of other projects are not shown, not counted and not offered to `x` (discard oldest).
- An "uncertain" delivery is listed with its own state word and its release hint.
- Each line still names the target pane and the release action.
- The block never pushes the task list off screen: at most 3 deliveries are drawn, then `+N more` (on 2026-12-07, 8 held deliveries of another project filled the whole Tasks pane in wA).

## Acceptance criteria

- [ ] With held records for two projects in one pane-locks folder, Tasks and Progress of project A list only A's records (test with the fake Herdr).
- [ ] An uncertain record of the project is listed with its release hint (test).
- [ ] With 8 held deliveries, Tasks still shows its task list (test).
- [ ] `x` never discards another project's delivery (test).
- [ ] Python and Rust return the same lines (parity suite).
- [ ] The executor tests of the Dispatch section pass.

## Does not change

How deliveries are sent, held, released or recorded; the two-minute stall rule; other blocks of Tasks and Progress.

Drawer: Entrega (held list and filter); Painéis UI only draws.
