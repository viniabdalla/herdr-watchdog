---
number: 87
title: "T60: watchdog setup adds Session Notes (docs/notes/session-notes.md and the AGENTS.md pointer)"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/87
blocked_by: []
updated: 2026-12-04
---

## What to build

`watchdog setup` (and the `/watchdog-setup` skill that drives it) gives every project the Session Notes convention that herdr-watchdog adopted on 2026-12-04:

- `docs/notes/session-notes.md`: the project's living session notes (Vini's decisions, what is pending on him, what the leader did). Setup creates it from a short template when it is missing and never overwrites an existing one.
- A `## Session Notes` section in `AGENTS.md`, before `## Dispatch`, that points the leader at the file: read it at the start of a session even when no pane has it open; the leader may append and update its own sections, never delete what Vini or another agent wrote; executors do not edit it. Added only when missing.

Both go through the existing preview → apply flow (`watchdog setup check|preview|apply`), like the `## Watchdog` section and `TODO.md`. The skill's plan and report list the two files.

Model text: the `## Session Notes` section in this repo's `AGENTS.md` (commit after ffac5d7).

## Acceptance criteria

- [ ] On a project without them, `setup preview` lists `docs/notes/session-notes.md` (new) and the `## Session Notes` section in `AGENTS.md`; `setup apply` writes both; a second run proposes nothing.
- [ ] An existing `docs/notes/session-notes.md` or `## Session Notes` section is left untouched.
- [ ] The section lands before `## Dispatch` when that section exists.
- [ ] `skills/watchdog-setup/SKILL.md` mentions the notes file in the plan, the stage list and the report.
- [ ] The executor tests of the Dispatch section pass.

## Blocked by

None - can start immediately
