---
number: 92
title: "T65: Bring the tab-cleanup panel into main"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/92
blocked_by: []
updated: 2026-12-04
---

## What to build

Bring the tab-cleanup panel (`watchdog tab-cleanup abrir|painel|plano|aplicar`, used by the `/watchdog-cleanup` skill) into main, so the skill links to the installed checkout like `/watchdog-setup` does.

Today it lives only on a side branch that never reached main: commit 790b237 (2026-11-25), now branch `archive/tab-cleanup`, checked out at `01-projects/herdr-watchdog/.worktrees/tab-cleanup`; `~/.agents/skills/watchdog-cleanup` points there (moved from the legacy ~/Projects clone on 2026-12-04).

- Place it in the drawer DRAWERS.md assigns (record the card change), on top of current main; port to Rust where the rack requires it.
- Move `skills/watchdog-cleanup` into main.

## Acceptance criteria

- [ ] `watchdog tab-cleanup …` works from the installed main with the same behavior as 790b237 (plan, panel, apply with confirmation, saved pane tails).
- [ ] `skills/watchdog-cleanup/SKILL.md` is in main and finds the code from the installed checkout.
- [ ] DRAWERS.md names the drawer that owns it.
- [ ] The executor tests of the Dispatch section pass.

## Blocked by

None - can start immediately


## Comentários

### 2026-12-04T16:46:59Z · viniabdalla

T65 integrated in drawers (b0b95ac, branch commit 751de5e). tab-cleanup panel from 790b237 restored in its own Python drawer (DRAWERS.md names it), forwarded by the Rust binary (TabCleanupParityTests), skills/watchdog-cleanup bundled and installed by install-skills.py. Kept in Python by leader ruling (no Rust port). Integration tests on drawers @ b0b95ac: cargo build + cargo test workspace OK; python suite 1150 tests OK (7 skipped) with the Rust binary; WATCHDOG_FULL_CONTROLS=1 suites (task_disclosure, triage, held_delivery_panels, leader_link, tasks_quit) OK. Logs: .watchdog/run/2026-12-04-leva-T61-T65-T66/.
