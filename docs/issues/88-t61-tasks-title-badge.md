---
number: 88
title: "T61: Tasks title badge: main or dev, and how many commits behind"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/88
blocked_by: []
updated: 2026-12-04
---

## What to build

The right end of the Tasks title line shows which Watchdog code the panel runs and whether it is behind:

```
WATCHDOG / TASKS          main ✓
WATCHDOG / TASKS          main ↓3
WATCHDOG / TASKS           dev ↓12
```

- Channel: `main` when the panel's code comes from the checkout on branch `main`; `dev` for any other worktree (whichever one we are developing in).
- `✓` (green): the revision the panel loaded at start is the tip of that checkout's branch.
- `↓n` (yellow): the loaded revision is n commits behind the tip; reopen the panel to update. Like Herdr's "behind" hint.
- No commit hash. The worktree stays where it is today, on the second line (`<worktree> · <leader pane> · <agent> · <conversation id>`).
- The loaded revision is recorded once at panel start; the tip is reread on the normal refresh. The knowledge of "which revision is installed/loaded" belongs to a lower drawer (see DRAWERS.md), not to the Tasks screen; T62 reuses it.

Origin: Vini's request on 2026-12-04 (screenshot: empty space right of the title). On that day the leader had to read /proc to tell 8 workspaces' versions apart.

## Acceptance criteria

- [ ] A panel started at the tip of `main` shows `main ✓`; after one more commit on `main` it shows `main ↓1` without restarting.
- [ ] A panel started from a non-main worktree shows `dev` with its own count.
- [ ] No hash in the title; the second line is unchanged.
- [ ] Narrow pane: the badge never pushes the title onto two lines (it is dropped first).
- [ ] The executor tests of the Dispatch section pass.

## Blocked by

None - can start immediately


## Comentários

### 2026-12-04T16:46:55Z · viniabdalla

T61 integrated in drawers (b0b95ac, branch commit c6f194a). Tasks title shows main ✓ / main ↓N / dev with its own count, refreshed without restart; no hash; badge dropped first on narrow panes. Tests cite #88 L21–34. Integration tests on drawers @ b0b95ac: cargo build + cargo test workspace OK; python suite 1150 tests OK (7 skipped) with the Rust binary; WATCHDOG_FULL_CONTROLS=1 suites (task_disclosure, triage, held_delivery_panels, leader_link, tasks_quit) OK. Logs: .watchdog/run/2026-12-04-leva-T61-T65-T66/.
