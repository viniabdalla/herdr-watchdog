---
number: 94
title: "Preview panes stop rescanning every process when the leader is not recognised"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/94
blocked_by: []
updated: 2026-12-04
---

## Problem

The Watchdog preview panes burn CPU while nobody looks at them. Measured on 2026-12-04: 19 `watchdog-preview.py` processes (tasks/progress/artifacts across 8 projects), 9 h old, together **2.7 cores** (memory is small: ~410 MB total). Panes bound to a leader sit at 25–38% of a core (Progress) and 6–27% (Tasks); unbound ones at 1–4%.

## Cause (measured, brainstorm with a Fable session in herdr-master wR:p11)

- Progress: the curses thread costs ~0.2%; the `Refresher` thread ~33%. Each `compute` costs ~2 s CPU, almost all in `actions.leader → bindings.discover`, called 3–4 times per round (`Session.for_panel → refresh_leader`, twice in `Progress.poll → verify`, once in `compute`).
- Tasks: `refresh_leader` ~0.41 s CPU every 2 s (~21% of its 25%). `Snapshot.read` 2.4 ms, `clean.poll` 0.3 ms: not the problem; redrawing is not the problem either.
- Why it repeats: `Session.leader()` (`watchdog_app/actions.py:58`) calls `known_candidate → bindings.discover` when the conversation changed **or `binding.history` is empty**. Synthesized bindings (spec #66) have `history=''`, `pid=0`, `account=''`, so `known_candidate` returns None, nothing is kept, and the full scan runs again on every check. 9 state files under `~/.local/state/herdr-watchdog/` have no history (e.g. the herdr-master panel, leader wR:p1).
- One `discover` ≈ 0.4 s CPU: `left_undone.runtime.candidates()` walks ~810 `/proc` entries (~15k reads), plus ~33 subprocesses: `herdr agent get`, `herdr agent list`, ~30 `git rev-parse --show-toplevel` (one per live session, `repository.project_root`), and ~8 full `/proc` passes (`processes`, `detached_codex_reporters`, 6× `codex_daemon_running`).

## Change

1. `Session.leader()` remembers the answer of `known_candidate` (found **or not found**) keyed by (kind, session, pane, terminal), and asks again only when that key changes, or every 60 s while the transcript has not appeared.
2. Progress builds one `Session` per `compute` and hands it to `Agents.poll` and `Progress.poll`, instead of four checks.
3. A key, a click or any action that sends something forces the check right away (bypasses the memory).
4. Optional, same ticket if cheap: `known_candidate` filters by pane before the repository filter (30 `git rev-parse` → 1).

Where: `watchdog_app/actions.py` (leader, known_candidate), `progress_ui.py` (compute), `progress_agents.py`, `session_progress.py`.

## Acceptance

- With the 19 panes open for 10 min: the sum in `ps` is **below 0.3 core**, and no pane above 3%.
- A test with the fake herdr proves **one** scan in 20 rounds with an unrecognised leader, and a new scan when the pane's session changes.
- A key/click/send triggers an immediate check (test).

## Does not change

What each pane shows, keys and buttons, the rhythm of Entregas / long_run / TODO.md reads (alerts like Entregas retidas and blocked executors keep arriving while nobody looks), the send-refusal rule of spec #66, and nothing in left-undone-herdr. No pausing, no visibility detection, no single shared process.

## Risk / open

- A new conversation whose transcript appears after the first answer takes up to 60 s to show usage/context.
- Separate question (possibly another ticket): why the herdr-master leader wR:p1 is "not recognised" — maybe `discover`'s repository filter (`repository_sessions`) when the conversation started in another folder.


## Leader note, 2026-12-07: second cause and Vini's decision

After T67 was integrated, the 6 real panels measured 1.05 core over 10 min (Progress 3-6%, Tasks 27-36%).
Profiling an idle Tasks: ~2 refreshes/s, ~85% of each spent in `panel_presence.progress_hint`
(the "Progress fechado / em outra versão" hint, T62): it read every presence record (~900, all but 7
left dead by tests) and walked every `/proc/*/cmdline`. TODO.md was also reparsed on every refresh.
Vini's decision: the hint becomes event-driven. Progress removes its own record on exit; Tasks
recomputes only when the presence folder changes (inotify, else folder mtime), checks only the shown
Progress pid for crashes, and the full `/proc` walk is removed. Dead records are pruned, tests stop
writing to the real folder, TODO.md is reparsed only when it changes. Done in fix round FIX2-L1
(.watchdog/run/2026-12-07/leva1-correcoes-2.md); the 10-min measurement on the real panels decides
the acceptance.
