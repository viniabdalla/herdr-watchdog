---
number: 84
title: "T57: setup check warns when the global watchdog cannot read the project's TODO.md"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/84
blocked_by: [81]
updated: 2026-12-02
---

## Parent

#78

## What to build

`watchdog setup check` warns when the `watchdog` found on PATH cannot read the project's TODO.md (for example the global launcher from main rejects `## Triagem`), and says that `watchdog-dev` reads it. The warning never changes the exit status. See spec #78 (audit F7).

## Acceptance criteria

- [ ] With a fake `watchdog` on PATH that rejects the TODO, `setup check` prints a warning naming it and `watchdog-dev`, and exits 0 on an otherwise prepared project.
- [ ] With a `watchdog` that reads the TODO, or when it is the same program, no warning.
- [ ] Both mandatory suites pass.

## Blocked by

- #81 (T55: same `setup check` output)
