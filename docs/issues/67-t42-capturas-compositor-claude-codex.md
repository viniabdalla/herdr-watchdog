---
number: 67
title: "T42: Capture real Claude and Codex composer screens and settle the send sequence"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/67
blocked_by: []
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

In disposable panes that this ticket creates itself (never an existing pane, never the leader's), observe what the Claude and Codex composers show and how they react to paste and Enter. Record it as fixtures and a short findings note under `docs/`, so that T43 is built on facts instead of guesses.

## Acceptance criteria

- [ ] Real captures exist, for Claude and for Codex, of: an empty composer; a person's draft; a long text that wraps over several rows; a paste shown as `[Pasted text #N]`; a slash command with its menu open; a permission dialog; the folder-trust screen; a pane too short to show the whole composer. Where a harness has no such state, the note says so.
- [ ] Each capture is a fixture that the Herdr double can serve as a pane screen, and at least one double test loads them.
- [ ] For each capture the note states the expected answer to "is the composer empty?": empty, busy or unknown.
- [ ] The note reproduces, or rules out with evidence, the case where a slash command that was just pasted was read as an empty composer (spec #66, Problem Statement).
- [ ] The note answers from the real panes, for an idle agent and for a working one: whether text and Enter in a single Herdr call submits the message or inserts a line break; which pause between paste and Enter is needed when they are separate calls; whether Enter on an empty composer does nothing; what the composer shows after Enter while the agent is working; whether Tab instead of the second Enter is still needed for a plain notice to a working Codex.
- [ ] The note ends with one recommended send sequence (single call, or paste, pause, Enter, with the measured pause and the number of Enter retries) for T43 to implement.
- [ ] No session ID, account name or home path of the machine is committed in a capture or in the note: the repository is public.
- [ ] Every pane and tab opened by the ticket is closed at the end, and nothing was typed into a pane the ticket did not create.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
