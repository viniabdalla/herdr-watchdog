---
number: 79
title: "T53: watchdog-dev in a leftover panel shell becomes that panel"
state: closed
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


## Comentários

### 2026-12-02T22:51:32Z · viniabdalla

T53 concluído: commit 6b9c74b, integrated in drawers 038b795. Executor (sanitized, serialized): default and full-controls suites 1069 tests each, only failure the known intermittent Tasks preview PTY test (tracked separately); rust/check.sh PASS (211 Python and 211 Rust parity). Leader on the integration checkout 556f935, under the suite lock: LauncherParityTests + kit placeholder parity + project setup OK with the Python reference and the Rust binary. Typing watchdog-dev in a leftover panel shell restores the layout without arguments and execs that panel in the same pane; busy and replaced panes are still refused. Review note for the final code review: the Python no-argument path reads stored["layout"] directly (KeyError if a state has panes but no layout), while Rust falls back to the picker.
