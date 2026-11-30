---
number: 70
title: "T45: Tasks is linked to the leader's pane"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/70
blocked_by: [68]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

The Vínculo stores the project and the ID of the leader's pane. Whoever runs in that pane is the leader. Tasks, the launcher and the plugin panel entry use this link, and "Trocar líder" replaces the Religar button. This ticket touches the Tasks panel, as T44 does; the merge order is the leader's call.

## Acceptance criteria

- [ ] After the Herdr double clears the session in the leader's pane, reopens the conversation there, or swaps Claude for Codex, Tasks stays linked and the next send goes to that pane with no relink step.
- [ ] A send from Tasks is refused only when the pane is gone or hosts neither Claude nor Codex. No check of session, account, process or folder gates a send.
- [ ] The preview shows the pane, the harness in it, its current folder and the exact text before sending; cancelling sends nothing and leaves the group unchanged.
- [ ] Within one conversation the first dispatch sends the meta and later ones send only "Grupo atualizado" (spec #49, story 6). After the session in the leader's pane changes, the next dispatch sends the full meta again, because the new conversation has none.
- [ ] "Trocar líder" replaces the Religar button in Tasks: it lists the panes with an agent in the workspace and stores the chosen one. Panels opened together share the link.
- [ ] `watchdog` run inside a pane that hosts an agent links to that pane without asking; `--pane ID` still selects the leader; `--session` is accepted and no longer required.
- [ ] The plugin panel entry stores the pane as the link before opening the screen.
- [ ] A link written by an older version keeps working: its pane is used.
- [ ] When the leader's pane no longer exists, including after a move to another workspace, Tasks says so in one sentence and offers "Trocar líder".
- [ ] `watchdog religar` still works as before, and no panel depends on it. The output of `watchdog list` and `watchdog status` is unchanged.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every behavior this ticket changes.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Tests that pin behavior cite the line of spec #66 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
