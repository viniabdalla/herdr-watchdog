---
number: 91
title: "T64: A Tasks key opens the project's Session Notes"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/91
blocked_by: []
updated: 2026-12-04
---

## What to build

One Tasks key/button opens the project's Session Notes, `docs/notes/session-notes.md` of the watched worktree (convention adopted 2026-12-04; `watchdog setup` creates the file since T60, #87).

- Opens the file in nvim in a pane of the same workspace; reuses that pane when the notes are already open there (like the layout panes).
- Creates the file from the setup template (`docs/templates/session-notes.md`) when it is missing.
- The key is listed with the other Tasks actions.

## Acceptance criteria

- [ ] With the notes closed, the key opens them in a pane of the same workspace.
- [ ] Pressed again, it focuses the same pane instead of opening another.
- [ ] Missing file: created from the template, then opened.
- [ ] The executor tests of the Dispatch section pass.

## Blocked by

None - can start immediately


## Comentários

### 2026-12-04T17:40:47Z · viniabdalla

T64 integrated in drawers (merge 1c1a64c, branch commit cf35d95). A Tasks key opens docs/notes/session-notes.md of the watched worktree in nvim in a pane of the same workspace, focuses that pane when pressed again, creates the file from the setup template when missing; Python and Rust. Tests cite #91 L15–23. Integration gate run with T62+T64 (.watchdog/run/2026-12-04-leva-T62-T64/): cargo build/test OK, five FULL_CONTROLS suites OK, Python suite 1160 tests with 3 failures all from T62 (Progress presence file); test_progress_panel_parity.py rerun on T64 alone: 8 OK. T62 was sent back.
