---
number: 91
title: "T64: A Tasks key opens the project's Session Notes"
state: open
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
