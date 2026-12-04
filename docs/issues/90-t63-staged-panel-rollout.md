---
number: 90
title: "T63: Update one test workspace first, then promote to the rest"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/90
blocked_by: [88, 89]
updated: 2026-12-04
---

## What to build

Update one test workspace first, then the rest after Vini's ok. During development some workspaces got the new Watchdog and others didn't; on 2026-12-04 the leader switched 15 panels by hand (Ctrl-C in each panel pane, then the same command from the new checkout, same pane and binding file). This ticket makes that flow a Watchdog feature:

1. **Versions view** (command, and reachable from Tasks): every Herdr workspace with Watchdog panels, its worktree, its panels and each panel's channel and behind count (T61).
2. **Update test**: restart the panels of one chosen workspace on the installed version, in place, keeping each pane and binding file; Tasks and its Progress together, on the same version (closes the T62 hint).
3. **Promote**: after Vini's ok, the same for every other workspace; show the list before acting; never touch a workspace Vini excluded (today: the dev worktree's workspace).
4. Rollback = the same restart on the previous version.

## Acceptance criteria

- [ ] The versions view lists the same workspaces, panels and versions a manual /proc reading gives.
- [ ] "Update test" on one workspace restarts only its panels, in the same panes, with the same binding files; conversation and agent panes are untouched.
- [ ] "Promote" shows the list and acts only after confirmation, skipping excluded workspaces.
- [ ] The executor tests of the Dispatch section pass.

## Blocked by

- Blocked by #88
- Blocked by #89


## Comentários

### 2026-12-04T19:02:23Z · viniabdalla

T63 integrated in drawers (merge af3af5c, branch commit fd3100d). Versions view (Tasks V and `watchdog versions`, --json) lists workspaces, worktrees, panels, channel and behind count from /proc; `update-test` restarts only one workspace's panels in the same panes with the same binding files; `promote` shows the list and acts only after typing PROMOVER, skipping the test and excluded workspaces (exclusions persist; dev checkouts excluded automatically); rollback = --target-root of the previous checkout. Usage: docs/panel-versions.md. Tests cite #90 L15–24. Integration gate: cargo build/test OK; Python suite Ran 1172 tests in 1267.890s OK with the Rust binary; five FULL_CONTROLS suites OK (.watchdog/run/2026-12-04-leva-T63/).
