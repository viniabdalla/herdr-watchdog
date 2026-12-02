---
number: 79
title: "T53: watchdog-dev in a leftover panel shell becomes that panel"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/79
blocked_by: []
updated: 2026-12-02
---

## Parent

#78

## What to build

Typing `watchdog-dev` (no arguments) in the shell left in a Watchdog panel's own pane brings the panels back: the launcher arranges the other panels as usual and then becomes that panel in the same pane, instead of refusing with "tasks pane is running another command; leaving it untouched". Works for every panel role, in Python and Rust. A panel pane running some other command, or replaced by another terminal, is still refused. See spec #78, Implementation Decisions (Launcher).

## Acceptance criteria

- [ ] Launcher parity test: open layout 4, end the Tasks panel process, run the launcher with `HERDR_PANE_ID` set to that pane and its foreground reported as the launcher; exit 0, no new terminal for Tasks, the other panels running, the process becomes the Tasks panel; same result from Python and Rust.
- [ ] Same for a leftover Progress pane.
- [ ] Existing refusals unchanged: busy pane with another command, replaced terminal (existing parity tests stay green).
- [ ] No `--repo` needed when the pane's cwd is the project.
- [ ] Both mandatory suites and `rust/check.sh` pass.

## Blocked by

None (can start immediately).
